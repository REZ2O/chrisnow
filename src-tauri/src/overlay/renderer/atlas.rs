//! Procedural sprite atlas.
//!
//! The original paints this with Canvas2D (`doc/Frostline/src/overlay/engine/atlas.js`)
//! and ships a PNG. We paint the same regions in Rust so the build needs no Node
//! toolchain and no binary asset. Region rectangles match the original exactly, so
//! the UV table stays 1:1 with it.

use crate::overlay::sim::spawn::Region;

pub const ATLAS_W: u32 = 2048;
pub const ATLAS_H: u32 = 1024;

/// UV rectangle plus the pixel size (sprites scale in DIP, the ratio matters).
#[derive(Clone, Copy, Debug)]
pub struct UvRect {
    pub u0: f32,
    pub v0: f32,
    pub u1: f32,
    pub v1: f32,
    pub w: f32,
    pub h: f32,
}

pub struct Atlas {
    pub pixels: Vec<u8>,
    uvs: [UvRect; COUNT],
}

const COUNT: usize = Region::Wheel as usize + 1;

fn index(region: Region) -> usize {
    region as usize
}

impl Atlas {
    pub fn build() -> Self {
        let mut canvas = Canvas::new(ATLAS_W, ATLAS_H);
        let mut uvs = [UvRect {
            u0: 0.0,
            v0: 0.0,
            u1: 0.0,
            v1: 0.0,
            w: 1.0,
            h: 1.0,
        }; COUNT];

        let mut put = |canvas: &mut Canvas, region: Region, x: u32, y: u32, w: u32, h: u32| {
            uvs[index(region)] = UvRect {
                u0: (x as f32 + 0.5) / ATLAS_W as f32,
                v0: (y as f32 + 0.5) / ATLAS_H as f32,
                u1: (x as f32 + w as f32 - 0.5) / ATLAS_W as f32,
                v1: (y as f32 + h as f32 - 0.5) / ATLAS_H as f32,
                w: w as f32,
                h: h as f32,
            };
            canvas.region = (x, y, w, h);
            canvas.reset_clip();
        };

        // Same layout as `buildAtlas()` in the original.
        put(&mut canvas, Region::Plow, 0, 0, 512, 288);
        draw_plow(&mut canvas);
        put(&mut canvas, Region::Wheel, 540, 0, 112, 112);
        draw_wheel(&mut canvas);
        put(&mut canvas, Region::Flake, 680, 0, 64, 64);
        draw_flake(&mut canvas);
        put(&mut canvas, Region::Bokeh, 760, 0, 96, 96);
        draw_bokeh(&mut canvas);
        put(&mut canvas, Region::Crystal0, 880, 0, 128, 128);
        draw_crystal(&mut canvas, 0);
        put(&mut canvas, Region::Crystal1, 1030, 0, 128, 128);
        draw_crystal(&mut canvas, 1);
        put(&mut canvas, Region::Crystal2, 1180, 0, 128, 128);
        draw_crystal(&mut canvas, 2);
        put(&mut canvas, Region::Clump0, 1330, 0, 64, 64);
        draw_clump(&mut canvas, 0);
        put(&mut canvas, Region::Clump1, 1410, 0, 64, 64);
        draw_clump(&mut canvas, 1);
        put(&mut canvas, Region::Puff, 1490, 0, 128, 128);
        draw_puff(&mut canvas);
        put(&mut canvas, Region::Glow, 1640, 0, 128, 128);
        draw_glow(&mut canvas);
        put(&mut canvas, Region::Sparkle, 1790, 0, 96, 96);
        draw_sparkle(&mut canvas);
        put(&mut canvas, Region::Shadow, 540, 140, 160, 48);
        draw_shadow(&mut canvas);
        put(&mut canvas, Region::Beam, 720, 140, 256, 128);
        draw_beam(&mut canvas);

        Self {
            pixels: canvas.encode(),
            uvs,
        }
    }

    pub fn uv(&self, region: Region) -> [f32; 4] {
        let r = self.uvs[index(region)];
        [r.u0, r.v0, r.u1, r.v1]
    }

    pub fn size(&self, region: Region) -> (f32, f32) {
        let r = self.uvs[index(region)];
        (r.w, r.h)
    }
}

