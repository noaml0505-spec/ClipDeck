//! Game catalog (Steam + Epic installs), name normalisation and exe classification.

use std::path::{Path, PathBuf};

/// Reads a text file as UTF-8, ignoring a leading byte order mark.
fn read_text(p: impl AsRef<Path>) -> std::io::Result<String> {
    let s = std::fs::read_to_string(p)?;
    Ok(s.strip_prefix('\u{feff}').map(str::to_string).unwrap_or(s))
}

/// Lowercase with all whitespace removed: the equality used for game names everywhere.
pub fn normalize(name: &str) -> String {
    name.chars().filter(|c| !c.is_whitespace()).flat_map(|c| c.to_lowercase()).collect()
}

/// Lowercased path with `\` separators and no trailing separator.
fn dir_key(p: &str) -> String {
    p.replace('/', "\\").trim_end_matches('\\').to_lowercase()
}

#[derive(Default)]
pub struct Catalog {
    /// (install dir lowercased, display name)
    dirs: Vec<(String, String)>,
}

impl Catalog {
    /// The real Steam and Epic installs of this machine. Missing launchers give an empty catalog.
    pub fn load() -> Catalog {
        let mut roots = Vec::new();
        if let Some(s) = steam_root() {
            roots.push(s);
        }
        let epic = std::env::var_os("ProgramData")
            .map(|p| PathBuf::from(p).join("Epic").join("EpicGamesLauncher").join("Data").join("Manifests"))
            .unwrap_or_default();
        Catalog::from_roots(&roots, &epic)
    }

    pub fn from_roots(steam_roots: &[PathBuf], epic_manifests: &Path) -> Catalog {
        let mut cat = Catalog::default();
        let mut libs: Vec<PathBuf> = Vec::new();
        for root in steam_roots {
            push_unique(&mut libs, root.clone());
            if let Ok(text) = read_text(root.join("steamapps").join("libraryfolders.vdf")) {
                for (k, v) in vdf_pairs(&text) {
                    if k == "path" {
                        push_unique(&mut libs, PathBuf::from(v));
                    }
                }
            }
        }
        for lib in &libs {
            let apps = lib.join("steamapps");
            let Ok(rd) = std::fs::read_dir(&apps) else { continue };
            for e in rd.flatten() {
                let fname = e.file_name().to_string_lossy().to_string();
                if !(fname.starts_with("appmanifest_") && fname.ends_with(".acf")) {
                    continue;
                }
                let Ok(text) = read_text(e.path()) else { continue };
                let (mut name, mut installdir) = (None, None);
                for (k, v) in vdf_pairs(&text) {
                    match k.as_str() {
                        "name" if name.is_none() => name = Some(v),
                        "installdir" if installdir.is_none() => installdir = Some(v),
                        _ => {}
                    }
                }
                if let (Some(n), Some(d)) = (name, installdir) {
                    if !n.trim().is_empty() && !d.trim().is_empty() {
                        cat.add(&apps.join("common").join(d).to_string_lossy(), n);
                    }
                }
            }
        }
        if let Ok(rd) = std::fs::read_dir(epic_manifests) {
            for e in rd.flatten() {
                if e.path().extension().and_then(|x| x.to_str()) != Some("item") {
                    continue;
                }
                let Ok(text) = read_text(e.path()) else { continue };
                let Ok(v) = serde_json::from_str::<serde_json::Value>(&text) else { continue };
                let name = v.get("DisplayName").and_then(|x| x.as_str()).unwrap_or("").trim();
                let loc = v.get("InstallLocation").and_then(|x| x.as_str()).unwrap_or("").trim();
                if !name.is_empty() && !loc.is_empty() {
                    cat.add(loc, name.to_string());
                }
            }
        }
        cat
    }

    fn add(&mut self, dir: &str, name: String) {
        let key = dir_key(dir);
        if !key.is_empty() && !self.dirs.iter().any(|(d, _)| *d == key) {
            self.dirs.push((key, name));
        }
    }

