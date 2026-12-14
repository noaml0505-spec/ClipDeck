//! App state and the Tauri commands/events the UI uses.
//! Events: `library-changed` (Library), `library-progress` (Library, partial list during a
//! scan), `thumb-ready` ({ path, thumb }). `list_clips` returns a Library too.
use crate::gamenames::{normalize, Catalog};
use crate::gate::ScanGate;
use crate::library::{self, ClipInfo, Index};
use crate::settings::{self, Settings};
use crate::tags::{Source, TagStore};
use crate::thumbs::ThumbQueue;
use crate::watcher::{self, WatchHandle};
use serde::Serialize;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager};

/// Lock order: `scans` before `settings` (and `watch` alone). `cache.index` is taken alone.
/// `tags`, `recent` and `catalog` are leaf locks: held briefly, no other lock is taken while one
/// of them is held, and none is held across a scan, probe, catalog load or emit. The one I/O
/// done under `tags` is saving the small games.json, so saves never interleave.
pub struct AppState {
    settings: Mutex<Settings>,
    cache: library::ProbeCache,
    /// Orders concurrent scans; holds the newest published list.
    scans: Mutex<ScanGate<Vec<ClipInfo>>>,
    thumbs: ThumbQueue,
    watch: Mutex<Option<WatchHandle>>,
    cache_dir: PathBuf,
    /// Stored game tags (games.json).
    tags: Mutex<TagStore>,
    /// Paths ClipDeck is writing or just wrote; save-time detection skips them.
    recent: Mutex<RecentWrites>,
    /// Steam/Epic catalog: loaded on first use, reloaded at most once per `CATALOG_MAX_AGE`.
    catalog: Mutex<Option<(Instant, Arc<Catalog>)>>,
    /// Cloud clips being downloaded (lowercased path) and their cancel flags. Leaf lock.
    hydrating: Mutex<HashMap<String, Arc<AtomicBool>>>,
    /// Clips ClipDeck downloaded and will return to the cloud (hydrated.json). Leaf lock.
    pub(crate) hydrated: Mutex<crate::cloud::Hydrated>,
    /// Clips the player is showing right now (lowercased path). Leaf lock.
    pub(crate) in_use: Mutex<std::collections::HashSet<String>>,
}

pub(crate) fn hydrated_path(state: &AppState) -> PathBuf {
    state.cache_dir.join("hydrated.json")
}

/// How long a path ClipDeck wrote stays exempt from detection after the write finished.
pub const RECENT_TTL: Duration = Duration::from_secs(10);
const CATALOG_MAX_AGE: Duration = Duration::from_secs(60 * 60);

/// Paths of ClipDeck's own writes (lowercased): `None` while the write is in progress, else
/// when it finished.
#[derive(Default)]
pub struct RecentWrites(HashMap<String, Option<Instant>>);

impl RecentWrites {
    fn prune(&mut self, now: Instant) {
        self.0.retain(|_, t| t.is_none_or(|t| now.saturating_duration_since(t) < RECENT_TTL));
    }
    /// `path` is about to be written; exempt until `add` plus `RECENT_TTL`.
    pub fn begin(&mut self, path: &Path, now: Instant) {
        self.prune(now);
        self.0.insert(path.to_string_lossy().to_lowercase(), None);
    }
    /// `path` was written at `now`.
    pub fn add(&mut self, path: &Path, now: Instant) {
        self.prune(now);
        self.0.insert(path.to_string_lossy().to_lowercase(), Some(now));
    }
    pub fn contains(&self, path: &Path, now: Instant) -> bool {
        match self.0.get(&path.to_string_lossy().to_lowercase()) {
            Some(None) => true,
            Some(Some(t)) => now.saturating_duration_since(*t) < RECENT_TTL,
            None => false,
        }
    }
}

/// Whether a newly created clip should get a save-time detection: not if ClipDeck wrote it.
pub fn should_detect(path: &Path, recent: &RecentWrites, now: Instant) -> bool {
    !recent.contains(path, now)
}

/// Tags after an edit of `src` into `out` (`out_size` bytes): "save as new" copies the source's
/// tag to the new file; "replace" keeps it on the unchanged path, with the new size.
pub fn tag_after_edit(store: &mut TagStore, src: &str, out: &str, out_size: u64, replace: bool) {
    store.copy(src, if replace { src } else { out }, out_size);
}

/// Whether reconcile must leave an orphan tag alone: its file still exists (e.g. its probe
/// failed this scan, or its folder left the library), or it is under a library folder that is
/// missing right now (unplugged drive).
fn orphan_keeper(folders: &[String]) -> impl Fn(&str) -> bool {
    let missing: Vec<String> = folders.iter().filter(|f| !Path::new(f).is_dir()).cloned().collect();
    // The missing-root check first: stat'ing a path on an unplugged drive can be slow.
    move |path| library::in_folders(Path::new(path), &missing) || Path::new(path).exists()
}

