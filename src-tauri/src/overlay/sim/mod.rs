//! One simulation world per monitor: ledges, clock, cursor, plows and the frame's
//! spawn requests.

pub mod clock;
pub mod env;
pub mod ledges;
pub mod plow;
pub mod roof;
pub mod spawn;

use crate::app::settings::Settings;
use crate::platform::Snapshot;

use clock::Clock;
use env::ScreenEnv;
use ledges::{DipWin, Ledges};
use plow::Plow;
use roof::{Rng, RoofKind};
use spawn::{Region, SpawnRequest, SpriteDraw, KIND_CLUMP, KIND_FAR, KIND_MID, KIND_NEAR, KIND_POWDER};

/// A deposit event coming back from the GPU.
#[derive(Clone, Copy, Debug, Default)]
pub struct Deposit {
    pub roof_id: u32,
    pub lx: f32,
    pub mass: f32,
    pub size: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Cursor {
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub inside: bool,
}

pub struct World {
    pub env: ScreenEnv,
    pub ledges: Ledges,
    pub clock: Clock,
    pub cursor: Cursor,
    pub plows: Vec<Plow>,
    /// Spawn requests produced this frame (CPU → GPU).
    pub spawns: Vec<SpawnRequest>,
    /// CPU-built sprite batch (plow sprites).
    pub sprites: Vec<SpriteDraw>,
    pub time: f32,
    /// Emission targets for the three snow layers (index 0 far, 1 mid, 2 near).
    pub targets: [f32; 3],
    /// Emission x origins / extents for the three layers.
    pub emit_x0: [f32; 3],
    pub emit_extent: [f32; 3],
    /// Frost amount (0..1).
    pub frost: f32,
}

impl World {
    pub fn new(env: ScreenEnv) -> Self {
        Self {
            env,
            ledges: Ledges::new(),
            clock: Clock::default(),
            cursor: Cursor::default(),
            plows: Vec::new(),
            spawns: Vec::with_capacity(256),
            sprites: Vec::with_capacity(64),
            time: 0.0,
            targets: [0.0; 3],
            emit_x0: [0.0; 3],
            emit_extent: [0.0; 3],
            frost: 0.0,
        }
    }

    pub fn rebuild_env(&mut self, env: ScreenEnv) {
        self.env = env;
    }

    /// Run one simulation step. `deposits` are last frame's GPU deposits.
    #[allow(clippy::too_many_arguments)]
    pub fn step(
        &mut self,
        dt: f32,
        snapshot: &Snapshot,
        settings: &Settings,
        active: bool,
        apply_plow: bool,
        deposits: &[Deposit],
        now: f32,
    ) {
        self.spawns.clear();
        self.sprites.clear();
        self.time = self.clock.t;

        // 1) Environment + ledges for this monitor.
        let windows = self.dip_windows(snapshot);
        self.ledges.sync(&windows, dt, &self.env, now);

        // 2) Clock.
        self.clock.step(dt, settings, snapshot.idle_seconds, active);
        self.clock.step_frost(dt, settings);
        self.frost = self.clock.frost;

        // 3) Deposits from the previous frame, then relaxation.
        for d in deposits {
            if d.mass <= 0.0 {
                continue;
            }
            if let Some(roof) = self.ledges.roof_mut(d.roof_id) {
                roof.deposit(d.lx, d.mass, d.size.max(3.0));
            }
        }
        let spills = self.ledges.relax_all(dt);
        for (roof_id, lx, mass) in spills {
            if let Some(roof) = self.ledges.roof(roof_id) {
                let x = roof.x + lx;
                let y = roof.y + roof.drop_at(lx) - 1.0;
                if !self.ledges.occluded(x, y, roof.z) {
                    let mut req = SpawnRequest::new(KIND_CLUMP, x, y, 0.0, -20.0, 4.0, 1);
                    req.mass = mass.max(2.0);
                    req.z = roof.depth;
                    req.jitter = 3.0;
                    self.spawns.push(req);
                }
            }
        }

        // 4) Window shake and cursor sweeping.
        self.update_cursor(dt, snapshot);
        if settings.shake_to_shed {
            self.shake(dt);
        }
        if settings.cursor_interaction {
            self.cursor_sweep();
        }

        // 5) Plows.
        if apply_plow {
            self.spawn_plows(settings);
        }
        self.update_plows(dt);

        // 6) Melt-out when clearing or paused.
        if !active || self.clock.clearing() {
            let f = 1.0 - (-3.4 * dt).exp();
            let factor = (1.0 - f).clamp(0.0, 1.0);
            if self.ledges.max_depth() > 0.02 || self.clock.clearing() {
                self.ledges.melt_all(factor);
            }
        }

        // 7) Emission budget for the GPU.
        self.update_targets(settings);
    }