// --------------------------------------------------------------------------- canvas

#[derive(Clone, Copy)]
struct Grad {
    /// Straight RGBA at t = 0 and t = 1 (t runs along `axis`).
    a: [f32; 4],
    b: [f32; 4],
    /// 0 = along x, 1 = along y.
    axis: u8,
    t0: f32,
    t1: f32,
}

impl Grad {
    fn flat(c: [f32; 4]) -> Self {
        Self {
            a: c,
            b: c,
            axis: 0,
            t0: 0.0,
            t1: 1.0,
        }
    }

    fn v(a: [f32; 4], b: [f32; 4], t0: f32, t1: f32) -> Self {
        Self { a, b, axis: 1, t0, t1 }
    }

    fn h(a: [f32; 4], b: [f32; 4], t0: f32, t1: f32) -> Self {
        Self { a, b, axis: 0, t0, t1 }
    }

    fn eval(&self, x: f32, y: f32) -> [f32; 4] {
        let p = if self.axis == 0 { x } else { y };
        let t = ((p - self.t0) / (self.t1 - self.t0).max(1e-4)).clamp(0.0, 1.0);
        [
            self.a[0] + (self.b[0] - self.a[0]) * t,
            self.a[1] + (self.b[1] - self.a[1]) * t,
            self.a[2] + (self.b[2] - self.a[2]) * t,
            self.a[3] + (self.b[3] - self.a[3]) * t,
        ]
    }
}

struct Canvas {
    w: u32,
    h: u32,
    px: Vec<f32>,
    /// Current region origin + size (local drawing coordinates).
    region: (u32, u32, u32, u32),
    clip: Option<(f32, f32, f32, f32)>,
}

impl Canvas {
    fn new(w: u32, h: u32) -> Self {
        Self {
            w,
            h,
            px: vec![0.0; (w * h * 4) as usize],
            region: (0, 0, w, h),
            clip: None,
        }
    }

    fn reset_clip(&mut self) {
        self.clip = None;
    }

    fn in_clip(&self, x: f32, y: f32) -> bool {
        match self.clip {
            Some((cx, cy, cw, ch)) => x >= cx && y >= cy && x < cx + cw && y < cy + ch,
            None => true,
        }
    }

    /// Composite a premultiplied colour at atlas pixel coordinates.
    fn over(&mut self, ax: i32, ay: i32, src: [f32; 4]) {
        if src[3] <= 0.0005 {
            return;
        }
        if ax < 0 || ay < 0 || ax >= self.w as i32 || ay >= self.h as i32 {
            return;
        }
        let i = ((ay as u32 * self.w + ax as u32) * 4) as usize;
        let inv = 1.0 - src[3];
        self.px[i] = src[0] + self.px[i] * inv;
        self.px[i + 1] = src[1] + self.px[i + 1] * inv;
        self.px[i + 2] = src[2] + self.px[i + 2] * inv;
        self.px[i + 3] = src[3] + self.px[i + 3] * inv;
    }

    /// Composite at a coordinate local to the current atlas region.
    fn over_local(&mut self, x: i32, y: i32, src: [f32; 4]) {
        let (ox, oy, _, _) = self.region;
        self.over(ox as i32 + x, oy as i32 + y, src);
    }

    /// Anti-aliased line segment with round caps, in local coordinates.
    ///
    /// Canvas2D's `stroke()` has no direct equivalent here, so the snow crystals
    /// are traced as distance-to-segment coverage instead.
    fn line(&mut self, x0: f32, y0: f32, x1: f32, y1: f32, width: f32, color: [f32; 4]) {
        let (ox, oy, _, _) = self.region;
        let half = (width * 0.5).max(0.5);
        let x_start = (x0.min(x1) - half - 1.0).floor().max(0.0);
        let x_end = x0.max(x1) + half + 1.0;
        let y_start = (y0.min(y1) - half - 1.0).floor().max(0.0);
        let y_end = y0.max(y1) + half + 1.0;
        let dx = x1 - x0;
        let dy = y1 - y0;
        let len2 = (dx * dx + dy * dy).max(1e-4);
        let mut y = y_start;
        while y <= y_end {
            let mut x = x_start;
            while x <= x_end {
                if self.in_clip(x, y) {
                    let px = x + 0.5;
                    let py = y + 0.5;
                    let t = (((px - x0) * dx + (py - y0) * dy) / len2).clamp(0.0, 1.0);
                    let d = ((px - (x0 + dx * t)).powi(2) + (py - (y0 + dy * t)).powi(2)).sqrt();
                    let cov = (half + 0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        let mut c = color;
                        c[3] *= cov;
                        self.over(ox as i32 + x as i32, oy as i32 + y as i32, premul(c));
                    }
                }
                x += 1.0;
            }
            y += 1.0;
        }
    }

