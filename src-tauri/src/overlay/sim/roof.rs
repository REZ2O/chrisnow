//! A single ledge: a one-dimensional per-column snow height field.
//!
//! Ported from `doc/Frostline/src/overlay/engine/roofs.js` with the same constants
//! and the same three-stage `relax`.

/// Column width in DIP.
pub const CELL: f32 = 2.5;
/// Angle of repose for window ledges (rise/run, ~50 degrees).
pub const WINDOW_SLOPE: f32 = 1.2;
/// Snow that can cling to the very edge before it spills over.
pub const EDGE_HOLD: f32 = 1.8;
/// Conservation smoothing rates (per second).
pub const GROUND_SMOOTH: f32 = 16.0;
pub const WINDOW_SMOOTH: f32 = 5.0;
/// Accumulated spill (DIP^2) needed to release a clump.
pub const SPILL_LIMIT: f32 = 7.0;
/// Corner radius on Windows.
pub const WINDOW_RADIUS: f32 = 8.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RoofKind {
    Window,
    Ground,
}

/// Simple deterministic PRNG so decorations stay stable between frames.
#[derive(Clone, Copy)]
pub struct Rng(u32);

impl Rng {
    pub fn new(seed: u32) -> Self {
        Self(seed | 1)
    }
    pub fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }
    pub fn unit(&mut self) -> f32 {
        (self.next_u32() >> 8) as f32 / 16_777_216.0
    }
    pub fn range(&mut self, a: f32, b: f32) -> f32 {
        a + (b - a) * self.unit()
    }
}

/// FNV-1a over the id bytes, so decorations are stable per window.
pub fn seed_of(id: u32) -> u32 {
    let mut h: u32 = 2166136261;
    for b in id.to_le_bytes() {
        h ^= b as u32;
        h = h.wrapping_mul(16777619);
    }
    h | 1
}

#[derive(Clone, Debug)]
pub struct Roof {
    pub kind: RoofKind,
    pub id: u32,
    pub x: f32,
    pub y: f32,
    pub w: f32,
    /// Height of the window this ledge belongs to (0 for the ground).
    pub win_h: f32,
    pub n: usize,
    pub h: Vec<f32>,
    pub drop: Vec<f32>,
    pub lumps: Vec<f32>,
    pub drips: Vec<f32>,
    pub cap: Vec<f32>,
    pub flux: Vec<f32>,
    pub vx: f32,
    pub vy: f32,
    pub svx: f32,
    pub svy: f32,
    pub mass: f32,
    pub peak: f32,
    pub depth: f32,
    pub z: u32,
    pub max_h: f32,
    pub radius: f32,
    pub spill_l: f32,
    pub spill_r: f32,
    /// Inclusive column range currently occupied by a plow ("wall").
    pub plow_range: Option<(usize, usize)>,
    pub last_seen: f32,
    /// Number of times this ledge shed snow because a window was dragged.
    pub shake_acc: f32,
}

impl Roof {
    pub fn columns_for(w: f32) -> usize {
        ((w / CELL).floor() as usize + 1).max(3)
    }

    pub fn window(id: u32, x: f32, y: f32, w: f32, radius: f32) -> Self {
        let n = Self::columns_for(w);
        let mut roof = Self {
            kind: RoofKind::Window,
            id,
            x,
            y,
            w,
            win_h: 0.0,
            n,
            h: vec![0.0; n],
            drop: vec![0.0; n],
            lumps: vec![0.0; n],
            drips: vec![0.0; n],
            cap: vec![0.0; n],
            flux: vec![0.0; n],
            vx: 0.0,
            vy: 0.0,
            svx: 0.0,
            svy: 0.0,
            mass: 0.0,
            peak: 0.0,
            depth: 0.0,
            z: 0,
            max_h: 26.0,
            radius: radius.min(w / 4.0),
            spill_l: 0.0,
            spill_r: 0.0,
            plow_range: None,
            last_seen: 0.0,
            shake_acc: 0.0,
        };
        roof.decorate();
        roof
    }

    pub fn ground(x: f32, y: f32, w: f32, max_h: f32) -> Self {
        let n = Self::columns_for(w);
        let mut roof = Self {
            kind: RoofKind::Ground,
            id: 0,
            x,
            y,
            w,
            win_h: 0.0,
            n,
            h: vec![0.0; n],
            drop: vec![0.0; n],
            lumps: vec![0.0; n],
            drips: vec![0.0; n],
            cap: vec![0.0; n],
            flux: vec![0.0; n],
            vx: 0.0,
            vy: 0.0,
            svx: 0.0,
            svy: 0.0,
            mass: 0.0,
            peak: 0.0,
            depth: 0.0,
            z: 0,
            max_h,
            radius: 0.0,
            spill_l: 0.0,
            spill_r: 0.0,
            plow_range: None,
            last_seen: 0.0,
            shake_acc: 0.0,
        };
        roof.decorate();
        roof
    }

