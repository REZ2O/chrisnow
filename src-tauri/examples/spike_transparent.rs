// M0 spike: transparent overlay window + the full render/particle pipeline,
// with no Tauri involved. Run with `cargo run --example spike_transparent`.
//
// It opens a click-through window over the primary monitor for a few seconds and
// reports flake/deposit counts, so shader or swapchain problems surface directly.

use std::sync::Arc;
use std::time::{Duration, Instant};

use chrisnow_lib::app::Settings;
use chrisnow_lib::overlay::renderer::{self, Gpu, View};
use chrisnow_lib::overlay::sim::env::ScreenEnv;
use chrisnow_lib::overlay::sim::World;
use chrisnow_lib::platform;
use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, ControlFlow, EventLoop};
use winit::platform::windows::{EventLoopBuilderExtWindows, WindowAttributesExtWindows};
use winit::window::{Window, WindowLevel};

struct Spike {
    seconds: f32,
    start: Option<Instant>,
    last: Instant,
    window: Option<Arc<Window>>,
    hwnd: isize,
    gpu: Option<Gpu>,
    view: Option<View>,
    world: Option<World>,
    settings: Settings,
    frames: u32,
    report_at: Instant,
    total_deposits: u32,
    /// `CHRISNOW_SHOT=<path.ppm>` grabs one offscreen frame before exiting.
    shot_path: Option<String>,
    /// `CHRISNOW_SHOT_AT=<secs>` delays that frame (default 3 s).
    shot_at: f32,
    /// `CHRISNOW_SWEEP=1` drives a synthetic cursor path, so the pointer
    /// interaction can be verified without a human hand.
    sweep: bool,
    /// `CHRISNOW_CURSOR=x,y` parks the synthetic cursor instead (DIP inside the
    /// monitor).
    fixed_cursor: Option<(i32, i32)>,
    /// `CHRISNOW_FAKE_WIN=x,y,w,h[;x,y,w,h...]` replaces the desktop window
    /// list with synthetic windows (first entry = front-most), so pile
    /// geometry and occlusion can be checked on any desktop.
    fake_win: Vec<(i32, i32, i32, i32)>,
    /// `CHRISNOW_FAKE_WIN_OFF=<secs>` hides that window again, to check that the
    /// roof stops catching snow once the window is gone.
    fake_win_off: Option<f32>,
    /// `CHRISNOW_FAKE_SNOW=<dip>` instantly fills the front window's drift, so
    /// the thick-snow shading can be inspected without waiting.
    fake_snow: Option<f32>,
    /// `CHRISNOW_PLOW=1` lets the sim send the plow, so its sprites can be
    /// checked in a screenshot.
    plow: bool,
    shot_taken: bool,
}

impl Spike {
    fn build(&mut self, event_loop: &ActiveEventLoop) {
        if self.world.is_some() {
            return;
        }
        let snapshot = platform::snapshot();
        let Some(mon) = snapshot.monitors.iter().find(|m| m.primary).or_else(|| snapshot.monitors.first()) else {
            println!("spike: no monitors");
            event_loop.exit();
            return;
        };

        let attrs = Window::default_attributes()
            .with_title("chrisnow spike")
            .with_decorations(false)
            .with_transparent(true)
            .with_window_level(WindowLevel::AlwaysOnTop)
            .with_skip_taskbar(true)
            .with_no_redirection_bitmap(true)
            .with_visible(false)
            .with_inner_size(winit::dpi::PhysicalSize::new(
                mon.rect.w.max(1) as u32,
                mon.rect.h.max(1) as u32,
            ))
            .with_position(winit::dpi::PhysicalPosition::new(mon.rect.x, mon.rect.y));

        let window = match event_loop.create_window(attrs) {
            Ok(w) => Arc::new(w),
            Err(err) => {
                println!("spike: window creation failed: {err}");
                event_loop.exit();
                return;
            }
        };
        let _ = window.set_cursor_hittest(false);
        let hwnd = platform::windows::hwnd_of(&window);
        platform::windows::tune_overlay_window(hwnd, false);
        window.set_visible(true);

        let instance = renderer::instance();
        let surface = match instance.create_surface(window.clone()) {
            Ok(s) => s,
            Err(err) => {
                println!("spike: surface failed: {err}");
                event_loop.exit();
                return;
            }
        };
        let gpu = match Gpu::new(&instance, &surface) {
            Ok(g) => g,
            Err(err) => {
                println!("spike: GPU init failed: {err}");
                event_loop.exit();
                return;
            }
        };
        println!("spike: {}", gpu.describe());
        let size = window.inner_size();
        let view = match View::new(&gpu, surface, size.width, size.height) {
            Ok(v) => v,
            Err(err) => {
                println!("spike: view failed: {err}");
                event_loop.exit();
                return;
            }
        };
        println!("spike: surface {}x{} format {:?}", size.width, size.height, gpu.format);

        let mut world = World::new(ScreenEnv::from_snapshot(mon, &snapshot, 0.0));
        world.clock.start();

        self.hwnd = hwnd;
        self.gpu = Some(gpu);
        self.view = Some(view);
        self.world = Some(world);
        self.window = Some(window);
        self.start = Some(Instant::now());
        self.last = Instant::now();
        self.report_at = Instant::now();
    }

