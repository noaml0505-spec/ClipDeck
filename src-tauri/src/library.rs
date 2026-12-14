use crate::probe::ProbeInfo;
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{mpsc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClipInfo {
    pub path: String,
    /// File name without extension.
    pub name: String,
    pub folder: String,
    pub size: u64,
    pub modified_ms: i64,
    pub duration: f64,
    pub audio_tracks: u32,
    pub has_video: bool,
    /// Absolute path of the cached thumbnail, once it exists.
    pub thumb: Option<String>,
    /// Display name of the clip's game. `None` is "Not a game" (source manual/detected) or
    /// Untagged (source none).
    #[serde(default)]
    pub game: Option<String>,
    #[serde(default)]
    pub game_source: GameSource,
    /// Online-only cloud file (OneDrive placeholder): listed without reading its data.
    #[serde(default)]
    pub cloud: bool,
}

/// Where a clip's game comes from, highest priority first.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum GameSource {
    Manual,
    Detected,
    Folder,
    #[default]
    None,
}

/// The first directory between `root` and the clip, nearest the clip first, whose name is a
/// known game (`gamenames::match_known`); the known spelling is returned. The root itself and
/// paths outside it give `None`.
pub fn folder_game(clip_path: &Path, root: &str, known: &[String]) -> Option<String> {
    let lower = |c: std::path::Component| c.as_os_str().to_string_lossy().to_lowercase();
    let root: Vec<String> = Path::new(root).components().map(lower).collect();
    let dirs: Vec<std::path::Component> = clip_path.parent()?.components().collect();
    if dirs.len() < root.len() || !dirs.iter().zip(&root).all(|(c, r)| lower(*c) == *r) {
        return None;
    }
    dirs[root.len()..].iter().rev().find_map(|d| crate::gamenames::match_known(&d.as_os_str().to_string_lossy(), known))
}

/// The clip's own folder (below `root`) when the clip's file name starts with that folder's
/// name and a space, as recorders that sort by game name them ("Valorant\Valorant 2025.06.29 -
/// ….mp4"). Case is ignored; the folder's spelling is returned.
pub fn named_folder_game(clip_path: &Path, root: &str) -> Option<String> {
    let dir = clip_path.parent()?;
    let lower = |p: &Path| p.to_string_lossy().replace('/', "\\").trim_end_matches('\\').to_lowercase();
    let (dir_l, root_l) = (lower(dir), lower(Path::new(root)));
    if !dir_l.starts_with(&format!("{root_l}\\")) {
        return None;
    }
    let folder = dir.file_name()?.to_string_lossy().to_string();
    let stem = clip_path.file_stem()?.to_string_lossy().to_lowercase();
    let rest = stem.strip_prefix(&folder.to_lowercase())?;
    rest.starts_with(' ').then_some(folder)
}

/// A clip's game and its source: stored tag (manual or detected) over folder over nothing.
pub fn resolve(tag: Option<&crate::tags::Tag>, folder: Option<String>) -> (Option<String>, GameSource) {
    use crate::tags::Source;
    match (tag, folder) {
        (Some(t), _) => (t.game.clone(), if t.source == Source::Manual { GameSource::Manual } else { GameSource::Detected }),
        (None, Some(g)) => (Some(g), GameSource::Folder),
        (None, None) => (None, GameSource::None),
    }
}

impl ClipInfo {
    pub fn key(&self) -> String {
        cache_key(&self.path, self.size, self.modified_ms)
    }
}

/// Probe results keyed by `cache_key`, persisted as `index.json`.
#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Index {
    #[serde(default)]
    pub version: u32,
    pub entries: HashMap<String, ProbeInfo>,
}

/// Bump when ProbeInfo gains fields, so stale cached probes are discarded.
pub const INDEX_VERSION: u32 = 2;

impl Index {
    pub fn load(path: &Path) -> Index {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<Index>(&b).ok())
            .filter(|i| i.version == INDEX_VERSION)
            .unwrap_or_else(|| Index { version: INDEX_VERSION, entries: HashMap::new() })
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(tmp, path)
    }
}

/// The probe index, plus the files some scan is probing right now. Scans that run at the same
/// time share it, so a file is probed once even when two scans reach it together.
#[derive(Default)]
pub struct ProbeCache {
    pub index: Mutex<Index>,
    probing: Mutex<HashSet<String>>,
    probed: Condvar,
}

impl ProbeCache {
    pub fn new(index: Index) -> ProbeCache {
        ProbeCache { index: Mutex::new(index), ..Default::default() }
    }

    /// The probe for `key`, running `probe` only if no scan has it yet. If another scan is
    /// probing the same file, this waits for that result instead of probing it again (when that
    /// probe fails, this one tries itself). A successful probe is cached before it is shared.
    pub(crate) fn probe_once(&self, key: &str, probe: impl FnOnce() -> Result<ProbeInfo, String>) -> Result<ProbeInfo, String> {
        let mut probing = self.probing.lock().unwrap();
        loop {
            if let Some(info) = self.index.lock().unwrap().entries.get(key) {
                return Ok(*info);
            }
            if probing.insert(key.to_string()) {
                break;
            }
            probing = self.probed.wait(probing).unwrap();
        }
        drop(probing);
        // Releases the claim even if `probe` panics, so waiting scans never hang.
        struct Claim<'a>(&'a ProbeCache, &'a str);
        impl Drop for Claim<'_> {
            fn drop(&mut self) {
                self.0.probing.lock().unwrap().remove(self.1);
                self.0.probed.notify_all();
            }
        }
        let _claim = Claim(self, key);
        let result = probe();
        if let Ok(info) = result {
            self.index.lock().unwrap().entries.insert(key.to_string(), info);
        }
        result
    }
}