/// Reconciles `tags` against `present` without holding the lock during `keep`'s file-system
/// checks: the orphan keys are gathered under the lock, checked with it released, then applied
/// under it again. A tag that became an orphan meanwhile was not checked, so it is kept.
/// `save` runs under the lock if anything changed. Returns whether anything changed.
fn reconcile_unlocked(
    tags: &Mutex<TagStore>,
    present: &[(String, u64)],
    keep: impl Fn(&str) -> bool,
    save: impl FnOnce(&TagStore),
) -> bool {
    let candidates = tags.lock().unwrap().orphan_keys(present);
    let droppable: std::collections::HashSet<String> = candidates.into_iter().filter(|k| !keep(k)).collect();
    let mut tags = tags.lock().unwrap();
    let changed = tags.reconcile(present, |k| !droppable.contains(k));
    if changed {
        save(&tags);
    }
    changed
}

fn catalog(state: &AppState) -> Arc<Catalog> {
    if let Some((at, cat)) = &*state.catalog.lock().unwrap() {
        if at.elapsed() < CATALOG_MAX_AGE {
            return cat.clone();
        }
    }
    // Loaded without the lock held; two loads racing just both store a fresh catalog.
    let cat = Arc::new(Catalog::load());
    *state.catalog.lock().unwrap() = Some((Instant::now(), cat.clone()));
    cat
}

/// Gives clips their game from a snapshot of the tags, the folder names and the known names.
struct GameResolver {
    tags: TagStore,
    /// Steam/Epic names first, then tagged games: the spelling `folder_game` returns.
    known: Vec<String>,
    /// Normalized name -> display name (Steam/Epic name if known, else first seen).
    display: HashMap<String, String>,
    /// Folder game per (root, clip directory), lowercased: most clips share a few folders.
    folders: HashMap<String, Option<String>>,
}

impl GameResolver {
    fn new(state: &AppState) -> GameResolver {
        let tags = state.tags.lock().unwrap().clone();
        let mut known = catalog(state).names();
        known.extend(tags.known_games());
        let mut display = HashMap::new();
        for k in &known {
            display.entry(normalize(k)).or_insert_with(|| k.clone());
        }
        GameResolver { tags, known, display, folders: HashMap::new() }
    }

    fn apply(&mut self, clip: &mut ClipInfo) {
        let GameResolver { tags, known, display, folders } = self;
        let tag = tags.get(&clip.path);
        let folder = match tag {
            Some(_) => None,
            None => {
                let path = Path::new(&clip.path);
                let dir = path.parent().map(|d| d.to_string_lossy().to_lowercase()).unwrap_or_default();
                folders
                    .entry(format!("{}|{dir}", clip.folder.to_lowercase()))
                    .or_insert_with(|| library::folder_game(path, &clip.folder, known))
                    .clone()
                    // A known name in the path wins; else a folder the clip is named after.
                    .or_else(|| library::named_folder_game(path, &clip.folder))
            }
        };
        let (game, source) = library::resolve(tag, folder);
        clip.game = game.map(|g| display.get(&normalize(&g)).cloned().unwrap_or(g));
        clip.game_source = source;
    }
}

/// Re-key / prune tags against a completed scan's clips; saves games.json if anything changed.
fn reconcile_tags(state: &AppState, folders: &[String], clips: &[ClipInfo]) {
    let present: Vec<(String, u64)> = clips.iter().map(|c| (c.path.clone(), c.size)).collect();
    reconcile_unlocked(&state.tags, &present, orphan_keeper(folders), |tags| {
        let _ = tags.save(&settings::games_path());
    });
}

/// Watcher callback for a newly created clip (notify thread): read the foreground program now,
/// then name it and store the tag on a short-lived thread, so the watcher never waits.
fn on_clip_created(app: &AppHandle, path: PathBuf) {
    let state = app.state::<AppState>();
    if !should_detect(&path, &state.recent.lock().unwrap(), Instant::now()) {
        return;
    }
    let Some(fg) = crate::foreground::current() else { return };
    let app = app.clone();
    std::thread::spawn(move || {
        let state = app.state::<AppState>();
        let cat = catalog(&state);
        let known = state.tags.lock().unwrap().known_games();
        let Some(game) = crate::foreground::detect(&cat, &fg, &known) else { return };
        let size = std::fs::metadata(&path).map_or(0, |m| m.len());
        let mut tags = state.tags.lock().unwrap();
        tags.set(&path.to_string_lossy(), size, game, Source::Detected);
        let _ = tags.save(&settings::games_path());
    });
}

/// Runs `write` with `paths` marked as ClipDeck's own writes: detection skips them while it
/// runs and for `RECENT_TTL` after.
fn own_writes<T>(app: &AppHandle, paths: &[PathBuf], write: impl FnOnce() -> T) -> T {
    let state = app.state::<AppState>();
    {
        let mut recent = state.recent.lock().unwrap();
        for p in paths {
            recent.begin(p, Instant::now());
        }
    }
    let out = write();
    let mut recent = state.recent.lock().unwrap();
    for p in paths {
        recent.add(p, Instant::now());
    }
    out
}

