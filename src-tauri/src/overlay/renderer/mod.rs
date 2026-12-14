//! wgpu device, shared pipelines and the per-window render target.

pub mod atlas;
pub mod frost;
pub mod gpu_particles;
pub mod occ;
pub mod pile;
pub mod sprite;
#[cfg(test)]
mod shader_tests;
pub mod uniform;

use wgpu::{Device, Queue, TextureFormat, TextureView};

use crate::overlay::sim::World;

pub const DEPTH_FORMAT: TextureFormat = TextureFormat::Depth32Float;
pub const TARGET_FORMAT: TextureFormat = TextureFormat::Bgra8UnormSrgb;

/// Creates the wgpu instance with DirectComposition-backed swapchains so the
/// surface alpha actually reaches the desktop.
pub fn instance() -> wgpu::Instance {
    let mut desc = wgpu::InstanceDescriptor::new_without_display_handle();
    desc.backends = wgpu::Backends::DX12 | wgpu::Backends::VULKAN;
    desc.backend_options.dx12.presentation_system = wgpu::Dx12SwapchainKind::DxgiFromVisual;
    desc.backend_options.vulkan.swapchain_kind = wgpu::VulkanSwapchainKind::DxgiFromVisual;
    wgpu::Instance::new(desc)
}

pub struct View {
    pub surface: wgpu::Surface<'static>,
    pub config: wgpu::SurfaceConfiguration,
    pub particles: gpu_particles::Particles,
    depth: TextureView,
    uniform: wgpu::Buffer,
    bind_group: wgpu::BindGroup,
    size: (u32, u32),
}

impl View {
    pub fn new(gpu: &Gpu, surface: wgpu::Surface<'static>, width: u32, height: u32) -> Result<Self, String> {
        let caps = surface.get_capabilities(&gpu.adapter);
        if !caps.alpha_modes.contains(&wgpu::CompositeAlphaMode::PreMultiplied) {
            log::error!(
                "surface does not offer premultiplied alpha ({:?}); transparency will fail",
                caps.alpha_modes
            );
            return Err("no premultiplied alpha mode".into());
        }
        let format = if caps.formats.contains(&TARGET_FORMAT) {
            TARGET_FORMAT
        } else {
            *caps.formats.first().ok_or("surface offers no formats")?
        };
        let mut config = surface
            .get_default_config(&gpu.adapter, width.max(1), height.max(1))
            .ok_or("surface does not support this size")?;
        config.format = format;
        config.alpha_mode = wgpu::CompositeAlphaMode::PreMultiplied;
        config.present_mode = wgpu::PresentMode::Fifo;
        config.desired_maximum_frame_latency = 2;
        config.usage = wgpu::TextureUsages::RENDER_ATTACHMENT;
        surface.configure(&gpu.device, &config);

        let depth = create_depth(&gpu.device, config.width, config.height);
        let uniform = gpu.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("uniforms"),
            size: uniform::SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let bind_group = gpu.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("frame"),
            layout: &gpu.bgl,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: uniform.as_entire_binding(),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::TextureView(&gpu.atlas_view),
                },
                wgpu::BindGroupEntry {
                    binding: 2,
                    resource: wgpu::BindingResource::Sampler(&gpu.sampler),
                },
            ],
        });

        let particles = gpu_particles::Particles::new(
            &gpu.device,
            &gpu.bgl,
            &uniform,
            &gpu.atlas_view,
            &gpu.sampler,
        );

        Ok(Self {
            surface,
            config,
            particles,
            depth,
            uniform,
            bind_group,
            size: (width, height),
        })
    }

    /// Deposits produced by the GPU two frames ago.
    pub fn take_deposits(&mut self, device: &Device) -> Vec<crate::overlay::sim::Deposit> {
        self.particles.take_deposits(device)
    }

    pub fn resize(&mut self, device: &Device, width: u32, height: u32) {
        if self.size == (width, height) || width == 0 || height == 0 {
            return;
        }
        self.config.width = width;
        self.config.height = height;
        self.surface.configure(device, &self.config);
        self.depth = create_depth(device, width, height);
        self.size = (width, height);
    }
}