pub fn cache_key(path: &str, size: u64, modified_ms: i64) -> String {
    sha1_smol::Sha1::from(format!("{}|{size}|{modified_ms}", path.to_lowercase())).digest().to_string()
}

pub fn modified_ms(meta: &std::fs::Metadata) -> i64 {
    meta.modified()
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

pub fn is_mp4(path: &Path) -> bool {
    path.extension().and_then(|e| e.to_str()).is_some_and(|e| e.eq_ignore_ascii_case("mp4"))
}

/// Every `.mp4` at any depth under `folders`: (root folder, path, metadata). Skips symlinks,
/// hidden/system directories and reparse points; unreadable dirs are ignored. Each path appears
/// once (case-insensitive); the first root that reaches it wins.
pub fn collect_mp4s(folders: &[String]) -> Vec<(String, PathBuf, std::fs::Metadata)> {
    let mut out = Vec::new();
    let mut seen = std::collections::HashSet::new();
    for folder in folders {
        let mut stack = vec![PathBuf::from(folder)];
        while let Some(dir) = stack.pop() {
            let Ok(entries) = std::fs::read_dir(&dir) else { continue };
            for entry in entries.flatten() {
                let Ok(ft) = entry.file_type() else { continue };
                if ft.is_symlink() {
                    continue;
                }
                let path = entry.path();
                if ft.is_dir() {
                    let Ok(meta) = std::fs::symlink_metadata(&path) else { continue };
                    if skip_dir_attrs(&path, &meta) {
                        continue;
                    }
                    stack.push(path);
                } else if ft.is_file() && is_mp4(&path) {
                    let Ok(meta) = entry.metadata() else { continue };
                    if seen.insert(path.to_string_lossy().to_lowercase()) {
                        out.push((folder.clone(), path, meta));
                    }
                }
            }
        }
    }
    out
}

const HIDDEN: u32 = 0x2;
const SYSTEM: u32 = 0x4;
const REPARSE_POINT: u32 = 0x400;
const OFFLINE: u32 = 0x1000;
const RECALL_ON_OPEN: u32 = 0x40000;
const RECALL_ON_DATA_ACCESS: u32 = 0x400000;

/// Whether a file's attributes mark a cloud placeholder whose data is not on this PC
/// (OneDrive "online-only"). Reading such a file downloads it.
pub fn is_cloud_only(attrs: u32) -> bool {
    attrs & (RECALL_ON_DATA_ACCESS | OFFLINE) != 0
}

/// Windows file attributes from metadata the directory walk already has (no file is opened).
#[cfg(windows)]
pub fn file_attrs(meta: &std::fs::Metadata) -> u32 {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes()
}

#[cfg(not(windows))]
pub fn file_attrs(_meta: &std::fs::Metadata) -> u32 {
    0
}

/// Whether a reparse tag is one of the cloud-files tags (`IO_REPARSE_TAG_CLOUD`..`_F`), which
/// every OneDrive file and folder carries.
pub fn is_cloud_tag(tag: u32) -> bool {
    tag & 0xFFFF_0FFF == 0x9000_001A
}

/// Hidden and system dirs are skipped, and so are reparse points (junctions, symlinks), except
/// cloud-file placeholder dirs (OneDrive folders), which are walked. `tag` reads the reparse
/// tag; it is only asked for a reparse point without a recall bit.
fn skip_dir_bits(attrs: u32, tag: impl FnOnce() -> Option<u32>) -> bool {
    if attrs & (HIDDEN | SYSTEM) != 0 {
        return true;
    }
    if attrs & REPARSE_POINT == 0 || attrs & (RECALL_ON_DATA_ACCESS | RECALL_ON_OPEN | OFFLINE) != 0 {
        return false;
    }
    !tag().is_some_and(is_cloud_tag)
}

fn skip_dir_attrs(path: &Path, meta: &std::fs::Metadata) -> bool {
    skip_dir_bits(file_attrs(meta), || reparse_tag(path))
}

/// The reparse tag of `path` itself (not following it). Opening a folder's handle this way
/// reads no file data, so nothing downloads.
#[cfg(windows)]
fn reparse_tag(path: &Path) -> Option<u32> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::Storage::FileSystem::{
        CreateFileW, FileAttributeTagInfo, GetFileInformationByHandleEx, FILE_ATTRIBUTE_TAG_INFO, FILE_FLAG_BACKUP_SEMANTICS,
        FILE_FLAG_OPEN_REPARSE_POINT, FILE_SHARE_DELETE, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING,
    };
    let w: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    unsafe {
        let h = CreateFileW(
            w.as_ptr(),
            0,
            FILE_SHARE_READ | FILE_SHARE_WRITE | FILE_SHARE_DELETE,
            std::ptr::null(),
            OPEN_EXISTING,
            FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OPEN_REPARSE_POINT,
            std::ptr::null_mut(),
        );
        if h == INVALID_HANDLE_VALUE {
            return None;
        }
        let mut info: FILE_ATTRIBUTE_TAG_INFO = std::mem::zeroed();
        let ok = GetFileInformationByHandleEx(h, FileAttributeTagInfo, (&mut info as *mut FILE_ATTRIBUTE_TAG_INFO).cast(), size_of::<FILE_ATTRIBUTE_TAG_INFO>() as u32);
        CloseHandle(h);
        (ok != 0).then_some(info.ReparseTag)
    }
}