/// Apply `f` to the tags and save them.
fn update_tags(app: &AppHandle, f: impl FnOnce(&mut TagStore)) -> Result<(), String> {
    let state = app.state::<AppState>();
    let mut tags = state.tags.lock().unwrap();
    f(&mut tags);
    tags.save(&settings::games_path()).map_err(|e| format!("Couldn't save app tags: {e}"))
}

/// A clip list and the scan generation it comes from. The UI ignores a list older than the
/// one it shows, since IPC replies and events can arrive out of order.
#[derive(Clone, Serialize)]
pub struct Library {
    generation: u64,
    clips: Vec<ClipInfo>,
}

#[derive(Clone, Serialize)]
struct ThumbReady {
    path: String,
    thumb: String,
}

pub fn setup(app: &AppHandle) {
    let cache_dir = settings::cache_dir();
    let handle = app.clone();
    let thumbs = ThumbQueue::start(
        cache_dir.clone(),
        2,
        Box::new(move |path, thumb| {
            let _ = handle.emit("thumb-ready", ThumbReady { path, thumb });
        }),
    );
    let hydrated = crate::cloud::Hydrated::load(&cache_dir.join("hydrated.json"));
    app.manage(AppState {
        settings: Mutex::new(settings::load(&settings::settings_path())),
        cache: library::ProbeCache::new(Index::load(&cache_dir.join("index.json"))),
        scans: Mutex::new(ScanGate::default()),
        thumbs,
        watch: Mutex::new(None),
        cache_dir,
        tags: Mutex::new(TagStore::load(&settings::games_path())),
        recent: Mutex::new(RecentWrites::default()),
        catalog: Mutex::new(None),
        hydrating: Mutex::new(HashMap::new()),
        hydrated: Mutex::new(hydrated),
        in_use: Mutex::new(Default::default()),
    });
    allow_assets(app);
    restart_watcher(app);
    start_cloud_returner(app);
}

/// Scan all folders, attach cached thumbs, queue missing ones, persist the probe index.
/// While a long scan runs, partial lists go out as `library-progress` (cached thumbs only) and
/// the index is saved with each one, so quitting mid-import keeps the probes done so far.
///
/// Scans may overlap (an import, a rescan after a rename, the watcher). Each takes a generation;
/// once a newer scan has published, or the folders changed, an older one reports nothing more,
/// and it returns the newest published list instead of its own. With `announce`, a list this
/// scan publishes also goes out as `library-changed`.
fn refresh(app: &AppHandle, announce: bool) -> Library {
    let state = app.state::<AppState>();
    // Generation and folders are read together, so `set_folders` can't fall between them.
    let (generation, folders) = {
        let mut scans = state.scans.lock().unwrap();
        (scans.start(), state.settings.lock().unwrap().folders.clone())
    };
    let index_path = state.cache_dir.join("index.json");
    // Thumb lookups per clip path, so each partial only stats clips it hasn't seen yet.
    let mut thumb_of: HashMap<String, Option<String>> = HashMap::new();
    let mut games = GameResolver::new(&state);
    let mut clips = library::scan(&folders, &state.cache, |partial| {
        let _ = state.cache.index.lock().unwrap().save(&index_path);
        if !state.scans.lock().unwrap().current(generation) {
            return;
        }
        let mut partial = partial.to_vec();
        for c in &mut partial {
            c.thumb = thumb_of.entry(c.path.clone()).or_insert_with(|| state.thumbs.existing(c)).clone();
            games.apply(c);
        }
        // Checked again under the lock, so no partial follows a newer published list.
        let scans = state.scans.lock().unwrap();
        if scans.current(generation) {
            let _ = app.emit("library-progress", Library { generation, clips: partial });
        }
    });
    let _ = state.cache.index.lock().unwrap().save(&index_path);
    for c in &mut clips {
        // A thumb seen during this scan still exists; a missing one may have been made meanwhile.
        c.thumb = match thumb_of.get(&c.path) {
            Some(Some(t)) => Some(t.clone()),
            _ => state.thumbs.existing(c),
        };
    }
    // Only a scan of the current folders may prune tags; tags set meanwhile are kept anyway,
    // since their files exist (see `keep_orphan`).
    if state.scans.lock().unwrap().current(generation) {
        reconcile_tags(&state, &folders, &clips);
    }
    let mut games = GameResolver::new(&state);
    for c in &mut clips {
        games.apply(c);
    }
    let (generation, clips, published) = {
        let mut scans = state.scans.lock().unwrap();
        let (generation, clips, published) = scans.finish(generation, clips);
        if published && announce {
            let _ = app.emit("library-changed", Library { generation, clips: clips.clone() });
        }
        (generation, clips, published)
    };
    // A scan that outlives the window queues nothing: `window_closed` already emptied the queue.
    if published && crate::has_window(app) {
        // Audio-only files have no frame to thumbnail; the UI shows an audio placeholder for them.
        let missing: Vec<ClipInfo> = clips.iter().filter(|c| c.thumb.is_none() && c.has_video).cloned().collect();
        state.thumbs.enqueue(&missing);
    }
    Library { generation, clips }
}