    /// Distinct display names, in discovery order.
    pub fn names(&self) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        for (_, n) in &self.dirs {
            if !out.contains(n) {
                out.push(n.clone());
            }
        }
        out
    }

    /// Display name of the game whose install dir contains `exe` (deepest dir wins).
    pub fn game_for_exe(&self, exe: &Path) -> Option<String> {
        let p = dir_key(&exe.to_string_lossy());
        self.dirs
            .iter()
            .filter(|(d, _)| p.len() > d.len() && p.starts_with(d.as_str()) && p.as_bytes()[d.len()] == b'\\')
            .max_by_key(|(d, _)| d.len())
            .map(|(_, n)| n.clone())
    }
}

fn push_unique(v: &mut Vec<PathBuf>, p: PathBuf) {
    let k = dir_key(&p.to_string_lossy());
    if !v.iter().any(|x| dir_key(&x.to_string_lossy()) == k) {
        v.push(p);
    }
}

/// Every `"key" "value"` pair on a line of a Valve KeyValues file; values have `\\` unescaped.
fn vdf_pairs(text: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    for line in text.lines() {
        let mut toks = Vec::new();
        let mut chars = line.chars();
        while let Some(c) = chars.next() {
            if c != '"' {
                continue;
            }
            let mut s = String::new();
            while let Some(c) = chars.next() {
                match c {
                    '"' => break,
                    '\\' => match chars.next() {
                        Some('n') => s.push('\n'),
                        Some('t') => s.push('\t'),
                        Some(o) => s.push(o),
                        None => break,
                    },
                    _ => s.push(c),
                }
            }
            toks.push(s);
        }
        if toks.len() == 2 {
            let v = toks.pop().unwrap();
            out.push((toks.pop().unwrap().to_lowercase(), v));
        }
    }
    out
}

#[cfg(windows)]
fn steam_root() -> Option<PathBuf> {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_SZ, RegGetValueW};
    let sub: Vec<u16> = "Software\\Valve\\Steam".encode_utf16().chain(Some(0)).collect();
    let val: Vec<u16> = "SteamPath".encode_utf16().chain(Some(0)).collect();
    let mut buf = vec![0u16; 1024];
    let mut bytes = (buf.len() * 2) as u32;
    let rc = unsafe {
        RegGetValueW(HKEY_CURRENT_USER, sub.as_ptr(), val.as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), buf.as_mut_ptr().cast(), &mut bytes)
    };
    if rc == 0 {
        let n = (bytes as usize / 2).min(buf.len());
        let s = String::from_utf16_lossy(&buf[..n]);
        let s = s.trim_end_matches('\0').trim();
        if !s.is_empty() {
            return Some(PathBuf::from(s.replace('/', "\\")));
        }
    }
    let p = PathBuf::from(std::env::var_os("ProgramFiles(x86)")?).join("Steam");
    p.is_dir().then_some(p)
}

#[cfg(not(windows))]
fn steam_root() -> Option<PathBuf> {
    None
}

#[derive(Debug, PartialEq, Eq)]
pub enum ExeKind {
    Game(String),
    NotAGame,
    Ignore,
}

pub fn classify(cat: &Catalog, exe: &Path, _title: Option<&str>) -> ExeKind {
    let stem = exe.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    match stem.to_lowercase().as_str() {
        "explorer" | "clipdeck" => return ExeKind::Ignore,
        "chrome" | "msedge" | "firefox" | "opera" | "brave" | "discord" | "obs64" | "obs32" => {
            return ExeKind::NotAGame;
        }
        _ => {}
    }
    if let Some(n) = cat.game_for_exe(exe) {
        return ExeKind::Game(n);
    }
    if let Some(n) = version_name(exe) {
        return ExeKind::Game(n);
    }
    if stem.trim().is_empty() { ExeKind::Ignore } else { ExeKind::Game(stem) }
}

