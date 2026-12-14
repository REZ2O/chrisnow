//! The little red plow: state machine, blade physics and sprite assembly.
//!
//! Ported from `doc/Frostline/src/overlay/engine/plow.js`.

use super::roof::{Roof, CELL};
use super::spawn::{Region, SpawnRequest, SpriteDraw, KIND_CLUMP, KIND_POWDER, KIND_SMOKE};

pub const REAR: f32 = 3.0;
/// Blade length in design units.
pub const LEN: f32 = 60.5;
const CX: f32 = 32.0;
const CY: f32 = 34.0;
const GROUND: f32 = 34.0;
const BLADE_TOP: f32 = 12.0;
/// Blade front, in design units from the body origin.
const BLADE_FRONT: f32 = 63.5;
const WHEEL_R: f32 = 6.0;

const ENTER_SECS: f32 = 0.55;
const EXIT_SECS: f32 = 0.38;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlowState {
    Wait,
    Enter,
    Drive,
    Dump,
    Exit,
}

#[derive(Clone, Debug)]
pub struct Plow {
    pub roof_id: u32,
    pub state: PlowState,
    pub t: f32,
    pub delay: f32,
    pub dir: f32,
    /// Blade front position, local x on the ledge.
    pub nx: f32,
    pub end_lx: f32,
    pub speed: f32,
    pub vmax: f32,
    pub load: f32,
    pub scale: f32,
    pub seed: f32,
    pub wheel_rot: f32,
    pub tilt: f32,
    pub dumping: bool,
    pub abort: bool,
    spray_acc: f32,
    smoke_acc: f32,
    pub pop: f32,
    pub hop: f32,
}

impl Plow {
    #[allow(clippy::too_many_arguments)]
    pub fn new(roof_id: u32, dir: f32, scale: f32, vmax: f32, delay: f32, seed: f32) -> Self {
        Self {
            roof_id,
            state: PlowState::Wait,
            t: 0.0,
            delay,
            dir,
            nx: 0.0,
            end_lx: 0.0,
            speed: 0.0,
            vmax,
            load: 0.0,
            scale,
            seed,
            wheel_rot: 0.0,
            tilt: 0.0,
            dumping: false,
            abort: false,
            spray_acc: 0.0,
            smoke_acc: 0.0,
            pop: 0.0,
            hop: 0.0,
        }
    }

    pub fn finished(&self) -> bool {
        self.state == PlowState::Exit && self.t >= EXIT_SECS
    }

    fn blade_height(&self) -> f32 {
        (GROUND - BLADE_TOP) * self.scale
    }

