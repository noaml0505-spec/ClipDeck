//! Cloud-only clips: download on demand (by reading the file through, which makes the cloud
//! provider fetch it), and the list of files ClipDeck downloaded so they can be returned to the
//! cloud later.
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};

const CHUNK: usize = 4 * 1024 * 1024;

/// Reads `path` start to end in 4 MiB chunks, calling `on_progress(done, total)` after each one
/// (and once at the start). Stops with `Err("cancelled")` once `cancel` is set.
pub fn read_through(path: &Path, cancel: &AtomicBool, mut on_progress: impl FnMut(u64, u64)) -> Result<(), String> {
    let mut f = std::fs::File::open(path).map_err(|e| e.to_string())?;
    let total = f.metadata().map_err(|e| e.to_string())?.len();
    let mut buf = vec![0u8; CHUNK];
    let mut done = 0u64;
    on_progress(0, total);
    loop {
        if cancel.load(Ordering::Relaxed) {
            return Err("cancelled".into());
        }
        let n = f.read(&mut buf).map_err(|e| e.to_string())?;
        if n == 0 {
            return Ok(());
        }
        done += n as u64;
        on_progress(done.min(total), total);
    }
}

/// A file ClipDeck downloaded and will return to the cloud.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Entry {
    pub path: String,
    pub size: u64,
    pub modified_ms: i64,
    /// When the player last stopped showing it (or when it was downloaded).
    pub last_used_ms: i64,
}

/// `%LOCALAPPDATA%\ClipDeck\hydrated.json`.
#[derive(Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Hydrated {
    pub entries: Vec<Entry>,
}

impl Hydrated {
    pub fn load(path: &Path) -> Hydrated {
        std::fs::read(path).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
    }

    /// Atomic: write `.tmp`, then rename over the real file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec(self)?)?;
        std::fs::rename(tmp, path)
    }

    /// Adds `e`, or replaces the entry with the same path (case-insensitive).
    pub fn upsert(&mut self, e: Entry) {
        match self.entries.iter_mut().find(|x| x.path.eq_ignore_ascii_case(&e.path)) {
            Some(x) => *x = e,
            None => self.entries.push(e),
        }
    }

    pub fn remove(&mut self, path: &str) {
        self.entries.retain(|x| !x.path.eq_ignore_ascii_case(path));
    }

    /// Moves the entry for `path` to the end, so one that can't be freed doesn't hold up the rest.
    pub fn move_to_back(&mut self, path: &str) {
        if let Some(i) = self.entries.iter().position(|x| x.path.eq_ignore_ascii_case(path)) {
            let e = self.entries.remove(i);
            self.entries.push(e);
        }
    }

    pub fn get_mut(&mut self, path: &str) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|x| x.path.eq_ignore_ascii_case(path))
    }
}

/// How long after the player stops showing a downloaded clip it goes back to the cloud.
pub const FREE_AFTER_MS: i64 = 10 * 60 * 1000;
const PINNED: u32 = 0x80000;
const UNPINNED: u32 = 0x100000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Verdict {
    /// Not yet (in use, or released less than `FREE_AFTER_MS` ago).
    Wait,
    /// Return it to the cloud now.
    Free,
    /// Forget it without touching the file: gone, changed, or pinned by the user.
    Drop,
}

/// What to do with `e` now. `current` is the file's (size, modified ms, attributes), or `None`
/// if it is gone.
pub fn eligible(e: &Entry, now_ms: i64, in_use: bool, current: Option<(u64, i64, u32)>) -> Verdict {
    let Some((size, mtime, attrs)) = current else { return Verdict::Drop };
    // Still online-only is not dropped: a cancelled download can leave part of it on disk.
    if size != e.size || mtime != e.modified_ms || attrs & PINNED != 0 {
        return Verdict::Drop;
    }
    if in_use || now_ms - e.last_used_ms < FREE_AFTER_MS {
        return Verdict::Wait;
    }
    Verdict::Free
}