fn create_depth(device: &Device, width: u32, height: u32) -> TextureView {
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("depth"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        texture_binding_view_dimension: None,
        view_formats: &[],
    });
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}

pub struct Gpu {
    pub device: Device,
    pub queue: Queue,
    pub adapter: wgpu::Adapter,
    pub format: TextureFormat,
    bgl: wgpu::BindGroupLayout,
    atlas_uv: atlas::Atlas,
    atlas_view: TextureView,
    sampler: wgpu::Sampler,
    occ: occ::Occ,
    sprite: sprite::SpritePipeline,
    pile: pile::Pile,
    frost: frost::Frost,
}

impl Gpu {
    /// Build the device against the first surface so the adapter is known to present on it.
    pub fn new(instance: &wgpu::Instance, surface: &wgpu::Surface<'static>) -> Result<Self, String> {
        let adapter = pollster::block_on(instance.request_adapter(&wgpu::RequestAdapterOptions {
            power_preference: wgpu::PowerPreference::HighPerformance,
            compatible_surface: Some(surface),
            force_fallback_adapter: false,
            apply_limit_buckets: false,
        }))
        .map_err(|err| format!("no suitable GPU adapter: {err}"))?;
        log::info!("adapter: {:?}", adapter.get_info());

        let (device, queue) = pollster::block_on(adapter.request_device(&wgpu::DeviceDescriptor {
            label: Some("chrisnow"),
            required_features: wgpu::Features::empty(),
            required_limits: wgpu::Limits::default(),
            ..Default::default()
        }))
        .map_err(|err| format!("failed to create device: {err}"))?;

        device.on_uncaptured_error(std::sync::Arc::new(|err| {
            log::error!("wgpu: {err}");
        }));

        let caps = surface.get_capabilities(&adapter);
        let format = if caps.formats.contains(&TARGET_FORMAT) {
            TARGET_FORMAT
        } else {
            *caps.formats.first().ok_or("surface offers no formats")?
        };

        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("frame"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::VERTEX_FRAGMENT | wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Buffer {
                        ty: wgpu::BufferBindingType::Uniform,
                        has_dynamic_offset: false,
                        min_binding_size: None,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 2,
                    visibility: wgpu::ShaderStages::FRAGMENT | wgpu::ShaderStages::COMPUTE,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("frame"),
            bind_group_layouts: &[Some(&bgl)],
            immediate_size: 0,
        });

        let atlas = atlas::Atlas::build();
        let atlas_view = upload_atlas(&device, &queue, &atlas.pixels);
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("atlas"),
            address_mode_u: wgpu::AddressMode::ClampToEdge,
            address_mode_v: wgpu::AddressMode::ClampToEdge,
            address_mode_w: wgpu::AddressMode::ClampToEdge,
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            mipmap_filter: wgpu::MipmapFilterMode::Linear,
            ..Default::default()
        });

        let sprite_shader = shader(
            &device,
            "sprite",
            include_str!("shaders/sprite.wgsl"),
        );
        let pile_shader = shader(&device, "pile", include_str!("shaders/pile.wgsl"));
        let frost_shader = shader(&device, "frost", include_str!("shaders/frost.wgsl"));
        let occ_shader = shader(&device, "occ", include_str!("shaders/occ.wgsl"));

        Ok(Self {
            occ: occ::Occ::new(&device, &layout, &occ_shader, DEPTH_FORMAT, format),
            sprite: sprite::SpritePipeline::new(&device, &layout, &sprite_shader, DEPTH_FORMAT, format),
            pile: pile::Pile::new(&device, &layout, &pile_shader, DEPTH_FORMAT, format),
            frost: frost::Frost::new(&device, &layout, &frost_shader, format),
            device,
            queue,
            adapter,
            format,
            bgl,
            atlas_uv: atlas,
            atlas_view,
            sampler,
        })
    }

    pub fn create_view(
        &self,
        instance: &wgpu::Instance,
        window: std::sync::Arc<winit::window::Window>,
        width: u32,
        height: u32,
    ) -> Result<View, String> {
        let surface = instance
            .create_surface(window)
            .map_err(|err| format!("create_surface failed: {err}"))?;
        View::new(self, surface, width, height)
    }

    /// Draw one monitor's frame. `world` already holds this frame's state.
    pub fn render(
        &mut self,
        view: &mut View,
        world: &World,
        dpr: f32,
        dt: f32,
        deposit_mul: f32,
    ) -> Result<(), String> {
        let uniforms = uniform::Uniforms::from_world(world, dpr, dt, deposit_mul);
        uniforms.write(&self.queue, &view.uniform, 0);

        // Geometry.
        self.occ.build(world, &self.device);
        self.occ.upload(&self.queue);
        self.pile.build(world, &self.device);
        self.pile.upload(&self.queue);
        self.sprite.clear();
        for d in &world.sprites {
            self.sprite.push(d, &self.atlas_uv);
        }
        self.sprite.upload(&self.queue);

        let mut encoder = self
            .device
            .create_command_encoder(&wgpu::CommandEncoderDescriptor { label: Some("frame") });

        // GPU simulation: recycle → emit → simulate → compose.
        view.particles
            .encode(&self.queue, &mut encoder, &view.bind_group, world);

        let frame = view.surface.get_current_texture();
        let frame = match frame {
            wgpu::CurrentSurfaceTexture::Success(f) | wgpu::CurrentSurfaceTexture::Suboptimal(f) => f,
            wgpu::CurrentSurfaceTexture::Outdated => {
                view.surface.configure(&self.device, &view.config);
                return Ok(());
            }
            wgpu::CurrentSurfaceTexture::Timeout | wgpu::CurrentSurfaceTexture::Occluded => return Ok(()),
            other => return Err(format!("swapchain unavailable: {other:?}")),
        };

        let target = frame
            .texture
            .create_view(&wgpu::TextureViewDescriptor::default());
        let (w, h) = (view.config.width, view.config.height);
        self.scene(&mut encoder, view, world, &target, w, h);

        self.queue.submit(std::iter::once(encoder.finish()));
        self.queue.present(frame);
        view.particles.after_submit(&self.device);
        Ok(())
    }

    /// Draw one full frame into `target` (shared by the swapchain and the
    /// offscreen screenshot path).
    fn scene(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        view: &mut View,
        world: &World,
        target: &TextureView,
        width: u32,
        height: u32,
    ) {
        {
            let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
                label: Some("overlay"),
                color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                    view: target,
                    depth_slice: None,
                    resolve_target: None,
                    ops: wgpu::Operations {
                        load: wgpu::LoadOp::Clear(wgpu::Color::TRANSPARENT),
                        store: wgpu::StoreOp::Store,
                    },
                })],
                depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                    view: &view.depth,
                    depth_ops: Some(wgpu::Operations {
                        load: wgpu::LoadOp::Clear(1.0),
                        store: wgpu::StoreOp::Store,
                    }),
                    stencil_ops: None,
                }),
                timestamp_writes: None,
                occlusion_query_set: None,
                multiview_mask: None,
            });

            if let Some((x, y, w, h)) = world.env.scissor_phys() {
                if w > 0 && h > 0 {
                    let x = x.min(width.saturating_sub(1));
                    let y = y.min(height.saturating_sub(1));
                    pass.set_scissor_rect(
                        x,
                        y,
                        w.min(width - x),
                        h.min(height - y),
                    );
                }
            }

            pass.set_bind_group(0, &view.bind_group, &[]);
            self.occ.draw(&mut pass);
            let back = view.particles.back_instances();
            let front = view.particles.front_instances();
            let add = view.particles.add_instances();
            self.sprite
                .draw_gpu(&mut pass, &back, gpu_particles::INST_BACK_CAP, false);
            self.pile.draw(&mut pass);
            self.sprite.draw_ledge(&mut pass);
            self.sprite
                .draw_gpu(&mut pass, &front, gpu_particles::INST_FRONT_CAP, false);
            self.sprite
                .draw_gpu(&mut pass, &add, gpu_particles::INST_ADD_CAP, true);
            if world.frost > 0.01 {
                self.frost.draw(&mut pass);
            }
        }
    }

    /// Render the current world into an offscreen texture and return its pixels
    /// as tightly packed BGRA rows. Used by the spike to eyeball the picture.
    pub fn render_offscreen(
        &mut self,
        view: &mut View,
        world: &World,
        dpr: f32,
        dt: f32,
        deposit_mul: f32,
    ) -> Result<(u32, u32, Vec<u8>), String> {
        let width = view.config.width.max(1);
        let height = view.config.height.max(1);
        let uniforms = uniform::Uniforms::from_world(world, dpr, dt, deposit_mul);
        uniforms.write(&self.queue, &view.uniform, 0);

        self.occ.build(world, &self.device);
        self.occ.upload(&self.queue);
        self.pile.build(world, &self.device);
        self.pile.upload(&self.queue);
        self.sprite.clear();
        for d in &world.sprites {
            self.sprite.push(d, &self.atlas_uv);
        }
        self.sprite.upload(&self.queue);

        let mut encoder = self.device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
            label: Some("shot"),
        });
        view.particles
            .encode(&self.queue, &mut encoder, &view.bind_group, world);

        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some("shot"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            texture_binding_view_dimension: None,
            view_formats: &[],
        });
        let target = texture.create_view(&wgpu::TextureViewDescriptor::default());
        self.scene(&mut encoder, view, world, &target, width, height);

        let unpadded = width as usize * 4;
        let padded = unpadded.div_ceil(wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize)
            * wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as usize;
        let readback = self.device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("shot-read"),
            size: (padded * height as usize) as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            wgpu::TexelCopyBufferInfo {
                buffer: &readback,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded as u32),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        self.queue.submit(std::iter::once(encoder.finish()));

        let slice = readback.slice(..);
        slice.map_async(wgpu::MapMode::Read, |_| {});
        let _ = self.device.poll(wgpu::PollType::wait_indefinitely());
        let data = slice
            .get_mapped_range()
            .map_err(|err| format!("map readback: {err}"))?;
        let mut pixels = Vec::with_capacity(unpadded * height as usize);
        for row in 0..height as usize {
            let start = row * padded;
            pixels.extend_from_slice(&data[start..start + unpadded]);
        }
        drop(data);
        readback.unmap();
        Ok((width, height, pixels))
    }

    /// Diagnostics for the panel: which backend and device was chosen.
    pub fn describe(&self) -> String {
        let info = self.adapter.get_info();
        format!("{:?} / {:?}", info.backend, info.device_type)
    }

}

