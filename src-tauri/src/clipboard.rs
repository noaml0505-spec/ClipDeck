//! Put a clip file on the clipboard as a file (CF_HDROP), so Ctrl+V in Discord/Explorer attaches it.
use std::path::Path;

pub fn copy_file(path: &Path) -> Result<(), String> {
    if !path.is_file() {
        return Err("The clip no longer exists.".into());
    }
    let full = std::fs::canonicalize(path).map_err(|e| e.to_string())?;
    // canonicalize gives a \\?\ verbatim path; Explorer/Discord expect a normal one.
    let s = full.to_string_lossy();
    let s = s.strip_prefix(r"\\?\").unwrap_or(&s).to_string();
    use clipboard_win::Setter;
    // FileList's Setter is for the unsized slice, so open the clipboard and write directly.
    let _open = clipboard_win::Clipboard::new_attempts(10).map_err(|e| format!("Couldn't open the clipboard: {e}"))?;
    let _ = clipboard_win::empty();
    let files = [s.as_str()];
    clipboard_win::formats::FileList
        .write_clipboard(&files[..])
        .map_err(|e| format!("Couldn't copy to the clipboard: {e}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Overwrites the real system clipboard, so it only runs when asked:
    /// `cargo test clipboard -- --ignored`
    #[test]
    #[ignore]
    fn copy_file_puts_file_list() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("קליפ להעתקה.mp4");
        std::fs::write(&p, "x").unwrap();
        copy_file(&p).unwrap();
        let files: Vec<String> = clipboard_win::get_clipboard(clipboard_win::formats::FileList).unwrap();
        assert_eq!(files, vec![p.to_string_lossy().to_string()]);
    }

    #[test]
    fn copy_missing_file_errors() {
        assert!(copy_file(Path::new("Z:\\nope\\missing.mp4")).is_err());
    }
}