    fn decorate(&mut self) {
        let mut rng = Rng::new(seed_of(self.id ^ self.n as u32));
        let n = self.n;
        match self.kind {
            RoofKind::Window => {
                // Rounded-corner baseline: snow slides off near the ends.
                for i in 0..n {
                    let lx = self.col_x(i);
                    let r = self.radius.max(0.001);
                    let drop = if lx < r {
                        let t = (r - lx) / r;
                        r - (r * r - (r - t * r) * (r - t * r)).max(0.0).sqrt()
                    } else if self.w - lx < r {
                        let t = (r - (self.w - lx)) / r;
                        r - (r * r - (r - t * r) * (r - t * r)).max(0.0).sqrt()
                    } else {
                        0.0
                    };
                    self.drop[i] = drop.clamp(0.0, self.radius);
                }
                // Scalloped drips hanging under the ledge.
                let mut i = 0usize;
                while i < n {
                    let lobe = (rng.range(7.0, 15.0) as usize).max(1);
                    let depth = rng.range(0.45, 1.0);
                    for k in 0..lobe {
                        if i + k >= n {
                            break;
                        }
                        let u = (k as f32 + 0.5) / lobe as f32;
                        self.drips[i + k] = depth * (std::f32::consts::PI * u).sin().max(0.0).sqrt();
                    }
                    i += lobe;
                }
            }
            RoofKind::Ground => {
                // Dune envelope so a saturated ground still looks lumpy.
                for i in 0..n {
                    let u = i as f32 / (n.max(2) - 1) as f32;
                    let v = 0.85 + 0.07 * (u * 9.1).sin() + 0.05 * (u * 23.7 + 1.7).sin();
                    self.cap[i] = v.clamp(0.7, 1.0);
                }
            }
        }
        // Four-octave crumb texture shared by both kinds (frequencies are per
        // column, exactly as the original's `makeLumps`).
        let a1 = rng.range(0.0, 6.28);
        let a2 = rng.range(0.0, 6.28);
        let a3 = rng.range(0.0, 6.28);
        for i in 0..n {
            let x = i as f32;
            self.lumps[i] = 0.11 * (x * 0.061 + a1).sin()
                + 0.075 * (x * 0.167 + a2).sin()
                + 0.04 * (x * 0.43 + a3).sin()
                + 0.022 * (x * 1.13 + a1 * 2.0).sin();
        }
    }

    pub fn col_x(&self, i: usize) -> f32 {
        (i as f32 * CELL).min(self.w)
    }

    /// Column index range covering `[lx0, lx1]`.
    fn col_range(&self, lx0: f32, lx1: f32) -> (usize, usize) {
        let i0 = (lx0 / CELL).floor().max(0.0) as usize;
        let i1 = ((lx1 / CELL).ceil().min((self.n - 1) as f32)).max(0.0) as usize;
        (i0.min(self.n - 1), i1.min(self.n - 1))
    }

    pub fn height_at(&self, lx: f32) -> f32 {
        let n = self.n;
        if n == 0 {
            return 0.0;
        }
        let f = (lx / CELL).clamp(0.0, (n - 1) as f32);
        let i = f.floor() as usize;
        let frac = f - i as f32;
        let a = self.h[i];
        let b = self.h[(i + 1).min(n - 1)];
        a + (b - a) * frac
    }

    pub fn drop_at(&self, lx: f32) -> f32 {
        let n = self.n;
        let f = (lx / CELL).clamp(0.0, (n - 1) as f32);
        let i = f.floor() as usize;
        let frac = f - i as f32;
        let a = self.drop[i];
        let b = self.drop[(i + 1).min(n - 1)];
        a + (b - a) * frac
    }

    /// y coordinate of the snow surface at local x.
    pub fn surface_y(&self, lx: f32) -> f32 {
        self.y + self.drop_at(lx) - self.height_at(lx)
    }

