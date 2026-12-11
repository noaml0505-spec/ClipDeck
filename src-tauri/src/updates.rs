//! Updates come from the latest GitHub Release (see `plugins.updater` in tauri.conf.json): the
//! app checks `latest.json`, verifies the installer's signature, installs it passively (progress
//! bar, keeps all data) and relaunches.
//!
//! Every step is noted in `%LOCALAPPDATA%\ClipDeck\update.log`, so a failed update can be
//! diagnosed afterwards. The log holds only versions, timings and error text.
use serde::Serialize;
use std::io::Write;
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Update {
    pub version: String,
}

const MAX_LOG_BYTES: u64 = 64 * 1024;

/// Append one line to the update log. Never fails the caller.
pub fn note(msg: &str) {
    let path = crate::settings::cache_dir().join("update.log");
    let _ = std::fs::create_dir_all(path.parent().unwrap_or(&path));
    // Start over rather than grow forever.
    if std::fs::metadata(&path).is_ok_and(|m| m.len() > MAX_LOG_BYTES) {
        let _ = std::fs::remove_file(&path);
    }
    let secs = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(&path) {
        let _ = writeln!(f, "[{secs}] {msg}");
    }
}

/// The newer release on GitHub, if any. Offline or no release yet is "no update", not an error.
pub async fn check(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    updater.check().await.map_err(|e| e.to_string())
}

/// Download and install the newest release. On Windows the installer takes over and the app exits.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    note(&format!("install requested from ClipDeck {}", app.package_info().version));
    let result = run_install(app).await;
    if let Err(e) = &result {
        note(&format!("install failed: {e}"));
    }
    result
}

async fn run_install(app: &AppHandle) -> Result<(), String> {
    // The same updater the plugin builds, plus a hook that runs right before the app exits to
    // hand over to the installer: the installer must outlive us (see `release_children_job`).
    let handle = app.clone();
    let updater = app
        .updater_builder()
        .on_before_exit(move || {
            note("starting the installer and exiting");
            handle.cleanup_before_exit();
            crate::proc::release_children_job();
        })
        .build()
        .map_err(|e| e.to_string())?;
    let update = updater.check().await.map_err(|e| e.to_string())?.ok_or("No update is waiting.")?;
    note(&format!("downloading {}", update.version));
    update
        .download_and_install(|_, _| {}, || note("download finished and signature checked"))
        .await
        .map_err(|e| format!("Couldn't install the update: {e}"))?;
    note("installer returned without exiting; restarting");
    app.restart()
}