/// The known display name that equals `name` under `normalize`.
pub fn match_known(name: &str, known: &[String]) -> Option<String> {
    let n = normalize(name);
    known.iter().find(|k| normalize(k) == n).cloned()
}

/// FileDescription, else ProductName, from the exe's version resource. None on any failure.
#[cfg(windows)]
fn version_name(exe: &Path) -> Option<String> {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};

    let wide: Vec<u16> = exe.as_os_str().encode_wide().chain(Some(0)).collect();
    let mut handle = 0u32;
    let size = unsafe { GetFileVersionInfoSizeW(wide.as_ptr(), &mut handle) };
    if size == 0 {
        return None;
    }
    // u16 storage keeps the block 2-byte aligned for the UTF-16 reads below.
    let mut buf = vec![0u16; (size as usize).div_ceil(2)];
    if unsafe { GetFileVersionInfoW(wide.as_ptr(), 0, size, buf.as_mut_ptr().cast()) } == 0 {
        return None;
    }
    let query = |sub: &str| -> Option<String> {
        let w: Vec<u16> = sub.encode_utf16().chain(Some(0)).collect();
        let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if unsafe { VerQueryValueW(buf.as_ptr().cast(), w.as_ptr(), &mut p, &mut len) } == 0 || p.is_null() || len == 0 {
            return None;
        }
        Some((p, len as usize))
            .map(|(p, len)| unsafe { std::slice::from_raw_parts(p as *const u16, len) })
            .map(|s| String::from_utf16_lossy(s).trim_end_matches('\0').trim().to_string())
            .filter(|s| !s.is_empty())
    };
    // First (language, codepage) pair of the translation table, else US English / Unicode.
    let mut langs: Vec<String> = Vec::new();
    {
        let w: Vec<u16> = "\\VarFileInfo\\Translation".encode_utf16().chain(Some(0)).collect();
        let mut p: *mut core::ffi::c_void = std::ptr::null_mut();
        let mut len = 0u32;
        if unsafe { VerQueryValueW(buf.as_ptr().cast(), w.as_ptr(), &mut p, &mut len) } != 0 && !p.is_null() && len >= 4 {
            let pair = unsafe { std::slice::from_raw_parts(p as *const u16, 2) };
            langs.push(format!("{:04x}{:04x}", pair[0], pair[1]));
        }
    }
    langs.push("040904b0".to_string());
    for lang in &langs {
        for key in ["FileDescription", "ProductName"] {
            if let Some(v) = query(&format!("\\StringFileInfo\\{lang}\\{key}")) {
                return Some(v);
            }
        }
    }
    None
}