    fn dip_windows(&self, snapshot: &Snapshot) -> Vec<DipWin> {
        snapshot
            .windows
            .iter()
            .filter_map(|w| {
                let intersect = w.rect.intersect(&self.env.monitor)?;
                let rect = self.env.rect_to_dip(&intersect);
                let id = ((w.hwnd as u64) & 0xFFFF_FFFF) as u32;
                Some(DipWin {
                    id: id.max(1),
                    rect,
                    z: w.z,
                })
            })
            .collect()
    }

    fn update_cursor(&mut self, dt: f32, snapshot: &Snapshot) {
        let (cx, cy) = (snapshot.cursor.0 as f32, snapshot.cursor.1 as f32);
        let (dx, dy) = self.env.to_dip(cx, cy);
        // The original keeps the pointer "live" a little way off-screen.
        let inside = dx > -150.0
            && dy > -150.0
            && dx < self.env.width + 150.0
            && dy < self.env.height + 150.0;
        let dt = dt.max(1e-3);
        let vx = (dx - self.cursor.x) / dt;
        let vy = (dy - self.cursor.y) / dt;
        let k = 1.0 - (-dt / 0.04).exp();
        self.cursor.vx += (vx - self.cursor.vx) * k;
        self.cursor.vy += (vy - self.cursor.vy) * k;
        self.cursor.x = dx;
        self.cursor.y = dy;
        self.cursor.inside = inside;
    }

    /// Windows dragged or flung quickly shed their snow.
    ///
    /// Port of the original: snow lags behind the window, so the difference
    /// between window velocity and snow velocity is what flings it off.
    fn shake(&mut self, dt: f32) {
        let ids: Vec<u32> = self.ledges.order.clone();
        for id in ids {
            let Some(roof) = self.ledges.roofs.get(&id) else { continue };
            if roof.peak <= 0.4 {
                continue;
            }
            let sx = roof.vx - roof.svx;
            let sy = (roof.vy - roof.svy).max(0.0);
            let slip = (sx * sx + sy * sy).sqrt();
            if slip < 420.0 {
                continue;
            }
            let frac = (0.65f32).min((slip - 420.0) / 2000.0) * (1.0f32).min(dt * 9.0);
            let w = roof.w;
            let snow = (roof.svx, roof.svy);
            let mut rng = Rng::new(((self.time * 977.0) as u32) ^ id);
            let mut events = Vec::new();
            {
                let roof = self.ledges.roofs.get_mut(&id).unwrap();
                let mut lx = 0.0;
                while lx < w {
                    let removed = roof.scoop(lx, lx + 8.0, frac);
                    if removed > 0.35 {
                        let mid = (lx + 4.0).min(w);
                        events.push((roof.x + mid, roof.surface_y(mid) - 1.0, removed));
                    }
                    lx += 8.0;
                }
                roof.accumulate_stats();
            }
            for (x, y, mass) in events {
                let vx = snow.0 * 0.95 + rng.range(-40.0, 40.0);
                let vy = snow.1 * 0.95 + rng.range(-90.0, 10.0);
                self.push_clump(x, y, vx, vy, mass);
            }
        }
    }

