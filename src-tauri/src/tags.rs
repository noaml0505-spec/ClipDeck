use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Source {
    Manual,
    Detected,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Tag {
    /// `None` = "Not a game".
    pub game: Option<String>,
    pub source: Source,
    /// File name (original case), used to follow Explorer moves.
    pub name: String,
    pub size: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TagStore {
    version: u32,
    tags: BTreeMap<String, Tag>,
    /// games.json exists but couldn't be read or backed up: `save` refuses, so the file on
    /// disk (which may hold the user's tags) is never replaced by this store.
    #[serde(skip)]
    read_only: bool,
}

impl Default for TagStore {
    fn default() -> Self {
        TagStore { version: 1, tags: BTreeMap::new(), read_only: false }
    }
}

/// Where an unreadable games.json is moved: `games.json.bak`, or if that is taken the first
/// free `games.json.bak2`, `games.json.bak3`… An older bad copy is never overwritten.
fn backup_path(path: &Path) -> PathBuf {
    let first = path.with_extension("json.bak");
    if !first.exists() {
        return first;
    }
    (2u32..)
        .map(|n| path.with_extension(format!("json.bak{n}")))
        .find(|p| !p.exists())
        .expect("a free backup name")
}

/// Moves (or, failing that, copies) `path` to a fresh backup name. Returns whether it worked.
fn back_up(path: &Path) -> bool {
    let to = backup_path(path);
    std::fs::rename(path, &to).is_ok() || std::fs::copy(path, &to).is_ok()
}

fn key(path: &str) -> String {
    path.to_lowercase()
}

fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

impl TagStore {
    /// A missing file gives an empty store. A corrupt or unknown-version file is moved to a
    /// backup (see `backup_path`) and an empty store is used. If the file can't be read (other
    /// than not existing) or backed up, the store is empty and read-only, so the file is kept.
    pub fn load(path: &Path) -> TagStore {
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return TagStore::default(),
            Err(_) => return TagStore { read_only: true, ..TagStore::default() },
        };
        match serde_json::from_slice::<TagStore>(&bytes) {
            Ok(s) if s.version == 1 => s,
            _ => TagStore { read_only: !back_up(path), ..TagStore::default() },
        }
    }

    /// Atomic: write `.tmp`, flush it to disk, then rename over the real file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if self.read_only {
            return Err(std::io::Error::other("games.json couldn't be read, so it is left untouched"));
        }
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        let mut f = std::fs::File::create(&tmp)?;
        f.write_all(&serde_json::to_vec_pretty(self)?)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(tmp, path)
    }

    /// Keys (lowercased paths) of tags whose file is not in `present`.
    pub fn orphan_keys(&self, present: &[(String, u64)]) -> Vec<String> {
        let present: std::collections::HashSet<String> = present.iter().map(|(p, _)| key(p)).collect();
        self.tags.keys().filter(|k| !present.contains(*k)).cloned().collect()
    }

    pub fn get(&self, path: &str) -> Option<&Tag> {
        self.tags.get(&key(path))
    }

    /// A `Detected` set never overwrites a `Manual` tag.
    pub fn set(&mut self, path: &str, size: u64, game: Option<String>, source: Source) {
        let k = key(path);
        if source == Source::Detected && self.tags.get(&k).is_some_and(|t| t.source == Source::Manual) {
            return;
        }
        self.tags.insert(k, Tag { game, source, name: file_name(path), size });
    }

    pub fn clear(&mut self, path: &str) {
        self.tags.remove(&key(path));
    }

    pub fn rename(&mut self, old: &str, new: &str) {
        if let Some(mut t) = self.tags.remove(&key(old)) {
            t.name = file_name(new);
            self.tags.insert(key(new), t);
        }
    }

    pub fn remove(&mut self, path: &str) {
        self.clear(path);
    }

    pub fn copy(&mut self, from: &str, to: &str, to_size: u64) {
        if let Some(t) = self.tags.get(&key(from)).cloned() {
            self.tags.insert(key(to), Tag { name: file_name(to), size: to_size, ..t });
        }
    }

    /// After a full scan listing `present` (path, size): refresh the size of present tagged
    /// files, re-key each orphan tag (path not present) onto the one untagged present file with
    /// the same file name and size (Explorer move), and drop orphans with no such file.
    ///
    /// A match must be unique both ways: when several orphans or several untagged files share a
    /// name and size, nothing is adopted and those orphans are kept. Orphans for which `keep`
    /// (given the lowercased path) says true — file still on disk, drive unplugged… — are left
    /// exactly as they are.
    /// Returns whether anything changed.
    pub fn reconcile(&mut self, present: &[(String, u64)], keep: impl Fn(&str) -> bool) -> bool {
        use std::collections::HashMap;
        let mut changed = false;
        // (lowercased file name, size) -> orphan keys / untagged present paths with it.
        let mut orphans: HashMap<(String, u64), Vec<String>> = HashMap::new();
        let mut untagged: HashMap<(String, u64), Vec<&str>> = HashMap::new();
        let present_keys: std::collections::HashSet<String> = present.iter().map(|(p, _)| key(p)).collect();
        for (p, size) in present {
            match self.tags.get_mut(&key(p)) {
                Some(t) => {
                    if t.size != *size {
                        t.size = *size;
                        changed = true;
                    }
                }
                None => untagged.entry((file_name(p).to_lowercase(), *size)).or_default().push(p),
            }
        }
        for (k, t) in &self.tags {
            if !present_keys.contains(k) && !keep(k) {
                orphans.entry((t.name.to_lowercase(), t.size)).or_default().push(k.clone());
            }
        }
        for (id, keys) in orphans {
            let files = untagged.get(&id).map_or(&[][..], |v| v.as_slice());
            match (keys.as_slice(), files) {
                ([k], [p]) => {
                    let mut t = self.tags.remove(k).expect("orphan key is in the store");
                    t.name = file_name(p);
                    self.tags.insert(key(p), t);
                }
                (_, []) => {
                    for k in &keys {
                        self.tags.remove(k);
                    }
                }
                _ => continue, // ambiguous: keep the orphans, adopt nothing
            }
            changed = true;
        }
        changed
    }

    /// Distinct non-null games, deduped by `gamenames::normalize`, first-seen display name.
    pub fn known_games(&self) -> Vec<String> {
        let mut seen = std::collections::HashSet::new();
        self.tags
            .values()
            .filter_map(|t| t.game.clone())
            .filter(|g| seen.insert(crate::gamenames::normalize(g)))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn g(s: &str) -> Option<String> {
        Some(s.to_string())
    }

    #[test]
    fn detected_never_overwrites_manual() {
        let mut t = TagStore::default();
        t.set("C:\\Clips\\a.mp4", 10, g("Halo"), Source::Manual);
        t.set("c:\\clips\\A.mp4", 10, g("Fortnite"), Source::Detected);
        let tag = t.get("C:\\CLIPS\\a.mp4").unwrap();
        assert_eq!(tag.game, g("Halo"));
        assert_eq!(tag.source, Source::Manual);
    }

    #[test]
    fn manual_overwrites_detected() {
        let mut t = TagStore::default();
        t.set("C:\\Clips\\a.mp4", 10, g("Fortnite"), Source::Detected);
        t.set("C:\\Clips\\a.mp4", 10, None, Source::Manual);
        let tag = t.get("C:\\Clips\\a.mp4").unwrap();
        assert_eq!(tag.game, None);
        assert_eq!(tag.source, Source::Manual);
    }

    #[test]
    fn rename_moves_tag() {
        let mut t = TagStore::default();
        t.set("C:\\Clips\\a.mp4", 10, g("Halo"), Source::Manual);
        t.rename("C:\\Clips\\a.mp4", "C:\\Clips\\b.mp4");
        assert!(t.get("C:\\Clips\\a.mp4").is_none());
        let tag = t.get("C:\\Clips\\b.mp4").unwrap();
        assert_eq!(tag.game, g("Halo"));
        assert_eq!(tag.name, "b.mp4");
    }

    #[test]
    fn copy_keeps_game() {
        let mut t = TagStore::default();
        t.set("C:\\Clips\\a.mp4", 10, g("Halo"), Source::Detected);
        t.copy("C:\\Clips\\a.mp4", "C:\\Clips\\a_edit.mp4", 7);
        assert!(t.get("C:\\Clips\\a.mp4").is_some());
        let tag = t.get("C:\\Clips\\a_edit.mp4").unwrap();
        assert_eq!(tag.game, g("Halo"));
        assert_eq!(tag.size, 7);
        assert_eq!(tag.name, "a_edit.mp4");
        // copying an untagged source does nothing
        t.copy("C:\\Clips\\none.mp4", "C:\\Clips\\x.mp4", 1);
        assert!(t.get("C:\\Clips\\x.mp4").is_none());
    }

    #[test]
    fn reconcile_follows_explorer_move() {
        let mut t = TagStore::default();
        t.set("C:\\Clips\\a.mp4", 10, g("Halo"), Source::Manual);
        t.reconcile(&[("C:\\Clips\\Fortnite\\a.mp4".to_string(), 10)], |_| false);
        assert!(t.get("C:\\Clips\\a.mp4").is_none());
        assert_eq!(t.get("C:\\Clips\\Fortnite\\a.mp4").unwrap().game, g("Halo"));
    }

    #[test]
    fn reconcile_drops_unmatched_orphans() {
        let mut t = TagStore::default();
        t.set("C:\\Clips\\a.mp4", 10, g("Halo"), Source::Manual);
        t.set("C:\\Clips\\keep.mp4", 5, g("Doom"), Source::Manual);
        t.reconcile(&[
            ("C:\\Clips\\keep.mp4".to_string(), 5),
            ("C:\\Clips\\other.mp4".to_string(), 99),
        ], |_| false);
        assert!(t.get("C:\\Clips\\a.mp4").is_none());
        assert!(t.get("C:\\Clips\\other.mp4").is_none());
        assert!(t.get("C:\\Clips\\keep.mp4").is_some());
    }

    #[test]
    fn reconcile_ambiguous_match_leaves_untagged() {
        let mut t = TagStore::default();
        t.set("C:\\Clips\\a\\Replay.mp4", 10, g("Halo"), Source::Manual);
        t.set("C:\\Clips\\b\\Replay.mp4", 10, g("Doom"), Source::Manual);
        // Two orphans, one candidate: which game it was is unknown.
        t.reconcile(&[("C:\\Clips\\c\\Replay.mp4".to_string(), 10)], |_| false);
        assert!(t.get("C:\\Clips\\c\\Replay.mp4").is_none());
        assert!(t.get("C:\\Clips\\a\\Replay.mp4").is_some(), "ambiguous orphans are kept");
        assert!(t.get("C:\\Clips\\b\\Replay.mp4").is_some(), "ambiguous orphans are kept");

        let mut t = TagStore::default();
        t.set("C:\\Clips\\a\\Replay.mp4", 10, g("Halo"), Source::Manual);
        // One orphan, two candidates: which file it moved to is unknown.
        t.reconcile(
            &[("C:\\Clips\\c\\Replay.mp4".to_string(), 10), ("C:\\Clips\\d\\Replay.mp4".to_string(), 10)],
            |_| false,
        );
        assert!(t.get("C:\\Clips\\c\\Replay.mp4").is_none());
        assert!(t.get("C:\\Clips\\d\\Replay.mp4").is_none());
        assert!(t.get("C:\\Clips\\a\\Replay.mp4").is_some(), "ambiguous orphan is kept");
    }

    #[test]
    fn reconcile_keeps_orphans_under_missing_root() {
        let mut t = TagStore::default();
        t.set("E:\\Clips\\a.mp4", 10, g("Halo"), Source::Manual);
        t.set("C:\\Clips\\gone.mp4", 10, g("Doom"), Source::Manual);
        // E: is unplugged: its tags are neither dropped nor handed to a look-alike file.
        t.reconcile(&[("C:\\Clips\\a.mp4".to_string(), 10)], |p| p.to_lowercase().starts_with("e:\\clips\\"));
        assert_eq!(t.get("E:\\Clips\\a.mp4").unwrap().game, g("Halo"));
        assert!(t.get("C:\\Clips\\a.mp4").is_none());
        assert!(t.get("C:\\Clips\\gone.mp4").is_none(), "orphans elsewhere are still pruned");
    }

    #[test]
    fn reconcile_refreshes_sizes_and_reports_changes() {
        let mut t = TagStore::default();
        // Detected while OBS was still writing: size 0.
        t.set("C:\\Clips\\a.mp4", 0, g("Halo"), Source::Detected);
        assert!(t.reconcile(&[("C:\\Clips\\a.mp4".to_string(), 500)], |_| false));
        assert_eq!(t.get("C:\\Clips\\a.mp4").unwrap().size, 500);
        assert!(!t.reconcile(&[("C:\\Clips\\a.mp4".to_string(), 500)], |_| false), "nothing changed");
    }

    #[test]
    fn load_corrupt_file_is_empty() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("games.json");
        std::fs::write(&p, "{not json").unwrap();
        assert_eq!(TagStore::load(&p), TagStore::default());
        assert_eq!(TagStore::load(&dir.path().join("missing.json")), TagStore::default());
        std::fs::write(&p, r#"{"version":99,"tags":{}}"#).unwrap();
        assert_eq!(TagStore::load(&p), TagStore::default());
    }

    #[test]
    fn corrupt_file_is_backed_up_and_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("games.json");
        let bak = dir.path().join("games.json.bak");
        std::fs::write(&p, "{not json").unwrap();
        let mut t = TagStore::load(&p);
        assert_eq!(std::fs::read(&bak).unwrap(), b"{not json");
        // A later save writes a fresh games.json and leaves the backup alone.
        t.set("C:\\Clips\\a.mp4", 1, g("Halo"), Source::Manual);
        t.save(&p).unwrap();
        assert_eq!(std::fs::read(&bak).unwrap(), b"{not json");
        assert_eq!(TagStore::load(&p), t);
        // A second bad file gets its own backup; the first one is kept.
        std::fs::write(&p, r#"{"version":99,"tags":{}}"#).unwrap();
        TagStore::load(&p).save(&p).unwrap();
        assert_eq!(std::fs::read(&bak).unwrap(), b"{not json");
        assert_eq!(std::fs::read(dir.path().join("games.json.bak2")).unwrap(), br#"{"version":99,"tags":{}}"#);
    }

    #[test]
    fn unreadable_file_is_never_overwritten() {
        let dir = tempfile::tempdir().unwrap();
        // A directory where the file should be: reading fails with something other than NotFound.
        let p = dir.path().join("games.json");
        std::fs::create_dir(&p).unwrap();
        let t = TagStore::load(&p);
        assert!(t.save(&p).is_err());
        assert!(p.is_dir());
    }

    #[test]
    fn save_replaces_existing_file() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("games.json");
        let mut t = TagStore::default();
        t.set("C:\\Clips\\a.mp4", 1, g("Halo"), Source::Manual);
        t.save(&p).unwrap();
        t.set("C:\\Clips\\b.mp4", 2, g("Doom"), Source::Manual);
        t.save(&p).unwrap();
        assert_eq!(TagStore::load(&p), t);
        assert!(!dir.path().join("games.json.tmp").exists());
    }

    #[test]
    fn orphan_keys_lists_tags_not_present() {
        let mut t = TagStore::default();
        t.set("C:\\Clips\\a.mp4", 1, g("Halo"), Source::Manual);
        t.set("C:\\Clips\\b.mp4", 1, g("Halo"), Source::Manual);
        assert_eq!(t.orphan_keys(&[("c:\\clips\\A.mp4".to_string(), 1)]), vec!["c:\\clips\\b.mp4".to_string()]);
    }

    #[test]
    fn save_then_load_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub").join("games.json");
        let mut t = TagStore::default();
        t.set("C:\\Clips\\a.mp4", 10, g("Halo"), Source::Manual);
        t.set("C:\\Clips\\b.mp4", 3, None, Source::Detected);
        t.save(&p).unwrap();
        assert_eq!(TagStore::load(&p), t);
        assert!(std::fs::read_to_string(&p).unwrap().contains("\"manual\""));
    }

    #[test]
    fn known_games_dedupes_by_normalized_name() {
        let mut t = TagStore::default();
        t.set("C:\\a.mp4", 1, g("Fortnite"), Source::Manual);
        t.set("C:\\b.mp4", 1, g("fort nite"), Source::Manual);
        t.set("C:\\c.mp4", 1, None, Source::Manual);
        t.set("C:\\d.mp4", 1, g("Halo"), Source::Manual);
        assert_eq!(t.known_games().len(), 2);
    }
}
