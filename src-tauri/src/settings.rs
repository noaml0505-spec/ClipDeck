use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Settings {
    pub folders: Vec<String>,
    /// Favorite clips by full path.
    pub favorites: Vec<String>,
    /// Closing the window keeps ClipDeck in the tray (for save-time game detection).
    pub keep_running_in_background: bool,
    /// Start (in the tray) when Windows starts.
    pub start_with_windows: bool,
}

/// Manual so settings files from before these fields existed load with the right defaults. New
/// installs do not stay in the tray; a file that already holds the choice keeps it.
impl Default for Settings {
    fn default() -> Settings {
        Settings { folders: Vec::new(), favorites: Vec::new(), keep_running_in_background: false, start_with_windows: false }
    }
}

/// `%APPDATA%\ClipDeck\settings.json`
pub fn settings_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("ClipDeck").join("settings.json")
}

/// `%APPDATA%\ClipDeck\games.json`
pub fn games_path() -> PathBuf {
    dirs::config_dir().unwrap_or_else(std::env::temp_dir).join("ClipDeck").join("games.json")
}

/// `%LOCALAPPDATA%\ClipDeck`
pub fn cache_dir() -> PathBuf {
    dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("ClipDeck")
}

/// First run: no folders. The welcome screen asks the user to choose one.
pub fn default_settings() -> Settings {
    Settings::default()
}

pub fn load(path: &Path) -> Settings {
    std::fs::read(path)
        .ok()
        .and_then(|b| serde_json::from_slice::<Settings>(&b).ok())
        .unwrap_or_else(default_settings)
}

/// Atomic: write `.tmp`, then rename over the real file.
pub fn save(path: &Path, s: &Settings) -> std::io::Result<()> {
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let tmp = path.with_extension("json.tmp");
    std::fs::write(&tmp, serde_json::to_vec_pretty(s)?)?;
    std::fs::rename(tmp, path)
}

/// Trim, drop empties, dedupe case-insensitively (Windows paths), keep first-seen order.
pub fn normalize_folders(folders: Vec<String>) -> Vec<String> {
    let mut seen = std::collections::HashSet::new();
    folders
        .into_iter()
        .map(|f| f.trim().to_string())
        .filter(|f| !f.is_empty() && seen.insert(f.to_lowercase()))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn new_install_does_not_keep_running_in_background() {
        assert!(!Settings::default().keep_running_in_background);
    }

    #[test]
    fn existing_file_keeps_its_background_choice() {
        let s: Settings = serde_json::from_str(r#"{"folders":[],"keepRunningInBackground":true}"#).unwrap();
        assert!(s.keep_running_in_background);
    }

    #[test]
    fn missing_file_gives_default() {
        let dir = tempfile::tempdir().unwrap();
        assert_eq!(load(&dir.path().join("nope.json")), default_settings());
    }

    #[test]
    fn corrupt_file_gives_default() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("s.json");
        std::fs::write(&p, "{not json").unwrap();
        assert_eq!(load(&p), default_settings());
    }

    #[test]
    fn roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("sub").join("s.json");
        let s = Settings { folders: vec!["C:\\a".into(), "D:\\קליפים".into()], favorites: vec!["C:\\a\\x.mp4".into()], ..Default::default() };
        save(&p, &s).unwrap();
        assert_eq!(load(&p), s);
    }

    #[test]
    fn old_settings_without_favorites_load() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("s.json");
        std::fs::write(&p, r#"{"folders":["C:\\a"]}"#).unwrap();
        let s = load(&p);
        assert_eq!(s.folders, vec!["C:\\a".to_string()]);
        assert!(s.favorites.is_empty());
    }

    #[test]
    fn settings_without_the_field_default_to_tray_off() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("s.json");
        std::fs::write(&p, r#"{"folders":[],"favorites":[]}"#).unwrap();
        let s = load(&p);
        assert!(!s.keep_running_in_background);
        assert!(!s.start_with_windows);
        assert!(!default_settings().keep_running_in_background);
    }

    #[test]
    fn set_folders_dedupes_and_trims() {
        let out = normalize_folders(vec![" C:\\a ".into(), "C:\\a".into(), "c:\\A".into(), "".into(), "D:\\b".into()]);
        assert_eq!(out, vec!["C:\\a".to_string(), "D:\\b".to_string()]);
    }
}
