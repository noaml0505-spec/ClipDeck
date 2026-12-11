//! Spawning ffmpeg/ffprobe: hidden (no console flash) and tied to the app's lifetime.
use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

#[cfg(windows)]
use std::os::windows::process::CommandExt;

const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Where to look for `name.exe`, in order: next to the app, every PATH entry, then winget's
/// install locations (an app started from the Start menu may have a PATH older than the install).
pub fn find_tool(name: &str, exe_dir: Option<&Path>, path_var: Option<&OsStr>, local_app_data: Option<&Path>) -> Option<PathBuf> {
    let file = format!("{name}.exe");
    let mut dirs: Vec<PathBuf> = exe_dir.map(Path::to_path_buf).into_iter().collect();
    if let Some(p) = path_var {
        dirs.extend(std::env::split_paths(p));
    }
    if let Some(local) = local_app_data {
        let winget = local.join("Microsoft").join("WinGet");
        dirs.push(winget.join("Links"));
        // Packages\Gyan.FFmpeg_*\ffmpeg-*\bin
        let packages = std::fs::read_dir(winget.join("Packages")).into_iter().flatten().flatten();
        for pkg in packages.filter(|e| e.file_name().to_string_lossy().to_lowercase().contains("ffmpeg")) {
            for build in std::fs::read_dir(pkg.path()).into_iter().flatten().flatten() {
                dirs.push(build.path().join("bin"));
            }
        }
    }
    dirs.into_iter().map(|d| d.join(&file)).find(|c| c.is_file())
}

/// Resolved once per tool; falls back to the bare name so errors still say what's missing.
pub fn tool(name: &str) -> PathBuf {
    use std::collections::HashMap;
    use std::sync::{Mutex, OnceLock};
    static CACHE: OnceLock<Mutex<HashMap<String, PathBuf>>> = OnceLock::new();
    let mut cache = CACHE.get_or_init(Default::default).lock().unwrap();
    cache
        .entry(name.to_string())
        .or_insert_with(|| {
            let exe_dir = std::env::current_exe().ok().and_then(|e| e.parent().map(Path::to_path_buf));
            let local = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
            find_tool(name, exe_dir.as_deref(), std::env::var_os("PATH").as_deref(), local.as_deref()).unwrap_or_else(|| PathBuf::from(name))
        })
        .clone()
}

/// None when ffmpeg and ffprobe both run; otherwise a message for the user.
pub fn tools_problem() -> Option<String> {
    let works = |name: &str| command(name).arg("-version").stdout(Stdio::null()).stderr(Stdio::null()).status().is_ok_and(|s| s.success());
    let missing: Vec<&str> = ["ffmpeg", "ffprobe"].into_iter().filter(|n| !works(n)).collect();
    (!missing.is_empty()).then(|| {
        format!(
            "ClipDeck can't find {}. Thumbnails, audio tracks and editing need it. Install it with \"winget install Gyan.FFmpeg\", then restart ClipDeck.",
            missing.join(" and ")
        )
    })
}

#[cfg(test)]
mod tests {
    use super::find_tool;
    use std::ffi::OsString;

    fn touch(p: &std::path::Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"").unwrap();
    }

    #[test]
    fn finds_on_path_then_winget() {
        let d = tempfile::tempdir().unwrap();
        let on_path = d.path().join("tools");
        touch(&on_path.join("ffmpeg.exe"));
        let path_var = std::env::join_paths([d.path().join("nothing"), on_path.clone()]).unwrap();
        assert_eq!(find_tool("ffmpeg", None, Some(&path_var), None), Some(on_path.join("ffmpeg.exe")));

        let local = d.path().join("local");
        let bin = local.join(r"Microsoft\WinGet\Packages\Gyan.FFmpeg_x\ffmpeg-9.1-full_build\bin");
        touch(&bin.join("ffprobe.exe"));
        assert_eq!(find_tool("ffprobe", None, Some(&OsString::new()), Some(&local)), Some(bin.join("ffprobe.exe")));
    }

    #[test]
    fn next_to_exe_wins_and_missing_is_none() {
        let d = tempfile::tempdir().unwrap();
        touch(&d.path().join("ffmpeg.exe"));
        assert_eq!(find_tool("ffmpeg", Some(d.path()), None, None), Some(d.path().join("ffmpeg.exe")));
        assert_eq!(find_tool("ffprobe", Some(d.path()), None, Some(d.path())), None);
    }
}

/// A command for `name` that never opens a console window and has no stdin.
pub fn command(name: &str) -> Command {
    let mut cmd = Command::new(tool(name));
    #[cfg(windows)]
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.stdin(Stdio::null());
    cmd
}

/// The job lives as long as the process; the OS closes it on exit.
#[cfg(windows)]
static JOB: std::sync::OnceLock<win32job::Job> = std::sync::OnceLock::new();

/// Put this process in a Job Object that kills every child process when the app exits,
/// so closing the window never leaves ffmpeg running.
pub fn kill_children_on_exit() {
    #[cfg(windows)]
    {
        use win32job::{ExtendedLimitInfo, Job};
        let mut info = ExtendedLimitInfo::new();
        info.limit_kill_on_job_close();
        if let Ok(job) = Job::create_with_limit_info(&mut info) {
            if job.assign_current_process().is_ok() {
                let _ = JOB.set(job);
            }
        }
    }
}

/// Stop the job from killing child processes when the app exits. The updater starts the
/// installer (without asking for breakaway, which `ShellExecute` can't do) and then quits, so
/// without this the installer would be killed halfway through the update.
pub fn release_children_job() {
    #[cfg(windows)]
    if let Some(job) = JOB.get() {
        if let Ok(mut info) = job.query_extended_limit_info() {
            info.clear_limits();
            let _ = job.set_extended_limit_info(&info);
        }
    }
}