    /// Brushing the cursor across a drift knocks snow off it.
    ///
    /// Port of the original: a swipe faster than 380 DIP/s scoops the first
    /// ledge under the pointer, 16 DIP wide, and throws a clump plus powder.
    fn cursor_sweep(&mut self) {
        let sp = (self.cursor.vx.powi(2) + self.cursor.vy.powi(2)).sqrt();
        if sp <= 380.0 || !self.cursor.inside {
            return;
        }
        let frac = (0.85f32).min((sp - 380.0) / 1400.0);
        let cx = self.cursor.x;
        let cy = self.cursor.y;

        let mut ids = self.ledges.order.clone();
        if self.ledges.ground.is_some() {
            ids.push(0);
        }

        for id in ids {
            let Some(roof) = self.ledges.roof(id) else { continue };
            if roof.peak <= 0.3 {
                continue;
            }
            let lx = cx - roof.x;
            if lx < 0.0 || lx > roof.w {
                continue;
            }
            let surface = roof.surface_y(lx);
            let base = roof.y + roof.drop_at(lx);
            if cy < surface - 6.0 || cy > base + 3.0 {
                continue;
            }
            if roof.kind == RoofKind::Window && self.ledges.occluded(cx, cy, roof.z) {
                continue;
            }
            let removed = {
                let roof = self.ledges.roof_mut(id).unwrap();
                let removed = roof.scoop(lx - 8.0, lx + 8.0, frac);
                roof.accumulate_stats();
                removed
            };
            if removed > 0.3 {
                self.push_clump(
                    cx,
                    surface - 2.0,
                    self.cursor.vx * 0.55,
                    self.cursor.vy * 0.4 - 140.0,
                    removed,
                );
                let mut powder =
                    SpawnRequest::new(KIND_POWDER, cx, surface - 2.0, self.cursor.vx * 0.3, -60.0, 2.0, 4);
                powder.jitter = 0.0;
                self.spawns.push(powder);
            }
            break;
        }
    }

    /// Split a shed mass into falling clumps, the way the original's
    /// `clump()` does (chunks of 10..36 DIP², capped at six per event).
    fn push_clump(&mut self, x: f32, y: f32, vx: f32, vy: f32, mass: f32) {
        if mass <= 0.4 {
            return;
        }
        let n = ((mass / 20.0).ceil() as u32).clamp(1, 6);
        let each = mass / n as f32;
        let mut req = SpawnRequest::new(KIND_CLUMP, x, y, vx, vy, 3.2, n);
        req.mass = each;
        req.z = 0.0;
        req.jitter = 4.0;
        self.spawns.push(req);
    }

    /// Pick ledges worth clearing and send the plows in.
    fn spawn_plows(&mut self, settings: &Settings) {
        if std::env::var_os("CHRISNOW_NO_PLOW").is_some() {
            return;
        }
        let mut candidates: Vec<(u32, f32, f32, f32)> = Vec::new(); // id, peak, mass, z
        for id in self.ledges.order.clone() {
            let Some(roof) = self.ledges.roofs.get(&id) else { continue };
            if self.plows.iter().any(|p| p.roof_id == id) {
                continue;
            }
            if roof.max_h < 2.5 || roof.w <= 150.0 || roof.mass <= 60.0 || roof.peak < 1.0 {
                continue;
            }
            if self.ledges.visible_fraction(roof) <= 0.25 {
                continue;
            }
            candidates.push((id, roof.peak, roof.mass, roof.z.max(0) as f32));
        }
        candidates.sort_by(|a, b| a.3.partial_cmp(&b.3).unwrap_or(std::cmp::Ordering::Equal));
        candidates.truncate(8);
        let mut delay = 0.15;
        for (id, peak, _mass, _z) in candidates {
            let scale = (peak / 13.0).clamp(0.82, 1.3);
            let vmax = 120.0 + 45.0 * scale;
            let dir = self.pick_dir(id);
            let seed = (id as f32) * 0.37 + 1.0;
            let mut plow = Plow::new(id, dir, scale, vmax, delay, seed);
            if let Some(roof) = self.ledges.roofs.get(&id) {
                plow.nx = if dir > 0.0 { -plow::LEN * scale } else { roof.w + plow::LEN * scale };
            }
            self.plows.push(plow);
            delay += 0.35 + (id % 7) as f32 * 0.05;
        }
        // Ground plow.
        if let Some(g) = self.ledges.ground.as_ref() {
            if g.mass > 400.0 && !self.plows.iter().any(|p| p.roof_id == 0) {
                let scale = (g.peak / 17.0).clamp(1.3, 3.4);
                let vmax = 170.0 + 45.0 * scale;
                let mut plow = Plow::new(0, 1.0, scale, vmax, 0.15, 3.0);
                plow.nx = -plow::LEN * scale;
                self.plows.push(plow);
            }
        }
        let _ = settings;
    }