#[cfg(not(windows))]
fn reparse_tag(_path: &Path) -> Option<u32> {
    None
}

pub fn scan(folders: &[String], cache: &ProbeCache, on_partial: impl FnMut(&[ClipInfo])) -> Vec<ClipInfo> {
    scan_with(folders, cache, crate::probe::probe, on_partial)
}

/// Partial lists are only worth sending for a big batch of new files (not each new replay).
const PARTIAL_MIN_UNKNOWN: usize = 50;
/// While probing, report a partial list after max(100, a tenth of the list) new clips or
/// 1.5 s, whichever comes first, so a big import sends a bounded number of partials.
const PARTIAL_MIN_CLIPS: usize = 100;
const PARTIAL_EVERY: Duration = Duration::from_millis(1500);

fn partial_due(new_since: usize, total: usize, elapsed: Duration) -> bool {
    new_since >= PARTIAL_MIN_CLIPS.max(total / 10) || elapsed >= PARTIAL_EVERY
}

/// A collected file the index has no probe for yet.
struct Unknown {
    key: String,
    folder: String,
    path: PathBuf,
    size: u64,
    mtime: i64,
}

pub fn clip_info(folder: String, path: &Path, size: u64, mtime: i64, info: ProbeInfo) -> ClipInfo {
    ClipInfo {
        name: path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
        folder,
        path: path.to_string_lossy().to_string(),
        size,
        modified_ms: mtime,
        duration: info.duration,
        audio_tracks: info.audio_tracks,
        has_video: info.has_video,
        thumb: None,
        game: None,
        game_source: GameSource::None,
        cloud: false,
    }
}

fn sort_newest_first(clips: &mut [ClipInfo]) {
    clips.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms).then_with(|| a.name.cmp(&b.name)));
}

/// Every `.mp4` (any case) at any depth under each folder (hidden/system dirs and reparse
/// points skipped, overlapping roots deduped), newest first. Cached clips are known at once;
/// unknown files are probed on a small thread pool, and a file whose probe fails (e.g. still
/// being written) is skipped this time and not cached.
///
/// The index is locked only to look up cached probes and to insert each new one, never while
/// walking, probing or calling `on_partial`. Concurrent scans share the probing: a file another
/// scan is probing is not probed again, this scan waits for that result (see `probe_once`).
///
/// When at least `PARTIAL_MIN_UNKNOWN` files need probing, `on_partial` gets the cached clips
/// first (if any), then the growing list as `partial_due` allows; every partial list is sorted
/// like the result. Fewer unknown files means no partials.
pub fn scan_with(
    folders: &[String],
    cache: &ProbeCache,
    probe: impl Fn(&Path) -> Result<ProbeInfo, String> + Sync,
    on_partial: impl FnMut(&[ClipInfo]),
) -> Vec<ClipInfo> {
    let no_info = |_: &Path| ProbeInfo { duration: 0.0, audio_tracks: 0, has_video: true };
    scan_full(folders, cache, probe, no_info, |_, m| file_attrs(m), on_partial)
}

