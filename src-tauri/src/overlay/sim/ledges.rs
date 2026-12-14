//! The set of ledges on one monitor: live roofs, parked (off-screen) roofs and the ground.

use std::collections::HashMap;

use crate::platform::DipRect;

use super::env::ScreenEnv;
use super::roof::{Roof, RoofKind, WINDOW_RADIUS, WINDOW_SLOPE, WINDOW_SMOOTH, GROUND_SMOOTH};

/// A window that can be hit by snow, in this monitor's DIP space, front-most first.
#[derive(Clone, Copy, Debug)]
pub struct DipWin {
    pub id: u32,
    pub rect: DipRect,
    pub z: u32,
}

#[derive(Default)]
pub struct Ledges {
    pub roofs: HashMap<u32, Roof>,
    pub parked: HashMap<u32, Roof>,
    pub ground: Option<Roof>,
    /// Front-to-back ids of `roofs`.
    pub order: Vec<u32>,
    pub windows: Vec<DipWin>,
    pub clip: Option<DipRect>,
}

impl Ledges {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn roof(&self, id: u32) -> Option<&Roof> {
        if id == 0 {
            self.ground.as_ref()
        } else {
            self.roofs.get(&id)
        }
    }

    pub fn roof_mut(&mut self, id: u32) -> Option<&mut Roof> {
        if id == 0 {
            self.ground.as_mut()
        } else {
            self.roofs.get_mut(&id)
        }
    }

    /// Rebuild the roof set for this frame.
    pub fn sync(&mut self, windows: &[DipWin], dt: f32, env: &ScreenEnv, now: f32) {
        let dt = dt.max(1.0 / 240.0);
        self.windows = windows.to_vec();
        self.clip = env.clip;

        let mut order = Vec::with_capacity(windows.len());
        for win in windows {
            let entry = self.roofs.remove(&win.id).or_else(|| {
                // A parked roof coming back keeps its snow.
                self.parked.remove(&win.id).map(|mut roof| {
                    roof.vx = 0.0;
                    roof.vy = 0.0;
                    roof.svx = 0.0;
                    roof.svy = 0.0;
                    roof
                })
            });
            let mut roof = match entry {
                Some(roof) => roof,
                None => Roof::window(win.id, win.rect.x, win.rect.y, win.rect.w, WINDOW_RADIUS),
            };

            let dx = win.rect.x - roof.x;
            let dy = win.rect.y - roof.y;
            let teleport = dx.abs() > 220.0 || dy.abs() > 220.0;
            let target_vx = if teleport { 0.0 } else { dx / dt };
            let target_vy = if teleport { 0.0 } else { dy / dt };

            let k = 1.0 - (-dt / 0.035).exp();
            roof.vx += (target_vx - roof.vx) * k;
            roof.vy += (target_vy - roof.vy) * k;
            if teleport {
                roof.svx = 0.0;
                roof.svy = 0.0;
            }
            let ks = 1.0 - (-dt * 9.0).exp();
            roof.svx += (roof.vx - roof.svx) * ks;
            roof.svy += (roof.vy - roof.svy) * ks;

            roof.set_geometry(win.rect.x, win.rect.y, win.rect.w, WINDOW_RADIUS);
            roof.win_h = win.rect.h;
            roof.depth = 0.02 + (win.z.min(600) as f32) * 0.0015;
            roof.z = win.z;
            roof.kind = RoofKind::Window;
            roof.last_seen = now;
            // Snow cannot pile higher than the space above the window; a window
            // that slides up (or is maximised) just trims its drift.
            let space = roof.y - env.work_top - 1.0;
            let max_h = space.clamp(0.0, env.max_window_snow);
            if max_h < roof.max_h - 0.01 {
                roof.clamp_to(max_h);
                roof.accumulate_stats();
            }
            roof.max_h = max_h;
            order.push(win.id);
            self.roofs.insert(win.id, roof);
        }

        // Windows that vanished keep their snow for a while (原版 parked 机制).
        let live: Vec<u32> = self.roofs.keys().copied().collect();
        for id in live {
            if order.contains(&id) {
                continue;
            }
            if let Some(mut roof) = self.roofs.remove(&id) {
                roof.last_seen = now;
                roof.plow_range = None;
                self.parked.insert(id, roof);
            }
        }
        if self.parked.len() > 64 {
            let mut stale: Vec<(u32, f32)> = self
                .parked
                .iter()
                .map(|(id, roof)| (*id, roof.last_seen))
                .collect();
            stale.sort_by(|a, b| a.1.partial_cmp(&b.1).unwrap_or(std::cmp::Ordering::Equal));
            for (id, seen) in stale {
                if now - seen > 1800.0 || self.parked.len() > 64 {
                    self.parked.remove(&id);
                }
            }
        }
        self.order = order;

        // Ground: the bottom of the work area, sitting on top of the taskbar.
        let ground = self.ground.get_or_insert_with(|| {
            Roof::ground(0.0, env.ground_y, env.width, env.max_ground_snow)
        });
        ground.set_geometry(0.0, env.ground_y, env.width, 0.0);
        ground.max_h = env.max_ground_snow;
        ground.clamp_to(ground.max_h);
        ground.kind = RoofKind::Ground;
    }