fn restart_watcher(app: &AppHandle) {
    let state = app.state::<AppState>();
    let folders = state.settings.lock().unwrap().folders.clone();
    let (handle, created) = (app.clone(), app.clone());
    let mut slot = state.watch.lock().unwrap();
    *slot = None; // stop the old watcher first
    *slot = watcher::watch(
        &folders,
        move || {
            // Windowless (tray) mode stays light; reopening the window runs a full refresh.
            if crate::has_window(&handle) {
                refresh(&handle, true);
            }
        },
        move |path| on_clip_created(&created, path),
    )
    .ok();
}

/// The clip path, if it is an .mp4 anywhere under one of the library folders.
fn clip_path(app: &AppHandle, path: &str) -> Result<PathBuf, String> {
    let folders = app.state::<AppState>().settings.lock().unwrap().folders.clone();
    let p = PathBuf::from(path);
    if library::in_folders(&p, &folders) {
        Ok(p)
    } else {
        Err("That file isn't in one of your clip folders.".into())
    }
}

/// Let the webview load video/thumbnails from the library folders and the thumbnail cache only.
/// Folders removed later stay readable until the app restarts (scopes can only be narrowed by
/// forbidding, which would block re-adding the folder).
fn allow_assets(app: &AppHandle) {
    let state = app.state::<AppState>();
    let scope = app.asset_protocol_scope();
    let _ = scope.allow_directory(&state.cache_dir, true);
    for f in state.settings.lock().unwrap().folders.iter() {
        let _ = scope.allow_directory(f, true);
    }
}

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> Result<T, String> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

#[tauri::command]
pub fn get_settings(state: tauri::State<'_, AppState>) -> Settings {
    state.settings.lock().unwrap().clone()
}

/// Apply `f` to the settings, persist them, and return the new value.
fn update_settings(app: &AppHandle, f: impl FnOnce(&mut Settings)) -> Result<Settings, String> {
    let state = app.state::<AppState>();
    let mut s = state.settings.lock().unwrap();
    f(&mut s);
    settings::save(&settings::settings_path(), &s).map_err(|e| e.to_string())?;
    Ok(s.clone())
}

/// Whether closing the last window keeps ClipDeck running in the tray.
pub fn keep_running_in_background(app: &AppHandle) -> bool {
    app.try_state::<AppState>().is_some_and(|s| s.settings.lock().unwrap().keep_running_in_background)
}

/// The main window was closed: drop queued thumbnails, nobody is there to see them.
pub fn window_closed(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppState>() {
        state.thumbs.clear();
    }
}

/// Switches Windows autostart with `toggle`, then records it with `save` only if that worked.
/// The registry call runs before (outside) the settings lock `save` takes.
pub fn switch_autostart(
    on: bool,
    toggle: impl FnOnce(bool) -> Result<(), String>,
    save: impl FnOnce(bool) -> Result<Settings, String>,
) -> Result<Settings, String> {
    toggle(on)?;
    save(on)
}

#[tauri::command]
pub async fn set_background(app: AppHandle, on: bool) -> Result<Settings, String> {
    blocking(move || update_settings(&app, |s| s.keep_running_in_background = on)).await?
}

#[tauri::command]
pub async fn set_autostart(app: AppHandle, on: bool) -> Result<Settings, String> {
    use tauri_plugin_autostart::ManagerExt;
    blocking(move || {
        let launcher = app.autolaunch();
        let toggle = |on: bool| {
            if on {
                launcher.enable()
            } else if launcher.is_enabled().unwrap_or(true) {
                launcher.disable()
            } else {
                Ok(())
            }
            .map_err(|e| format!("Couldn't change Start with Windows: {e}"))
        };
        switch_autostart(on, toggle, |on| update_settings(&app, |s| s.start_with_windows = on))
    })
    .await?
}

/// Rescan and tell the UI, instead of waiting for the watcher's debounce. Runs in the
/// background, so the action that called it returns at once even while an import is probing.
fn notify_library(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        refresh(&app, true);
    });
}

#[tauri::command]
pub async fn set_folders(app: AppHandle, folders: Vec<String>) -> Result<Settings, String> {
    blocking(move || {
        let s = {
            // Under the scan lock: no scan reads the old folders after this, and every scan that
            // did can no longer publish.
            let state = app.state::<AppState>();
            let mut scans = state.scans.lock().unwrap();
            scans.invalidate();
            update_settings(&app, |s| s.folders = settings::normalize_folders(folders))?
        };
        allow_assets(&app);
        restart_watcher(&app);
        Ok(s)
    })
    .await?
}

#[tauri::command]
pub async fn set_favorite(app: AppHandle, path: String, on: bool) -> Result<Settings, String> {
    blocking(move || {
        update_settings(&app, |s| {
            s.favorites.retain(|f| !f.eq_ignore_ascii_case(&path));
            if on {
                s.favorites.push(path);
            }
        })
    })
    .await?
}

