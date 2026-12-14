//! Sprite pipeline. Particle instances are written by the GPU `compose` pass; the
//! plow sprites are still built on the CPU into their own small batch.

use std::ops::Range;

use wgpu::util::DeviceExt;
use wgpu::{Buffer, BufferSlice, BufferUsages, Device, Queue, RenderPass, RenderPipeline};

use crate::overlay::sim::spawn::SpriteDraw;

/// Floats per instance: rect4 + rotz2 + pad2 + uv4 + color4.
pub const FLOATS: usize = 16;
pub const STRIDE: u64 = (FLOATS * 4) as u64;

pub struct Batch {
    pub buffer: Buffer,
    pub capacity: usize,
    pub len: usize,
    cpu: Vec<f32>,
}

impl Batch {
    pub fn new(device: &Device, capacity: usize, label: &str) -> Self {
        Self {
            buffer: create(device, capacity, label),
            capacity,
            len: 0,
            cpu: Vec::with_capacity(FLOATS),
        }
    }

    pub fn clear(&mut self) {
        self.cpu.clear();
        self.len = 0;
    }

    /// Push one sprite; silently dropped when the batch is full (the original does the same).
    pub fn push(&mut self, d: &SpriteDraw, uv: [f32; 4]) {
        if self.len >= self.capacity {
            return;
        }
        let c = &d.color;
        self.cpu.extend_from_slice(&[
            d.x, d.y, d.w, d.h, d.rot, d.z, 0.0, 0.0, uv[0], uv[1], uv[2], uv[3], c[0], c[1],
            c[2], c[3],
        ]);
        self.len += 1;
    }

    pub fn upload(&mut self, queue: &Queue) {
        if self.len > 0 {
            queue.write_buffer(&self.buffer, 0, super::uniform::as_bytes(&self.cpu));
        }
    }
}

fn create(device: &Device, capacity: usize, label: &str) -> Buffer {
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: super::uniform::as_bytes(&vec![0.0f32; capacity * FLOATS]),
        usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
    })
}

pub struct SpritePipeline {
    pub opaque: RenderPipeline,
    pub add: RenderPipeline,
    quad: Buffer,
    /// Plow parts and other CPU-built sprites.
    pub ledge: Batch,
}

impl SpritePipeline {
    pub fn new(
        device: &Device,
        layout: &wgpu::PipelineLayout,
        shader: &wgpu::ShaderModule,
        depth_format: wgpu::TextureFormat,
        format: wgpu::TextureFormat,
    ) -> Self {
        let quad = device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
            label: Some("sprite-quad"),
            contents: super::uniform::as_bytes(&[
                -0.5f32, -0.5, 0.5, -0.5, -0.5, 0.5, 0.5, 0.5,
            ]),
            usage: BufferUsages::VERTEX | BufferUsages::COPY_DST,
        });

        let buffers = [
            Some(wgpu::VertexBufferLayout {
                array_stride: 8,
                step_mode: wgpu::VertexStepMode::Vertex,
                attributes: &[wgpu::VertexAttribute {
                    format: wgpu::VertexFormat::Float32x2,
                    offset: 0,
                    shader_location: 0,
                }],
            }),
            Some(wgpu::VertexBufferLayout {
                array_stride: STRIDE,
                step_mode: wgpu::VertexStepMode::Instance,
                attributes: &[
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 0,
                        shader_location: 1,
                    },
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x2,
                        offset: 16,
                        shader_location: 2,
                    },
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 32,
                        shader_location: 3,
                    },
                    wgpu::VertexAttribute {
                        format: wgpu::VertexFormat::Float32x4,
                        offset: 48,
                        shader_location: 4,
                    },
                ],
            }),
        ];

        let make = |label: &str, blend: wgpu::BlendState| {
            device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
                label: Some(label),
                layout: Some(layout),
                vertex: wgpu::VertexState {
                    module: shader,
                    entry_point: Some("vs_sprite"),
                    compilation_options: Default::default(),
                    buffers: &buffers,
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
                    entry_point: Some("fs_sprite"),
                    compilation_options: Default::default(),
                    targets: &[Some(wgpu::ColorTargetState {
                        format,
                        blend: Some(blend),
                        write_mask: wgpu::ColorWrites::ALL,
                    })],
                }),
                multiview_mask: None,
                cache: None,
            })
        };

        let premul = wgpu::BlendState {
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
        };
        let additive = wgpu::BlendState {
            color: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
            alpha: wgpu::BlendComponent {
                src_factor: wgpu::BlendFactor::One,
                dst_factor: wgpu::BlendFactor::One,
                operation: wgpu::BlendOperation::Add,
            },
        };

        Self {
            opaque: make("sprite", premul),
            add: make("sprite-add", additive),
            quad,
            ledge: Batch::new(device, 512, "inst-ledge"),
        }
    }

    pub fn clear(&mut self) {
        self.ledge.clear();
    }

    pub fn push(&mut self, d: &SpriteDraw, atlas: &super::atlas::Atlas) {
        self.ledge.push(d, atlas.uv(d.region));
    }

    pub fn upload(&mut self, queue: &Queue) {
        self.ledge.upload(queue);
    }

    /// Draw a GPU-written instance region.
    pub fn draw_gpu(
        &self,
        pass: &mut RenderPass<'_>,
        slice: &BufferSlice<'_>,
        count: u32,
        additive: bool,
    ) {
        if count == 0 {
            return;
        }
        pass.set_pipeline(if additive { &self.add } else { &self.opaque });
        pass.set_vertex_buffer(0, self.quad.slice(..));
        pass.set_vertex_buffer(1, slice.clone());
        pass.draw(0..4, 0..count);
    }

    pub fn draw_ledge(&self, pass: &mut RenderPass<'_>) {
        if self.ledge.len == 0 {
            return;
        }
        pass.set_pipeline(&self.opaque);
        pass.set_vertex_buffer(0, self.quad.slice(..));
        pass.set_vertex_buffer(1, self.ledge.buffer.slice(..));
        pass.draw(0..4, 0..self.ledge.len as u32);
    }
}

/// Byte range of a region inside the shared instance buffer (documentation helper).
pub fn range_bytes(first_instance: u32, count: u32) -> Range<u64> {
    let begin = first_instance as u64 * STRIDE;
    begin..begin + count as u64 * STRIDE
}