    /// Change geometry, keeping the snow that is still covered.
    pub fn set_geometry(&mut self, x: f32, y: f32, w: f32, radius: f32) {
        let new_n = Self::columns_for(w);
        if new_n != self.n || (radius - self.radius).abs() > 0.01 || (w - self.w).abs() > 0.01 {
            let mut h = vec![0.0; new_n];
            for i in 0..new_n.min(self.n) {
                h[i] = self.h[i];
            }
            self.h = h;
            self.n = new_n;
            self.drop = vec![0.0; new_n];
            self.lumps = vec![0.0; new_n];
            self.drips = vec![0.0; new_n];
            self.cap = vec![0.0; new_n];
            self.flux = vec![0.0; new_n];
            self.w = w;
            self.radius = radius.min(w / 4.0);
            self.decorate();
        }
        self.x = x;
        self.y = y;
        self.w = w;
    }

    /// Triangular deposit kernel. `mass` is in DIP^2.
    pub fn deposit(&mut self, lx: f32, mass: f32, radius: f32) {
        if self.n == 0 || mass <= 0.0 || !mass.is_finite() || self.max_h <= 0.5 {
            return;
        }
        let lx = lx.clamp(0.0, self.w);
        let r = (CELL * 1.01).max(radius.max(0.01));
        let (i0, i1) = self.col_range(lx - r, lx + r);
        let mut wsum = 0.0;
        for i in i0..=i1 {
            let d = (self.col_x(i) - lx).abs();
            wsum += (1.0 - d / r).max(0.0);
        }
        if wsum <= 0.0 {
            return;
        }
        let k = mass / CELL / wsum;
        for i in i0..=i1 {
            let d = (self.col_x(i) - lx).abs();
            let wt = (1.0 - d / r).max(0.0);
            if wt <= 0.0 {
                continue;
            }
            let cap = if self.kind == RoofKind::Ground {
                self.max_h * self.cap[i]
            } else {
                self.max_h
            };
            self.h[i] = (self.h[i] + k * wt).min(cap);
        }
    }

    /// Remove a fraction of the snow in `[lx0, lx1]`; returns the removed mass.
    pub fn scoop(&mut self, lx0: f32, lx1: f32, frac: f32) -> f32 {
        if self.n == 0 || frac <= 0.0 {
            return 0.0;
        }
        let (i0, i1) = self.col_range(lx0.min(lx1), lx0.max(lx1));
        let mut removed = 0.0;
        for i in i0..=i1 {
            let take = self.h[i] * frac;
            self.h[i] -= take;
            removed += take * CELL;
        }
        removed
    }

    fn blocked(&self, i: usize) -> bool {
        match self.plow_range {
            Some((lo, hi)) => i >= lo && i <= hi,
            None => false,
        }
    }

    /// Three-stage relaxation: angle of repose, conservation smoothing, edges.
    pub fn relax(&mut self, dt: f32, slope: f32, smooth: f32) -> (f32, f32) {
        let n = self.n;
        if n == 0 {
            return (0.0, 0.0);
        }
        let step = slope * CELL;

        // 1) Angle of repose, three alternating passes.
        for pass in 0..3 {
            let forward = pass % 2 == 0;
            if forward {
                for i in 0..n - 1 {
                    self.slide(i, i + 1, step);
                }
            } else {
                for i in (0..n - 1).rev() {
                    self.slide(i, i + 1, step);
                }
            }
        }

        // 2) Conservation smoothing (flux form: what leaves one column enters the next).
        let k = (0.45f32).min(dt * smooth) * 0.5;
        if k > 0.0 && n > 1 {
            for i in 0..n - 1 {
                let blocked = self.blocked(i) || self.blocked(i + 1);
                self.flux[i] = if blocked { 0.0 } else { k * (self.h[i] - self.h[i + 1]) };
            }
            for i in 0..n - 1 {
                let f = self.flux[i];
                self.h[i] -= f;
                self.h[i + 1] += f;
            }
        }

        // 3) Edges: snow can't hang in mid-air (原版 `relax` 的末端处理).
        let mut spill_l = 0.0;
        let mut spill_r = 0.0;
        match self.kind {
            RoofKind::Window => {
                if self.h[0] > EDGE_HOLD {
                    self.spill_l += (self.h[0] - EDGE_HOLD) * CELL;
                    self.h[0] = EDGE_HOLD;
                }
                if self.h[n - 1] > EDGE_HOLD {
                    self.spill_r += (self.h[n - 1] - EDGE_HOLD) * CELL;
                    self.h[n - 1] = EDGE_HOLD;
                }
            }
            RoofKind::Ground => {
                self.h[0] = self.h[0].min(self.h[1]);
                self.h[n - 1] = self.h[n - 1].min(self.h[n - 2]);
            }
        }
        if self.spill_l > SPILL_LIMIT {
            spill_l = self.spill_l;
            self.spill_l = 0.0;
        }
        if self.spill_r > SPILL_LIMIT {
            spill_r = self.spill_r;
            self.spill_r = 0.0;
        }

        self.accumulate_stats();
        (spill_l, spill_r)
    }