fn shader(device: &Device, label: &str, body: &str) -> wgpu::ShaderModule {
    let source = format!(
        "{}\n{}",
        include_str!("shaders/common.wgsl"),
        body
    );
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn upload_atlas(device: &Device, queue: &Queue, pixels: &[u8]) -> TextureView {
    let size = wgpu::Extent3d {
        width: atlas::ATLAS_W,
        height: atlas::ATLAS_H,
        depth_or_array_layers: 1,
    };
    let texture = device.create_texture(&wgpu::TextureDescriptor {
        label: Some("atlas"),
        size,
        mip_level_count: 1,
        sample_count: 1,
        dimension: wgpu::TextureDimension::D2,
        format: wgpu::TextureFormat::Rgba8UnormSrgb,
        usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
        texture_binding_view_dimension: None,
        view_formats: &[],
    });
    queue.write_texture(
        wgpu::TexelCopyTextureInfo {
            texture: &texture,
            mip_level: 0,
            origin: wgpu::Origin3d::ZERO,
            aspect: wgpu::TextureAspect::All,
        },
        pixels,
        wgpu::TexelCopyBufferLayout {
            offset: 0,
            bytes_per_row: Some(atlas::ATLAS_W * 4),
            rows_per_image: Some(atlas::ATLAS_H),
        },
        size,
    );
    texture.create_view(&wgpu::TextureViewDescriptor::default())
}
