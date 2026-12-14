//! Snow drift geometry: two vertices per height-field column, one triangle
//! strip per ledge (ports the original's `buildPiles`).

use wgpu::util::DeviceExt;
use wgpu::{Buffer, BufferUsages, Device, Queue, RenderPass, RenderPipeline};

use crate::overlay::sim::roof::{Roof, RoofKind, CELL};
use crate::overlay::sim::World;

pub const FLOATS: usize = 7;

/// DIP above the crust reserved for AA + halo.
const FEATHER: f32 = 2.6;
/// DIP below the ledge for the contact shadow.
const SHADOW: f32 = 6.0;

pub struct Pile {
    pub pipeline: RenderPipeline,
    pub buffer: Buffer,
    pub capacity: usize,
    pub vertices: u32,
    /// One triangle strip per roof: (first vertex, vertex count). Strips must
    /// never be joined, otherwise neighbouring roofs get bridged by a huge
    /// triangle across the screen.
    ranges: Vec<(u32, u32)>,
    data: Vec<f32>,
}

impl Pile {
    pub fn new(
        device: &Device,
        layout: &wgpu::PipelineLayout,
        shader: &wgpu::ShaderModule,
        depth_format: wgpu::TextureFormat,
        format: wgpu::TextureFormat,
    ) -> Self {
        let capacity = 4096;
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("pile"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_pile"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: (FLOATS * 4) as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x3,
                            offset: 0,
                            shader_location: 0,
                        },
                        wgpu::VertexAttribute {
                            format: wgpu::VertexFormat::Float32x4,
                            offset: 12,
                            shader_location: 1,
                        },
                    ],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleStrip,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(false),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_pile"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: Some(wgpu::BlendState {
                        color: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                        alpha: wgpu::BlendComponent {
                            src_factor: wgpu::BlendFactor::One,
                            dst_factor: wgpu::BlendFactor::OneMinusSrcAlpha,
                            operation: wgpu::BlendOperation::Add,
                        },
                    }),
                    write_mask: wgpu::ColorWrites::ALL,
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            pipeline,
            buffer: create(device, capacity),
            capacity,
            vertices: 0,
            ranges: Vec::with_capacity(64),
            data: Vec::with_capacity(capacity * FLOATS),
        }
    }

    pub fn build(&mut self, world: &World, device: &Device) {
        let roofs = world.ledges.render_order();
        geometry(&roofs, world.env.width, &mut self.data, &mut self.ranges);
        let verts = self.data.len() / FLOATS;
        let mut columns = verts / 2 + 16;
        while self.data.len() > self.capacity * FLOATS {
            columns *= 2;
            self.capacity = columns.max(self.capacity * 2);
            self.buffer = create(device, self.capacity);
        }
        self.vertices = verts as u32;
    }

    pub fn upload(&mut self, queue: &Queue) {
        if self.vertices > 0 {
            queue.write_buffer(&self.buffer, 0, super::uniform::as_bytes(&self.data));
        }
    }

    pub fn draw(&self, pass: &mut RenderPass<'_>) {
        if self.vertices == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        for (first, count) in &self.ranges {
            pass.draw(*first..first + count, 0..1);
        }
    }
}

/// Emit one strip per ledge with snow on it. Each strip is a separate draw
/// range: joining them into one `TRIANGLE_STRIP` bridges neighbouring ledges
/// with huge triangles across the screen.
fn geometry(roofs: &[&Roof], width: f32, data: &mut Vec<f32>, ranges: &mut Vec<(u32, u32)>) {
    data.clear();
    ranges.clear();
    for roof in roofs {
        if !(roof.peak > 0.05) {
            continue;
        }
        let first = (data.len() / FLOATS) as u32;
        emit_roof(roof, width, data);
        let count = (data.len() / FLOATS) as u32 - first;
        if count >= 4 {
            ranges.push((first, count));
        }
    }
}

