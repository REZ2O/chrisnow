//! Thin wrapper over `tauri-plugin-autostart`.
//!
//! Like the original, the OS state is never reconciled at startup: only an
//! explicit panel change touches the registry value.

use tauri::{AppHandle, Runtime};
use tauri_plugin_autostart::ManagerExt;

/// `--autostart` is forwarded so the app can tell a login launch from a manual one.
pub fn init<R: Runtime>() -> tauri::plugin::TauriPlugin<R> {
    tauri_plugin_autostart::init(
        tauri_plugin_autostart::MacosLauncher::LaunchAgent,
        Some(vec!["--autostart"]),
    )
}

pub fn apply<R: Runtime>(app: &AppHandle<R>, enabled: bool) {
    let manager = app.autolaunch();
    let result = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
    if let Err(err) = result {
        log::warn!("autostart {} failed: {err}", if enabled { "enable" } else { "disable" });
    }
}
