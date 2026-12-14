//! Tray icon and its menu. The menu is rebuilt whenever settings or runtime change,
//! mirroring the original's `updateTrayMenu`.

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem, Submenu};
use tauri::tray::{MouseButton, MouseButtonState, TrayIcon, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Manager, Wry};

use super::commands::{self, AppCtx};
use super::lang::Key;
use super::state::{OverlayAction, OverlayCommand};

const TRAY_ID: &str = "main";

/// The tray icon is created once; the menu is swapped afterwards.
pub fn build(app: &AppHandle, ctx: &AppCtx) -> tauri::Result<()> {
    let lang = ctx.lang();
    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .tooltip(lang.tr(Key::Tooltip))
        .show_menu_on_left_click(false)
        .on_menu_event(on_menu)
        .on_tray_icon_event(on_icon);

    if let Some(icon) = app.default_window_icon().cloned() {
        builder = builder.icon(icon);
    }
    if let Ok(menu) = build_menu(app, ctx) {
        builder = builder.menu(&menu);
    }
    builder.build(app)?;
    Ok(())
}

/// Rebuild the menu to match the current state.
pub fn refresh(app: &AppHandle, ctx: &AppCtx) {
    let Some(tray) = app.tray_by_id(TRAY_ID) else { return };
    match build_menu(app, ctx) {
        Ok(menu) => {
            if let Err(err) = tray.set_menu(Some(menu)) {
                log::warn!("failed to update tray menu: {err}");
            }
        }
        Err(err) => log::warn!("failed to build tray menu: {err}"),
    }
}

fn build_menu(app: &AppHandle, ctx: &AppCtx) -> tauri::Result<Menu<Wry>> {
    let lang = ctx.lang();
    let settings = ctx.shared.settings();
    let runtime = ctx.shared.runtime();
    let snoozed = runtime.snoozed_until.is_some();

    let open = MenuItem::with_id(app, "open", lang.tr(Key::Open), true, None::<&str>)?;
    let bury = MenuItem::with_id(app, "bury", lang.tr(Key::Bury), !snoozed, None::<&str>)?;
    let plow = MenuItem::with_id(app, "plow", lang.tr(Key::Plow), !snoozed, None::<&str>)?;
    let clear = MenuItem::with_id(app, "clear", lang.tr(Key::Clear), !snoozed, None::<&str>)?;

    let s15 = MenuItem::with_id(app, "snooze15", lang.tr(Key::Snooze15), true, None::<&str>)?;
    let s60 = MenuItem::with_id(app, "snooze60", lang.tr(Key::Snooze60), true, None::<&str>)?;
    let stom = MenuItem::with_id(
        app,
        "snooze_tomorrow",
        lang.tr(Key::SnoozeTomorrow),
        true,
        None::<&str>,
    )?;

    let snooze = Submenu::with_items(
        app,
        lang.tr(Key::Snooze),
        !snoozed,
        &[&s15, &s60, &stom],
    )?;
    let wake = MenuItem::with_id(app, "wake", lang.tr(Key::Wake), snoozed, None::<&str>)?;

    let enabled = CheckMenuItem::with_id(
        app,
        "enabled",
        lang.tr(Key::Enabled),
        true,
        settings.enabled,
        None::<&str>,
    )?;

    let status = match runtime.next_plow_at {
        Some(at) => {
            let minutes = ((at - commands::now_secs()).max(0) + 59) / 60;
            MenuItem::with_id(
                app,
                "status",
                lang.next_plow(minutes),
                false,
                None::<&str>,
            )?
        }
        None => MenuItem::with_id(app, "status", lang.tr(Key::Plow), false, None::<&str>)?,
    };

    let quit = MenuItem::with_id(app, "quit", lang.tr(Key::Quit), true, None::<&str>)?;

    let sep1 = PredefinedMenuItem::separator(app)?;
    let sep2 = PredefinedMenuItem::separator(app)?;
    let sep3 = PredefinedMenuItem::separator(app)?;

    Menu::with_items(
        app,
        &[
            &open,
            &sep1,
            &bury,
            &plow,
            &clear,
            &sep2,
            &snooze,
            &wake,
            &enabled,
            &status,
            &sep3,
            &quit,
        ],
    )
}

fn on_menu(app: &AppHandle, event: tauri::menu::MenuEvent) {
    let ctx = app.state::<AppCtx>();
    let shared = ctx.shared.clone();
    match event.id().as_ref() {
        "open" => commands::show_panel(app),
        "bury" => shared.send(OverlayCommand::Action(OverlayAction::Bury)),
        "plow" => {
            shared.send(OverlayCommand::Action(OverlayAction::Plow));
            commands::schedule_next_plow(&shared);
        }
        "clear" => shared.send(OverlayCommand::Action(OverlayAction::Clear)),
        "snooze15" | "snooze60" | "snooze_tomorrow" => {
            let now = commands::now_secs();
            let until = match event.id().as_ref() {
                "snooze60" => now + 3600,
                "snooze_tomorrow" => now + 24 * 3600,
                _ => now + 15 * 60,
            };
            shared.with_runtime(|rt| rt.snoozed_until = Some(until));
            shared.send(OverlayCommand::Action(OverlayAction::Snooze));
        }
        "wake" => {
            shared.with_runtime(|rt| rt.snoozed_until = None);
            shared.send(OverlayCommand::Action(OverlayAction::Wake));
            commands::show_panel(app);
        }
        "enabled" => {
            let enabled = !shared.settings().enabled;
            shared.with_settings(|s| s.enabled = enabled);
            shared
                .send(OverlayCommand::Action(OverlayAction::SetEnabled(enabled)));
            shared.send(OverlayCommand::Settings);
            let mut store = ctx.store.lock().unwrap();
            store.mark_settings(&shared.settings());
        }
        "quit" => {
            commands::shutdown(app, &ctx);
            return;
        }
        _ => {
            // Status line and separators do nothing.
            return;
        }
    }

    commands::persist_runtime(&ctx);
    commands::emit_state(app, &shared);
    refresh(app, &ctx);
}

fn on_icon(tray: &TrayIcon<Wry>, event: TrayIconEvent) {
    match event {
        TrayIconEvent::Click {
            button: MouseButton::Left,
            button_state: MouseButtonState::Up,
            rect,
            position,
            ..
        } => {
            let _ = (rect, position);
            commands::toggle_panel(tray.app_handle());
        }
        _ => {}
    }
}