    /// Filled polygon (hexagon core of the crystals), anti-aliased by supersampling.
    fn hexagon(&mut self, cx: f32, cy: f32, r: f32, width: f32, color: [f32; 4]) {
        let mut ring = [(0.0f32, 0.0f32); 6];
        for (k, slot) in ring.iter_mut().enumerate() {
            let a = k as f32 * std::f32::consts::PI / 3.0;
            *slot = (cx + a.sin() * r, cy - a.cos() * r);
        }
        for k in 0..6 {
            let (x0, y0) = ring[k];
            let (x1, y1) = ring[(k + 1) % 6];
            self.line(x0, y0, x1, y1, width, color);
        }
    }

    /// Radial gradient disc, in region-local coordinates.
    fn disc(&mut self, cx: f32, cy: f32, r: f32, stops: &[(f32, [f32; 4])]) {
        let (ox, oy, _, _) = self.region;
        let x0 = (cx - r).floor().max(0.0);
        let x1 = (cx + r).ceil();
        let y0 = (cy - r).floor().max(0.0);
        let y1 = (cy + r).ceil();
        let mut y = y0;
        while y <= y1 {
            let mut x = x0;
            while x <= x1 {
                if self.in_clip(x, y) {
                    let d = ((x - cx).powi(2) + (y - cy).powi(2)).sqrt();
                    let aa = (r - d).clamp(0.0, 1.0);
                    if aa > 0.0 {
                        let t = (d / r).clamp(0.0, 1.0);
                        let mut c = sample(stops, t);
                        c[3] *= aa;
                        let c = premul(c);
                        self.over(ox as i32 + x as i32, oy as i32 + y as i32, c);
                    }
                }
                x += 1.0;
            }
            y += 1.0;
        }
    }

    /// Rounded rectangle with a gradient fill; local coordinates.
    fn rrect(&mut self, x: f32, y: f32, w: f32, h: f32, rad: f32, grad: Grad) {
        let (ox, oy, _, _) = self.region;
        let x0 = x.floor().max(0.0);
        let x1 = (x + w).ceil();
        let y0 = y.floor().max(0.0);
        let y1 = (y + h).ceil();
        let mut py = y0;
        while py <= y1 {
            let mut px = x0;
            while px <= x1 {
                if self.in_clip(px, py) {
                    let d = sd_rrect(px + 0.5, py + 0.5, x, y, w, h, rad);
                    let cov = (0.5 - d).clamp(0.0, 1.0);
                    if cov > 0.0 {
                        let mut c = grad.eval(px, py);
                        c[3] *= cov;
                        let c = premul(c);
                        self.over(ox as i32 + px as i32, oy as i32 + py as i32, c);
                    }
                }
                px += 1.0;
            }
            py += 1.0;
        }
    }

    /// Star / snowflake: `branches` spikes with a soft core.
    fn star(&mut self, cx: f32, cy: f32, r: f32, branches: f32, sharp: f32, color: [f32; 4]) {
        let (ox, oy, _, _) = self.region;
        let x0 = (cx - r).floor().max(0.0);
        let x1 = (cx + r).ceil();
        let y0 = (cy - r).floor().max(0.0);
        let y1 = (cy + r).ceil();
        let mut y = y0;
        while y <= y1 {
            let mut x = x0;
            while x <= x1 {
                if self.in_clip(x, y) {
                    let dx = x + 0.5 - cx;
                    let dy = y + 0.5 - cy;
                    let d = (dx * dx + dy * dy).sqrt();
                    if d < r {
                        let ang = dy.atan2(dx);
                        let lobe = (ang * branches * 0.5).cos().abs().powf(sharp);
                        let edge = r * (0.18 + 0.82 * lobe);
                        let core = 1.0 - (d / (r * 0.22)).min(1.0);
                        let cov = ((edge - d) * 0.9).clamp(0.0, 1.0) * (0.55 + 0.45 * core);
                        let mut c = color;
                        c[3] *= cov;
                        let c = premul(c);
                        self.over(ox as i32 + x as i32, oy as i32 + y as i32, c);
                    }
                }
                x += 1.0;
            }
            y += 1.0;
        }
    }