    pub fn update(&mut self, roof: &mut Roof, dt: f32, out: &mut Vec<SpawnRequest>, time: f32) {
        if self.abort && self.state != PlowState::Exit {
            self.state = PlowState::Exit;
            self.t = 0.35;
        }

        let mut rng_seed = (time * 1000.0) as u32 ^ self.seed.to_bits();
        if rng_seed == 0 {
            rng_seed = 1;
        }

        match self.state {
            PlowState::Wait => {
                self.nx = if self.dir >= 0.0 {
                    -LEN * self.scale
                } else {
                    roof.w + LEN * self.scale
                };
                self.end_lx = if self.dir >= 0.0 {
                    roof.w + LEN * self.scale
                } else {
                    -LEN * self.scale
                };
                self.delay -= dt;
                if self.delay <= 0.0 {
                    self.state = PlowState::Enter;
                    self.t = 0.0;
                }
            }
            PlowState::Enter => {
                self.t += dt;
                if self.t >= ENTER_SECS {
                    self.state = PlowState::Drive;
                    self.t = 0.0;
                }
            }
            PlowState::Drive => {
                self.t += dt;
                let factor = 1.0 / (1.0 + self.load / (900.0 * self.scale * self.scale).max(1.0));
                let target = self.vmax * factor;
                let prev = self.speed;
                self.speed += (target - self.speed) * (1.0 - (-dt * 2.6).exp());
                // Lean with acceleration: the body rocks back when the plow
                // pulls away and settles again as it coasts.
                let accel = (self.speed - prev) / dt.max(1e-3);
                self.tilt += (accel * -0.00035 * self.dir - self.tilt) * (1.0 - (-dt * 8.0).exp());
                self.drive_blade(roof, dt, out, rng_seed);
                if (self.dir > 0.0 && self.nx >= self.end_lx) || (self.dir < 0.0 && self.nx <= self.end_lx)
                {
                    self.state = PlowState::Dump;
                    self.t = 0.0;
                    self.dumping = true;
                }
            }
            PlowState::Dump => {
                self.t += dt;
                self.speed *= (-6.0 * dt).exp();
                self.tilt *= (-6.0 * dt).exp();
                self.drive_blade(roof, dt, out, rng_seed);
                if self.t > 0.85 || (self.load < 2.0 && self.t > 0.35) {
                    self.state = PlowState::Exit;
                    self.t = 0.0;
                    self.dumping = true;
                    self.burst(roof, out, rng_seed);
                }
            }
            PlowState::Exit => {
                self.t += dt;
                self.nx += self.dir * self.speed * dt * 0.4;
                self.speed *= (-4.0 * dt).exp();
            }
        }

        // Animate scalars used by `draw`.
        let k = match self.state {
            PlowState::Wait => 0.0,
            PlowState::Enter => (self.t / ENTER_SECS).clamp(0.0, 1.0),
            PlowState::Drive | PlowState::Dump => 1.0,
            PlowState::Exit => (self.t / EXIT_SECS).clamp(0.0, 1.0),
        };
        self.pop = match self.state {
            PlowState::Wait => 0.0,
            PlowState::Enter => ease_out_back(k),
            PlowState::Drive | PlowState::Dump => 1.0,
            PlowState::Exit => (1.0 - k * k * k) * (1.0 + 0.15 * (k * std::f32::consts::PI).sin()),
        };
        self.hop = match self.state {
            PlowState::Wait => 0.0,
            PlowState::Enter => (k * std::f32::consts::PI).sin() * 6.0 * self.scale,
            PlowState::Drive => (17.0 * time + self.seed).sin() * 0.28 * self.scale,
            PlowState::Dump => (14.0 * time).sin() * 1.2 * self.scale,
            PlowState::Exit => (k * std::f32::consts::PI).sin() * 9.0 * self.scale,
        };
        self.wheel_rot += self.speed * dt / (6.0 * self.scale).max(0.5);

        // Exhaust puffs while the engine runs.
        if matches!(self.state, PlowState::Enter | PlowState::Drive) {
            self.smoke_acc += dt * 6.0;
            while self.smoke_acc >= 1.0 {
                self.smoke_acc -= 1.0;
                let (wx, wy) = self.world(26.3, 0.2, roof);
                let mut r = super::roof::Rng::new(rng_seed.rotate_left(3));
                out.push(SpawnRequest {
                    kind: KIND_SMOKE,
                    x: wx,
                    y: wy,
                    vx: -self.dir * r.range(6.0, 22.0),
                    vy: -r.range(18.0, 34.0),
                    size: 2.6 * self.scale,
                    jitter: 0.0,
                    mass: 0.0,
                    z: roof.depth,
                    n: 1,
                });
            }
        }

        // Snow wall so the rest of the drift cannot flow into the blade.
        if matches!(self.state, PlowState::Drive | PlowState::Dump) {
            let (lo, hi) = self.blade_range(roof);
            if hi > lo {
                roof.plow_range = Some((lo, hi));
            }
        } else {
            roof.plow_range = None;
        }
    }

    fn blade_range(&self, roof: &Roof) -> (usize, usize) {
        let front = self.nx;
        let rear = self.nx - self.dir * LEN * self.scale;
        let a = front.min(rear).max(0.0);
        let b = front.max(rear).min(roof.w);
        if b <= a {
            return (0, 0);
        }
        let lo = (a / CELL).floor() as usize;
        let hi = (b / CELL).ceil() as usize;
        (lo.min(roof.n - 1), hi.min(roof.n - 1))
    }

