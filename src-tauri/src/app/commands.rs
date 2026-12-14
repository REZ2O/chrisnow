//! Tauri commands, panel placement and the one-second background tick.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State};

use super::lang::Lang;
use super::settings::{Settings, PLOW_INTERVALS};
use super::state::{OverlayAction, OverlayCommand, RuntimeSnapshot, Shared, Stats};
use super::store::Store;

/// Everything the commands and the tray need that is not in [`Shared`].
pub struct AppCtx {
    pub shared: Arc<Shared>,
    pub store: Mutex<Store>,
    pub system_lang: Lang,
    pub quitting: AtomicBool,
}

impl AppCtx {
    pub fn new(shared: Arc<Shared>, store: Store, system_lang: Lang) -> Self {
        Self {
            shared,
            store: Mutex::new(store),
            system_lang,
            quitting: AtomicBool::new(false),
        }
    }

    pub fn lang(&self) -> Lang {
        Lang::resolve(self.shared.settings().ui_language)
    }
}

pub fn now_secs() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Seconds elapsed since local midnight (0..86400).
///
/// Used for "until tomorrow 08:00"; the DST shift inside the next day is ignored,
/// which is harmless for a snooze timer.
fn local_seconds_since_midnight() -> i64 {
    #[cfg(windows)]
    unsafe {
        let mut st: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
        windows_sys::Win32::System::SystemInformation::GetLocalTime(&mut st);
        st.wHour as i64 * 3600 + st.wMinute as i64 * 60 + st.wSecond as i64
    }
    #[cfg(not(windows))]
    {
        // UTC fallback keeps the arithmetic meaningful on other platforms.
        (now_secs()).rem_euclid(86_400)
    }
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct StateChanged {
    pub settings: Settings,
    pub runtime: RuntimeSnapshot,
}

#[derive(Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FullState {
    pub settings: Settings,
    pub runtime: RuntimeSnapshot,
    pub system_locale: &'static str,
    pub version: &'static str,
}

/// Push the current settings/runtime to the panel.
pub fn emit_state(app: &AppHandle, shared: &Shared) {
    let payload = StateChanged {
        settings: shared.settings(),
        runtime: shared.runtime(),
    };
    if let Err(err) = app.emit("state-changed", payload) {
        log::warn!("failed to emit state-changed: {err}");
    }
}

fn panel(app: &AppHandle) -> Option<tauri::WebviewWindow> {
    app.get_webview_window("main")
}

pub fn show_panel(app: &AppHandle) {
    if let Some(win) = panel(app) {
        let _ = win.unminimize();
        let _ = win.show();
        let _ = win.set_focus();
        // The panel may have been hidden while settings or the snooze timer
        // moved on, so hand it the current state instead of letting it guess.
        if let Some(ctx) = app.try_state::<AppCtx>() {
            emit_state(app, &ctx.shared);
        }
    }
}

pub fn hide_panel_window(app: &AppHandle) {
    if let Some(win) = panel(app) {
        let _ = win.hide();
    }
}

pub fn toggle_panel(app: &AppHandle) {
    let Some(win) = panel(app) else { return };
    let visible = win.is_visible().unwrap_or(false);
    let minimized = win.is_minimized().unwrap_or(false);
    // Tray click: bring the window back unless it is already in front.
    if visible && !minimized && win.is_focused().unwrap_or(false) {
        let _ = win.hide();
    } else {
        show_panel(app);
    }
}

#[tauri::command]
pub fn get_state(ctx: State<'_, AppCtx>) -> FullState {
    FullState {
        settings: ctx.shared.settings(),
        runtime: ctx.shared.runtime(),
        system_locale: ctx.system_lang.tag(),
        version: env!("CARGO_PKG_VERSION"),
    }
}

#[tauri::command]
pub fn get_stats(ctx: State<'_, AppCtx>) -> Stats {
    ctx.shared.stats()
}

#[tauri::command]
pub fn hide_panel(app: AppHandle) {
    hide_panel_window(&app);
}

#[tauri::command]
pub fn set_setting(
    app: AppHandle,
    ctx: State<'_, AppCtx>,
    key: String,
    value: Value,
) -> Result<(), String> {
    let mut settings = ctx.shared.settings();
    settings.set(&key, value.clone())?;

    ctx.shared.with_settings(|s| *s = settings.clone());

    // Side effects.
    match key.as_str() {
        "launchAtLogin" => {
            super::autostart::apply(&app, settings.launch_at_login);
        }
        "plowIntervalMin" => {
            let next = now_secs() + settings.plow_interval_min as i64 * 60;
            ctx.shared.with_runtime(|rt| rt.next_plow_at = Some(next));
        }
        "enabled" => {
            ctx.shared
                .send(OverlayCommand::Action(OverlayAction::SetEnabled(settings.enabled)));
        }
        _ => {}
    }

    {
        let mut store = ctx.store.lock().unwrap();
        store.mark_settings(&settings);
        let state = ctx.shared.with_runtime(|rt| rt.to_persisted());
        store.mark_state(&state);
        store.maybe_flush(false);
    }

    ctx.shared.send(OverlayCommand::Settings);
    emit_state(&app, &ctx.shared);
    super::tray::refresh(&app, &ctx);

    Ok(())
}

