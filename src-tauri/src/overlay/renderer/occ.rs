//! Window-rectangle occluders: depth-only geometry, rebuilt from the snapshot each frame.

use wgpu::util::DeviceExt;
use wgpu::{Buffer, BufferUsages, Device, Queue, RenderPass, RenderPipeline};

use crate::overlay::sim::World;

pub const FLOATS: usize = 3;
const START_CAPACITY: usize = 256 * 6;

pub struct Occ {
    pub buffer: Buffer,
    pub pipeline: RenderPipeline,
    pub capacity: usize,
    pub count: u32,
    data: Vec<f32>,
}

impl Occ {
    pub fn new(
        device: &Device,
        layout: &wgpu::PipelineLayout,
        shader: &wgpu::ShaderModule,
        depth_format: wgpu::TextureFormat,
        format: wgpu::TextureFormat,
    ) -> Self {
        let buffer = create(device, START_CAPACITY, "occ");
        let pipeline = device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
            label: Some("occ"),
            layout: Some(layout),
            vertex: wgpu::VertexState {
                module: shader,
                entry_point: Some("vs_occ"),
                compilation_options: Default::default(),
                buffers: &[Some(wgpu::VertexBufferLayout {
                    array_stride: (FLOATS * 4) as u64,
                    step_mode: wgpu::VertexStepMode::Vertex,
                    attributes: &[wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x3,
                        offset: 0,
                        shader_location: 0,
                    }],
                })],
            },
            primitive: wgpu::PrimitiveState {
                topology: wgpu::PrimitiveTopology::TriangleList,
                cull_mode: None,
                ..Default::default()
            },
            depth_stencil: Some(wgpu::DepthStencilState {
                format: depth_format,
                depth_write_enabled: Some(true),
                depth_compare: Some(wgpu::CompareFunction::LessEqual),
                stencil: Default::default(),
                bias: Default::default(),
            }),
            multisample: Default::default(),
            fragment: Some(wgpu::FragmentState {
                module: shader,
                entry_point: Some("fs_occ"),
                compilation_options: Default::default(),
                targets: &[Some(wgpu::ColorTargetState {
                    format,
                    blend: None,
                    write_mask: wgpu::ColorWrites::empty(),
                })],
            }),
            multiview_mask: None,
            cache: None,
        });
        Self {
            buffer,
            pipeline,
            capacity: START_CAPACITY,
            count: 0,
            data: Vec::with_capacity(START_CAPACITY * FLOATS),
        }
    }

    /// Rebuild the quads from the window list (front-to-back).
    pub fn build(&mut self, world: &World, device: &Device) {
        self.data.clear();
        for win in &world.ledges.windows {
            let r = win.rect;
            if r.w <= 1.0 || r.h <= 1.0 {
                continue;
            }
            let z = 0.02 + (win.z.min(600) as f32) * 0.0015;
            let (x0, y0, x1, y1) = (r.x, r.y, r.right(), r.bottom());
            quad(&mut self.data, x0, y0, x1, y1, z);
        }
        self.count = (self.data.len() / FLOATS) as u32;
        if self.data.len() + FLOATS * 6 > self.capacity * FLOATS {
            self.capacity = (self.capacity * 2).max(self.data.len() / FLOATS);
            self.buffer = create(device, self.capacity, "occ");
        }
    }

    pub fn upload(&mut self, queue: &Queue) {
        if self.count > 0 {
            queue.write_buffer(&self.buffer, 0, super::uniform::as_bytes(&self.data));
        }
    }

    pub fn draw(&self, pass: &mut RenderPass<'_>) {
        if self.count == 0 {
            return;
        }
        pass.set_pipeline(&self.pipeline);
        pass.set_vertex_buffer(0, self.buffer.slice(..));
        pass.draw(0..self.count, 0..1);
    }
}

fn quad(out: &mut Vec<f32>, x0: f32, y0: f32, x1: f32, y1: f32, z: f32) {
    let p = [(x0, y0), (x1, y0), (x1, y1), (x0, y0), (x1, y1), (x0, y1)];
    for (x, y) in p {
        out.push(x);
        out.push(y);
        out.push(z);
    }
}

fn create(device: &Device, vertices: usize, label: &str) -> Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: super::uniform::as_bytes(&vec![0.0f32; vertices * FLOATS]),
        usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
    })
}