#[tauri::command]
pub async fn rename_clip(app: AppHandle, path: String, name: String) -> Result<String, String> {
    blocking(move || {
        let p = clip_path(&app, &path)?;
        let target = crate::files::rename_target(&p, &name)?;
        let new_path = own_writes(&app, &[target], || crate::files::rename_clip(&p, &name))?.to_string_lossy().to_string();
        update_settings(&app, |s| {
            for f in s.favorites.iter_mut().filter(|f| f.eq_ignore_ascii_case(&path)) {
                *f = new_path.clone();
            }
        })?;
        update_tags(&app, |t| t.rename(&path, &new_path))?;
        notify_library(&app);
        Ok(new_path)
    })
    .await?
}

#[derive(Clone, Serialize)]
struct Progress {
    path: String,
    ratio: f64,
}

fn progress_emitter(app: &AppHandle, path: &str) -> impl Fn(f64) {
    let (app, path) = (app.clone(), path.to_string());
    move |ratio| {
        let _ = app.emit("edit-progress", Progress { path: path.clone(), ratio });
    }
}

#[derive(Clone, Serialize)]
struct HydrateProgress {
    path: String,
    done: u64,
    total: u64,
}

/// Download a cloud-only clip (OneDrive "online-only") so it can play: reads it through, which
/// makes the provider fetch it, emitting `hydrate-progress` at most every 100 ms (plus the last
/// one). Then probes it (caching the probe, so it keeps its length and audio tracks once it is
/// back in the cloud), and remembers it to return it to the cloud later. Returns the clip as
/// it is now. A clip that was already on this PC is just returned and not remembered.
#[tauri::command]
pub async fn hydrate(app: AppHandle, path: String) -> Result<ClipInfo, String> {
    blocking(move || {
        let p = clip_path(&app, &path)?;
        let state = app.state::<AppState>();
        let key = path.to_lowercase();
        let cancel = Arc::new(AtomicBool::new(false));
        {
            let mut busy = state.hydrating.lock().unwrap();
            if busy.contains_key(&key) {
                return Err("This clip is already downloading.".to_string());
            }
            busy.insert(key.clone(), cancel.clone());
        }
        let result = (|| {
            let was_cloud = library::is_cloud_only(library::file_attrs(&std::fs::metadata(&p).map_err(|e| e.to_string())?));
            if was_cloud {
                // Remembered before reading, so a download that is cancelled, fails or is cut
                // short by quitting is still returned to the cloud later. Hydrating doesn't
                // change the size or modified time.
                let meta = std::fs::metadata(&p).map_err(|e| e.to_string())?;
                let mut h = state.hydrated.lock().unwrap();
                h.upsert(crate::cloud::Entry { path: path.clone(), size: meta.len(), modified_ms: library::modified_ms(&meta), last_used_ms: crate::cloud::now_ms() });
                let _ = h.save(&hydrated_path(&state));
                drop(h);
                let mut last = Instant::now() - Duration::from_secs(1);
                crate::cloud::read_through(&p, &cancel, |done, total| {
                    if done == total || last.elapsed() >= Duration::from_millis(100) {
                        last = Instant::now();
                        let _ = app.emit("hydrate-progress", HydrateProgress { path: path.clone(), done, total });
                    }
                })
                .map_err(|e| if e == "cancelled" { e } else { format!("Couldn't download the clip: {e}") })?;
            }
            let meta = std::fs::metadata(&p).map_err(|e| e.to_string())?;
            let (size, mtime) = (meta.len(), library::modified_ms(&meta));
            let ck = library::cache_key(&path, size, mtime);
            let info = state.cache.probe_once(&ck, || crate::probe::probe(&p))?;
            let _ = state.cache.index.lock().unwrap().save(&state.cache_dir.join("index.json"));
            let folders = state.settings.lock().unwrap().folders.clone();
            let root = folders.iter().find(|f| library::in_folders(&p, std::slice::from_ref(f))).cloned().unwrap_or_default();
            let mut clip = library::clip_info(root, &p, size, mtime, info);
            clip.cloud = library::is_cloud_only(library::file_attrs(&meta));
            clip.thumb = state.thumbs.existing(&clip);
            // The provider may have had no thumbnail for it (OneDrive makes none for big videos):
            // it is local now, so make one; it stays after the clip goes back to the cloud.
            if clip.thumb.is_none() && clip.has_video && !clip.cloud {
                state.thumbs.enqueue(std::slice::from_ref(&clip));
            }
            GameResolver::new(&state).apply(&mut clip);
            Ok(clip)
        })();
        state.hydrating.lock().unwrap().remove(&key);
        result
    })
    .await?
}

/// The player started showing `path`: it is not returned to the cloud while shown.
#[tauri::command]
pub fn clip_in_use(state: tauri::State<'_, AppState>, path: String) {
    state.in_use.lock().unwrap().insert(path.to_lowercase());
}

