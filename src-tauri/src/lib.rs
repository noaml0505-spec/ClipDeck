pub mod audio;
pub mod clipboard;
pub mod commands;
pub mod edit;
pub mod files;
pub mod foreground;
pub mod gamenames;
pub mod gate;
pub mod library;
pub mod probe;
pub mod proc;
pub mod settings;
pub mod tags;
pub mod thumbs;
pub mod updates;
pub mod watcher;

#[cfg(test)]
mod test_support;

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    proc::kill_children_on_exit();
    tauri::Builder::default()
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Remembers size, position and maximized state between runs. The window starts hidden
        // (tauri.conf.json) so it appears already in place instead of jumping there.
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .setup(|app| {
            use tauri::Manager;
            updates::note(&format!("ClipDeck {} started", app.package_info().version));
            commands::setup(app.handle());
            if let Some(w) = app.get_webview_window("main") {
                let _ = w.show();
                let _ = w.set_focus();
            }
            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::set_folders,
            commands::list_clips,
            commands::read_audio_track,
            commands::set_favorite,
            commands::rename_clip,
            commands::delete_clip,
            commands::set_game,
            commands::copy_clip,
            commands::edit_clip,
            commands::export_audio,
            commands::tools_problem,
            commands::missing_folders,
            commands::check_update,
            commands::check_update_verbose,
            commands::install_update
        ])
        .run(tauri::generate_context!())
        .expect("error while running ClipDeck");
}