/// `scan_with`, plus the cloud seams: `attrs` gives a file's attributes, and a cloud-only file
/// the index doesn't know is never probed (that would download it): it is listed with
/// `cloud_info` (what Windows knows without downloading), which is not cached.
pub fn scan_full(
    folders: &[String],
    cache: &ProbeCache,
    probe: impl Fn(&Path) -> Result<ProbeInfo, String> + Sync,
    cloud_info: impl Fn(&Path) -> ProbeInfo,
    attrs: impl Fn(&Path, &std::fs::Metadata) -> u32,
    mut on_partial: impl FnMut(&[ClipInfo]),
) -> Vec<ClipInfo> {
    let files = collect_mp4s(folders);
    let mut clips = Vec::new();
    let mut unknown = Vec::new();
    let mut cloud_unknown = Vec::new();
    {
        let index = cache.index.lock().unwrap();
        for (folder, path, meta) in files {
            let (size, mtime) = (meta.len(), modified_ms(&meta));
            let cloud = is_cloud_only(attrs(&path, &meta));
            let key = cache_key(&path.to_string_lossy(), size, mtime);
            match index.entries.get(&key) {
                Some(info) => clips.push(ClipInfo { cloud, ..clip_info(folder, &path, size, mtime, *info) }),
                None if cloud => cloud_unknown.push((folder, path, size, mtime)),
                None => unknown.push(Unknown { key, folder, path, size, mtime }),
            }
        }
    }
    // Outside the index lock: asking Windows may take a moment.
    for (folder, path, size, mtime) in cloud_unknown {
        let info = cloud_info(&path);
        clips.push(ClipInfo { cloud: true, ..clip_info(folder, &path, size, mtime, info) });
    }
    if !unknown.is_empty() {
        let report = unknown.len() >= PARTIAL_MIN_UNKNOWN;
        if report && !clips.is_empty() {
            sort_newest_first(&mut clips);
            on_partial(&clips);
        }
        let workers = std::thread::available_parallelism().map_or(2, |n| n.get()).clamp(2, 6).min(unknown.len());
        let cursor = AtomicUsize::new(0);
        let (tx, rx) = mpsc::channel();
        std::thread::scope(|s| {
            for _ in 0..workers {
                let (tx, cursor, unknown, probe) = (tx.clone(), &cursor, &unknown, &probe);
                s.spawn(move || {
                    while let Some(file) = unknown.get(cursor.fetch_add(1, Ordering::Relaxed)) {
                        if tx.send((file, cache.probe_once(&file.key, || probe(&file.path)))).is_err() {
                            break;
                        }
                    }
                });
            }
            drop(tx);
            let (mut new_since, mut last) = (0, Instant::now());
            for (file, result) in rx {
                let Ok(info) = result else { continue };
                clips.push(clip_info(file.folder.clone(), &file.path, file.size, file.mtime, info));
                new_since += 1;
                if report && partial_due(new_since, clips.len(), last.elapsed()) {
                    sort_newest_first(&mut clips);
                    on_partial(&clips);
                    (new_since, last) = (0, Instant::now());
                }
            }
        });
    }
    sort_newest_first(&mut clips);
    clips
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    fn fake(_: &Path) -> Result<ProbeInfo, String> {
        Ok(ProbeInfo { duration: 60.0, audio_tracks: 4, has_video: true })
    }
    fn touch(p: &Path, secs: i64) {
        std::fs::write(p, b"x").unwrap();
        let t = std::time::UNIX_EPOCH + std::time::Duration::from_secs(secs as u64);
        let f = std::fs::File::options().write(true).open(p).unwrap();
        f.set_times(std::fs::FileTimes::new().set_modified(t)).unwrap();
    }

    fn names_of(folders: &[String]) -> Vec<String> {
        let mut n: Vec<_> = scan_with(folders, &ProbeCache::default(), fake, |_| {}).into_iter().map(|c| c.name).collect();
        n.sort();
        n
    }
    fn run(args: &[&str]) {
        let out = std::process::Command::new(args[0]).args(&args[1..]).output().unwrap();
        assert!(out.status.success(), "{:?} failed: {:?}", args, out);
    }

    #[test]
    fn folder_game_matches_nearest_known_folder() {
        let known = vec!["Fortnite".to_string(), "Week 1".to_string()];
        let clip = Path::new("C:\\Clips\\Fortnite\\Week 1\\a.mp4");
        assert_eq!(folder_game(clip, "C:\\Clips", &known), Some("Week 1".to_string()), "nearest first");
        let known = vec!["Fortnite".to_string()];
        assert_eq!(folder_game(clip, "C:\\Clips", &known), Some("Fortnite".to_string()));
        assert_eq!(folder_game(clip, "c:\\clips\\", &["fort nite".to_string()]), Some("fort nite".to_string()));
        // The root itself is not a game folder.
        assert_eq!(folder_game(Path::new("C:\\Fortnite\\a.mp4"), "C:\\Fortnite", &known), None);
    }

    #[test]
    fn folder_game_ignores_unknown_folders() {
        let known = vec!["Fortnite".to_string()];
        assert_eq!(folder_game(Path::new("C:\\Clips\\Old stuff\\a.mp4"), "C:\\Clips", &known), None);
        assert_eq!(folder_game(Path::new("C:\\Clips\\a.mp4"), "C:\\Clips", &known), None);
    }

    #[test]
    fn named_folder_game_when_the_clip_name_starts_with_its_folder() {
        let g = |p: &str| named_folder_game(Path::new(p), "C:\\Clips");
        assert_eq!(g("C:\\Clips\\NVIDIA\\Valorant\\Valorant 2025.06.29 - 15.50.41.06.DVR.mp4"), Some("Valorant".to_string()));
        assert_eq!(g("C:\\Clips\\Counter-strike 2\\counter-strike 2 2025.11.21.mp4"), Some("Counter-strike 2".to_string()), "case is ignored, the folder's spelling is kept");
        // A folder the clip name doesn't start with, or only starts with mid-word, is not an app.
        assert_eq!(g("C:\\Clips\\Favorites\\Valorant 2025.mp4"), None);
        assert_eq!(g("C:\\Clips\\Val\\Valorant 2025.mp4"), None);
        assert_eq!(g("C:\\Clips\\Exports\\Exports.mp4"), None, "the name must go on past the folder's");
        // The root itself is never an app folder, nor a path outside it.
        assert_eq!(named_folder_game(Path::new("C:\\Valorant\\Valorant 1.mp4"), "C:\\Valorant"), None);
        assert_eq!(g("D:\\Valorant\\Valorant 1.mp4"), None);
    }

    #[test]
    fn resolve_priority_manual_detected_folder_none() {
        use crate::tags::{Source, Tag};
        let tag = |game: Option<&str>, source| Tag { game: game.map(String::from), source, name: "a.mp4".into(), size: 1 };
        let folder = || Some("Doom".to_string());
        let manual = tag(Some("Halo"), Source::Manual);
        assert_eq!(resolve(Some(&manual), folder()), (Some("Halo".into()), GameSource::Manual));
        let not_a_game = tag(None, Source::Manual);
        assert_eq!(resolve(Some(&not_a_game), folder()), (None, GameSource::Manual));
        let detected = tag(Some("Halo"), Source::Detected);
        assert_eq!(resolve(Some(&detected), folder()), (Some("Halo".into()), GameSource::Detected));
        assert_eq!(resolve(None, folder()), (Some("Doom".into()), GameSource::Folder));
        assert_eq!(resolve(None, None), (None, GameSource::None));
        assert_eq!(serde_json::to_string(&GameSource::Folder).unwrap(), "\"folder\"");
        assert_eq!(serde_json::to_string(&GameSource::None).unwrap(), "\"none\"");
    }

    #[test]
    fn scan_finds_mp4_at_any_depth() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.mp4"), 100);
        touch(&d.path().join("B.MP4"), 100);
        touch(&d.path().join("c.mkv"), 100);
        std::fs::create_dir_all(d.path().join("sub").join("deeper")).unwrap();
        touch(&d.path().join("sub").join("d.mp4"), 100);
        touch(&d.path().join("sub").join("deeper").join("e.mp4"), 100);
        let folders = vec![d.path().to_string_lossy().to_string()];
        assert_eq!(names_of(&folders), vec!["B", "a", "d", "e"]);
    }

    #[test]
    fn scan_skips_hidden_and_system_dirs() {
        let d = tempfile::tempdir().unwrap();
        let (hid, sys) = (d.path().join("hid"), d.path().join("sys"));
        std::fs::create_dir(&hid).unwrap();
        std::fs::create_dir(&sys).unwrap();
        touch(&hid.join("x.mp4"), 100);
        touch(&sys.join("y.mp4"), 100);
        touch(&d.path().join("a.mp4"), 100);
        run(&["attrib", "+h", hid.to_str().unwrap()]);
        run(&["attrib", "+s", sys.to_str().unwrap()]);
        let folders = vec![d.path().to_string_lossy().to_string()];
        assert_eq!(names_of(&folders), vec!["a"]);
    }

    #[test]
    fn scan_skips_junctions() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.mp4"), 100);
        let link = d.path().join("loop");
        run(&["cmd", "/c", "mklink", "/J", link.to_str().unwrap(), d.path().to_str().unwrap()]);
        let folders = vec![d.path().to_string_lossy().to_string()];
        assert_eq!(names_of(&folders), vec!["a"]);
    }

    #[test]
    fn scan_dedupes_overlapping_folders() {
        let d = tempfile::tempdir().unwrap();
        std::fs::create_dir(d.path().join("sub")).unwrap();
        touch(&d.path().join("sub").join("a.mp4"), 100);
        let root = d.path().to_string_lossy().to_string();
        let folders = vec![root.clone(), d.path().join("sub").to_string_lossy().to_string()];
        let clips = scan_with(&folders, &ProbeCache::default(), fake, |_| {});
        assert_eq!(clips.len(), 1);
        assert_eq!(clips[0].folder, root);
    }

    #[test]
    fn scan_sorts_newest_first() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("old.mp4"), 1_000);
        touch(&d.path().join("new.mp4"), 3_000);
        touch(&d.path().join("mid.mp4"), 2_000);
        let folders = vec![d.path().to_string_lossy().to_string()];
        let names: Vec<_> = scan_with(&folders, &ProbeCache::default(), fake, |_| {}).into_iter().map(|c| c.name).collect();
        assert_eq!(names, vec!["new", "mid", "old"]);
    }

    #[test]
    fn scan_skips_missing_folder() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.mp4"), 100);
        let folders = vec![d.path().to_string_lossy().to_string(), "Z:\\nope".to_string()];
        assert_eq!(scan_with(&folders, &ProbeCache::default(), fake, |_| {}).len(), 1);
    }

    #[test]
    fn scan_uses_index_cache() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.mp4"), 100);
        let folders = vec![d.path().to_string_lossy().to_string()];
        let calls = AtomicUsize::new(0);
        let counting = |p: &Path| { calls.fetch_add(1, Ordering::SeqCst); fake(p) };
        let cache = ProbeCache::default();
        scan_with(&folders, &cache, &counting, |_| {});
        let clips = scan_with(&folders, &cache, &counting, |_| {});
        assert_eq!(calls.load(Ordering::SeqCst), 1);
        assert_eq!(clips[0].audio_tracks, 4);
        assert_eq!(clips[0].duration, 60.0);
    }

    #[test]
    fn scan_skips_unprobeable_without_caching() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.mp4"), 100);
        let folders = vec![d.path().to_string_lossy().to_string()];
        let cache = ProbeCache::default();
        assert!(scan_with(&folders, &cache, |_| Err("busy".into()), |_| {}).is_empty());
        assert!(cache.index.lock().unwrap().entries.is_empty());
        assert_eq!(scan_with(&folders, &cache, fake, |_| {}).len(), 1);
    }

    /// Files whose name starts with "cloud" look like OneDrive online-only placeholders.
    fn fake_attrs(p: &Path, _: &std::fs::Metadata) -> u32 {
        if p.file_name().unwrap().to_string_lossy().starts_with("cloud") { 0x400000 } else { 0 }
    }
    fn no_cloud_info(_: &Path) -> ProbeInfo {
        ProbeInfo { duration: 0.0, audio_tracks: 0, has_video: true }
    }
    fn no_probe_for_cloud(p: &Path) -> Result<ProbeInfo, String> {
        assert!(!p.file_name().unwrap().to_string_lossy().starts_with("cloud"), "probed a cloud-only file");
        fake(p)
    }

    #[test]
    fn is_cloud_only_matches_recall_and_offline() {
        assert!(is_cloud_only(0x400000));
        assert!(is_cloud_only(0x1000));
        assert!(!is_cloud_only(0x80000));
        assert!(!is_cloud_only(0));
    }

    #[test]
    fn cloud_clip_is_listed_without_probing() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("cloud1.mp4"), 200);
        touch(&d.path().join("local.mp4"), 100);
        let folders = vec![d.path().to_string_lossy().to_string()];
        let clips = scan_full(&folders, &ProbeCache::default(), no_probe_for_cloud, no_cloud_info, fake_attrs, |_| {});
        assert_eq!(clips.len(), 2);
        assert_eq!((clips[0].name.as_str(), clips[0].cloud, clips[0].duration), ("cloud1", true, 0.0));
        assert_eq!((clips[1].name.as_str(), clips[1].cloud, clips[1].duration), ("local", false, 60.0));
    }

    #[test]
    fn cloud_clip_uses_cached_probe_without_probing() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("cloud1.mp4");
        touch(&p, 200);
        let meta = std::fs::metadata(&p).unwrap();
        let cache = ProbeCache::default();
        let key = cache_key(&p.to_string_lossy(), meta.len(), modified_ms(&meta));
        cache.index.lock().unwrap().entries.insert(key, ProbeInfo { duration: 42.0, audio_tracks: 3, has_video: true });
        let folders = vec![d.path().to_string_lossy().to_string()];
        let clips = scan_full(&folders, &cache, no_probe_for_cloud, no_cloud_info, fake_attrs, |_| {});
        assert_eq!((clips[0].duration, clips[0].audio_tracks, clips[0].cloud), (42.0, 3, true));
    }

    #[test]
    fn cloud_info_is_not_cached() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("cloud1.mp4"), 200);
        let folders = vec![d.path().to_string_lossy().to_string()];
        let cache = ProbeCache::default();
        scan_full(&folders, &cache, no_probe_for_cloud, |_| ProbeInfo { duration: 9.0, audio_tracks: 0, has_video: true }, fake_attrs, |_| {});
        assert!(cache.index.lock().unwrap().entries.is_empty());
    }

    #[test]
    fn cloud_placeholder_dirs_are_walked() {
        // A OneDrive folder: reparse point with the cloud tag, often with no recall bit at all.
        assert!(!skip_dir_bits(0x100410, || Some(0x9000e01a)));
        assert!(!skip_dir_bits(0x410, || Some(0x9000001a)));
        assert!(!skip_dir_bits(0x400 | 0x400000, || None));
        // Junctions and symlinks stay skipped.
        assert!(skip_dir_bits(0x410, || Some(0xA0000003)));
        assert!(skip_dir_bits(0x410, || Some(0xA000000C)));
        assert!(skip_dir_bits(0x410, || None));
        assert!(skip_dir_bits(0x2, || Some(0x9000001a)));
        assert!(skip_dir_bits(0x4 | 0x400000, || None));
        assert!(!skip_dir_bits(0x10, || panic!("tag read for a plain dir")));
    }

    #[test]
    fn is_cloud_tag_matches_every_cloud_variant() {
        assert!(is_cloud_tag(0x9000001a));
        assert!(is_cloud_tag(0x9000e01a));
        assert!(is_cloud_tag(0x9000f01a));
        assert!(!is_cloud_tag(0xA0000003));
        assert!(!is_cloud_tag(0x80000017));
    }

    fn is_newest_first(clips: &[ClipInfo]) -> bool {
        clips.windows(2).all(|w| w[0].modified_ms >= w[1].modified_ms)
    }

    #[test]
    fn scan_reports_cached_then_partials() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("cached.mp4"), 2_000);
        let folders = vec![d.path().to_string_lossy().to_string()];
        let cache = ProbeCache::default();
        scan_with(&folders, &cache, fake, |_| {});
        touch(&d.path().join("old.mp4"), 1_000);
        touch(&d.path().join("new.mp4"), 3_000);
        for i in 0..PARTIAL_MIN_UNKNOWN as i64 {
            touch(&d.path().join(format!("x{i}.mp4")), 1_500);
        }
        let partials = RefCell::new(Vec::<Vec<ClipInfo>>::new());
        let clips = scan_with(&folders, &cache, fake, |c| partials.borrow_mut().push(c.to_vec()));
        let partials = partials.into_inner();
        let first: Vec<_> = partials.first().expect("no partial reported").iter().map(|c| c.name.as_str()).collect();
        assert_eq!(first, vec!["cached"]);
        assert_eq!(clips.len(), PARTIAL_MIN_UNKNOWN + 3);
        assert_eq!((clips[0].name.as_str(), clips[1].name.as_str()), ("new", "cached"));
        assert_eq!(clips.last().unwrap().name, "old");
        assert!(partials.iter().all(|p| is_newest_first(p)));
    }

    #[test]
    fn scan_reports_nothing_for_a_few_new_clips() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("cached.mp4"), 100);
        let folders = vec![d.path().to_string_lossy().to_string()];
        let cache = ProbeCache::default();
        scan_with(&folders, &cache, fake, |_| {});
        for i in 0..PARTIAL_MIN_UNKNOWN as i64 - 1 {
            touch(&d.path().join(format!("{i}.mp4")), 200);
        }
        let calls = Cell::new(0);
        let clips = scan_with(&folders, &cache, fake, |_| calls.set(calls.get() + 1));
        assert_eq!(clips.len(), PARTIAL_MIN_UNKNOWN);
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn partials_back_off_as_the_list_grows() {
        let quick = Duration::from_millis(10);
        assert!(!partial_due(99, 99, quick));
        assert!(partial_due(100, 100, quick));
        assert!(!partial_due(199, 2_000, quick));
        assert!(partial_due(200, 2_000, quick));
        assert!(partial_due(1, 10, PARTIAL_EVERY));
    }

    #[test]
    fn scan_does_not_hold_the_index_while_probing() {
        let (slow_dir, cached_dir) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        touch(&slow_dir.path().join("slow.mp4"), 100);
        touch(&cached_dir.path().join("cached.mp4"), 100);
        let slow_folders = vec![slow_dir.path().to_string_lossy().to_string()];
        let cached_folders = vec![cached_dir.path().to_string_lossy().to_string()];
        let cache = ProbeCache::default();
        scan_with(&cached_folders, &cache, fake, |_| {});
        let (probing, release) = (std::sync::atomic::AtomicBool::new(false), std::sync::atomic::AtomicBool::new(false));
        std::thread::scope(|s| {
            let slow_scan = s.spawn(|| {
                scan_with(&slow_folders, &cache, |p: &Path| {
                    probing.store(true, Ordering::SeqCst);
                    // Blocks until released (or 3 s, so a regression fails instead of hanging).
                    let start = Instant::now();
                    while !release.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(3) {
                        std::thread::sleep(Duration::from_millis(5));
                    }
                    fake(p)
                }, |_| {})
            });
            while !probing.load(Ordering::SeqCst) {
                std::thread::sleep(Duration::from_millis(1));
            }
            let start = Instant::now();
            let clips = scan_with(&cached_folders, &cache, |_: &Path| Err("not cached".into()), |_| {});
            let took = start.elapsed();
            release.store(true, Ordering::SeqCst);
            assert_eq!(clips.len(), 1);
            assert!(took < Duration::from_millis(500), "cached scan waited {took:?} for the probing scan");
            assert_eq!(slow_scan.join().unwrap().len(), 1);
        });
        assert_eq!(cache.index.lock().unwrap().entries.len(), 2);
    }

    #[test]
    fn overlapping_scans_probe_each_file_once_and_both_list_everything() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..12 {
            touch(&d.path().join(format!("{i}.mp4")), 100 + i);
        }
        let folders = vec![d.path().to_string_lossy().to_string()];
        let cache = ProbeCache::default();
        let probes = Mutex::new(HashMap::<PathBuf, usize>::new());
        let slow = |p: &Path| {
            *probes.lock().unwrap().entry(p.to_path_buf()).or_default() += 1;
            std::thread::sleep(Duration::from_millis(100));
            fake(p)
        };
        let (a, b) = std::thread::scope(|s| {
            let a = s.spawn(|| scan_with(&folders, &cache, &slow, |_| {}));
            std::thread::sleep(Duration::from_millis(30)); // the second scan starts mid-import
            let b = s.spawn(|| scan_with(&folders, &cache, &slow, |_| {}));
            (a.join().unwrap(), b.join().unwrap())
        });
        let probes = probes.into_inner().unwrap();
        assert_eq!(probes.len(), 12);
        assert!(probes.values().all(|&n| n == 1), "probed twice: {probes:?}");
        assert_eq!((a.len(), b.len()), (12, 12));
    }

    #[test]
    fn scan_handles_a_large_nested_library() {
        let d = tempfile::tempdir().unwrap();
        for f in 0..50 {
            let sub = d.path().join(format!("folder {f}")).join("nested");
            std::fs::create_dir_all(&sub).unwrap();
            for i in 0..100 {
                std::fs::write(sub.join(format!("clip {i}.mp4")), b"").unwrap();
            }
        }
        let folders = vec![d.path().to_string_lossy().to_string()];
        let partials = Cell::new(0);
        let start = Instant::now();
        let clips = scan_with(&folders, &ProbeCache::default(), fake, |_| partials.set(partials.get() + 1));
        let took = start.elapsed();
        assert_eq!(clips.len(), 5_000);
        assert!(partials.get() <= 40, "{} partials", partials.get());
        assert!(took < Duration::from_secs(5), "took {took:?}");
    }

    #[test]
    fn scan_reports_nothing_when_all_cached() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.mp4"), 100);
        let folders = vec![d.path().to_string_lossy().to_string()];
        let cache = ProbeCache::default();
        scan_with(&folders, &cache, fake, |_| {});
        let calls = Cell::new(0);
        scan_with(&folders, &cache, fake, |_| calls.set(calls.get() + 1));
        assert_eq!(calls.get(), 0);
    }

    #[test]
    fn scan_probes_in_parallel() {
        let d = tempfile::tempdir().unwrap();
        for i in 0..8 {
            touch(&d.path().join(format!("{i}.mp4")), 100 + i);
        }
        let folders = vec![d.path().to_string_lossy().to_string()];
        let slow = |p: &Path| {
            std::thread::sleep(std::time::Duration::from_millis(200));
            fake(p)
        };
        let start = std::time::Instant::now();
        let clips = scan_with(&folders, &ProbeCache::default(), slow, |_| {});
        let took = start.elapsed();
        assert_eq!(clips.len(), 8);
        assert!(took < std::time::Duration::from_millis(1000), "took {took:?}");
    }

    #[test]
    fn index_from_older_version_is_discarded() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("index.json");
        std::fs::write(&p, r#"{"entries":{"k":{"duration":1.0,"audio_tracks":1}}}"#).unwrap();
        assert!(Index::load(&p).entries.is_empty());
        let mut i = Index::load(&p);
        i.entries.insert("k".into(), ProbeInfo { duration: 1.0, audio_tracks: 1, has_video: false });
        i.save(&p).unwrap();
        assert_eq!(Index::load(&p).entries.len(), 1);
    }

    #[test]
    fn cache_key_changes_with_size_or_mtime() {
        let a = cache_key("C:\\x.mp4", 10, 5);
        assert_eq!(a, cache_key("C:\\x.mp4", 10, 5));
        assert_ne!(a, cache_key("C:\\x.mp4", 11, 5));
        assert_ne!(a, cache_key("C:\\x.mp4", 10, 6));
        assert_ne!(a, cache_key("C:\\y.mp4", 10, 5));
    }
}