/// The player stopped showing `path`: its 10 minutes before going back to the cloud start now.
#[tauri::command]
pub fn clip_released(state: tauri::State<'_, AppState>, path: String) {
    state.in_use.lock().unwrap().remove(&path.to_lowercase());
    let mut h = state.hydrated.lock().unwrap();
    if let Some(e) = h.get_mut(&path) {
        e.last_used_ms = crate::cloud::now_ms();
        let _ = h.save(&hydrated_path(&state));
    }
}

/// Once a minute, on a lowest-priority thread, return at most one downloaded clip to the cloud
/// (or forget one that changed, was pinned or is gone). Freeing touches only attributes.
pub fn start_cloud_returner(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || {
        lower_thread_priority();
        loop {
            std::thread::sleep(Duration::from_secs(60));
            return_one(&app);
        }
    });
}

fn return_one(app: &AppHandle) {
    use crate::cloud::{eligible, Verdict};
    let state = app.state::<AppState>();
    let entries = state.hydrated.lock().unwrap().entries.clone();
    let now = crate::cloud::now_ms();
    for e in entries {
        let key = e.path.to_lowercase();
        // Downloading counts as in use, so a download longer than the wait isn't cut short.
        let in_use = state.in_use.lock().unwrap().contains(&key) || state.hydrating.lock().unwrap().contains_key(&key);
        let current = std::fs::metadata(&e.path).ok().map(|m| (m.len(), library::modified_ms(&m), library::file_attrs(&m)));
        let verdict = eligible(&e, now, in_use, current);
        if verdict == Verdict::Wait {
            continue;
        }
        let mut h = state.hydrated.lock().unwrap();
        // A failed free keeps the entry, at the back, so it doesn't hold up the others.
        if verdict == Verdict::Free && crate::cloud::free(Path::new(&e.path)).is_err() {
            h.move_to_back(&e.path);
        } else {
            h.remove(&e.path);
        }
        let _ = h.save(&hydrated_path(&state));
        return;
    }
}

#[cfg(windows)]
fn lower_thread_priority() {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_LOWEST};
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_LOWEST) };
}

#[cfg(not(windows))]
fn lower_thread_priority() {}

/// Stop downloading `path` (no-op if it isn't downloading).
#[tauri::command]
pub fn cancel_hydrate(state: tauri::State<'_, AppState>, path: String) {
    if let Some(flag) = state.hydrating.lock().unwrap().get(&path.to_lowercase()) {
        flag.store(true, std::sync::atomic::Ordering::Relaxed);
    }
}

/// Trim / drop audio stems. Returns the path of the resulting clip.
#[tauri::command]
pub async fn edit_clip(app: AppHandle, path: String, spec: crate::edit::EditSpec, replace: bool) -> Result<String, String> {
    blocking(move || {
        let p = &clip_path(&app, &path)?;
        let info = crate::probe::probe(p)?;
        let meta = crate::edit::ClipMeta { audio_tracks: info.audio_tracks, has_video: info.has_video };
        let target = if replace { p.clone() } else { crate::edit::save_as_path(p)? };
        let out = own_writes(&app, &[target], || crate::edit::apply(p, &spec, &meta, replace, &progress_emitter(&app, &path)))?;
        // In case another file took the predicted name meanwhile.
        app.state::<AppState>().recent.lock().unwrap().add(&out, Instant::now());
        let out_str = out.to_string_lossy().to_string();
        let size = std::fs::metadata(&out).map_or(0, |m| m.len());
        update_tags(&app, |t| tag_after_edit(t, &path, &out_str, size, replace))?;
        notify_library(&app);
        Ok(out.to_string_lossy().to_string())
    })
    .await?
}

/// Mix the given (1-based) audio tracks into an MP3 next to the clip. Returns the MP3 path.
#[tauri::command]
pub async fn export_audio(app: AppHandle, path: String, tracks: Vec<u32>) -> Result<String, String> {
    blocking(move || {
        let out = crate::edit::export_audio(&clip_path(&app, &path)?, &tracks, &progress_emitter(&app, &path))?;
        Ok(out.to_string_lossy().to_string())
    })
    .await?
}

#[tauri::command]
pub async fn copy_clip(app: AppHandle, path: String) -> Result<(), String> {
    blocking(move || crate::clipboard::copy_file(&clip_path(&app, &path)?)).await?
}

/// A clip `delete_clips` couldn't delete, and why.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct DeleteFailure {
    pub path: String,
    pub error: String,
}

/// Runs `delete` on every path (a failure doesn't stop the rest), then, if any was deleted,
/// `finish` once with the deleted paths. Returns the failures; an error from `finish`.
pub fn delete_each(
    paths: &[String],
    delete: impl Fn(&str) -> Result<(), String>,
    finish: impl FnOnce(&[String]) -> Result<(), String>,
) -> Result<Vec<DeleteFailure>, String> {
    let mut done = Vec::new();
    let mut failed = Vec::new();
    for p in paths {
        match delete(p) {
            Ok(()) => done.push(p.clone()),
            Err(error) => failed.push(DeleteFailure { path: p.clone(), error }),
        }
    }
    if !done.is_empty() {
        finish(&done)?;
    }
    Ok(failed)
}