    fn encode(&self) -> Vec<u8> {
        let mut out = Vec::with_capacity(self.px.len());
        for p in self.px.chunks_exact(4) {
            let a = p[3].clamp(0.0, 1.0);
            let (r, g, b) = if a > 1e-4 {
                (
                    (p[0] / a).clamp(0.0, 1.0),
                    (p[1] / a).clamp(0.0, 1.0),
                    (p[2] / a).clamp(0.0, 1.0),
                )
            } else {
                (0.0, 0.0, 0.0)
            };
            out.push((r * 255.0).round() as u8);
            out.push((g * 255.0).round() as u8);
            out.push((b * 255.0).round() as u8);
            out.push((a * 255.0).round() as u8);
        }
        out
    }
}

fn sd_rrect(px: f32, py: f32, x: f32, y: f32, w: f32, h: f32, r: f32) -> f32 {
    let r = r.min(w * 0.5).min(h * 0.5);
    let cx = x + w * 0.5;
    let cy = y + h * 0.5;
    let qx = (px - cx).abs() - (w * 0.5 - r);
    let qy = (py - cy).abs() - (h * 0.5 - r);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - r
}

fn premul(c: [f32; 4]) -> [f32; 4] {
    [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]
}

fn sample(stops: &[(f32, [f32; 4])], t: f32) -> [f32; 4] {
    if stops.is_empty() {
        return [1.0, 1.0, 1.0, 1.0];
    }
    let mut prev = stops[0];
    for &next in stops.iter().skip(1) {
        if t <= next.0 {
            let span = (next.0 - prev.0).max(1e-4);
            let k = ((t - prev.0) / span).clamp(0.0, 1.0);
            return [
                prev.1[0] + (next.1[0] - prev.1[0]) * k,
                prev.1[1] + (next.1[1] - prev.1[1]) * k,
                prev.1[2] + (next.1[2] - prev.1[2]) * k,
                prev.1[3] + (next.1[3] - prev.1[3]) * k,
            ];
        }
        prev = next;
    }
    stops[stops.len() - 1].1
}

// --------------------------------------------------------------------------- sprites

fn draw_flake(c: &mut Canvas) {
    // Faint shadow halo so flakes read on white windows.
    c.disc(
        32.0,
        33.5,
        32.0,
        &[
            (0.0, [0.12, 0.18, 0.28, 0.20]),
            (0.55, [0.12, 0.18, 0.28, 0.09]),
            (1.0, [0.12, 0.18, 0.28, 0.0]),
        ],
    );
    // Core gradient reaches only 62% of the tile, exactly like the original
    // Canvas2D gradient, so a flake stays a soft speck instead of a white ball.
    c.disc(
        32.0,
        32.0,
        19.8,
        &[
            (0.0, [1.0, 1.0, 1.0, 1.0]),
            (0.45, [0.98, 0.99, 1.0, 0.95]),
            (0.8, [0.94, 0.97, 1.0, 0.42]),
            (1.0, [0.94, 0.97, 1.0, 0.0]),
        ],
    );
}

fn draw_bokeh(c: &mut Canvas) {
    c.disc(
        48.0,
        48.0,
        48.0,
        &[
            (0.0, [1.0, 1.0, 1.0, 0.9]),
            (0.5, [1.0, 1.0, 1.0, 0.55]),
            (0.82, [1.0, 1.0, 1.0, 0.18]),
            (1.0, [1.0, 1.0, 1.0, 0.0]),
        ],
    );
}