    /// Avoid pushing snow onto a ledge below; prefer the direction with more room.
    fn pick_dir(&self, id: u32) -> f32 {
        let Some(roof) = self.ledges.roofs.get(&id) else {
            return 1.0;
        };
        let mut left_blocked = false;
        for other in self.ledges.roofs.values() {
            if other.id == id {
                continue;
            }
            if (other.y - (roof.y - 20.0)).abs() < 40.0 && other.x < roof.x {
                left_blocked = true;
            }
        }
        if left_blocked {
            1.0
        } else {
            -1.0
        }
    }

    fn update_plows(&mut self, dt: f32) {
        let mut i = 0;
        while i < self.plows.len() {
            let id = self.plows[i].roof_id;
            let mut spawns = std::mem::take(&mut self.spawns);
            let finished = {
                let time = self.clock.t;
                match self.ledges.roof_mut(id) {
                    Some(roof) => {
                        let plow = &mut self.plows[i];
                        plow.update(roof, dt, &mut spawns, time);
                        // Draw into the CPU sprite batch.
                        let mut draws = Vec::new();
                        plow.draw(roof, &mut draws, time);
                        self.sprites.extend(draws);
                        plow.finished()
                    }
                    None => {
                        self.plows[i].abort = true;
                        true
                    }
                }
            };
            self.spawns = spawns;
            if finished {
                if let Some(roof) = self.ledges.roof_mut(id) {
                    roof.plow_range = None;
                }
                self.plows.remove(i);
            } else {
                i += 1;
            }
        }
    }

    fn update_targets(&mut self, settings: &Settings) {
        let i = self.clock.intensity;
        let af = (self.env.width * self.env.height) / (1512.0 * 982.0);
        let far = if settings.background_snow && settings.quality.far_layer() {
            620.0 * i * af
        } else {
            0.0
        };
        let mid = 520.0 * i * af;
        let near = if i > 1.0 { (10.0 * (i - 1.0) * af).min(30.0) } else { 0.0 };
        self.targets = [far, mid, near];

        let speeds = [37.0f32, 75.0, 205.0];
        let layers = [0.45f32, 1.0, 1.7];
        for l in 0..3 {
            let life = (self.env.height + 60.0) / speeds[l];
            let drift = (self.clock.wind * (self.env.height / speeds[l]) * layers[l])
                .clamp(-1.5 * self.env.width, 1.5 * self.env.width);
            let x0 = (0.0f32).min(-drift) - 60.0;
            let x1 = self.env.width.max(self.env.width - drift) + 60.0;
            self.emit_x0[l] = x0;
            self.emit_extent[l] = x1 - x0;
            let _ = life;
        }
    }

    pub fn anything_visible(&self) -> bool {
        if self.clock.intensity > 0.005 || self.frost > 0.01 {
            return true;
        }
        if !self.plows.is_empty() {
            return true;
        }
        for id in &self.ledges.order {
            if let Some(roof) = self.ledges.roofs.get(id) {
                if roof.mass > 0.02 {
                    return true;
                }
            }
        }
        if let Some(g) = self.ledges.ground.as_ref() {
            if g.mass > 0.02 {
                return true;
            }
        }
        false
    }

    pub fn max_depth(&self) -> f32 {
        self.ledges.max_depth()
    }

    pub fn flake_estimate(&self) -> u32 {
        (self.targets[0] + self.targets[1] + self.targets[2]) as u32
    }

    /// Ground roof height for stats/debug.
    pub fn ground_kind(&self) -> RoofKind {
        RoofKind::Ground
    }