/// Moves clips to the Recycle Bin, then updates favorites and tags and rescans once.
/// Returns the clips that couldn't be moved.
#[tauri::command]
pub async fn delete_clips(app: AppHandle, paths: Vec<String>) -> Result<Vec<DeleteFailure>, String> {
    blocking(move || {
        delete_each(
            &paths,
            |p| crate::files::trash_clip(&clip_path(&app, p)?),
            |done| {
                let is_done = |f: &String| done.iter().any(|d| d.eq_ignore_ascii_case(f));
                let favorites = update_settings(&app, |s| s.favorites.retain(|f| !is_done(f)));
                let tags = update_tags(&app, |t| done.iter().for_each(|d| t.remove(d)));
                // The files are gone either way: the library must show it.
                notify_library(&app);
                favorites.and(tags).map(|_| ())
            },
        )
    })
    .await?
}

/// Tag clips by hand: `game` (`None` = Not a game), or with `clear` back to automatic.
#[tauri::command]
pub async fn set_game(app: AppHandle, paths: Vec<String>, game: Option<String>, clear: bool) -> Result<(), String> {
    blocking(move || {
        let game = match game.map(|g| g.trim().to_string()) {
            Some(g) if g.is_empty() => return Err("Game name can't be empty.".to_string()),
            g => g,
        };
        let clips = paths.iter().map(|p| clip_path(&app, p)).collect::<Result<Vec<_>, _>>()?;
        let sizes: Vec<u64> = clips.iter().map(|p| std::fs::metadata(p).map_or(0, |m| m.len())).collect();
        update_tags(&app, |t| {
            for (path, size) in paths.iter().zip(sizes) {
                if clear {
                    t.clear(path);
                } else {
                    t.set(path, size, game.clone(), Source::Manual);
                }
            }
        })?;
        notify_library(&app);
        Ok(())
    })
    .await?
}

#[tauri::command]
pub async fn list_clips(app: AppHandle) -> Result<Library, String> {
    blocking(move || refresh(&app, false)).await
}

#[tauri::command]
pub async fn read_audio_track(app: AppHandle, path: String, track: u32) -> Result<tauri::ipc::Response, String> {
    let p = clip_path(&app, &path)?;
    let bytes = blocking(move || crate::audio::read_track(&p, track)).await??;
    Ok(tauri::ipc::Response::new(bytes))
}

/// A message for the user if ffmpeg/ffprobe can't run, else None.
#[tauri::command]
pub async fn tools_problem() -> Result<Option<String>, String> {
    blocking(crate::proc::tools_problem).await
}

/// Library folders that don't exist right now (unplugged drive, renamed folder…).
#[tauri::command]
pub fn missing_folders(state: tauri::State<'_, AppState>) -> Vec<String> {
    state.settings.lock().unwrap().folders.iter().filter(|f| !std::path::Path::new(f).is_dir()).cloned().collect()
}

/// The newest GitHub release if it is newer than this app. Network trouble counts as "none".
#[tauri::command]
pub async fn check_update(app: AppHandle) -> Option<crate::updates::Update> {
    let update = crate::updates::check(&app).await.ok()??;
    Some(crate::updates::Update { version: update.version })
}

/// Same check, but says why it failed (for the "Check for updates" button).
#[tauri::command]
pub async fn check_update_verbose(app: AppHandle) -> Result<Option<crate::updates::Update>, String> {
    Ok(crate::updates::check(&app).await?.map(|u| crate::updates::Update { version: u.version }))
}