/// Six-armed snow crystal with side branches, matching the original atlas:
/// a dark blurred underlay, a soft white body and a crisp core line.
fn draw_crystal(c: &mut Canvas, variant: u32) {
    const TILE: f32 = 128.0;
    let cx = TILE * 0.5;
    let cy = TILE * 0.5;
    let radius = TILE * 0.43;
    let n_branches = 2 + variant as usize;

    // Deterministic LCG, same constants as the original atlas.
    let mut seed: u32 = 97 + variant * 31;
    let mut rnd = move || {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        seed as f32 / 4_294_967_296.0
    };
    let mut branches: Vec<(f32, f32, f32)> = Vec::with_capacity(n_branches);
    for i in 0..n_branches {
        let at = 0.28 + (i as f32 / n_branches as f32) * 0.55 + rnd() * 0.05;
        let len = (0.36 - i as f32 * 0.07 + rnd() * 0.06) * radius;
        let ang = if variant == 2 { 45.0 } else { 58.0 } * std::f32::consts::PI / 180.0;
        branches.push((at, len, ang));
    }

    let arms = |c: &mut Canvas, color: [f32; 4], width: f32, off_y: f32| {
        for k in 0..6 {
            let a = k as f32 * std::f32::consts::PI / 3.0;
            let (sa, ca) = (a.sin(), a.cos());
            let rot = |px: f32, py: f32| {
                (cx + px * ca - py * sa, cy + off_y + px * sa + py * ca)
            };
            let (tip_x, tip_y) = rot(0.0, -radius);
            c.line(cx, cy + off_y, tip_x, tip_y, width, color);
            for &(at, len, ang) in &branches {
                let y = -radius * at;
                let (bx, by) = rot(0.0, y);
                for side in [-1.0f32, 1.0] {
                    let (ex, ey) = rot(side * ang.sin() * len, y - ang.cos() * len);
                    c.line(bx, by, ex, ey, width * 0.82, color);
                }
            }
            if variant == 1 {
                // The original dots the arm tips of one variant.
                c.disc(
                    tip_x,
                    tip_y,
                    width * 0.9,
                    &[(0.0, color), (1.0, [color[0], color[1], color[2], 0.0])],
                );
            }
        }
        c.hexagon(cx, cy + off_y, radius * 0.14, width, color);
    };

    arms(c, [0.10, 0.16, 0.28, 0.22], TILE * 0.05, TILE * 0.02);
    arms(c, [0.80, 0.88, 1.0, 0.42], TILE * 0.055, 0.0);
    arms(c, [0.96, 0.99, 1.0, 0.95], TILE * 0.026, 0.0);
    c.disc(
        cx,
        cy,
        radius * 0.42,
        &[
            (0.0, [1.0, 1.0, 1.0, 0.5]),
            (0.6, [0.95, 0.98, 1.0, 0.16]),
            (1.0, [0.95, 0.98, 1.0, 0.0]),
        ],
    );
}

fn draw_clump(c: &mut Canvas, variant: u32) {
    // Lumpy blob: a disc whose edge wobbles with a few harmonics.
    let (ox, oy, w, h) = c.region;
    let _ = (ox, oy);
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let r = w as f32 * 0.47;
    let phase = variant as f32 * 1.7;
    let mut y = 0.0;
    while y < h as f32 {
        let mut x = 0.0;
        while x < w as f32 {
            let dx = x + 0.5 - cx;
            let dy = y + 0.5 - cy;
            let d = (dx * dx + dy * dy).sqrt();
            let ang = dy.atan2(dx);
            let edge = r
                * (1.0
                    + 0.10 * (ang * 3.0 + phase).sin()
                    + 0.06 * (ang * 5.0 - phase).cos()
                    + 0.04 * (ang * 9.0).sin());
            let cov = (edge - d).clamp(0.0, 1.0);
            if cov > 0.0 {
                let t = (d / edge).clamp(0.0, 1.0);
                let mut col = [
                    1.0 - 0.12 * t,
                    1.0 - 0.10 * t,
                    1.0 - 0.04 * t,
                    0.98 - 0.5 * t * t,
                ];
                col[3] *= cov;
                c.over_local(x as i32, y as i32, premul(col));
            }
            x += 1.0;
        }
        y += 1.0;
    }
}

