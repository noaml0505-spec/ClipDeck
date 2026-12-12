//! App state and the Tauri commands/events the UI uses.
//! Events: `library-changed` (Library), `library-progress` (Library, partial list during a
//! scan), `thumb-ready` ({ path, thumb }). `list_clips` returns a Library too.
use crate::gate::ScanGate;
use crate::library::{self, ClipInfo, Index};
use crate::settings::{self, Settings};
use crate::thumbs::ThumbQueue;
use crate::watcher::{self, WatchHandle};
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use tauri::{AppHandle, Emitter, Manager};

pub struct AppState {
    settings: Mutex<Settings>,
    cache: library::ProbeCache,
    /// Orders concurrent scans; holds the newest published list.
    scans: Mutex<ScanGate<Vec<ClipInfo>>>,
    thumbs: ThumbQueue,
    watch: Mutex<Option<WatchHandle>>,
    cache_dir: PathBuf,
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
    app.manage(AppState {
        settings: Mutex::new(settings::load(&settings::settings_path())),
        cache: library::ProbeCache::new(Index::load(&cache_dir.join("index.json"))),
        scans: Mutex::new(ScanGate::default()),
        thumbs,
        watch: Mutex::new(None),
        cache_dir,
    });
    allow_assets(app);
    restart_watcher(app);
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
    let mut clips = library::scan(&folders, &state.cache, |partial| {
        let _ = state.cache.index.lock().unwrap().save(&index_path);
        if !state.scans.lock().unwrap().current(generation) {
            return;
        }
        let mut partial = partial.to_vec();
        for c in &mut partial {
            c.thumb = thumb_of.entry(c.path.clone()).or_insert_with(|| state.thumbs.existing(c)).clone();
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
    let (generation, clips, published) = {
        let mut scans = state.scans.lock().unwrap();
        let (generation, clips, published) = scans.finish(generation, clips);
        if published && announce {
            let _ = app.emit("library-changed", Library { generation, clips: clips.clone() });
        }
        (generation, clips, published)
    };
    if published {
        // Audio-only files have no frame to thumbnail; the UI shows an audio placeholder for them.
        let missing: Vec<ClipInfo> = clips.iter().filter(|c| c.thumb.is_none() && c.has_video).cloned().collect();
        state.thumbs.enqueue(&missing);
    }
    Library { generation, clips }
}

fn restart_watcher(app: &AppHandle) {
    let state = app.state::<AppState>();
    let folders = state.settings.lock().unwrap().folders.clone();
    let handle = app.clone();
    let mut slot = state.watch.lock().unwrap();
    *slot = None; // stop the old watcher first
    *slot = watcher::watch(&folders, move || {
        refresh(&handle, true);
    })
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
        let new_path = crate::files::rename_clip(&clip_path(&app, &path)?, &name)?.to_string_lossy().to_string();
        update_settings(&app, |s| {
            for f in s.favorites.iter_mut().filter(|f| f.eq_ignore_ascii_case(&path)) {
                *f = new_path.clone();
            }
        })?;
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

/// Trim / drop audio stems. Returns the path of the resulting clip.
#[tauri::command]
pub async fn edit_clip(app: AppHandle, path: String, spec: crate::edit::EditSpec, replace: bool) -> Result<String, String> {
    blocking(move || {
        let p = &clip_path(&app, &path)?;
        let info = crate::probe::probe(p)?;
        let meta = crate::edit::ClipMeta { audio_tracks: info.audio_tracks, has_video: info.has_video };
        let out = crate::edit::apply(p, &spec, &meta, replace, &progress_emitter(&app, &path))?;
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

#[tauri::command]
pub async fn delete_clip(app: AppHandle, path: String) -> Result<(), String> {
    blocking(move || {
        crate::files::trash_clip(&clip_path(&app, &path)?)?;
        update_settings(&app, |s| s.favorites.retain(|f| !f.eq_ignore_ascii_case(&path)))?;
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