#[cfg(not(windows))]
fn version_name(_exe: &Path) -> Option<String> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    fn fixture() -> (tempfile::TempDir, Catalog) {
        let t = tempfile::tempdir().unwrap();
        let lib = t.path().join("SteamLib");
        let apps = lib.join("steamapps");
        fs::create_dir_all(apps.join("common").join("ULTRAKILL")).unwrap();
        let steam = t.path().join("Steam");
        fs::create_dir_all(steam.join("steamapps")).unwrap();
        let lib_str = lib.to_string_lossy().replace('\\', "\\\\");
        fs::write(
            steam.join("steamapps").join("libraryfolders.vdf"),
            format!("\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{lib_str}\"\n\t}}\n}}\n"),
        )
        .unwrap();
        fs::write(
            apps.join("appmanifest_1.acf"),
            "\"AppState\"\n{\n\t\"appid\"\t\t\"1\"\n\t\"name\"\t\t\"ULTRAKILL\"\n\t\"installdir\"\t\t\"ULTRAKILL\"\n}\n",
        )
        .unwrap();
        let epic = t.path().join("Manifests");
        fs::create_dir_all(&epic).unwrap();
        fs::write(
            epic.join("a.item"),
            r#"{"DisplayName":"Fortnite","InstallLocation":"C:\\Epic\\Fortnite"}"#,
        )
        .unwrap();
        let cat = Catalog::from_roots(&[steam], &epic);
        (t, cat)
    }

    #[test]
    fn normalize_merges_case_and_spaces() {
        assert_eq!(normalize("ULTRA KILL"), "ultrakill");
        assert_eq!(normalize("Fortnite "), normalize("fort nite"));
    }

    #[test]
    fn catalog_reads_steam_and_epic() {
        let (t, cat) = fixture();
        let exe = t.path().join("SteamLib/steamapps/common/ULTRAKILL/ULTRAKILL.exe");
        assert_eq!(cat.game_for_exe(&exe), Some("ULTRAKILL".to_string()));
        assert_eq!(
            cat.game_for_exe(Path::new(
                "C:\\Epic\\Fortnite\\FortniteGame\\Binaries\\Win64\\FortniteClient-Win64-Shipping.exe"
            )),
            Some("Fortnite".to_string())
        );
        assert_eq!(cat.game_for_exe(Path::new("C:\\Epic\\FortniteOther\\x.exe")), None);
        let mut names = cat.names();
        names.sort();
        assert_eq!(names, vec!["Fortnite", "ULTRAKILL"]);
    }

    #[test]
    fn classify_explorer_is_ignore() {
        let cat = Catalog::default();
        assert_eq!(classify(&cat, Path::new("C:\\Windows\\Explorer.EXE"), None), ExeKind::Ignore);
        assert_eq!(classify(&cat, Path::new("C:\\x\\ClipDeck.exe"), None), ExeKind::Ignore);
    }

    #[test]
    fn classify_browser_is_not_a_game() {
        let cat = Catalog::default();
        for e in ["chrome.exe", "msedge.exe", "firefox.exe", "opera.exe", "brave.exe", "Discord.exe", "obs64.exe", "obs32.exe"] {
            assert_eq!(classify(&cat, &Path::new("C:\\apps").join(e), None), ExeKind::NotAGame, "{e}");
        }
    }

    #[test]
    fn classify_unknown_falls_back_to_stem() {
        let cat = Catalog::default();
        assert_eq!(
            classify(&cat, Path::new("C:\\nope\\does-not-exist\\MyGame.exe"), Some("title")),
            ExeKind::Game("MyGame".to_string())
        );
    }

    #[test]
    fn classify_catalog_hit_wins() {
        let (t, cat) = fixture();
        let exe = t.path().join("SteamLib/steamapps/common/ULTRAKILL/ULTRAKILL.exe");
        assert_eq!(classify(&cat, &exe, None), ExeKind::Game("ULTRAKILL".to_string()));
    }

    #[cfg(windows)]
    #[test]
    fn version_name_reads_a_real_exe() {
        let cmd = Path::new("C:\\Windows\\System32\\cmd.exe");
        let n = version_name(cmd).expect("cmd.exe has version info");
        assert!(!n.trim().is_empty());
        assert_eq!(classify(&Catalog::default(), cmd, None), ExeKind::Game(n));
    }

    #[test]
    fn bom_prefixed_files_are_read() {
        let t = tempfile::tempdir().unwrap();
        let epic = t.path().join("M");
        fs::create_dir_all(&epic).unwrap();
        fs::write(epic.join("b.item"), "\u{feff}{\"DisplayName\":\"Halo\",\"InstallLocation\":\"D:\\\\Halo\"}").unwrap();
        assert_eq!(Catalog::from_roots(&[], &epic).names(), vec!["Halo"]);
    }

    #[test]
    fn match_known_ignores_case_and_spaces() {
        let known = vec!["Ultra Kill".to_string(), "Fortnite".to_string()];
        assert_eq!(match_known("ULTRAKILL", &known), Some("Ultra Kill".to_string()));
        assert_eq!(match_known(" fort nite", &known), Some("Fortnite".to_string()));
        assert_eq!(match_known("Other", &known), None);
    }
}