fn draw_puff(c: &mut Canvas) {
    c.disc(
        64.0,
        64.0,
        63.0,
        &[
            (0.0, [1.0, 1.0, 1.0, 0.55]),
            (0.45, [0.98, 0.99, 1.0, 0.30]),
            (0.8, [0.96, 0.98, 1.0, 0.10]),
            (1.0, [0.96, 0.98, 1.0, 0.0]),
        ],
    );
    c.disc(
        52.0,
        58.0,
        34.0,
        &[
            (0.0, [1.0, 1.0, 1.0, 0.30]),
            (1.0, [1.0, 1.0, 1.0, 0.0]),
        ],
    );
}

fn draw_glow(c: &mut Canvas) {
    c.disc(
        64.0,
        64.0,
        64.0,
        &[
            (0.0, [1.0, 0.97, 0.85, 0.85]),
            (0.3, [1.0, 0.94, 0.72, 0.45]),
            (0.7, [1.0, 0.9, 0.6, 0.14]),
            (1.0, [1.0, 0.9, 0.6, 0.0]),
        ],
    );
}

fn draw_sparkle(c: &mut Canvas) {
    c.star(48.0, 48.0, 44.0, 2.0, 0.12, [1.0, 1.0, 1.0, 0.85]);
    c.disc(
        48.0,
        48.0,
        12.0,
        &[
            (0.0, [1.0, 1.0, 1.0, 1.0]),
            (1.0, [1.0, 1.0, 1.0, 0.0]),
        ],
    );
}

fn draw_shadow(c: &mut Canvas) {
    // Elliptical contact shadow, squashed vertically.
    let (_, _, w, h) = c.region;
    let cx = w as f32 * 0.5;
    let cy = h as f32 * 0.5;
    let rx = w as f32 * 0.5;
    let ry = h as f32 * 0.5;
    let mut y = 0.0;
    while y < h as f32 {
        let mut x = 0.0;
        while x < w as f32 {
            let dx = (x + 0.5 - cx) / rx;
            let dy = (y + 0.5 - cy) / ry;
            let d = (dx * dx + dy * dy).sqrt();
            let cov = (1.0 - d).clamp(0.0, 1.0).powf(1.6);
            if cov > 0.002 {
                let col = [0.06 * cov, 0.09 * cov, 0.16 * cov, 0.38 * cov];
                c.over_local(x as i32, y as i32, col);
            }
            x += 1.0;
        }
        y += 1.0;
    }
}

fn draw_beam(c: &mut Canvas) {
    // Headlight cone: bright at the left edge, fading to the right and downwards.
    let (_, _, w, h) = c.region;
    let mut y = 0.0;
    while y < h as f32 {
        let mut x = 0.0;
        while x < w as f32 {
            let u = x / w as f32;
            let v = (y / h as f32 - 0.5).abs() * 2.0;
            let spread = (1.0 - v.powf(1.4)).clamp(0.0, 1.0);
            let falloff = (1.0 - u).powf(1.8);
            let a = 0.42 * spread * falloff;
            if a > 0.003 {
                c.over_local(x as i32, y as i32, [a * 1.0, a * 0.96, a * 0.78, a]);
            }
            x += 1.0;
        }
        y += 1.0;
    }
}