    fn slide(&mut self, i: usize, j: usize, step: f32) {
        let si = self.h[i] - self.drop[i];
        let sj = self.h[j] - self.drop[j];
        let diff = si - sj;
        if diff > step && self.h[i] > 0.0 && !self.blocked(j) {
            let m = self.h[i].min((diff - step) * 0.45);
            self.h[i] -= m;
            self.h[j] += m;
        } else if -diff > step && self.h[j] > 0.0 && !self.blocked(i) {
            let m = self.h[j].min((-diff - step) * 0.45);
            self.h[j] -= m;
            self.h[i] += m;
        }
    }

    /// Cap the height field at `max_h` (the ground follows its dune shape).
    pub fn clamp_to(&mut self, max_h: f32) {
        if self.n == 0 {
            return;
        }
        let ground = self.kind == RoofKind::Ground;
        for i in 0..self.n {
            let c = if ground { max_h * self.cap[i] } else { max_h };
            if self.h[i] > c {
                self.h[i] = c;
            }
        }
    }

    pub fn accumulate_stats(&mut self) {
        let mut mass = 0.0;
        let mut peak = 0.0f32;
        for i in 0..self.n {
            mass += self.h[i] * CELL;
            peak = peak.max(self.h[i]);
        }
        self.mass = mass;
        self.peak = peak;
    }

    pub fn total_mass(&self) -> f32 {
        self.h.iter().sum::<f32>() * CELL
    }

    /// Surface slope used by the shading (central difference).
    pub fn slope_at(&self, i: usize) -> f32 {
        let n = self.n;
        let l = (i.saturating_sub(1)).min(n - 1);
        let r = (i + 1).min(n - 1);
        let hl = self.h[l] - self.drop[l];
        let hr = self.h[r] - self.drop[r];
        let d = ((r as f32) - (l as f32)) * CELL;
        if d <= 0.0 {
            0.0
        } else {
            (hr - hl) / d
        }
    }

    /// Melt exponentially (used by "clear snow" and by sleep/hide).
    pub fn melt(&mut self, factor: f32) {
        for v in self.h.iter_mut() {
            *v *= factor;
            if *v < 0.0015 {
                *v = 0.0;
            }
        }
        self.spill_l = 0.0;
        self.spill_r = 0.0;
        self.accumulate_stats();
    }

    pub fn clear(&mut self) {
        for v in self.h.iter_mut() {
            *v = 0.0;
        }
        self.spill_l = 0.0;
        self.spill_r = 0.0;
        self.accumulate_stats();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deposit_conserves_mass_within_cap() {
        let mut r = Roof::window(7, 0.0, 100.0, 200.0, WINDOW_RADIUS);
        r.max_h = 1000.0;
        r.deposit(100.0, 500.0, 3.0);
        let expected = 500.0 / CELL; // sum of h
        let actual: f32 = r.h.iter().sum();
        assert!((actual - expected).abs() < 0.5, "{actual} vs {expected}");
    }

    #[test]
    fn repose_brings_peak_down() {
        let mut r = Roof::window(7, 0.0, 0.0, 200.0, WINDOW_RADIUS);
        r.max_h = 1000.0;
        r.deposit(100.0, 4000.0, 2.0);
        // `deposit` defers the statistics to the relaxation pass, so refresh them here.
        r.accumulate_stats();
        let before = r.peak;
        let mut total_before = 0.0;
        for i in 0..r.n {
            total_before += r.h[i];
        }
        for _ in 0..60 {
            r.relax(1.0 / 60.0, WINDOW_SLOPE, WINDOW_SMOOTH);
        }
        let mut total_after = 0.0;
        for i in 0..r.n {
            total_after += r.h[i];
        }
        assert!(r.peak < before);
        // Mass is preserved (no spill on a tall cap).
        assert!((total_after - total_before).abs() / total_before < 0.02);
        // Slope bounded by roughly the repose angle.
        for i in 0..r.n - 1 {
            let diff = (r.h[i] - r.h[i + 1]).abs();
            assert!(diff < WINDOW_SLOPE * CELL * 1.6, "column {i} diff {diff}");
        }
    }

    #[test]
    fn scoop_returns_removed_mass() {
        let mut r = Roof::window(3, 0.0, 0.0, 100.0, 8.0);
        r.max_h = 500.0;
        r.deposit(50.0, 200.0, 4.0);
        let removed = r.scoop(40.0, 60.0, 0.5);
        assert!(removed > 0.0);
    }
}