#[tauri::command]
pub fn action(app: AppHandle, ctx: State<'_, AppCtx>, name: String, arg: Option<Value>) -> Result<(), String> {
    match name.as_str() {
        "bury" => ctx.shared.send(OverlayCommand::Action(OverlayAction::Bury)),
        "clear" => ctx.shared.send(OverlayCommand::Action(OverlayAction::Clear)),
        "plow" => {
            ctx.shared.send(OverlayCommand::Action(OverlayAction::Plow));
            schedule_next_plow(&ctx.shared);
        }
        "snooze" => {
            let now = now_secs();
            let until = match arg.as_ref() {
                Some(Value::Number(n)) => now + n.as_i64().unwrap_or(15) * 60,
                Some(Value::String(s)) if s == "tomorrow" => {
                    // Tomorrow at 08:00 local time, like the original panel.
                    now - local_seconds_since_midnight() + 86_400 + 8 * 3600
                }
                _ => now + 15 * 60,
            };
            ctx.shared.with_runtime(|rt| rt.snoozed_until = Some(until));
            persist_runtime(&ctx);
            ctx.shared.send(OverlayCommand::Action(OverlayAction::Snooze));
        }
        "wake" => {
            ctx.shared.with_runtime(|rt| rt.snoozed_until = None);
            persist_runtime(&ctx);
            ctx.shared.send(OverlayCommand::Action(OverlayAction::Wake));
            show_panel(&app);
        }
        other => return Err(format!("unknown action: {other}")),
    }
    emit_state(&app, &ctx.shared);
    Ok(())
}

#[tauri::command]
pub fn quit(app: AppHandle, ctx: State<'_, AppCtx>) {
    shutdown(&app, &ctx);
}

/// Persist everything and take the process down.
pub fn shutdown(app: &AppHandle, ctx: &AppCtx) {
    if ctx.quitting.swap(true, Ordering::SeqCst) {
        return;
    }
    {
        let mut store = ctx.store.lock().unwrap();
        store.mark_settings(&ctx.shared.settings());
        let state = ctx.shared.with_runtime(|rt| rt.to_persisted());
        store.mark_state(&state);
        store.maybe_flush(true);
    }
    ctx.shared.send(OverlayCommand::Shutdown);
    ctx.shared.begin_shutdown();
    app.exit(0);
}

/// Write the runtime state immediately (snooze/wake and first-run marker are
/// rare, and losing them to a crash is worse than one small synchronous write).
pub fn persist_runtime(ctx: &AppCtx) {
    let mut store = ctx.store.lock().unwrap();
    let state = ctx.shared.with_runtime(|rt| rt.to_persisted());
    store.mark_state(&state);
    store.maybe_flush(true);
}

/// Set `next_plow_at` from the current interval.
pub fn schedule_next_plow(shared: &Shared) {
    let minutes = shared.settings().plow_interval_min as i64;
    let next = now_secs() + minutes * 60;
    shared.with_runtime(|rt| rt.next_plow_at = Some(next));
}

/// Called once per second from the Tauri event loop.
pub fn tick(app: &AppHandle, ctx: &AppCtx) {
    let now = now_secs();
    let mut changed = false;

    let mut due_plow = false;
    let mut wake = false;
    ctx.shared.with_runtime(|rt| {
        if let Some(until) = rt.snoozed_until {
            if now >= until {
                rt.snoozed_until = None;
                wake = true;
            }
        }
        if !ctx.shared.settings().enabled {
            return;
        }
        if let Some(at) = rt.next_plow_at {
            if now >= at && rt.snoozed_until.is_none() {
                due_plow = true;
                rt.next_plow_at = Some(now + ctx.shared.settings().plow_interval_min as i64 * 60);
                changed = true;
            }
        }
    });

    if wake {
        ctx.shared.send(OverlayCommand::Action(OverlayAction::Wake));
        show_panel(app);
        changed = true;
    }
    if due_plow {
        ctx.shared.send(OverlayCommand::Action(OverlayAction::Plow));
    }

    {
        let mut store = ctx.store.lock().unwrap();
        store.maybe_flush(false);
        if changed {
            let state = ctx.shared.with_runtime(|rt| rt.to_persisted());
            store.mark_state(&state);
        }
    }

    if changed {
        emit_state(app, &ctx.shared);
        super::tray::refresh(app, ctx);
    }
}

/// Interval list used by the panel (kept here so the command surface stays small).
pub fn plow_intervals() -> [u32; 7] {
    PLOW_INTERVALS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tomorrow_snooze_lands_on_next_morning() {
        let now = now_secs();
        let until = now - local_seconds_since_midnight() + 86_400 + 8 * 3600;
        let delta = until - now;
        // Always 8..32 hours ahead: 08:00 tomorrow, give or take one day of clock.
        assert!(delta >= 8 * 3600 - 1, "delta {delta}");
        assert!(delta <= 32 * 3600, "delta {delta}");
    }
}
