//! The overlay thread: a winit event loop owning one transparent window per monitor.

pub mod renderer;
pub mod sim;
pub mod window;

use std::sync::Arc;
use std::time::{Duration, Instant};

use crossbeam_channel::Receiver;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::platform::windows::EventLoopBuilderExtWindows;
use winit::window::Window;

use crate::app::state::{OverlayAction, OverlayCommand, OverlayEvent, Shared, Stats};
use crate::platform::Snapshot;

use renderer::{Gpu, View};
use sim::env::ScreenEnv;
use sim::World;

/// Start the overlay on its own thread. Returns immediately.
pub fn spawn(shared: Arc<Shared>) -> std::thread::JoinHandle<()> {
    std::thread::Builder::new()
        .name("overlay".into())
        .spawn(move || {
            let mut builder = EventLoop::<OverlayEvent>::with_user_event();
            builder.with_any_thread(true);
            let event_loop = match builder.build() {
                Ok(loop_) => loop_,
                Err(err) => {
                    shared.set_overlay_status(format!("failed: {err}"));
                    return;
                }
            };
            shared.set_proxy(event_loop.create_proxy());

            let mut app = Overlay::new(shared);
            if let Err(err) = event_loop.run_app(&mut app) {
                log::error!("overlay event loop stopped: {err}");
                app.shared.set_overlay_status("failed: event loop");
            }
        })
        .expect("failed to spawn overlay thread")
}

struct MonitorView {
    window: Arc<Window>,
    hwnd: isize,
    monitor_id: u64,
    world: World,
    view: View,
    /// Last bury level, so the environment can be rebuilt once per frame.
    bury_seen: f32,
}

struct Overlay {
    shared: Arc<Shared>,
    rx: Option<Receiver<OverlayCommand>>,
    instance: Option<wgpu::Instance>,
    gpu: Option<Gpu>,
    views: Vec<MonitorView>,
    active: bool,
    started: bool,
    rebuild: bool,
    plow_pending: bool,
    last: Instant,
    time: f32,
    frames: u32,
    stat_at: Instant,
    stat_fps: u32,
    stat_flakes: u32,
    stat_depth: f32,
    stat_plows: u32,
    stat_windows: u32,
    stat_cpu: f32,
    hidden: bool,
}

impl Overlay {
    fn new(shared: Arc<Shared>) -> Self {
        // Start in whatever state the saved settings describe: a paused or
        // snoozed app must not fall out of the sky on launch.
        let active = shared.settings().enabled
            && shared
                .runtime()
                .snoozed_until
                .is_none_or(|until| until <= crate::app::commands::now_secs());
        Self {
            rx: shared.take_receiver(),
            shared,
            instance: None,
            gpu: None,
            views: Vec::new(),
            active,
            started: false,
            rebuild: false,
            plow_pending: false,
            last: Instant::now(),
            time: 0.0,
            frames: 0,
            stat_at: Instant::now(),
            stat_fps: 0,
            stat_flakes: 0,
            stat_depth: 0.0,
            stat_plows: 0,
            stat_windows: 0,
            stat_cpu: 0.0,
            hidden: false,
        }
    }

    fn build(&mut self, event_loop: &ActiveEventLoop) {
        if self.started {
            return;
        }
        let snapshot = crate::platform::snapshot();
        if snapshot.monitors.is_empty() {
            self.shared.set_overlay_status("failed: no monitors");
            return;
        }
        let instance = renderer::instance();
        let Some(window) = window::create(event_loop, &snapshot.monitors[0], "chrisnow") else {
            self.shared.set_overlay_status("failed: window");
            return;
        };
        let surface = match instance.create_surface(window.clone()) {
            Ok(s) => s,
            Err(err) => {
                self.shared.set_overlay_status(format!("failed: surface {err}"));
                return;
            }
        };
        let gpu = match Gpu::new(&instance, &surface) {
            Ok(g) => g,
            Err(err) => {
                self.shared.set_overlay_status(format!("failed: {err}"));
                return;
            }
        };
        let size = window.inner_size();
        let view = match View::new(&gpu, surface, size.width, size.height) {
            Ok(v) => v,
            Err(err) => {
                self.shared.set_overlay_status(format!("failed: {err}"));
                return;
            }
        };

        self.shared
            .set_overlay_status(format!("running ({})", gpu.describe()));
        self.instance = Some(instance);
        self.gpu = Some(gpu);
        self.views.clear();
        let mon = snapshot.monitors[0].clone();
        let hwnd = crate::platform::windows::hwnd_of(&window);
        let world = World::new(ScreenEnv::from_snapshot(&mon, &snapshot, 0.0));
        self.views.push(MonitorView {
            window,
            hwnd,
            monitor_id: mon.id,
            world,
            view,
            bury_seen: 0.0,
        });
        self.sync_views(event_loop, &snapshot);
        self.started = true;
        self.last = Instant::now();
        self.stat_at = Instant::now();
    }

