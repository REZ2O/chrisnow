//! Per-window uniform block (mirrors `Uniforms` in `shaders/common.wgsl`).

use wgpu::{Buffer, Queue};

use crate::overlay::sim::World;

pub const SIZE: u64 = 144;

#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct Uniforms {
    /// res.xy (DIP), dpr, time
    pub a: [f32; 4],
    /// wind, light, cursor_on, dt
    pub b: [f32; 4],
    /// cursor.xy, cursor velocity.xy
    pub c: [f32; 4],
    /// deposit_mul, frost, far_enabled, shimmer
    pub d: [f32; 4],
    /// clip x/y/w/h
    pub e: [f32; 4],
    /// emission targets
    pub f: [f32; 4],
    /// emission x origins
    pub g: [f32; 4],
    /// emission extents
    pub h: [f32; 4],
    /// roof_count, flags, seed, pad
    pub i: [u32; 4],
}

impl Uniforms {
    pub fn from_world(world: &World, dpr: f32, dt: f32, deposit_mul: f32) -> Self {
        let clip = world.env.clip;
        let (cx, cy, cw, ch) = match clip {
            Some(c) => (c.x, c.y, c.w, c.h),
            None => (0.0, 0.0, 0.0, 0.0),
        };
        let cursor_on = if world.cursor.inside { 1.0 } else { 0.0 };
        Self {
            a: [world.env.width, world.env.height, dpr, world.clock.t],
            b: [
                world.clock.wind,
                0.35 + 0.35 * world.clock.bury_level,
                cursor_on,
                dt,
            ],
            c: [world.cursor.x, world.cursor.y, world.cursor.vx, world.cursor.vy],
            d: [
                deposit_mul,
                world.frost,
                if world.ledges.windows.is_empty() { 0.0 } else { 1.0 },
                1.0,
            ],
            e: [cx, cy, cw, ch],
            f: [
                world.targets[0],
                world.targets[1],
                world.targets[2],
                0.0,
            ],
            g: [world.emit_x0[0], world.emit_x0[1], world.emit_x0[2], 0.0],
            h: [
                world.emit_extent[0],
                world.emit_extent[1],
                world.emit_extent[2],
                0.0,
            ],
            i: [(world.ledges.order.len() as u32 + 1).min(64), 0, 0, 0],
        }
    }

    pub fn write(&self, queue: &Queue, buffer: &Buffer, offset: u64) {
        queue.write_buffer(buffer, offset, as_bytes(std::slice::from_ref(self)));
    }
}

/// Reinterpret a slice of `#[repr(C)]` plain-old-data as bytes.
///
/// # Safety
/// Only used on types that are `Copy` and made entirely of `f32`/`u32` fields.
pub fn as_bytes<T>(slice: &[T]) -> &[u8] {
    unsafe {
        std::slice::from_raw_parts(
            slice.as_ptr() as *const u8,
            std::mem::size_of_val(slice),
        )
    }
}