    pub fn region_for_kind(kind: u32) -> Region {
        match kind {
            KIND_FAR => Region::Flake,
            KIND_MID => Region::Flake,
            KIND_NEAR => Region::Bokeh,
            _ => Region::Clump0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::platform::{DipRect, PhysRect, Snapshot};

    fn flat_env() -> ScreenEnv {
        ScreenEnv {
            monitor: PhysRect {
                x: 0,
                y: 0,
                w: 800,
                h: 600,
            },
            scale: 1.0,
            width: 800.0,
            height: 600.0,
            work_top: 0.0,
            work_bottom: 560.0,
            clip: Some(DipRect {
                x: 0.0,
                y: 0.0,
                w: 800.0,
                h: 560.0,
            }),
            fullscreen: false,
            ground_y: 560.0,
            max_window_snow: 24.0,
            max_ground_snow: 40.0,
        }
    }

    #[test]
    fn cursor_brushing_the_ground_sheds_snow() {
        let mut world = World::new(flat_env());
        let settings = Settings::default();
        let mut snap = Snapshot::default();

        // First step creates the ground height field.
        snap.cursor = (100, 500);
        world.step(1.0 / 60.0, &snap, &settings, true, false, &[], 0.0);

        let surface = {
            let ground = world.ledges.ground.as_mut().expect("ground");
            ground.deposit(300.0, 900.0, 8.0);
            ground.accumulate_stats();
            ground.surface_y(300.0)
        };
        assert!(world.ledges.ground.as_ref().unwrap().peak > 0.3);

        // Swipe across the drift, at the height of its surface.
        snap.cursor = (300, (surface + 2.0) as i32);
        world.step(1.0 / 60.0, &snap, &settings, true, false, &[], 1.0 / 60.0);

        assert!(world.cursor.inside);
        assert!(world.cursor.vx.abs() > 300.0, "vx {}", world.cursor.vx);
        assert!(
            world.spawns.iter().any(|s| s.kind == KIND_CLUMP),
            "expected a shed-away clump, got {} spawns",
            world.spawns.len()
        );
    }

    #[test]
    fn dragging_then_releasing_a_window_sheds_snow() {
        use crate::platform::WinEntry;

        let mut world = World::new(flat_env());
        let settings = Settings::default();
        let mut snap = Snapshot::default();
        snap.cursor = (10, 10);

        let win = |x: i32| WinEntry {
            hwnd: 0x1234,
            rect: PhysRect {
                x,
                y: 200,
                w: 400,
                h: 300,
            },
            z: 0,
        };
        let step = |world: &mut World, snap: &Snapshot, at: f32| {
            world.step(1.0 / 60.0, snap, &settings, true, false, &[], at);
        };

        // Two still frames so the roof has a known position and zero velocity.
        snap.windows = vec![win(100)];
        step(&mut world, &snap, 0.0);
        step(&mut world, &snap, 0.05);

        let id = *world.ledges.order.first().expect("window roof");
        {
            let roof = world.ledges.roof_mut(id).unwrap();
            for _ in 0..20 {
                roof.deposit(200.0, 40.0, 4.0);
            }
            roof.accumulate_stats();
            assert!(roof.peak > 0.4, "peak {}", roof.peak);
        }

        // Fling it: 1500 px/s for a fifth of a second, one frame at a time.
        let mut x = 100;
        let mut at = 0.1;
        for _ in 0..12 {
            x += 25;
            snap.windows = vec![win(x)];
            step(&mut world, &snap, at);
            at += 1.0 / 60.0;
        }

        // Release: the window stops dead, the snow keeps going.
        let mut shed = false;
        for _ in 0..30 {
            step(&mut world, &snap, at);
            at += 1.0 / 60.0;
            if let Some(clump) = world.spawns.iter().find(|s| s.kind == KIND_CLUMP) {
                assert!(clump.vx.abs() > 100.0, "clump should fly, vx {}", clump.vx);
                assert!(clump.mass > 0.2, "clump mass {}", clump.mass);
                shed = true;
                break;
            }
        }
        assert!(shed, "releasing a dragged window should shed snow");
    }

}
