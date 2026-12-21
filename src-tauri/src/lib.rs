pub mod app;
pub mod overlay;
pub mod platform;

use std::time::Duration;

use tauri::Manager;

pub fn run() {
    platform::init_process_dpi();
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .try_init();

    let builder = tauri::Builder::default()
        // Must be registered before anything else.
        .plugin(tauri_plugin_single_instance::init(|app, _argv, _cwd| {
            app::commands::show_panel(app);
        }))
        .plugin(app::autostart::init())
        .invoke_handler(tauri::generate_handler![
            app::commands::get_state,
            app::commands::set_setting,
            app::commands::action,
            app::commands::get_stats,
            app::commands::hide_panel,
            app::commands::quit,
        ])
        .setup(|app| {
            let handle = app.handle().clone();

            // Persistence.
            let dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::path::PathBuf::from("."));
            log::info!("config dir: {}", dir.display());
            let store = app::Store::new(dir);
            let settings = store.load_settings();
            let persisted = store.load_state();
            let system_lang = app::Lang::system();

            // Shared state.
            let shared = app::Shared::new(settings);
            shared.set_app_handle(app.handle().clone());
            let now = app::commands::now_secs();
            shared.with_runtime(|rt| {
                rt.apply(&persisted, now);
                if rt.next_plow_at.is_none() {
                    rt.next_plow_at = Some(now + 60);
                }
            });
            let ctx = app::commands::AppCtx::new(shared.clone(), store, system_lang);
            app.manage(ctx);

            // Panel window behaviour: closing it destroys the Webview so a
            // tray-resident app does not keep a hidden page alive. The tray
            // rebuilds the panel from `tauri.conf.json` on demand.
            shared.with_runtime(|rt| rt.material = false);
            app::commands::init_panel(app.handle());

            // Tray.
            {
                let ctx = app.state::<app::commands::AppCtx>();
                if let Err(err) = app::tray::build(&handle, &ctx) {
                    log::warn!("tray unavailable: {err}");
                }
            }

            // Overlay thread.
            overlay::spawn(shared.clone());

            // One-second tick.
            {
                let tick_handle = handle.clone();
                std::thread::Builder::new()
                    .name("tick".into())
                    .spawn(move || loop {
                        std::thread::sleep(Duration::from_millis(1000));
                        let ctx = tick_handle.state::<app::commands::AppCtx>();
                        if ctx.quitting.load(std::sync::atomic::Ordering::Relaxed) {
                            break;
                        }
                        app::commands::tick(&tick_handle, &ctx);
                        app::commands::destroy_minimized_panel(&tick_handle);
                    })
                    .ok();
            }

            // Open the panel on every launch (it is a normal window now); the
            // tray can bring it back after it has been closed.
            shared.with_runtime(|rt| rt.first_run = false);
            {
                let ctx = app.state::<app::commands::AppCtx>();
                app::commands::persist_runtime(&ctx);
            }
            let first_handle = handle.clone();
            std::thread::spawn(move || {
                // Let the snow start falling first, then bring the panel up.
                std::thread::sleep(Duration::from_millis(2000));
                app::commands::show_panel(&first_handle);
            });
            Ok(())
        });

    builder
        .build(tauri::generate_context!())
        .expect("error while building chrisnow")
        .run(|app_handle, event| {
            // Destroying the panel Webview removes the last Tauri window, which
            // normally makes Tauri exit. A tray-resident app must keep running
            // (tray + snow overlay), so only the explicit quit path may exit.
            if let tauri::RunEvent::ExitRequested { api, .. } = event {
                let quitting = app_handle
                    .try_state::<app::commands::AppCtx>()
                    .map(|ctx| ctx.quitting.load(std::sync::atomic::Ordering::Relaxed))
                    .unwrap_or(false);
                if !quitting {
                    api.prevent_exit();
                }
            }
        });
}