    fn frame(&mut self, event_loop: &ActiveEventLoop) {
        let now = Instant::now();
        let dt = (now - self.last).as_secs_f32().clamp(0.0, 1.0 / 15.0);
        self.last = now;

        let Some(window) = self.window.clone() else { return };
        let mut snapshot = platform::snapshot();
        if self.sweep || self.fixed_cursor.is_some() {
            if let Some(mon) = snapshot.monitors.iter().find(|m| m.primary).or_else(|| snapshot.monitors.first()) {
                let t = self.start.map_or(0.0, |s| s.elapsed().as_secs_f32());
                let (cx, cy) = match self.fixed_cursor {
                    Some(p) => (p.0 as f32, p.1 as f32),
                    None => (
                        700.0 + 640.0 * (t * 1.4).cos(),
                        150.0 + 60.0 * (t * 2.1).sin(),
                    ),
                };
                snapshot.cursor = (mon.rect.x + cx as i32, mon.rect.y + cy as i32);
            }
        }
        if !self.fake_win.is_empty() {
            let t = self.start.map_or(0.0, |s| s.elapsed().as_secs_f32());
            let gone = self.fake_win_off.is_some_and(|off| t >= off);
            snapshot.windows.clear();
            if !gone {
                for (i, (x, y, w, h)) in self.fake_win.iter().enumerate() {
                    snapshot.windows.push(platform::WinEntry {
                        hwnd: 0x7fff_0001 + i as isize,
                        rect: platform::PhysRect { x: *x, y: *y, w: *w, h: *h },
                        z: i as u32,
                    });
                }
            }
        }
        let settings = self.settings.clone();
        let Some(gpu) = self.gpu.as_mut() else { return };
        let (Some(view), Some(world)) = (self.view.as_mut(), self.world.as_mut()) else {
            return;
        };
        if let Some(target) = self.fake_snow {
            // Mirrors the original's blizzard fill: small deposits scattered
            // along the ledge, so the drift grows the way it really does.
            use chrisnow_lib::overlay::sim::roof::Rng;
            let mut rng = Rng::new((self.frames.wrapping_mul(2654435761)) | 1);
            if let Some(id) = world.ledges.order.first().copied() {
                if let Some(roof) = world.ledges.roof_mut(id) {
                    if roof.peak < target {
                        let w = roof.w.max(1.0);
                        let m = dt * w * 0.75;
                        for _ in 0..3 {
                            roof.deposit(rng.unit() * w, m / 3.0, 10.0);
                        }
                        roof.accumulate_stats();
                    }
                }
            }
        }

        let deposits = view.take_deposits(&gpu.device);
        self.total_deposits += deposits.len() as u32;
        world.step(dt, &snapshot, &settings, true, self.plow, &deposits, now.elapsed().as_secs_f32());

        let size = window.inner_size();
        let dpr = platform::windows::window_scale(self.hwnd).max(0.5);
        view.resize(&gpu.device, size.width.max(1), size.height.max(1));
        let mul = world.clock.deposit_mul(&settings);
        match gpu.render(view, world, dpr, dt, mul) {
            Ok(()) => {}
            Err(err) => {
                println!("spike: render failed: {err}");
                event_loop.exit();
                return;
            }
        }

        if std::env::var_os("CHRISNOW_DEBUG").is_some() && self.report_at.elapsed() >= Duration::from_secs(1) {
            println!(
                "spike[gpu]: {}",
                view.particles.debug_report(&gpu.device, &gpu.queue, Some((1280.0, 200.0)))
            );
            println!(
                "spike[env]: {:.0}x{:.0} scale {:.3} dpr {:.3} cursor {:.1},{:.1} inside {} | clip {:?}",
                world.env.width,
                world.env.height,
                world.env.scale,
                dpr,
                world.cursor.x,
                world.cursor.y,
                world.cursor.inside,
                world.env.clip,
            );
            let plows: Vec<String> = world
                .plows
                .iter()
                .map(|p| format!("roof{} dir{:+.0} nx{:.0} {:?}", p.roof_id, p.dir, p.nx, p.state))
                .collect();
            if !plows.is_empty() {
                println!("spike[plow]: {}", plows.join(" "));
            }
            let wins: Vec<String> = world
                .ledges
                .windows
                .iter()
                .take(6)
                .map(|w| {
                    format!(
                        "#{} {}x{}@({:.0},{:.0}) z{}",
                        w.id, w.rect.w, w.rect.h, w.rect.x, w.rect.y, w.z
                    )
                })
                .collect();
            println!("spike[wins]: {}", if wins.is_empty() { "none".to_string() } else { wins.join(" ") });
        }

        if let Some(path) = self.shot_path.clone() {
            if !self.shot_taken && self.start.is_some_and(|s| s.elapsed().as_secs_f32() >= self.shot_at) {
                self.shot_taken = true;
                match gpu.render_offscreen(view, world, dpr, dt, mul) {
                    Ok((w, h, pixels)) => {
                        write_ppm(&path, w, h, &pixels);
                        println!("spike: shot {path} ({w}x{h})");
                    }
                    Err(err) => println!("spike: shot failed: {err}"),
                }
            }
        }

        self.frames += 1;
        if self.report_at.elapsed() >= Duration::from_secs(1) {
            let secs = self.report_at.elapsed().as_secs_f32();
            println!(
                "spike: {} fps, flakes {} (gpu {}), drifts {:.1} dip, ground {:.1} dip, plows {}, windows {}, deposits {}",
                (self.frames as f32 / secs) as u32,
                world.flake_estimate(),
                view.particles.alive(),
                world.max_depth(),
                world.ledges.ground.as_ref().map_or(0.0, |g| g.peak),
                world.plows.len(),
                world.ledges.windows.len(),
                self.total_deposits,
            );
            self.frames = 0;
            self.report_at = Instant::now();
        }

        if let Some(start) = self.start {
            if start.elapsed().as_secs_f32() >= self.seconds {
                println!("spike: done");
                event_loop.exit();
            }
        }
        event_loop.set_control_flow(ControlFlow::WaitUntil(
            Instant::now() + Duration::from_millis(16),
        ));
    }
}