/// Download and install the newest release; the installer relaunches ClipDeck.
#[tauri::command]
pub async fn install_update(app: AppHandle) -> Result<(), String> {
    crate::updates::install(&app).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tags::{Source, TagStore};
    use std::time::{Duration, Instant};

    #[test]
    fn own_writes_are_not_detected() {
        let now = Instant::now();
        let mut recent = RecentWrites::default();
        recent.add(Path::new("C:\\Clips\\a_edit.mp4"), now);
        assert!(!should_detect(Path::new("c:\\clips\\A_EDIT.mp4"), &recent, now + Duration::from_secs(1)));
        assert!(should_detect(Path::new("C:\\Clips\\Replay.mp4"), &recent, now));
        // Entries expire after RECENT_TTL.
        assert!(should_detect(Path::new("C:\\Clips\\a_edit.mp4"), &recent, now + RECENT_TTL + Duration::from_millis(1)));
    }

    #[test]
    fn autostart_setting_follows_only_a_successful_switch() {
        let s = std::cell::RefCell::new(Settings::default());
        let save = |on: bool| {
            s.borrow_mut().start_with_windows = on;
            Ok(s.borrow().clone())
        };
        let out = switch_autostart(true, |on| if on { Ok(()) } else { Err("no".into()) }, save).unwrap();
        assert!(out.start_with_windows);
        // Turning it off fails: nothing is saved, the setting stays on, matching the registry.
        let failed = switch_autostart(false, |_| Err("denied".into()), |_| panic!("must not save"));
        assert_eq!(failed, Err("denied".to_string()));
        assert!(s.borrow().start_with_windows);
        assert!(!switch_autostart(false, |on| if on { Err("no".into()) } else { Ok(()) }, save).unwrap().start_with_windows);
        assert!(!s.borrow().start_with_windows);
    }

    #[test]
    fn edit_copies_tag() {
        let mut store = TagStore::default();
        store.set("C:\\Clips\\a.mp4", 10, Some("Halo".into()), Source::Detected);
        tag_after_edit(&mut store, "C:\\Clips\\a.mp4", "C:\\Clips\\a_edit.mp4", 7, false);
        assert_eq!(store.get("C:\\Clips\\a_edit.mp4").unwrap().game.as_deref(), Some("Halo"));
        assert_eq!(store.get("C:\\Clips\\a_edit.mp4").unwrap().source, Source::Detected);
        assert_eq!(store.get("C:\\Clips\\a.mp4").unwrap().game.as_deref(), Some("Halo"), "source keeps its tag");
        // Replace: same path keeps the tag, with the new size.
        tag_after_edit(&mut store, "C:\\Clips\\a.mp4", "C:\\Clips\\a.mp4", 5, true);
        let t = store.get("C:\\Clips\\a.mp4").unwrap();
        assert_eq!((t.game.as_deref(), t.size), (Some("Halo"), 5));
    }

    #[test]
    fn orphans_kept_when_file_exists_or_folder_missing() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().to_string_lossy().to_string();
        let folders = vec![root.clone(), "Z:\\Unplugged\\Clips".to_string()];
        let here = d.path().join("unprobed.mp4");
        std::fs::write(&here, b"x").unwrap();
        let keep = orphan_keeper(&folders);
        assert!(keep(&here.to_string_lossy()), "file still on disk (e.g. probe failed)");
        assert!(keep("z:\\unplugged\\clips\\sub\\a.mp4"), "drive unplugged");
        assert!(!keep(&d.path().join("gone.mp4").to_string_lossy()));
        assert!(!keep("Z:\\Unplugged\\ClipsOther\\a.mp4"));
    }

    #[test]
    fn reconcile_checks_files_without_the_lock() {
        let tags = Mutex::new(TagStore::default());
        {
            let mut t = tags.lock().unwrap();
            t.set("C:\\Clips\\gone.mp4", 1, Some("Halo".into()), Source::Manual);
            t.set("C:\\Clips\\kept.mp4", 1, Some("Halo".into()), Source::Manual);
            t.set("C:\\Clips\\here.mp4", 1, Some("Halo".into()), Source::Manual);
        }
        let present = vec![("C:\\Clips\\here.mp4".to_string(), 1)];
        let checked = std::cell::RefCell::new(Vec::new());
        let keep = |k: &str| {
            assert!(tags.try_lock().is_ok(), "keep runs with the tags lock released");
            checked.borrow_mut().push(k.to_string());
            k.ends_with("kept.mp4")
        };
        let saves = std::cell::Cell::new(0);
        assert!(reconcile_unlocked(&tags, &present, keep, |_| saves.set(saves.get() + 1)));
        assert_eq!(saves.get(), 1);
        let t = tags.lock().unwrap();
        assert!(t.get("C:\\Clips\\gone.mp4").is_none());
        assert!(t.get("C:\\Clips\\kept.mp4").is_some());
        assert!(t.get("C:\\Clips\\here.mp4").is_some());
        assert!(!checked.borrow().iter().any(|k| k.ends_with("here.mp4")), "present clips aren't stat'ed");
    }

    #[test]
    fn delete_each_reports_failures_and_finishes_once() {
        let paths: Vec<String> = ["a.mp4", "bad.mp4", "c.mp4"].iter().map(|s| s.to_string()).collect();
        let finished = std::cell::RefCell::new(Vec::new());
        let failed = delete_each(
            &paths,
            |p| if p == "bad.mp4" { Err("locked".into()) } else { Ok(()) },
            |done| {
                finished.borrow_mut().push(done.to_vec());
                Ok(())
            },
        )
        .unwrap();
        assert_eq!(failed, vec![DeleteFailure { path: "bad.mp4".into(), error: "locked".into() }]);
        assert_eq!(*finished.borrow(), vec![vec!["a.mp4".to_string(), "c.mp4".to_string()]], "one finish (one rescan)");
        // Nothing deleted: no finish, no rescan.
        let failed = delete_each(&paths[1..2], |_| Err("locked".into()), |_| panic!("must not finish")).unwrap();
        assert_eq!(failed.len(), 1);
        // A bookkeeping error is reported.
        assert_eq!(delete_each(&paths[..1], |_| Ok(()), |_| Err("disk full".into())), Err("disk full".to_string()));
    }
}