fn emit_roof(roof: &Roof, width: f32, data: &mut Vec<f32>) {
    let n = roof.n;
    if n == 0 || roof.w <= 0.5 {
        return;
    }
    let z = roof.depth;
    let is_win = roof.kind == RoofKind::Window;
    let end_fade = roof.radius + 7.0;
    // Columns that are off-screen (windows straddling a display edge).
    let i0 = (((-roof.x - 4.0) / CELL).floor().max(0.0)) as usize;
    let i1 = (((width - roof.x + 4.0) / CELL).ceil()).min((n - 1) as f32);
    if i1 <= i0 as f32 {
        return;
    }
    let i1 = i1 as usize;
    for i in i0..=i1 {
        let lx = roof.col_x(i);
        let x = roof.x + lx;
        let base = roof.y + roof.drop[i];
        let raw = roof.h[i];
        let lump = roof.lumps[i];
        let hv = if raw > 0.01 {
            raw + raw.min(22.0) * lump + raw.min(3.0) * lump * 2.4
        } else {
            0.0
        };
        let hl = if i > 0 {
            roof.h[i - 1] - roof.drop[i - 1]
        } else {
            raw - roof.drop[i]
        };
        let hr = if i < n - 1 {
            roof.h[i + 1] - roof.drop[i + 1]
        } else {
            raw - roof.drop[i]
        };
        let slope = (hr - hl) / (2.0 * CELL);
        // Snow drapes over the front edge of the ledge in rounded lobes.
        let mut ov = 0.0;
        if is_win && raw > 0.3 {
            let fade = (lx / end_fade).min((roof.w - lx) / end_fade).min(1.0);
            ov = (raw * 0.4).min(6.5) * roof.drips[i] * fade.max(0.0);
        }
        let th = hv + ov;
        // Top vertex (just above the crust).
        data.extend_from_slice(&[x, base - hv - FEATHER, z, -FEATHER, th, slope, lx]);
        // Bottom vertex (below the ledge, for the contact shadow).
        data.extend_from_slice(&[x, base + ov + SHADOW, z, th + SHADOW, th, slope, lx]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn snowy(id: u32, x: f32, y: f32, w: f32) -> Roof {
        let mut roof = Roof::window(id, x, y, w, 6.0);
        for i in 0..20 {
            roof.deposit((i as f32 + 0.5) * CELL * 2.0, 8.0, 3.0);
        }
        roof.accumulate_stats();
        roof
    }

    #[test]
    fn each_ledge_is_its_own_strip() {
        let a = snowy(1, 100.0, 300.0, 220.0);
        let b = snowy(2, 900.0, 120.0, 200.0);
        let mut data = Vec::new();
        let mut ranges = Vec::new();
        geometry(&[&a, &b], 2560.0, &mut data, &mut ranges);
        assert_eq!(ranges.len(), 2, "one strip per snowy ledge");
        for (first, count) in &ranges {
            let verts = &data[*first as usize * FLOATS..(*first + count) as usize * FLOATS];
            let xs: Vec<f32> = verts.chunks_exact(FLOATS).map(|v| v[0]).collect();
            let span = xs.iter().cloned().fold(f32::MIN, f32::max)
                - xs.iter().cloned().fold(f32::MAX, f32::min);
            assert!(span < 260.0, "strip must not span two ledges, got {span}");
        }
    }

    #[test]
    fn snow_sits_above_the_ledge_line() {
        let a = snowy(1, 100.0, 300.0, 220.0);
        let mut data = Vec::new();
        let mut ranges = Vec::new();
        geometry(&[&a], 2560.0, &mut data, &mut ranges);
        assert_eq!(ranges.len(), 1);
        // Top vertex of the first column: FEATHER above the crust, which is
        // above the ledge line by roughly the deposited height.
        let top = data[1];
        assert!(top < 300.0, "top {top} should sit above the ledge at 300");
        assert!(top > 300.0 - 24.0 - FEATHER - 1.0, "top {top} too high");
        // Bottom vertex: SHADOW below the ledge, so the strip covers the line.
        let bottom = data[FLOATS + 1];
        assert!(bottom > 300.0, "bottom {bottom} should sit below the ledge");
    }
}

fn create(device: &Device, columns: usize) -> Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some("pile"),
        contents: super::uniform::as_bytes(&vec![0.0f32; columns * 2 * FLOATS]),
        usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
    })
}
