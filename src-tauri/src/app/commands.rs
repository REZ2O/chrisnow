//! Tauri commands, panel placement and the one-second background tick.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, Manager, State, WebviewWindow, WebviewWindowBuilder, WindowEvent};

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
    /// Guards against two tray/single-instance events rebuilding the same
    /// window before the first builder has finished.
    pub panel_building: Arc<AtomicBool>,
}

impl AppCtx {
    pub fn new(shared: Arc<Shared>, store: Store, system_lang: Lang) -> Self {
        Self {
            shared,
            store: Mutex::new(store),
            system_lang,
            quitting: AtomicBool::new(false),
            panel_building: Arc::new(AtomicBool::new(false)),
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

fn panel(app: &AppHandle) -> Option<WebviewWindow> {
    app.get_webview_window("main")
}

/// Rebind close-to-tray behavior to a panel window instance.
fn bind_panel_events(app: &AppHandle, win: &WebviewWindow) {
    let app = app.clone();
    win.on_window_event(move |event| {
        if let WindowEvent::CloseRequested { api, .. } = event {
            api.prevent_close();
            hide_panel_window(&app);
        }
    });
}

/// Bind events for the window created from `tauri.conf.json` at startup.
pub fn init_panel(app: &AppHandle) {
    if let Some(win) = panel(app) {
        bind_panel_events(app, &win);
    }
}

/// Rebuild the panel from its static config. This must run off the UI/event
/// thread: WebView2 deadlocks when a window is created from a sync handler.
fn build_panel_window(app: &AppHandle) -> Result<WebviewWindow, String> {
    let config = app
        .config()
        .app
        .windows
        .iter()
        .find(|w| w.label == "main")
        .cloned()
        .ok_or_else(|| "main window config not found".to_string())?;

    let win = WebviewWindowBuilder::from_config(app, &config)
        .map_err(|err| err.to_string())?
        .build()
        .map_err(|err| err.to_string())?;
    bind_panel_events(app, &win);
    Ok(win)
}

fn spawn_panel_build(app: &AppHandle, building: Option<Arc<AtomicBool>>) {
    let handle = app.clone();
    let thread_building = building.clone();
    let spawned = std::thread::Builder::new()
        .name("panel-build".into())
        .spawn(move || {
            let result = build_panel_window(&handle);
            if let Some(flag) = thread_building {
                flag.store(false, Ordering::Release);
            }
            match result {
                Ok(_) => show_panel(&handle),
                Err(err) => log::warn!("failed to rebuild panel window: {err}"),
            }
        });
    if let Err(err) = spawned {
        if let Some(flag) = building {
            flag.store(false, Ordering::Release);
        }
        log::warn!("failed to spawn panel builder: {err}");
    }
}

pub fn show_panel(app: &AppHandle) {
    let Some(win) = panel(app) else {
        let building = app
            .try_state::<AppCtx>()
            .map(|ctx| ctx.panel_building.clone());
        if let Some(flag) = &building {
            if flag
                .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                .is_err()
            {
                return;
            }
        }
        spawn_panel_build(app, building);
        return;
    };

    let _ = win.unminimize();
    let _ = win.show();
    let _ = win.set_focus();
    // The panel may have been destroyed while settings or the snooze timer
    // moved on, so hand it the current state instead of letting it guess.
    if let Some(ctx) = app.try_state::<AppCtx>() {
        emit_state(app, &ctx.shared);
    }
}

pub fn hide_panel_window(app: &AppHandle) {
    let Some(win) = panel(app) else { return };
    if let Some(ctx) = app.try_state::<AppCtx>() {
        persist_runtime(&ctx);
    }
    let _ = win.destroy();
}

/// Native minimise should also release the panel Webview: a tray-resident app
/// has no reason to keep a hidden page rendered. The one-second tick is close
/// enough for this transition.
pub fn destroy_minimized_panel(app: &AppHandle) {
    if let Some(win) = panel(app) {
        if win.is_minimized().unwrap_or(false) {
            hide_panel_window(app);
        }
    }
}

pub fn toggle_panel(app: &AppHandle) {
    let Some(win) = panel(app) else {
        show_panel(app);
        return;
    };
    let visible = win.is_visible().unwrap_or(false);
    let minimized = win.is_minimized().unwrap_or(false);
    // Tray click: bring the window back unless it is already in front.
    if visible && !minimized && win.is_focused().unwrap_or(false) {
        hide_panel_window(app);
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