#[cfg(windows)]
fn set_attrs(path: &Path, attrs: u32) -> std::io::Result<()> {
    use std::os::windows::ffi::OsStrExt;
    let w: Vec<u16> = path.as_os_str().encode_wide().chain(Some(0)).collect();
    if unsafe { windows_sys::Win32::Storage::FileSystem::SetFileAttributesW(w.as_ptr(), attrs) } == 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

/// Ask the cloud provider to drop the local copy (Explorer's "Free up space"): set *unpinned*,
/// clear *pinned*. Content is never deleted or rewritten; the provider frees it once in sync.
#[cfg(windows)]
pub fn free(path: &Path) -> std::io::Result<()> {
    use std::os::windows::fs::MetadataExt;
    let attrs = std::fs::metadata(path)?.file_attributes();
    // NORMAL (0x80) is only valid on its own.
    set_attrs(path, (attrs & !(PINNED | 0x80)) | UNPINNED)
}

#[cfg(not(windows))]
pub fn free(_path: &Path) -> std::io::Result<()> {
    Ok(())
}

pub fn now_ms() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(path: &str, used: i64) -> Entry {
        Entry { path: path.into(), size: 10, modified_ms: 5, last_used_ms: used }
    }

    #[test]
    fn read_through_reports_progress_to_total() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.mp4");
        std::fs::write(&p, vec![7u8; 9 * 1024 * 1024]).unwrap();
        let mut seen = Vec::new();
        read_through(&p, &AtomicBool::new(false), |done, total| seen.push((done, total))).unwrap();
        assert!(seen.len() >= 3);
        assert_eq!(*seen.last().unwrap(), (9 * 1024 * 1024, 9 * 1024 * 1024));
    }

    #[test]
    fn read_through_stops_when_cancelled() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.mp4");
        std::fs::write(&p, vec![7u8; 9 * 1024 * 1024]).unwrap();
        let cancel = AtomicBool::new(false);
        let r = read_through(&p, &cancel, |_, _| cancel.store(true, Ordering::Relaxed));
        assert_eq!(r, Err("cancelled".to_string()));
    }

    #[test]
    fn list_roundtrips_through_disk() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("hydrated.json");
        let mut h = Hydrated::default();
        h.upsert(entry("C:\\c\\a.mp4", 1));
        h.upsert(entry("C:\\c\\b.mp4", 2));
        h.upsert(entry("c:\\C\\A.mp4", 3));
        assert_eq!(h.entries.len(), 2);
        assert_eq!(h.entries[0].last_used_ms, 3);
        h.save(&p).unwrap();
        assert_eq!(Hydrated::load(&p), h);
        h.remove("C:\\C\\B.MP4");
        assert_eq!(h.entries.len(), 1);
    }

    const MIN: i64 = 60_000;
    const NOW: i64 = 1_000 * MIN;

    #[test]
    fn eligible_waits_ten_minutes_after_release() {
        let e = entry("a", NOW - 9 * MIN);
        assert_eq!(eligible(&e, NOW, false, Some((10, 5, 0))), Verdict::Wait);
        let e = entry("a", NOW - 10 * MIN);
        assert_eq!(eligible(&e, NOW, false, Some((10, 5, 0))), Verdict::Free);
    }

    #[test]
    fn eligible_rejects_in_use() {
        assert_eq!(eligible(&entry("a", NOW - 60 * MIN), NOW, true, Some((10, 5, 0))), Verdict::Wait);
    }

    #[test]
    fn eligible_rejects_pinned() {
        assert_eq!(eligible(&entry("a", NOW - 60 * MIN), NOW, false, Some((10, 5, 0x80000))), Verdict::Drop);
    }

    #[test]
    fn eligible_rejects_changed_file() {
        let e = entry("a", NOW - 60 * MIN);
        assert_eq!(eligible(&e, NOW, false, Some((11, 5, 0))), Verdict::Drop);
        assert_eq!(eligible(&e, NOW, false, Some((10, 6, 0))), Verdict::Drop);
    }

    #[test]
    fn eligible_drops_missing_but_frees_partly_downloaded() {
        let e = entry("a", NOW - 60 * MIN);
        assert_eq!(eligible(&e, NOW, false, None), Verdict::Drop);
        // A cancelled download may leave part of the file on disk while it still reads as
        // online-only: marking it unpinned again lets the provider drop that part.
        assert_eq!(eligible(&e, NOW, false, Some((10, 5, 0x400000))), Verdict::Free);
        assert_eq!(eligible(&entry("a", NOW - MIN), NOW, false, Some((10, 5, 0x400000))), Verdict::Wait);
    }

    #[cfg(windows)]
    #[test]
    fn free_sets_unpinned_and_clears_pinned() {
        use std::os::windows::fs::MetadataExt;
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.mp4");
        std::fs::write(&p, b"x").unwrap();
        set_attrs(&p, std::fs::metadata(&p).unwrap().file_attributes() | 0x80000).unwrap();
        free(&p).unwrap();
        let a = std::fs::metadata(&p).unwrap().file_attributes();
        assert_eq!(a & 0x100000, 0x100000);
        assert_eq!(a & 0x80000, 0);
    }

    #[test]
    fn move_to_back_lets_the_next_entry_go_first() {
        let mut h = Hydrated::default();
        h.upsert(entry("C:\\c\\a.mp4", 1));
        h.upsert(entry("C:\\c\\b.mp4", 2));
        h.move_to_back("c:\\C\\A.mp4");
        let order: Vec<_> = h.entries.iter().map(|e| e.path.as_str()).collect();
        assert_eq!(order, ["C:\\c\\b.mp4", "C:\\c\\a.mp4"]);
        h.move_to_back("C:\\c\\missing.mp4");
        assert_eq!(h.entries.len(), 2);
    }

    #[test]
    fn missing_list_loads_empty() {
        let d = tempfile::tempdir().unwrap();
        assert!(Hydrated::load(&d.path().join("nope.json")).entries.is_empty());
    }
}

/// Manual check on one real OneDrive online-only clip:
/// `CLIPDECK_CLOUD_FILE=<clip> cargo test -- --ignored real_cloud_roundtrip --nocapture`.
#[cfg(all(test, windows))]
mod real_cloud {
    use super::*;
    use crate::library::{file_attrs, is_cloud_only};

    #[test]
    #[ignore]
    fn real_cloud_roundtrip() {
        let Ok(p) = std::env::var("CLIPDECK_CLOUD_FILE") else { return };
        let p = Path::new(&p);
        let attrs = || file_attrs(&std::fs::metadata(p).unwrap());
        assert!(is_cloud_only(attrs()), "pick an online-only clip");
        let mut steps = 0;
        read_through(p, &AtomicBool::new(false), |_, _| steps += 1).unwrap();
        eprintln!("downloaded: {steps} progress events, attrs now {:#x}", attrs());
        assert!(!is_cloud_only(attrs()));
        let info = crate::probe::probe(p).unwrap();
        eprintln!("probe after download: {:.1}s, {} audio tracks", info.duration, info.audio_tracks);
        free(p).unwrap();
        let start = std::time::Instant::now();
        while !is_cloud_only(attrs()) && start.elapsed() < std::time::Duration::from_secs(90) {
            std::thread::sleep(std::time::Duration::from_millis(500));
        }
        eprintln!("after free: attrs {:#x} in {:.1}s", attrs(), start.elapsed().as_secs_f32());
        assert!(is_cloud_only(attrs()), "OneDrive did not free it");
    }
}