/// Plow side view, 64 × 36 design units at 8 px per unit (the original's `PS`).
fn draw_plow(c: &mut Canvas) {
    const S: f32 = 8.0;
    let red_top = [1.0, 0.42, 0.36, 1.0];
    let red_bottom = [0.65, 0.07, 0.10, 1.0];
    let outline = [0.18, 0.06, 0.08, 1.0];

    let rr = |c: &mut Canvas, x: f32, y: f32, w: f32, h: f32, rad: f32, grad: Grad| {
        c.rrect(x * S, y * S, w * S, h * S, rad * S, grad);
    };

    // Chassis with an outline pass first.
    rr(c, 1.6, 12.6, 53.0, 21.6, 3.2, Grad::flat(outline));
    rr(
        c,
        1.8,
        12.8,
        52.6,
        21.2,
        3.0,
        Grad::v(red_top, red_bottom, 12.8 * S, 34.0 * S),
    );

    // Cab.
    rr(c, 26.8, 3.8, 19.8, 21.0, 2.6, Grad::flat(outline));
    rr(
        c,
        27.0,
        4.0,
        19.4,
        20.6,
        2.4,
        Grad::v(red_top, red_bottom, 4.0 * S, 25.0 * S),
    );

    // Windscreen.
    rr(c, 30.2, 6.4, 14.2, 9.0, 1.4, Grad::flat([0.16, 0.18, 0.21, 1.0]));
    rr(
        c,
        30.4,
        6.6,
        13.8,
        8.6,
        1.3,
        Grad::h([0.85, 0.95, 1.0, 1.0], [0.31, 0.56, 0.77, 1.0], 30.4 * S, 44.2 * S),
    );
    // B-pillar.
    rr(c, 36.6, 6.7, 1.0, 8.4, 0.3, Grad::flat([0.76, 0.10, 0.12, 1.0]));

    // Hood + grille.
    rr(
        c,
        46.0,
        13.4,
        8.8,
        11.4,
        1.6,
        Grad::v(red_top, red_bottom, 13.4 * S, 24.8 * S),
    );
    rr(c, 52.7, 18.2, 1.9, 5.4, 0.4, Grad::flat([0.12, 0.13, 0.15, 1.0]));

    // Tail light and side marker.
    rr(c, 3.1, 12.2, 1.2, 3.2, 0.4, Grad::flat([1.0, 0.16, 0.10, 1.0]));
    rr(c, 23.2, 19.2, 2.2, 1.0, 0.4, Grad::flat([1.0, 0.68, 0.10, 1.0]));

    // Door seam hint.
    rr(c, 30.3, 16.3, 0.25, 7.6, 0.1, Grad::flat([0.43, 0.04, 0.06, 0.65]));

    // Wheel arches + mud flap.
    c.disc(13.5 * S, 28.0 * S, 6.6 * S, &[(0.0, [0.09, 0.10, 0.12, 1.0])]);
    c.disc(45.0 * S, 28.0 * S, 6.6 * S, &[(0.0, [0.09, 0.10, 0.12, 1.0])]);
    rr(c, 21.6, 24.0, 1.4, 6.6, 0.4, Grad::flat([0.10, 0.11, 0.13, 1.0]));

    // Beacon.
    rr(c, 33.2, 3.0, 4.6, 1.2, 0.4, Grad::flat([0.16, 0.18, 0.21, 1.0]));
    c.disc(
        35.5 * S,
        2.8 * S,
        2.2 * S,
        &[
            (0.0, [1.0, 0.96, 0.78, 1.0]),
            (0.35, [1.0, 0.76, 0.23, 1.0]),
            (1.0, [0.88, 0.47, 0.00, 0.9]),
        ],
    );

    // Headlight.
    c.disc(
        53.6 * S,
        16.6 * S,
        1.4 * S,
        &[
            (0.0, [1.0, 1.0, 1.0, 1.0]),
            (0.6, [1.0, 0.95, 0.72, 1.0]),
            (1.0, [0.88, 0.71, 0.29, 1.0]),
        ],
    );

    // Blade arm.
    rr(c, 54.0, 20.4, 4.6, 2.2, 0.6, Grad::flat([0.23, 0.25, 0.29, 1.0]));
    rr(c, 54.0, 25.2, 4.6, 1.8, 0.6, Grad::flat([0.23, 0.25, 0.29, 1.0]));

    // Moldboard.
    rr(
        c,
        56.4,
        11.6,
        7.4,
        22.4,
        1.0,
        Grad::flat([0.10, 0.12, 0.15, 1.0]),
    );
    rr(
        c,
        56.6,
        11.8,
        7.0,
        22.0,
        0.9,
        Grad::h(
            [0.17, 0.20, 0.24, 1.0],
            [0.55, 0.62, 0.70, 1.0],
            56.6 * S,
            62.0 * S,
        ),
    );
    // Hazard stripes on the top lip.
    let mut i = 0;
    while i < 7 {
        let x = 56.6 + i as f32 * 1.0;
        let col = if i % 2 == 0 {
            [1.0, 0.80, 0.10, 1.0]
        } else {
            [0.11, 0.12, 0.14, 1.0]
        };
        rr(c, x, 11.8, 1.0, 2.1, 0.2, Grad::flat(col));
        i += 1;
    }
    // Cutting edge.
    rr(c, 57.0, 32.4, 6.6, 1.3, 0.4, Grad::flat([0.79, 0.83, 0.87, 1.0]));
    // Highlight down the mouldboard.
    rr(c, 62.4, 13.2, 0.5, 19.0, 0.25, Grad::flat([0.93, 0.96, 1.0, 0.7]));
    // Bolts.
    for y in [16.5f32, 22.5, 28.5] {
        c.disc(57.6 * S, y * S, 0.45 * S, &[(0.0, [0.85, 0.89, 0.93, 1.0])]);
    }
}

