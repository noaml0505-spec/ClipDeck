use crate::probe::ProbeInfo;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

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

pub fn cache_key(path: &str, size: u64, modified_ms: i64) -> String {
    sha1_smol::Sha1::from(format!("{}|{size}|{modified_ms}", path.to_lowercase())).digest().to_string()
}

fn modified_ms(meta: &std::fs::Metadata) -> i64 {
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
                    if skip_dir_attrs(&meta) {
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

#[cfg(windows)]
fn skip_dir_attrs(meta: &std::fs::Metadata) -> bool {
    use std::os::windows::fs::MetadataExt;
    meta.file_attributes() & (0x2 | 0x4 | 0x400) != 0
}

#[cfg(not(windows))]
fn skip_dir_attrs(_meta: &std::fs::Metadata) -> bool {
    false
}

pub fn scan(folders: &[String], index: &mut Index) -> Vec<ClipInfo> {
    scan_with(folders, index, crate::probe::probe)
}

/// Every `.mp4` (any case) at any depth under each folder (hidden/system dirs and reparse
/// points skipped, overlapping roots deduped), newest first. Probes only unknown files;
/// a file whose probe fails (e.g. still being written) is skipped this time and not cached.
pub fn scan_with(
    folders: &[String],
    index: &mut Index,
    probe: impl Fn(&Path) -> Result<ProbeInfo, String>,
) -> Vec<ClipInfo> {
    let mut clips = Vec::new();
    for (folder, path, meta) in collect_mp4s(folders) {
        {
            let path_str = path.to_string_lossy().to_string();
            let (size, mtime) = (meta.len(), modified_ms(&meta));
            let key = cache_key(&path_str, size, mtime);
            let info = match index.entries.get(&key) {
                Some(info) => *info,
                None => match probe(&path) {
                    Ok(info) => {
                        index.entries.insert(key, info);
                        info
                    }
                    Err(_) => continue,
                },
            };
            clips.push(ClipInfo {
                name: path.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default(),
                folder,
                path: path_str,
                size,
                modified_ms: mtime,
                duration: info.duration,
                audio_tracks: info.audio_tracks,
                has_video: info.has_video,
                thumb: None,
            });
        }
    }
    clips.sort_by(|a, b| b.modified_ms.cmp(&a.modified_ms).then_with(|| a.name.cmp(&b.name)));
    clips
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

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
        let mut n: Vec<_> = scan_with(folders, &mut Index::default(), fake).into_iter().map(|c| c.name).collect();
        n.sort();
        n
    }
    fn run(args: &[&str]) {
        let out = std::process::Command::new(args[0]).args(&args[1..]).output().unwrap();
        assert!(out.status.success(), "{:?} failed: {:?}", args, out);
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
        let clips = scan_with(&folders, &mut Index::default(), fake);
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
        let names: Vec<_> = scan_with(&folders, &mut Index::default(), fake).into_iter().map(|c| c.name).collect();
        assert_eq!(names, vec!["new", "mid", "old"]);
    }

    #[test]
    fn scan_skips_missing_folder() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.mp4"), 100);
        let folders = vec![d.path().to_string_lossy().to_string(), "Z:\\nope".to_string()];
        assert_eq!(scan_with(&folders, &mut Index::default(), fake).len(), 1);
    }

    #[test]
    fn scan_uses_index_cache() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.mp4"), 100);
        let folders = vec![d.path().to_string_lossy().to_string()];
        let calls = Cell::new(0);
        let counting = |p: &Path| { calls.set(calls.get() + 1); fake(p) };
        let mut index = Index::default();
        scan_with(&folders, &mut index, &counting);
        let clips = scan_with(&folders, &mut index, &counting);
        assert_eq!(calls.get(), 1);
        assert_eq!(clips[0].audio_tracks, 4);
        assert_eq!(clips[0].duration, 60.0);
    }

    #[test]
    fn scan_skips_unprobeable_without_caching() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("a.mp4"), 100);
        let folders = vec![d.path().to_string_lossy().to_string()];
        let mut index = Index::default();
        assert!(scan_with(&folders, &mut index, |_| Err("busy".into())).is_empty());
        assert!(index.entries.is_empty());
        assert_eq!(scan_with(&folders, &mut index, fake).len(), 1);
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

/// True if `path` is an .mp4 directly inside one of `folders` (the library is not recursive).
/// Every command that touches a clip checks this, so the UI can't be used to reach other files.
pub fn in_folders(path: &Path, folders: &[String]) -> bool {
    use std::path::Component;
    if !is_mp4(path) || path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return false;
    }
    let norm = |p: &str| p.trim_end_matches(['\\', '/']).replace('/', "\\").to_lowercase();
    let Some(parent) = path.parent() else { return false };
    let parent = norm(&parent.to_string_lossy());
    folders.iter().any(|f| norm(f) == parent)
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
    fn rejects_everything_else() {
        let folders = vec![r"C:\Clips".to_string()];
        assert!(!in_folders(Path::new(r"C:\Clips\sub\a.mp4"), &folders));
        assert!(!in_folders(Path::new(r"C:\Clips\..\Windows\a.mp4"), &folders));
        assert!(!in_folders(Path::new(r"C:\Clips\notes.txt"), &folders));
        assert!(!in_folders(Path::new(r"C:\ClipsOther\a.mp4"), &folders));
        assert!(!in_folders(Path::new(r"C:\Windows\a.mp4"), &folders));
        assert!(!in_folders(Path::new(r"C:\Clips\a.mp4"), &[]));
    }
}