    /// Lift snow inside `[rear, front]`, push it ahead of the blade and spill the rest.
    fn drive_blade(&mut self, roof: &mut Roof, dt: f32, out: &mut Vec<SpawnRequest>, rng_seed: u32) {
        if roof.n == 0 {
            return;
        }
        let prev = self.nx;
        self.nx += self.dir * self.speed * dt;
        self.nx = self.nx.clamp(-LEN * self.scale, roof.w + LEN * self.scale);

        let (lo, hi) = self.blade_range(roof);
        if hi <= lo {
            return;
        }
        let mut carried = 0.0;
        for i in lo..=hi {
            carried += roof.h[i] * CELL;
            roof.h[i] = 0.0;
        }

        let span_cols = 4usize;
        let ahead_start = if self.dir > 0.0 { hi + 1 } else { lo.saturating_sub(span_cols) };
        let span = if self.dir > 0.0 {
            (ahead_start..(ahead_start + span_cols)).filter(|i| *i < roof.n).collect::<Vec<_>>()
        } else {
            let end = ahead_start.saturating_sub(span_cols);
            (end..=ahead_start).filter(|i| *i < roof.n).collect::<Vec<_>>()
        };

        let over_edge = if self.dir > 0.0 {
            ahead_start + span_cols > roof.n
        } else {
            ahead_start < span_cols
        };

        if over_edge || self.dumping {
            if carried > 0.5 {
                self.spill(roof, carried, out, rng_seed);
            }
        } else if !span.is_empty() {
            let wsum: f32 = (0..span.len()).map(|k| (5 - k) as f32).sum();
            for (k, i) in span.iter().enumerate() {
                let w = (5 - k) as f32;
                roof.h[*i] += (carried / CELL) * (w / wsum);
            }
        }

        // Blade capacity and leakage.
        let cap = self.blade_height() * 1.12;
        let zone = (12.0f32).max(cap * 2.4);
        let zone_cols = ((zone / CELL) as usize).max(1);
        let zone_range: Vec<usize> = if self.dir > 0.0 {
            (hi..(hi + zone_cols)).filter(|i| *i < roof.n).collect()
        } else {
            (lo.saturating_sub(zone_cols)..=lo).collect()
        };

        let mut load = 0.0;
        let mut excess = 0.0;
        let mut rng = super::roof::Rng::new(rng_seed);
        for i in zone_range {
            if roof.h[i] > cap {
                excess += (roof.h[i] - cap) * CELL;
                roof.h[i] = cap;
            }
            load += roof.h[i] * CELL;
        }
        let leak = 1.0 - (-dt * 0.22).exp();
        let mut leaked = 0.0;
        for i in lo..=hi {
            leaked += roof.h[i] * leak;
        }
        self.load = load + carried;
        self.spray_acc += dt * (8.0 + load * 0.06 * (self.speed / 120.0)).min(70.0);

        let blade_lx = self.nx.clamp(0.0, roof.w);
        let world_x = roof.x + blade_lx;
        let world_y = roof.y + roof.drop_at(blade_lx);

        if excess > 0.5 {
            out.push(SpawnRequest {
                kind: KIND_CLUMP,
                x: world_x + self.dir * 6.0,
                y: world_y - 4.0,
                vx: self.dir * (self.speed * 1.3 + rng.range(40.0, 130.0)),
                vy: -rng.range(150.0, 320.0),
                size: (excess / 40.0).sqrt().clamp(2.6, 10.0),
                jitter: 3.0,
                mass: excess,
                z: roof.depth,
                n: 1,
            });
        }
        if self.spray_acc >= 1.0 && load > 4.0 {
            self.spray_acc = 0.0;
            out.push(SpawnRequest {
                kind: KIND_POWDER,
                x: world_x + self.dir * 10.0,
                y: world_y - self.blade_height() * 0.5,
                vx: self.dir * (self.speed * 0.8 + 40.0),
                vy: -rng.range(110.0, 190.0),
                size: 2.2 * self.scale,
                jitter: 6.0,
                mass: 0.0,
                z: roof.depth,
                n: 3,
            });
        }
        if leaked > 3.0 && rng.unit() < 0.5 {
            out.push(SpawnRequest {
                kind: KIND_POWDER,
                x: world_x,
                y: world_y - 2.0,
                vx: self.dir * self.speed * 0.4,
                vy: -rng.range(40.0, 90.0),
                size: 1.8 * self.scale,
                jitter: 4.0,
                mass: 0.0,
                z: roof.depth,
                n: 2,
            });
        }

        let _ = prev;
    }

    fn spill(&mut self, roof: &Roof, mass: f32, out: &mut Vec<SpawnRequest>, rng_seed: u32) {
        let mut rng = super::roof::Rng::new(rng_seed);
        let edge_lx = if self.dir > 0.0 { roof.w } else { 0.0 };
        let x = roof.x + edge_lx;
        let y = roof.y + roof.drop_at(edge_lx) - 2.0;
        out.push(SpawnRequest {
            kind: KIND_CLUMP,
            x,
            y,
            vx: self.dir * (self.speed * 0.9 + 70.0),
            vy: -rng.range(70.0, 130.0),
            size: (mass / 40.0).sqrt().clamp(2.6, 10.0),
            jitter: 4.0,
            mass,
            z: roof.depth,
            n: 1,
        });
    }

    fn burst(&mut self, roof: &Roof, out: &mut Vec<SpawnRequest>, rng_seed: u32) {
        let mut rng = super::roof::Rng::new(rng_seed.rotate_left(11));
        let lx = self.nx.clamp(0.0, roof.w);
        let x = roof.x + lx;
        let y = roof.y + roof.drop_at(lx);
        for _ in 0..6 {
            out.push(SpawnRequest {
                kind: KIND_POWDER,
                x,
                y: y - 3.0,
                vx: self.dir * rng.range(20.0, 90.0),
                vy: -rng.range(60.0, 160.0),
                size: rng.range(1.4, 2.6) * self.scale,
                jitter: 8.0,
                mass: 0.0,
                z: roof.depth,
                n: 2,
            });
        }
    }