fn draw_wheel(c: &mut Canvas) {
    let (_, _, w, _) = c.region;
    let s = w as f32 / 14.0;
    let cxy = w as f32 * 0.5;
    // Tyre.
    c.disc(
        cxy,
        cxy,
        6.0 * s,
        &[
            (0.0, [0.23, 0.26, 0.29, 1.0]),
            (0.7, [0.12, 0.14, 0.16, 1.0]),
            (1.0, [0.05, 0.06, 0.07, 1.0]),
        ],
    );
    // Tread blocks.
    for k in 0..14 {
        let a = k as f32 / 14.0 * std::f32::consts::TAU;
        let x = cxy + a.cos() * 5.55 * s - 0.55 * s;
        let y = cxy + a.sin() * 5.55 * s - 0.6 * s;
        c.rrect(x, y, 1.1 * s, 1.2 * s, 0.3 * s, Grad::flat([0.04, 0.05, 0.06, 1.0]));
    }
    // Rim.
    c.disc(
        cxy,
        cxy,
        3.3 * s,
        &[
            (0.0, [0.95, 0.96, 0.98, 1.0]),
            (0.5, [0.72, 0.76, 0.80, 1.0]),
            (1.0, [0.49, 0.53, 0.58, 1.0]),
        ],
    );
    c.disc(cxy, cxy, 2.55 * s, &[(0.0, [0.84, 0.16, 0.16, 1.0])]);
    // Lug nuts.
    for k in 0..5 {
        let a = k as f32 / 5.0 * std::f32::consts::TAU;
        c.disc(
            cxy + a.cos() * 1.7 * s,
            cxy + a.sin() * 1.7 * s,
            0.42 * s,
            &[(0.0, [0.93, 0.95, 0.96, 1.0])],
        );
    }
    c.disc(cxy, cxy, 0.9 * s, &[(0.0, [0.16, 0.18, 0.21, 1.0])]);
    c.disc(
        cxy - 0.3 * s,
        cxy - 0.3 * s,
        0.3 * s,
        &[(0.0, [1.0, 1.0, 1.0, 0.7])],
    );
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atlas_is_opaque_where_expected() {
        let atlas = Atlas::build();
        assert_eq!(atlas.pixels.len(), (ATLAS_W * ATLAS_H * 4) as usize);
        let uv = atlas.uv(Region::Flake);
        assert!(uv[0] > 0.0 && uv[2] < 1.0);
        assert!(uv[2] > uv[0] && uv[3] > uv[1]);
    }

    #[test]
    fn every_region_has_pixels() {
        // A region that paints at the canvas origin instead of its own rect is
        // invisible at runtime (this is how the snow clumps got lost once).
        let atlas = Atlas::build();
        let regions = [
            (Region::Flake, 680u32, 0u32, 64u32, 64u32),
            (Region::Bokeh, 760, 0, 96, 96),
            (Region::Crystal0, 880, 0, 128, 128),
            (Region::Crystal1, 1030, 0, 128, 128),
            (Region::Crystal2, 1180, 0, 128, 128),
            (Region::Clump0, 1330, 0, 64, 64),
            (Region::Clump1, 1410, 0, 64, 64),
            (Region::Puff, 1490, 0, 128, 128),
            (Region::Glow, 1640, 0, 128, 128),
            (Region::Sparkle, 1790, 0, 96, 96),
            (Region::Shadow, 540, 140, 160, 48),
            (Region::Beam, 720, 140, 256, 128),
        ];
        for (name, x, y, w, h) in regions {
            let mut peak = 0u8;
            for row in y..y + h {
                for col in x..x + w {
                    let i = ((row * ATLAS_W + col) * 4 + 3) as usize;
                    peak = peak.max(atlas.pixels[i]);
                }
            }
            assert!(peak > 12, "{name:?} region is empty (alpha peak {peak})");
        }
    }
}