    /// Front-to-back list of roofs (windows then ground), for rendering.
    pub fn render_order(&self) -> Vec<&Roof> {
        let mut out = Vec::with_capacity(self.order.len() + 1);
        for id in self.order.iter().rev() {
            if let Some(roof) = self.roofs.get(id) {
                out.push(roof);
            }
        }
        if let Some(g) = self.ground.as_ref() {
            out.push(g);
        }
        out
    }

    /// Roosts sorted front-to-back, ground last (used for GPU upload).
    pub fn gpu_order(&self) -> Vec<&Roof> {
        let mut out = Vec::with_capacity(self.order.len() + 1);
        for id in &self.order {
            if let Some(roof) = self.roofs.get(id) {
                out.push(roof);
            }
        }
        if let Some(g) = self.ground.as_ref() {
            out.push(g);
        }
        out
    }

    /// Is the point hidden behind a nearer window (or the taskbar clip rect)?
    pub fn occluded(&self, px: f32, py: f32, z: u32) -> bool {
        if let Some(clip) = self.clip {
            if !clip.contains(px, py) {
                return true;
            }
        }
        for win in &self.windows {
            if win.z >= z {
                break;
            }
            if win.rect.contains(px, py) {
                return true;
            }
        }
        false
    }

    /// 12-point visibility estimate across a ledge top (原版 visibleFraction).
    pub fn visible_fraction(&self, roof: &Roof) -> f32 {
        let mut visible = 0;
        let samples = 12;
        for k in 0..samples {
            let lx = (k as f32 + 0.5) / samples as f32 * roof.w;
            let px = roof.x + lx;
            let py = roof.surface_y(lx) - 1.0;
            if !self.occluded(px, py, roof.z) {
                visible += 1;
            }
        }
        visible as f32 / samples as f32
    }

    /// Run relaxation on every roof plus the ground; returns spill events
    /// as `(roof_id, lx, mass)`.
    pub fn relax_all(&mut self, dt: f32) -> Vec<(u32, f32, f32)> {
        let mut events = Vec::new();
        let ids: Vec<u32> = self.order.clone();
        for id in ids {
            if let Some(roof) = self.roofs.get_mut(&id) {
                let (l, r) = roof.relax(dt, WINDOW_SLOPE, WINDOW_SMOOTH);
                if l > 0.0 {
                    events.push((id, 0.0, l));
                }
                if r > 0.0 {
                    events.push((id, roof.w, r));
                }
            }
        }
        if let Some(g) = self.ground.as_mut() {
            g.relax(dt, 0.5, GROUND_SMOOTH);
        }
        events
    }

    pub fn melt_all(&mut self, factor: f32) {
        if let Some(g) = self.ground.as_mut() {
            g.melt(factor);
        }
        let ids: Vec<u32> = self.order.clone();
        for id in ids {
            if let Some(roof) = self.roofs.get_mut(&id) {
                roof.melt(factor);
            }
        }
    }

    pub fn clear_all(&mut self) {
        if let Some(g) = self.ground.as_mut() {
            g.clear();
        }
        let ids: Vec<u32> = self.order.clone();
        for id in ids {
            if let Some(roof) = self.roofs.get_mut(&id) {
                roof.clear();
            }
        }
    }

    /// Deepest drift on this screen, in DIP.
    pub fn max_depth(&self) -> f32 {
        let mut peak = 0.0f32;
        for id in &self.order {
            if let Some(roof) = self.roofs.get(id) {
                peak = peak.max(roof.peak);
            }
        }
        if let Some(g) = self.ground.as_ref() {
            peak = peak.max(g.peak);
        }
        peak
    }
}
