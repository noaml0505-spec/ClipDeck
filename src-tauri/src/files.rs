//! Renaming and Recycle-Bin deletion of clip files.
use std::path::{Path, PathBuf};

/// Windows file-name rules. Returns the trimmed name.
pub fn validate_name(name: &str) -> Result<String, String> {
    let name = name.trim();
    if name.is_empty() {
        return Err("Name can't be empty.".into());
    }
    if let Some(c) = name.chars().find(|c| r#"<>:"/\|?*"#.contains(*c) || c.is_control()) {
        return Err(format!("Names can't contain {c}"));
    }
    if name.ends_with('.') {
        return Err("Names can't end with a dot.".into());
    }
    const RESERVED: [&str; 22] = [
        "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9",
        "LPT1", "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
    ];
    if RESERVED.iter().any(|r| r.eq_ignore_ascii_case(name)) {
        return Err(format!("{name} is reserved by Windows."));
    }
    Ok(name.to_string())
}

/// The path `rename_clip(path, new_stem)` renames to (same folder and extension).
pub fn rename_target(path: &Path, new_stem: &str) -> Result<PathBuf, String> {
    let stem = validate_name(new_stem)?;
    let ext = path.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    Ok(path.with_file_name(format!("{stem}{ext}")))
}

/// Rename keeping the extension; refuses to overwrite an existing file.
pub fn rename_clip(path: &Path, new_stem: &str) -> Result<PathBuf, String> {
    let target = rename_target(path, new_stem)?;
    if target == path {
        return Ok(target);
    }
    // Case-only renames on Windows point at the same file; anything else must not exist.
    let same_file = target.to_string_lossy().eq_ignore_ascii_case(&path.to_string_lossy());
    if target.exists() && !same_file {
        let name = target.file_name().unwrap_or_default().to_string_lossy();
        return Err(format!("A file named \"{name}\" already exists."));
    }
    std::fs::rename(path, &target).map_err(|e| format!("Couldn't rename: {e}"))?;
    Ok(target)
}

/// Move to the Recycle Bin (never a permanent delete).
pub fn trash_clip(path: &Path) -> Result<(), String> {
    trash::delete(path).map_err(|e| format!("Couldn't move to the Recycle Bin: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn validate_name_accepts_hebrew_and_trims() {
        assert_eq!(validate_name("  קליפ טוב ").unwrap(), "קליפ טוב");
    }

    #[test]
    fn rename_rejects_invalid_names() {
        for bad in ["", "   ", "a:b", "x?", "a/b", "a\\b", "q\"", "<t>", "p|q", "s*", "end.", "end. ", "CON", "nul"] {
            assert!(validate_name(bad).is_err(), "{bad:?} should be rejected");
        }
    }

    #[test]
    fn rename_rejects_existing_target() {
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("a.mp4"), "a").unwrap();
        std::fs::write(d.path().join("b.mp4"), "b").unwrap();
        assert!(rename_clip(&d.path().join("a.mp4"), "b").is_err());
        assert_eq!(std::fs::read_to_string(d.path().join("b.mp4")).unwrap(), "b");
    }

    #[test]
    fn rename_keeps_extension_and_moves_file() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("Replay 1.MP4");
        std::fs::write(&src, "x").unwrap();
        let out = rename_clip(&src, "הקליפ הכי טוב").unwrap();
        assert_eq!(out, d.path().join("הקליפ הכי טוב.MP4"));
        assert!(out.exists() && !src.exists());
    }

    #[test]
    fn rename_to_same_name_is_ok() {
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("a.mp4");
        std::fs::write(&src, "x").unwrap();
        assert_eq!(rename_clip(&src, "a").unwrap(), src);
    }

    /// Puts a file in the real Recycle Bin, so it only runs when asked (`-- --ignored`).
    #[test]
    #[ignore]
    fn trash_clip_removes_file() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("clipdeck-trash-test.mp4");
        std::fs::write(&p, "x").unwrap();
        trash_clip(&p).unwrap();
        assert!(!p.exists());
    }
}