    /// Add windows for new monitors and drop windows for monitors that went away.
    fn sync_views(&mut self, event_loop: &ActiveEventLoop, snapshot: &Snapshot) {
        let (Some(instance), Some(gpu)) = (self.instance.as_ref(), self.gpu.as_ref()) else {
            return;
        };
        // Remove.
        self.views.retain(|m| {
            let alive = snapshot.monitors.iter().any(|x| x.id == m.monitor_id);
            if !alive {
                log::info!("monitor {} went away; dropping overlay window", m.monitor_id);
            }
            alive
        });
        // Add.
        for mon in &snapshot.monitors {
            if self.views.iter().any(|m| m.monitor_id == mon.id) {
                continue;
            }
            let Some(window) = window::create(event_loop, mon, "chrisnow") else {
                continue;
            };
            let size = window.inner_size();
            match gpu.create_view(instance, window.clone(), size.width, size.height) {
                Ok(view) => {
                    let hwnd = crate::platform::windows::hwnd_of(&window);
                    let world = World::new(ScreenEnv::from_snapshot(mon, snapshot, 0.0));
                    self.views.push(MonitorView {
                        window,
                        hwnd,
                        monitor_id: mon.id,
                        world,
                        view,
                        bury_seen: 0.0,
                    });
                }
                Err(err) => log::error!("failed to attach surface: {err}"),
            }
        }
        if self.hidden {
            for m in &self.views {
                m.window.set_visible(false);
            }
        }
    }

    fn drain_commands(&mut self, event_loop: &ActiveEventLoop) {
        let Some(rx) = self.rx.clone() else { return };
        loop {
            let Some(cmd) = self.shared.try_recv(&rx) else { break };
            match cmd {
                OverlayCommand::Action(action) => match action {
                    OverlayAction::Bury => {
                        for m in &mut self.views {
                            m.world.clock.trigger_bury();
                        }
                        self.set_active(true);
                    }
                    OverlayAction::Clear => {
                        for m in &mut self.views {
                            m.world.clock.trigger_clear();
                        }
                    }
                    OverlayAction::Plow => self.plow_pending = true,
                    OverlayAction::Snooze => self.set_active(false),
                    OverlayAction::Wake => {
                        for m in &mut self.views {
                            m.world.clock.wake();
                        }
                        self.set_active(true);
                    }
                    OverlayAction::SetEnabled(on) => self.set_active(on),
                },
                OverlayCommand::Settings => {
                    // Settings can change the enabled flag from the panel or the
                    // tray; mirror it here so the overlay never drifts out of sync.
                    let snoozed = self
                        .shared
                        .runtime()
                        .snoozed_until
                        .is_some_and(|until| until > crate::app::commands::now_secs());
                    let on = self.shared.settings().enabled && !snoozed;
                    if on != self.active {
                        self.set_active(on);
                    }
                }
                OverlayCommand::Rebuild => {
                    self.rebuild = true;
                    // Windows are recreated on the next frame, keeping the loops intact.
                    let _ = event_loop;
                }
                OverlayCommand::Shutdown => {
                    self.shared.begin_shutdown();
                    event_loop.exit();
                    return;
                }
            }
        }
    }