impl ApplicationHandler for Spike {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        self.build(event_loop);
    }

    fn window_event(&mut self, _el: &ActiveEventLoop, _id: winit::window::WindowId, event: WindowEvent) {
        if matches!(event, WindowEvent::CloseRequested) {
            std::process::exit(0);
        }
    }

    fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
        self.frame(event_loop);
    }
}

fn main() {
    let _ = env_logger::Builder::from_env(env_logger::Env::default().default_filter_or("info"))
        .try_init();
    let seconds = std::env::var("CHRISNOW_SPIKE_SECS")
        .ok()
        .and_then(|v| v.parse().ok())
        .unwrap_or(6.0f32);
    platform::init_process_dpi();
    let mut builder = EventLoop::builder();
    builder.with_any_thread(true);
    let event_loop = match builder.build() {
        Ok(l) => l,
        Err(err) => {
            println!("spike: event loop failed: {err}");
            return;
        }
    };

    let mut spike = Spike {
        seconds,
        start: None,
        last: Instant::now(),
        window: None,
        hwnd: 0,
        gpu: None,
        view: None,
        world: None,
        settings: Settings::default(),
        frames: 0,
        report_at: Instant::now(),
        total_deposits: 0,
        shot_path: std::env::var("CHRISNOW_SHOT").ok(),
        shot_at: std::env::var("CHRISNOW_SHOT_AT")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(3.0f32),
        sweep: std::env::var_os("CHRISNOW_SWEEP").is_some(),
        fixed_cursor: std::env::var("CHRISNOW_CURSOR")
            .ok()
            .and_then(|v| {
                let (x, y) = v.split_once(',')?;
                Some((x.trim().parse().ok()?, y.trim().parse().ok()?))
            }),
        fake_win: std::env::var("CHRISNOW_FAKE_WIN")
            .ok()
            .map(|v| {
                v.split(';')
                    .filter_map(|part| {
                        let mut it = part.split(',').map(|p| p.trim().parse::<i32>().ok());
                        Some((it.next()??, it.next()??, it.next()??, it.next()??))
                    })
                    .collect::<Vec<_>>()
            })
            .unwrap_or_default(),
        plow: std::env::var_os("CHRISNOW_PLOW").is_some(),
        fake_snow: std::env::var("CHRISNOW_FAKE_SNOW")
            .ok()
            .and_then(|v| v.trim().parse().ok()),
        fake_win_off: std::env::var("CHRISNOW_FAKE_WIN_OFF")
            .ok()
            .and_then(|v| v.trim().parse().ok()),
        shot_taken: false,
    };
    if let Err(err) = event_loop.run_app(&mut spike) {
        println!("spike: loop error: {err}");
    }
}

/// Write a PPM (P6) composited over the desktop's dark blue, so the transparent
/// overlay is readable in any image viewer.
fn write_ppm(path: &str, width: u32, height: u32, bgra: &[u8]) {
    let mut out = Vec::with_capacity((width * height * 3) as usize + 32);
    out.extend_from_slice(format!("P6\n{width} {height}\n255\n").as_bytes());
    let (bg_r, bg_g, bg_b) = (13.0f32, 21.0f32, 38.0);
    for px in bgra.chunks_exact(4) {
        let a = px[3] as f32 / 255.0;
        let b = px[0] as f32;
        let g = px[1] as f32;
        let r = px[2] as f32;
        out.push((r + bg_r * (1.0 - a)).clamp(0.0, 255.0) as u8);
        out.push((g + bg_g * (1.0 - a)).clamp(0.0, 255.0) as u8);
        out.push((b + bg_b * (1.0 - a)).clamp(0.0, 255.0) as u8);
    }
    if let Err(err) = std::fs::write(path, out) {
        println!("spike: could not write {path}: {err}");
    }
}
