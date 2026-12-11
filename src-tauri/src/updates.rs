//! Updates come from the latest GitHub Release (see `plugins.updater` in tauri.conf.json): the
//! app checks `latest.json`, verifies the installer's signature, installs it passively (progress
//! bar, keeps all data) and relaunches.
use serde::Serialize;
use tauri::AppHandle;
use tauri_plugin_updater::UpdaterExt;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Update {
    pub version: String,
}

/// The newer release on GitHub, if any. Offline or no release yet is "no update", not an error.
pub async fn check(app: &AppHandle) -> Result<Option<tauri_plugin_updater::Update>, String> {
    let updater = app.updater().map_err(|e| e.to_string())?;
    updater.check().await.map_err(|e| e.to_string())
}

/// Download and install the newest release. On Windows the installer takes over and the app exits.
pub async fn install(app: &AppHandle) -> Result<(), String> {
    let update = check(app).await?.ok_or("No update is waiting.")?;
    update
        .download_and_install(|_, _| {}, || {})
        .await
        .map_err(|e| format!("Couldn't install the update: {e}"))?;
    app.restart()
}