    fn set_active(&mut self, on: bool) {
        self.active = on;
        if on {
            self.hidden = false;
            for m in &self.views {
                m.window.set_visible(true);
            }
        }
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().clamp(0.0, 1.0 / 15.0);
        self.last = now;
        self.time += dt;

        if self.rebuild {
            self.rebuild = false;
            self.started = false;
            self.views.clear();
            self.build(event_loop);
            return;
        }
        if !self.started {
            event_loop.set_control_flow(ControlFlow::WaitUntil(now + Duration::from_millis(250)));
            return;
        }

        let snapshot = crate::platform::snapshot();
        let settings = self.shared.settings();

        // Remove/add windows to follow the current monitor topology.
        if snapshot.monitors.len() != self.views.len()
            || !snapshot
                .monitors
                .iter()
                .all(|m| self.views.iter().any(|v| v.monitor_id == m.id))
        {
            self.sync_views(event_loop, &snapshot);
        }

        let cpu_start = Instant::now();
        let mut live = 0u32;
        let mut depth = 0.0f32;
        let mut plows = 0u32;
        let mut windows = 0u32;

        let Some(gpu) = self.gpu.as_mut() else { return };
        for m in &mut self.views {
            let Some(mon) = snapshot.monitors.iter().find(|x| x.id == m.monitor_id) else {
                continue;
            };
            // Recompute the environment only when bury/limits change meaningfully.
            let bury = m.world.clock.bury_level;
            if (bury - m.bury_seen).abs() > 0.004 {
                m.world
                    .rebuild_env(ScreenEnv::from_snapshot(mon, &snapshot, bury));
                m.bury_seen = bury;
            }

            let bury_was = m.world.clock.bury;
            let deposits = m.view.take_deposits(&gpu.device);
            m.world.step(
                dt,
                &snapshot,
                &settings,
                self.active,
                self.plow_pending,
                &deposits,
                self.time,
            );
            if bury_was > 0.0 && m.world.clock.bury <= 0.0 {
                self.plow_pending = true;
            }

            let size = m.window.inner_size();
            let dpr = crate::platform::windows::window_scale(m.hwnd).max(0.5);
            m.view.resize(&gpu.device, size.width.max(1), size.height.max(1));
            let deposit_mul = m.world.clock.deposit_mul(&settings);
            if let Err(err) = gpu.render(&mut m.view, &m.world, dpr, dt, deposit_mul) {
                log::warn!("render failed: {err}");
                if err.contains("lost") || err.contains("Lost") {
                    self.rebuild = true;
                }
            }
            live += m.view.particles.alive();
            depth = depth.max(m.world.max_depth());
            plows += m.world.plows.len() as u32;
            windows += m.world.ledges.windows.len() as u32;
        }
        self.plow_pending = false;
        self.stat_cpu = cpu_start.elapsed().as_secs_f32() * 1000.0;

        // Fade the windows out once everything has melted.
        if !self.active && !self.hidden {
            let melted = self
                .views
                .iter()
                .all(|m| !m.world.anything_visible() && m.world.ledges.max_depth() < 0.02)
                && live == 0;
            if melted {
                for m in &self.views {
                    m.window.set_visible(false);
                }
                self.hidden = true;
            }
        }

        // Stats once per second.
        self.frames += 1;
        self.stat_flakes = live;
        self.stat_depth = depth;
        self.stat_plows = plows;
        self.stat_windows = windows;
        if self.stat_at.elapsed() >= Duration::from_secs(1) {
            let secs = self.stat_at.elapsed().as_secs_f32().max(0.001);
            self.stat_fps = self.frames;
            let stats = Stats {
                fps: self.frames as f32 / secs,
                flakes: live,
                max_depth: depth,
                plows,
                windows,
                cpu_ms: self.stat_cpu,
                gpu_ms: 0.0,
            };
            self.shared.set_stats(stats);
            self.frames = 0;
            self.stat_at = Instant::now();
        }

        // Sleep only when there is genuinely nothing left: paused snow still has
        // to keep falling at full frame rate until the last flake lands.
        let idle = live == 0
            && self
                .views
                .iter()
                .all(|m| !m.world.anything_visible() && m.world.ledges.max_depth() < 0.005);
        let interval = if idle {
            Duration::from_millis(250)
        } else {
            let cap = settings.quality.frame_cap().unwrap_or(120).max(30);
            Duration::from_secs_f32(1.0 / cap as f32)
        };
        event_loop.set_control_flow(ControlFlow::WaitUntil(Instant::now() + interval));
    }
}

impl ApplicationHandler<OverlayEvent> for Overlay {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.build(event_loop);
    }

    fn user_event(&mut self, _event_loop: &ActiveEventLoop, event: OverlayEvent) {
        if event == OverlayEvent::Shutdown {
            self.shared.begin_shutdown();
        }
    }

    fn window_event(&mut self, _event_loop: &ActiveEventLoop, _id: winit::window::WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            // Overlay windows are never closed by the user; ignore.
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.drain_commands(event_loop);
        self.frame(event_loop);
    }

    fn exiting(&mut self, _event_loop: &ActiveEventLoop) {
        self.shared.begin_shutdown();
    }
}

#[cfg(test)]
mod tests {
    use crate::app::settings::Settings;
    use crate::app::state::Shared;

    use super::Overlay;

    #[test]
    fn a_disabled_setting_means_no_snow_at_launch() {
        let shared = Shared::new(Settings {
            enabled: false,
            ..Settings::default()
        });
        let overlay = Overlay::new(shared);
        assert!(!overlay.active, "the overlay must start paused when snow is off");
    }

    #[test]
    fn a_snooze_that_is_still_running_means_no_snow_at_launch() {
        let shared = Shared::new(Settings::default());
        let until = crate::app::commands::now_secs() + 600;
        shared.with_runtime(|rt| rt.snoozed_until = Some(until));
        let overlay = Overlay::new(shared);
        assert!(!overlay.active, "a live snooze must keep the overlay idle");
    }
}
