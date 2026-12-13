//! The program that owns the foreground window, and what game (if any) it means.

use crate::gamenames::{Catalog, ExeKind, classify, match_known, normalize};
use std::path::PathBuf;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Foreground {
    pub exe: Option<PathBuf>,
    pub title: Option<String>,
}

#[cfg(windows)]
pub fn current() -> Option<Foreground> {
    use std::os::windows::ffi::OsStringExt;
    use windows_sys::Win32::Foundation::CloseHandle;
    use windows_sys::Win32::System::Threading::{
        OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, QueryFullProcessImageNameW,
    };
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        GetForegroundWindow, GetWindowTextW, GetWindowThreadProcessId,
    };

    let hwnd = unsafe { GetForegroundWindow() };
    if hwnd.is_null() {
        return None;
    }
    let mut buf = [0u16; 512];
    let n = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
    let title = (n > 0)
        .then(|| String::from_utf16_lossy(&buf[..n as usize]).trim().to_string())
        .filter(|t| !t.is_empty());

    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    let mut exe = None;
    if pid != 0 {
        let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid) };
        if !h.is_null() {
            let mut path = vec![0u16; 32768];
            let mut len = path.len() as u32;
            if unsafe { QueryFullProcessImageNameW(h, 0, path.as_mut_ptr(), &mut len) } != 0 && len > 0 {
                exe = Some(PathBuf::from(std::ffi::OsString::from_wide(&path[..len as usize])));
            }
            unsafe { CloseHandle(h) };
        }
    }
    Some(Foreground { exe, title })
}

#[cfg(not(windows))]
pub fn current() -> Option<Foreground> {
    None
}

/// `None` = store nothing, `Some(None)` = Not a game, `Some(Some(name))` = that game.
pub fn detect(cat: &Catalog, fg: &Foreground, known: &[String]) -> Option<Option<String>> {
    // Steam/Epic names first, so their spelling wins over the first one seen in a tag.
    let mut pool: Vec<String> = cat.names();
    pool.extend_from_slice(known);
    let canonical = |name: String| match_known(&name, &pool).unwrap_or(name);

    if let Some(exe) = &fg.exe {
        return match classify(cat, exe, fg.title.as_deref()) {
            ExeKind::Ignore => None,
            ExeKind::NotAGame => Some(None),
            ExeKind::Game(n) => Some(Some(canonical(n))),
        };
    }
    let title = fg.title.as_deref().map(str::trim).filter(|t| !normalize(t).is_empty())?;
    Some(Some(canonical(title.to_string())))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fg(exe: Option<&str>, title: Option<&str>) -> Foreground {
        Foreground { exe: exe.map(PathBuf::from), title: title.map(String::from) }
    }

    #[test]
    fn detect_ignores_explorer_foreground() {
        let cat = Catalog::default();
        assert_eq!(detect(&cat, &fg(Some(r"C:\Windows\explorer.exe"), Some("Downloads")), &[]), None);
        assert_eq!(detect(&cat, &fg(Some(r"C:\x\ClipDeck.exe"), None), &[]), None);
    }

    #[test]
    fn detect_browser_is_not_a_game() {
        let cat = Catalog::default();
        assert_eq!(detect(&cat, &fg(Some(r"C:\a\chrome.exe"), Some("YouTube")), &[]), Some(None));
    }

    #[test]
    fn detect_uses_title_when_exe_unreadable() {
        let cat = Catalog::default();
        let known = vec!["Valorant".to_string()];
        assert_eq!(
            detect(&cat, &fg(None, Some("VALORANT  ")), &known),
            Some(Some("Valorant".to_string()))
        );
        assert_eq!(detect(&cat, &fg(None, Some("  Some Game ")), &[]), Some(Some("Some Game".to_string())));
    }

    #[test]
    fn detect_nothing_without_exe_or_title() {
        let cat = Catalog::default();
        assert_eq!(detect(&cat, &fg(None, None), &[]), None);
        assert_eq!(detect(&cat, &fg(None, Some("   ")), &[]), None);
    }

    #[test]
    fn detect_game_exe_uses_canonical_known_name() {
        let cat = Catalog::default();
        let known = vec!["Some Game".to_string()];
        assert_eq!(
            detect(&cat, &fg(Some(r"C:\g\somegame.exe"), None), &known),
            Some(Some("Some Game".to_string()))
        );
    }

    #[test]
    fn detect_prefers_catalog_name_over_known() {
        let t = tempfile::tempdir().unwrap();
        std::fs::write(
            t.path().join("a.item"),
            r#"{"DisplayName":"Fortnite","InstallLocation":"C:\\Epic\\Fortnite"}"#,
        )
        .unwrap();
        let cat = Catalog::from_roots(&[], t.path());
        // A name first seen as a manual tag, spelled differently from the Epic display name.
        let known = vec!["fort nite".to_string()];
        let exe = r"C:\Epic\Fortnite\FortniteGame\Binaries\Win64\FortniteClient-Win64-Shipping.exe";
        assert_eq!(detect(&cat, &fg(Some(exe), None), &known), Some(Some("Fortnite".to_string())));
        assert_eq!(detect(&cat, &fg(None, Some("FORTNITE")), &known), Some(Some("Fortnite".to_string())));
    }

    #[test]
    #[ignore]
    fn current_returns_something_on_desktop() {
        assert!(current().is_some());
    }
}