/// True if `path` is an .mp4 anywhere under one of `folders` (at any depth).
/// Every command that touches a clip checks this, so the UI can't be used to reach other files.
pub fn in_folders(path: &Path, folders: &[String]) -> bool {
    if !is_mp4(path) {
        return false;
    }
    let norm = |p: &str| p.trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    let raw = norm(&path.to_string_lossy());
    // Checked on the raw text: Path::components() silently drops interior `.` segments.
    if raw.split('\\').any(|seg| seg == ".." || seg == ".") {
        return false;
    }
    let Some(parent) = path.parent() else { return false };
    let parent = norm(&parent.to_string_lossy());
    // The separator after the folder keeps `C:\ClipsOther` from matching `C:\Clips`.
    folders.iter().any(|f| {
        let f = norm(f);
        !f.is_empty() && (parent == f || parent.starts_with(&format!("{f}\\")))
    })
}

#[cfg(test)]
mod in_folders_tests {
    use super::in_folders;
    use std::path::Path;

    #[test]
    fn accepts_clips_directly_in_a_folder() {
        let folders = vec![r"C:\Users\me\Desktop\Clips".to_string(), r"D:\Replays\".to_string()];
        assert!(in_folders(Path::new(r"C:\Users\me\Desktop\Clips\a.mp4"), &folders));
        assert!(in_folders(Path::new(r"c:\users\ME\desktop\clips\קליפ.MP4"), &folders));
        assert!(in_folders(Path::new(r"D:\Replays\b.mp4"), &folders));
    }

    #[test]
    fn accepts_clips_in_nested_subfolders() {
        let folders = vec![r"C:\Clips".to_string()];
        assert!(in_folders(Path::new(r"C:\Clips\sub\a.mp4"), &folders));
        assert!(in_folders(Path::new(r"C:\Clips\a\b\c\d.mp4"), &folders));
    }

    #[test]
    fn rejects_everything_else() {
        let folders = vec![r"C:\Clips".to_string()];
        assert!(!in_folders(Path::new(r"C:\Clips\..\Windows\a.mp4"), &folders));
        assert!(!in_folders(Path::new(r"C:\Clips\.\a.mp4"), &folders));
        assert!(!in_folders(Path::new(r"C:\Clips\sub\a.mkv"), &folders));
        assert!(!in_folders(Path::new(r"C:\Clips\notes.txt"), &folders));
        assert!(!in_folders(Path::new(r"C:\ClipsOther\a.mp4"), &folders));
        assert!(!in_folders(Path::new(r"C:\ClipsOther\sub\a.mp4"), &folders));
        assert!(!in_folders(Path::new(r"C:\Windows\a.mp4"), &folders));
        assert!(!in_folders(Path::new(r"C:\Clips\a.mp4"), &[]));
    }
}

#[cfg(test)]
mod real_folder_apps {
    /// Manual check on a real library: CLIPDECK_CLOUD_DIR=<folder>. Reads names only.
    #[test]
    #[ignore]
    fn real_named_folder_apps() {
        let Ok(dir) = std::env::var("CLIPDECK_CLOUD_DIR") else { return };
        let mut apps: std::collections::BTreeMap<String, usize> = Default::default();
        let files = super::collect_mp4s(std::slice::from_ref(&dir));
        for (_, p, _) in &files {
            *apps.entry(super::named_folder_game(p, &dir).unwrap_or_else(|| "(none)".into())).or_default() += 1;
        }
        eprintln!("{} clips: {:?}", files.len(), apps);
    }
}
