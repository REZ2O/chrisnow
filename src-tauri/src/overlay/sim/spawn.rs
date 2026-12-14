//! Sprite and spawn-request types shared by the simulation and the renderer.

/// Atlas regions (layout matches `renderer::atlas`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Region {
    Flake,
    Crystal0,
    Crystal1,
    Crystal2,
    Bokeh,
    Clump0,
    Clump1,
    Puff,
    Glow,
    Sparkle,
    Shadow,
    Beam,
    Plow,
    Wheel,
}

/// A quad to draw this frame, in DIP.
#[derive(Clone, Copy, Debug)]
pub struct SpriteDraw {
    /// Centre of the sprite.
    pub x: f32,
    pub y: f32,
    /// Negative width mirrors horizontally (the original uses this trick).
    pub w: f32,
    pub h: f32,
    pub rot: f32,
    pub z: f32,
    pub region: Region,
    /// Premultiplied RGBA.
    pub color: [f32; 4],
}

impl SpriteDraw {
    pub fn new(x: f32, y: f32, w: f32, h: f32, rot: f32, z: f32, region: Region, color: [f32; 4]) -> Self {
        let [r, g, b, a] = color;
        Self {
            x,
            y,
            w,
            h,
            rot,
            z,
            region,
            color: [r * a, g * a, b * a, a],
        }
    }
}

/// Particle kinds (identical numbering to the original).
pub const KIND_FAR: u32 = 0;
pub const KIND_MID: u32 = 1;
pub const KIND_NEAR: u32 = 2;
pub const KIND_CLUMP: u32 = 3;
pub const KIND_POWDER: u32 = 4;
pub const KIND_SMOKE: u32 = 5;
pub const KIND_SPARK: u32 = 6;

/// A request to spawn particles, produced by the CPU and expanded on the GPU.
#[derive(Clone, Copy, Debug)]
pub struct SpawnRequest {
    pub kind: u32,
    pub x: f32,
    pub y: f32,
    pub vx: f32,
    pub vy: f32,
    pub size: f32,
    pub jitter: f32,
    pub mass: f32,
    pub z: f32,
    pub n: u32,
}

impl SpawnRequest {
    pub fn new(kind: u32, x: f32, y: f32, vx: f32, vy: f32, size: f32, n: u32) -> Self {
        Self {
            kind,
            x,
            y,
            vx,
            vy,
            size,
            jitter: 0.0,
            mass: 0.0,
            z: 0.0,
            n,
        }
    }
}
