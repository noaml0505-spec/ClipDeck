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

    pub fn get_mut(&mut self, path: &str) -> Option<&mut Entry> {
        self.entries.iter_mut().find(|x| x.path.eq_ignore_ascii_case(path))
    }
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

    #[test]
    fn missing_list_loads_empty() {
        let d = tempfile::tempdir().unwrap();
        assert!(Hydrated::load(&d.path().join("nope.json")).entries.is_empty());
    }
}
