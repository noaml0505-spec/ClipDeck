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

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, RunEvent, WebviewWindowBuilder, WindowEvent};

/// Passed by "Start with Windows": start in the tray, without a window.
pub const BACKGROUND_ARG: &str = "--background";
const MAIN: &str = "main";

/// Whether the main window exists. Without it ClipDeck runs light: no rescans, thumbnails or
/// emits, only save-time game detection.
pub fn has_window(app: &AppHandle) -> bool {
    app.get_webview_window(MAIN).is_some()
}

/// Shows and focuses the main window, creating it from tauri.conf.json if it was closed.
pub fn open_window(app: &AppHandle) {
    let window = match app.get_webview_window(MAIN) {
        Some(w) => w,
        None => {
            let Some(config) = app.config().app.windows.iter().find(|w| w.label == MAIN) else { return };
            match WebviewWindowBuilder::from_config(app, config).and_then(|b| b.build()) {
                Ok(w) => w,
                Err(e) => {
                    updates::note(&format!("couldn't open the window: {e}"));
                    return;
                }
            }
        }
    };
    let _ = window.unminimize();
    let _ = window.show();
    let _ = window.set_focus();
}

/// `open_window` for tray and second-launch callbacks. Those run inside the main thread's message
/// handling, where building a WebView deadlocks on Windows (wry#583); from another thread the
/// build is handed to the event loop instead.
fn open_window_later(app: &AppHandle) {
    let app = app.clone();
    std::thread::spawn(move || open_window(&app));
}

/// Tray icon: left-click opens ClipDeck; menu Open ClipDeck / Quit.
fn tray(app: &tauri::App) -> tauri::Result<()> {
    let open = MenuItem::with_id(app, "open", "Open ClipDeck", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let mut tray = TrayIconBuilder::with_id("clipdeck")
        .tooltip("ClipDeck")
        .menu(&Menu::with_items(app, &[&open, &quit])?)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id.as_ref() {
            "open" => open_window_later(app),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = event {
                open_window_later(tray.app_handle());
            }
        });
    if let Some(icon) = app.default_window_icon() {
        tray = tray.icon(icon.clone());
    }
    tray.build(app)?;
    Ok(())
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    proc::kill_children_on_exit();
    let app = tauri::Builder::default()
        // First, per the plugin's docs: a second launch hands over to this process and exits.
        .plugin(tauri_plugin_single_instance::init(|app, args, _cwd| {
            if !args.iter().any(|a| a == BACKGROUND_ARG) {
                open_window_later(app);
            }
        }))
        .plugin(tauri_plugin_dialog::init())
        .plugin(tauri_plugin_updater::Builder::new().build())
        // Remembers size, position and maximized state between runs, also for a window reopened
        // from the tray. The window is built hidden (tauri.conf.json) so it appears already in
        // place instead of jumping there.
        .plugin(tauri_plugin_window_state::Builder::default().build())
        .plugin(tauri_plugin_autostart::Builder::new().arg(BACKGROUND_ARG).build())
        .setup(|app| {
            updates::note(&format!("ClipDeck {} started", app.package_info().version));
            commands::setup(app.handle());
            tray(app)?;
            // The window isn't created by the config ("create": false), so a background start
            // never loads the WebView.
            if !std::env::args().any(|a| a == BACKGROUND_ARG) {
                open_window(app.handle());
            }
            Ok(())
        })
        .on_window_event(|window, event| {
            if let WindowEvent::Destroyed = event {
                if window.label() == MAIN {
                    use tauri_plugin_window_state::{AppHandleExt, StateFlags};
                    // The plugin writes its file only when the app exits; in the tray that may
                    // be at Windows shutdown, so save the closed window's place now.
                    let _ = window.app_handle().save_window_state(StateFlags::all());
                    commands::window_closed(window.app_handle());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commands::get_settings,
            commands::set_folders,
            commands::set_background,
            commands::set_autostart,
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
        .build(tauri::generate_context!())
        .expect("error while running ClipDeck");
    app.run(|app, event| {
        // Closing the last window asks to exit with no code: stay in the tray if the user wants
        // that. Quit, the updater and restarts exit with a code (or exit the process directly).
        if let RunEvent::ExitRequested { code: None, api, .. } = event {
            if commands::keep_running_in_background(app) {
                api.prevent_exit();
            }
        }
    });
}
