use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::path::Path;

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
}

impl Default for TagStore {
    fn default() -> Self {
        TagStore { version: 1, tags: BTreeMap::new() }
    }
}

fn key(path: &str) -> String {
    path.to_lowercase()
}

fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

impl TagStore {
    /// Missing, corrupt or unknown-version file gives an empty store.
    pub fn load(path: &Path) -> TagStore {
        std::fs::read(path)
            .ok()
            .and_then(|b| serde_json::from_slice::<TagStore>(&b).ok())
            .filter(|s| s.version == 1)
            .unwrap_or_default()
    }

    /// Atomic: write `.tmp`, then rename over the real file.
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(dir) = path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = path.with_extension("json.tmp");
        std::fs::write(&tmp, serde_json::to_vec_pretty(self)?)?;
        std::fs::rename(tmp, path)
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

    /// Re-key orphan tags (path no longer present) onto untagged present files with the
    /// same file name and size (Explorer move), then drop orphans still unmatched.
    pub fn reconcile(&mut self, present: &[(String, u64)]) {
        let present_keys: std::collections::HashSet<String> = present.iter().map(|(p, _)| key(p)).collect();
        let mut orphans: Vec<(String, Tag)> = Vec::new();
        self.tags.retain(|k, t| {
            if present_keys.contains(k) {
                true
            } else {
                orphans.push((k.clone(), t.clone()));
                false
            }
        });
        for (p, size) in present {
            let k = key(p);
            if self.tags.contains_key(&k) {
                continue;
            }
            let name = file_name(p).to_lowercase();
            if let Some(i) = orphans.iter().position(|(_, t)| t.size == *size && t.name.to_lowercase() == name) {
                let (_, mut t) = orphans.remove(i);
                t.name = file_name(p);
                self.tags.insert(k, t);
            }
        }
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
        t.reconcile(&[("C:\\Clips\\Fortnite\\a.mp4".to_string(), 10)]);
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
        ]);
        assert!(t.get("C:\\Clips\\a.mp4").is_none());
        assert!(t.get("C:\\Clips\\other.mp4").is_none());
        assert!(t.get("C:\\Clips\\keep.mp4").is_some());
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