    fn world(&self, dx: f32, dy: f32, roof: &Roof) -> (f32, f32) {
        // The blade front sits `BLADE_FRONT - CX` design units ahead of the
        // body centre, so anchor the body on that centre, not on the blade.
        let anchor_lx = self.nx - self.dir * (BLADE_FRONT - CX) * self.scale;
        let anchor_x = roof.x + anchor_lx;
        let anchor_y = roof.y + roof.drop_at(anchor_lx) - self.hop;
        let s = self.scale * self.pop.max(0.001);
        (
            anchor_x + (dx - CX) * s * self.dir,
            anchor_y + (dy - CY) * s,
        )
    }

    pub fn draw(&self, roof: &Roof, out: &mut Vec<SpriteDraw>, time: f32) {
        if self.state == PlowState::Wait || self.pop <= 0.001 {
            return;
        }
        let s = self.scale * self.pop;
        let z = roof.depth;
        let dir = self.dir;

        // Engine / road vibration, applied to everything that hangs on the
        // chassis (not to the wheels or the contact shadow).
        let moving = if self.state == PlowState::Drive {
            (self.speed / 60.0).min(1.0)
        } else {
            0.3
        };
        let bob = ((time * 17.0 + self.seed).sin() * 0.28
            + (time * 29.0 + self.seed * 2.0).sin() * 0.14)
            * self.scale
            * moving;

        // Contact shadow.
        let (sx, sy) = self.world(33.0, GROUND + 0.4, roof);
        out.push(SpriteDraw::new(
            sx,
            sy,
            70.0 * s,
            7.0 * s,
            0.0,
            z,
            Region::Shadow,
            [0.06, 0.09, 0.14, 0.30],
        ));

        // Head-light cone, under the body so the blade sits on top of it.
        let (bx, by) = self.world(68.6, 18.1, roof);
        out.push(SpriteDraw::new(
            bx,
            by + bob,
            32.0 * s * dir,
            15.0 * s,
            0.0,
            z,
            Region::Beam,
            [1.0, 0.94, 0.82, 0.20],
        ));

        // Body, rocking with acceleration.
        let (mx, my) = self.world(CX, 18.0, roof);
        out.push(SpriteDraw::new(
            mx,
            my + bob,
            64.0 * s * dir,
            36.0 * s,
            self.tilt,
            z,
            Region::Plow,
            [1.0, 1.0, 1.0, 1.0],
        ));

        // Wheels.
        for wx in [13.5f32, 45.0] {
            let (wxp, wyp) = self.world(wx, GROUND - WHEEL_R, roof);
            out.push(SpriteDraw::new(
                wxp,
                wyp,
                14.0 * s * dir,
                14.0 * s,
                self.wheel_rot * dir,
                z,
                Region::Wheel,
                [1.0, 1.0, 1.0, 1.0],
            ));
        }

        // Beacon: alternating flash.
        let ph = time * 7.5 + self.seed;
        let flash = ph.sin().max(0.0).powi(6) + 0.6 * (ph + 2.2).sin().max(0.0).powi(10);
        let (gx, gy) = self.world(35.5, 2.6, roof);
        out.push(SpriteDraw::new(
            gx,
            gy + bob,
            9.0 * s,
            9.0 * s,
            0.0,
            z + 0.0001,
            Region::Glow,
            [1.0, 0.72, 0.20, 0.55 + 0.45 * flash],
        ));
        out.push(SpriteDraw::new(
            gx,
            gy + bob,
            40.0 * s,
            40.0 * s,
            0.0,
            z + 0.0001,
            Region::Glow,
            [1.0, 0.62, 0.12, 0.45 * flash],
        ));

        // Head lamp.
        let (hx, hy) = self.world(53.6, 16.6, roof);
        out.push(SpriteDraw::new(
            hx,
            hy + bob,
            8.0 * s,
            8.0 * s,
            0.0,
            z + 0.0001,
            Region::Glow,
            [1.0, 0.95, 0.75, 0.7],
        ));
    }
}

fn ease_out_back(t: f32) -> f32 {
    let c1 = 1.9f32;
    let t = t - 1.0;
    (t * t * ((c1 + 1.0) * t + c1) + 1.0).clamp(0.0, 1.6)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::overlay::sim::roof::Roof;

    #[test]
    fn plow_clears_the_ledge() {
        let mut roof = Roof::window(1, 0.0, 100.0, 300.0, 8.0);
        roof.max_h = 500.0;
        for i in 0..roof.n {
            roof.h[i] = 20.0;
        }
        roof.accumulate_stats();
        let mut plow = Plow::new(1, 1.0, 1.0, 210.0, 0.0, 1.0);
        let mut out = Vec::new();
        for frame in 0..600 {
            plow.update(&mut roof, 1.0 / 60.0, &mut out, frame as f32 / 60.0);
        }
        assert!(plow.finished());
        assert!(roof.total_mass() < 300.0 * 20.0 * 0.6);
        assert!(!out.is_empty());
    }
}
