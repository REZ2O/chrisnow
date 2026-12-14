//! GPU particle pool: recycle → emit → simulate → compose, plus deposit readback.
//!
//! Everything the particles collide with is uploaded per frame: the ledge set
//! (front-to-back, ground last), the concatenated column heights and the window
//! rectangles. Deposits come back one frame later through a staging buffer.

use std::sync::{Arc, Mutex};

use wgpu::{
    Buffer, BufferSlice, BufferUsages, CommandEncoder, ComputePipeline, Device, Queue, ShaderModule,
};

use crate::overlay::sim::roof::RoofKind;
use crate::overlay::sim::{Deposit, World};

pub const CAP: usize = 14000;
pub const DEP_CAP: usize = 2048;
pub const SPAWN_CAP: usize = 1024;
pub const MAX_ROOFS: usize = 64;
pub const COLUMN_CAP: usize = 32768;

pub const PER_LAYER_CAP: u32 = 48;
pub const INST_BACK_CAP: u32 = 4000;
pub const INST_FRONT_CAP: u32 = 9000;
pub const INST_ADD_CAP: u32 = 1500;
/// Floats per instance: rect4 + rotz2 + pad2 + uv4 + color4.
pub const INST_FLOATS: usize = 16;

const PARTICLE_BYTES: usize = 80;
const INST_BYTES: u64 = (INST_FLOATS * 4) as u64;

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct SpawnReqGpu {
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
    pub claimed: u32,
    pub pad: u32,
}

#[repr(C)]
#[derive(Clone, Copy, Default)]
pub struct RoofGpu {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub win_h: f32,
    pub max_h: f32,
    pub depth: f32,
    pub base: f32,
    pub count: f32,
    pub z: f32,
    pub kind: u32,
    /// Stable roof id (`0` = ground); deposits are reported back with this.
    pub id: u32,
    pub pad1: u32,
}

#[derive(Default)]
struct ReadState {
    deposits: Vec<Deposit>,
    mapped: bool,
    /// Live particle count, read back so the overlay can idle only once the
    /// last flake has actually landed.
    alive: u32,
    alive_mapped: bool,
}

pub struct Particles {
    pub particles: Buffer,
    pub free_list: Buffer,
    pub counters: Buffer,
    pub spawn: Buffer,
    pub deposits: Buffer,
    pub roofs: Buffer,
    pub columns: Buffer,
    pub instances: Buffer,
    group: wgpu::BindGroup,
    recycle: ComputePipeline,
    plan: ComputePipeline,
    write: ComputePipeline,
    sim: ComputePipeline,
    compose: ComputePipeline,
    staging: [Buffer; 2],
    staging_at: usize,
    pending_copy: Option<usize>,
    /// 4-byte readback of `counters.free_count`.
    alive_staging: Buffer,
    pending_alive: bool,
    read: Arc<Mutex<ReadState>>,
    cpu_roofs: Vec<RoofGpu>,
    cpu_columns: Vec<f32>,
    cpu_spawn: Vec<SpawnReqGpu>,
}

impl Particles {
    pub fn new(
        device: &Device,
        frame_layout: &wgpu::BindGroupLayout,
        uniform: &Buffer,
        atlas_view: &wgpu::TextureView,
        atlas_sampler: &wgpu::Sampler,
    ) -> Self {
        let storage = BufferUsages::STORAGE | BufferUsages::COPY_DST | BufferUsages::COPY_SRC;
        let _ = uniform;
        let _ = atlas_view;
        let _ = atlas_sampler;

        let particles = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("particles"),
            size: (CAP * PARTICLE_BYTES) as u64,
            usage: storage,
            mapped_at_creation: false,
        });
        let free: Vec<u32> = (0..CAP as u32).collect();
        let free_list = create_init(device, "free-list", super::uniform::as_bytes(&free), storage);

        let mut counters = vec![0u8; 80];
        counters[0..4].copy_from_slice(&(CAP as u32).to_le_bytes());
        let counters = create_init(device, "counters", &counters, storage);

        let spawn = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("spawn-req"),
            size: (SPAWN_CAP * std::mem::size_of::<SpawnReqGpu>()) as u64,
            usage: storage,
            mapped_at_creation: false,
        });
        let deposits = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("deposits"),
            size: (DEP_CAP * 16) as u64,
            usage: storage | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let roofs = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("roofs"),
            size: (MAX_ROOFS * std::mem::size_of::<RoofGpu>()) as u64,
            usage: storage,
            mapped_at_creation: false,
        });
        let columns = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("columns"),
            size: (COLUMN_CAP * 4) as u64,
            usage: storage,
            mapped_at_creation: false,
        });
        let instances = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("instances"),
            size: (INST_BACK_CAP + INST_FRONT_CAP + INST_ADD_CAP) as u64 * INST_BYTES,
            usage: storage | BufferUsages::VERTEX | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let entries = [
            storage_entry(0, false),
            storage_entry(1, false),
            storage_entry(2, false),
            storage_entry(3, false),
            storage_entry(4, false),
            storage_entry(5, true),
            storage_entry(6, true),
            storage_entry(7, false),
        ];
        let bgl = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("particles"),
            entries: &entries,
        });
        let group = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("particles"),
            layout: &bgl,
            entries: &[
                wgpu::BindGroupEntry { binding: 0, resource: particles.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 1, resource: free_list.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 2, resource: counters.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 3, resource: spawn.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 4, resource: deposits.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 5, resource: roofs.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 6, resource: columns.as_entire_binding() },
                wgpu::BindGroupEntry { binding: 7, resource: instances.as_entire_binding() },
            ],
        });

        let layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("particles"),
            bind_group_layouts: &[Some(frame_layout), Some(&bgl)],
            immediate_size: 0,
        });

        let recycle_mod = module(device, "particle-recycle", include_str!("shaders/particle_recycle.wgsl"));
        let emit_mod = module(device, "particle-emit", include_str!("shaders/particle_emit.wgsl"));
        let sim_mod = module(device, "particle-sim", include_str!("shaders/particle_sim.wgsl"));
        let compose_mod = module(device, "particle-compose", include_str!("shaders/particle_compose.wgsl"));

        let recycle = pipeline(device, &layout, &recycle_mod, "recycle", "particle-recycle");
        let plan = pipeline(device, &layout, &emit_mod, "emit_plan", "particle-plan");
        let write = pipeline(device, &layout, &emit_mod, "emit_write", "particle-write");
        let sim = pipeline(device, &layout, &sim_mod, "simulate", "particle-sim");
        let compose = pipeline(device, &layout, &compose_mod, "compose", "particle-compose");

        let alive_staging = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("alive-staging"),
            size: 16,
            usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });

        let staging = [
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("deposit-staging"),
                size: (DEP_CAP * 16) as u64,
                usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
            device.create_buffer(&wgpu::BufferDescriptor {
                label: Some("deposit-staging"),
                size: (DEP_CAP * 16) as u64,
                usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
                mapped_at_creation: false,
            }),
        ];

        Self {
            particles,
            free_list,
            counters,
            spawn,
            deposits,
            roofs,
            columns,
            instances,
            group,
            recycle,
            plan,
            write,
            sim,
            compose,
            staging,
            staging_at: 0,
            pending_copy: None,
            alive_staging,
            pending_alive: false,
            read: Arc::new(Mutex::new(ReadState::default())),
            cpu_roofs: Vec::with_capacity(MAX_ROOFS),
            cpu_columns: Vec::with_capacity(COLUMN_CAP),
            cpu_spawn: Vec::with_capacity(SPAWN_CAP),
        }
    }

    pub fn bind_group(&self) -> &wgpu::BindGroup {
        &self.group
    }

    /// Blocking diagnostics (debug builds / the spike example only). `probe` is
    /// a DIP point whose 120 px radius is counted, so the cursor's push-away
    /// hole can be measured instead of guessed.
    pub fn debug_report(&self, device: &Device, queue: &Queue, probe: Option<(f32, f32)>) -> String {
        let mut text = String::new();
        if let Some(bytes) = read_blocking(device, queue, &self.counters, 80) {
            let u = |at: usize| u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
            let f = |at: usize| f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
            text.push_str(&format!(
                "free {} deposit_count {} spawn {} inst [{},{},{}] plan [{},{},{}] acc [{:.2},{:.2},{:.2}]",
                u(0),
                u(4),
                u(8),
                u(32),
                u(36),
                u(40),
                u(60),
                u(64),
                u(68),
                f(48),
                f(52),
                f(56)
            ));
        }
        if let Some(bytes) = read_blocking(device, queue, &self.particles, (CAP * PARTICLE_BYTES) as u64) {
            let mut alive = 0usize;
            let mut kinds = [0usize; 7];
            let mut crystals = 0usize;
            let mut near = 0usize;
            let mut pushed = 0usize;
            let (mut min_y, mut max_y, mut sum_y) = (f32::MAX, f32::MIN, 0.0f32);
            let (mut min_s, mut max_s) = (f32::MAX, f32::MIN);
            let mut shown = 0;
            for i in 0..CAP {
                let at = i * PARTICLE_BYTES;
                let live = u32::from_le_bytes([bytes[at + 72], bytes[at + 73], bytes[at + 74], bytes[at + 75]]);
                if live == 0 {
                    continue;
                }
                alive += 1;
                let kind = u32::from_le_bytes([bytes[at + 64], bytes[at + 65], bytes[at + 66], bytes[at + 67]]) as usize;
                if kind < kinds.len() {
                    kinds[kind] += 1;
                }
                let tex = u32::from_le_bytes([bytes[at + 68], bytes[at + 69], bytes[at + 70], bytes[at + 71]]);
                let size = f32::from_le_bytes([bytes[at + 24], bytes[at + 25], bytes[at + 26], bytes[at + 27]]);
                if tex >= 1 && tex <= 3 {
                    crystals += 1;
                }
                min_s = min_s.min(size);
                max_s = max_s.max(size);
                let x = f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]);
                let y = f32::from_le_bytes([bytes[at + 4], bytes[at + 5], bytes[at + 6], bytes[at + 7]]);
                if let Some((cx, cy)) = probe {
                    if (x - cx).powi(2) + (y - cy).powi(2) < 120.0 * 120.0 {
                        near += 1;
                    }
                }
                let ex = f32::from_le_bytes([bytes[at + 16], bytes[at + 17], bytes[at + 18], bytes[at + 19]]);
                let ey = f32::from_le_bytes([bytes[at + 20], bytes[at + 21], bytes[at + 22], bytes[at + 23]]);
                if ex.abs() + ey.abs() > 1.0 {
                    pushed += 1;
                }
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                sum_y += y;
                if shown < 3 {
                    let life = f32::from_le_bytes([bytes[at + 40], bytes[at + 41], bytes[at + 42], bytes[at + 43]]);
                    let vy = f32::from_le_bytes([bytes[at + 12], bytes[at + 13], bytes[at + 14], bytes[at + 15]]);
                    text.push_str(&format!(" | k{kind} ({x:.0},{y:.0}) vy {vy:.0} life {life:.1}"));
                    shown += 1;
                }
            }
            if alive == 0 {
                text.push_str(" | no live particles");
            } else {
                text.push_str(&format!(
                    " | alive {alive} y [{min_y:.0}..{max_y:.0}] mean {:.0} size [{min_s:.1}..{max_s:.1}] crystals {crystals} near {near} pushed {pushed} kinds {kinds:?}",
                    sum_y / alive as f32
                ));
            }
        }
        text
    }

    /// Deposits produced two frames ago (the copy needs one frame to land).
    pub fn take_deposits(&mut self, device: &Device) -> Vec<Deposit> {
        let _ = device.poll(wgpu::PollType::Poll);
        let mut read = self.read.lock().unwrap();
        std::mem::take(&mut read.deposits)
    }

    /// Upload inputs, clear the per-frame buffers and dispatch all compute passes.
    pub fn encode(
        &mut self,
        queue: &Queue,
        encoder: &mut CommandEncoder,
        frame_bind_group: &wgpu::BindGroup,
        world: &World,
    ) {
        self.upload_world(queue, world);

        encoder.clear_buffer(&self.instances, 0, None);
        encoder.clear_buffer(&self.deposits, 0, None);

        {
            let mut pass = encoder.begin_compute_pass(&wgpu::ComputePassDescriptor {
                label: Some("particles"),
                timestamp_writes: None,
            });
            pass.set_bind_group(0, frame_bind_group, &[]);
            pass.set_bind_group(1, &self.group, &[]);

            let groups = (CAP as u32).div_ceil(256);
            pass.set_pipeline(&self.recycle);
            pass.dispatch_workgroups(groups, 1, 1);

            pass.set_pipeline(&self.plan);
            pass.dispatch_workgroups(1, 1, 1);

            pass.set_pipeline(&self.write);
            let write_groups = (3 * PER_LAYER_CAP + SPAWN_CAP as u32).div_ceil(256);
            pass.dispatch_workgroups(write_groups, 1, 1);

            pass.set_pipeline(&self.sim);
            pass.dispatch_workgroups(groups, 1, 1);

            pass.set_pipeline(&self.compose);
            pass.dispatch_workgroups(groups, 1, 1);
        }

        // Live count: the per-bucket instance counters written by `compose`
        // (inst0..inst2 at bytes 32..44). `free_count` is not usable here.
        if !self.read.lock().unwrap().alive_mapped {
            encoder.copy_buffer_to_buffer(&self.counters, 32, &self.alive_staging, 0, 12);
            self.pending_alive = true;
        }

        // Stage the deposits for readback (only if no map is outstanding).
        if !self.read.lock().unwrap().mapped {
            let slot = self.staging_at;
            encoder.copy_buffer_to_buffer(
                &self.deposits,
                0,
                &self.staging[slot],
                0,
                (DEP_CAP * 16) as u64,
            );
            self.staging_at = 1 - slot;
            self.pending_copy = Some(slot);
        }
    }

    /// Kick off the async map for the buffer staged by the last [`Particles::encode`].
    pub fn after_submit(&mut self, device: &Device) {
        if std::mem::take(&mut self.pending_alive) {
            let read = self.read.clone();
            if !read.lock().unwrap().alive_mapped {
                read.lock().unwrap().alive_mapped = true;
                let handle = self.alive_staging.clone();
                self.alive_staging.slice(..).map_async(wgpu::MapMode::Read, move |result| {
                    let mut state = match read.lock() {
                        Ok(state) => state,
                        Err(_) => return,
                    };
                    if result.is_ok() {
                        if let Ok(data) = handle.slice(..).get_mapped_range() {
                            let mut drawn = 0u32;
                            for chunk in data.chunks_exact(4).take(3) {
                                drawn = drawn.saturating_add(u32::from_le_bytes([
                                    chunk[0], chunk[1], chunk[2], chunk[3],
                                ]));
                            }
                            drop(data);
                            state.alive = drawn;
                        }
                    }
                    state.alive_mapped = false;
                    drop(state);
                    handle.unmap();
                });
            }
        }

        let Some(slot) = self.pending_copy.take() else { return };
        let buffer = self.staging[slot].clone();
        let handle = buffer.clone();
        let read = self.read.clone();
        read.lock().unwrap().mapped = true;

        buffer.slice(..).map_async(wgpu::MapMode::Read, move |result| {
            if let Err(err) = result {
                log::warn!("deposit readback failed: {err}");
                if let Ok(mut state) = read.lock() {
                    state.mapped = false;
                }
                return;
            }
            if let Ok(data) = handle.slice(..).get_mapped_range() {
                let mut out = Vec::with_capacity(DEP_CAP / 4);
                for chunk in data.chunks_exact(16) {
                    let roof_id = u32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]);
                    let lx = f32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]);
                    let mass = f32::from_le_bytes([chunk[8], chunk[9], chunk[10], chunk[11]]);
                    let size = f32::from_le_bytes([chunk[12], chunk[13], chunk[14], chunk[15]]);
                    if mass > 0.0 && mass.is_finite() {
                        out.push(Deposit { roof_id, lx, mass, size });
                    }
                }
                drop(data);
                if let Ok(mut state) = read.lock() {
                    state.deposits = out;
                    state.mapped = false;
                }
            }
            handle.unmap();
        });
        let _ = device.poll(wgpu::PollType::Poll);
    }

    fn upload_world(&mut self, queue: &Queue, world: &World) {
        self.cpu_roofs.clear();
        self.cpu_columns.clear();
        for (index, roof) in world.ledges.gpu_order().iter().enumerate() {
            if index >= MAX_ROOFS {
                break;
            }
            let base = self.cpu_columns.len();
            if base + roof.n > COLUMN_CAP {
                break;
            }
            for i in 0..roof.n {
                self.cpu_columns.push(roof.h[i] - roof.drop[i]);
            }
            let ground = roof.kind == RoofKind::Ground;
            self.cpu_roofs.push(RoofGpu {
                x: roof.x,
                y: roof.y,
                w: roof.w,
                win_h: roof.win_h,
                max_h: roof.max_h,
                depth: roof.depth,
                base: base as f32,
                count: roof.n as f32,
                z: roof.depth,
                kind: if ground { 0 } else { 1 },
                id: roof.id,
                pad1: 0,
            });
        }
        if !self.cpu_roofs.is_empty() {
            queue.write_buffer(&self.roofs, 0, super::uniform::as_bytes(&self.cpu_roofs));
        }
        if !self.cpu_columns.is_empty() {
            queue.write_buffer(&self.columns, 0, super::uniform::as_bytes(&self.cpu_columns));
        }

        self.cpu_spawn.clear();
        for req in world.spawns.iter().take(SPAWN_CAP) {
            self.cpu_spawn.push(SpawnReqGpu {
                kind: req.kind,
                x: req.x,
                y: req.y,
                vx: req.vx,
                vy: req.vy,
                size: req.size,
                jitter: req.jitter,
                mass: req.mass,
                z: req.z,
                n: req.n,
                claimed: 0,
                pad: 0,
            });
        }
        if !self.cpu_spawn.is_empty() {
            queue.write_buffer(&self.spawn, 0, super::uniform::as_bytes(&self.cpu_spawn));
        }

        // deposit_count and spawn_count live at bytes 4..12 of `counters`.
        let mut patch = [0u8; 8];
        patch[0..4].copy_from_slice(&0u32.to_le_bytes());
        patch[4..8].copy_from_slice(&(self.cpu_spawn.len() as u32).to_le_bytes());
        queue.write_buffer(&self.counters, 4, &patch);
    }

    /// Live particle count from the most recent readback (0 until the first
    /// frame has been mapped).
    pub fn alive(&self) -> u32 {
        self.read.lock().map(|state| state.alive).unwrap_or(0)
    }

    pub fn back_instances(&self) -> BufferSlice<'_> {
        self.instances.slice(0..INST_BACK_CAP as u64 * INST_BYTES)
    }

    pub fn front_instances(&self) -> BufferSlice<'_> {
        let start = INST_BACK_CAP as u64 * INST_BYTES;
        self.instances.slice(start..start + INST_FRONT_CAP as u64 * INST_BYTES)
    }

    pub fn add_instances(&self) -> BufferSlice<'_> {
        let start = (INST_BACK_CAP + INST_FRONT_CAP) as u64 * INST_BYTES;
        self.instances.slice(start..start + INST_ADD_CAP as u64 * INST_BYTES)
    }
}

fn read_blocking(device: &Device, queue: &Queue, buffer: &Buffer, size: u64) -> Option<Vec<u8>> {
    let staging = device.create_buffer(&wgpu::BufferDescriptor {
        label: Some("debug-staging"),
        size,
        usage: BufferUsages::MAP_READ | BufferUsages::COPY_DST,
        mapped_at_creation: false,
    });
    let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor {
        label: Some("debug-read"),
    });
    encoder.copy_buffer_to_buffer(buffer, 0, &staging, 0, size);
    queue.submit(std::iter::once(encoder.finish()));

    let slice = staging.slice(..);
    let (tx, rx) = std::sync::mpsc::channel();
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let _ = tx.send(result);
    });
    let _ = device.poll(wgpu::PollType::wait_indefinitely());
    match rx.recv() {
        Ok(Ok(())) => {}
        _ => return None,
    }
    let data = slice.get_mapped_range().ok()?;
    let out = data.to_vec();
    drop(data);
    staging.unmap();
    Some(out)
}

fn storage_entry(binding: u32, read_only: bool) -> wgpu::BindGroupLayoutEntry {
    wgpu::BindGroupLayoutEntry {
        binding,
        visibility: wgpu::ShaderStages::COMPUTE,
        ty: wgpu::BindingType::Buffer {
            ty: if read_only {
                wgpu::BufferBindingType::Storage { read_only: true }
            } else {
                wgpu::BufferBindingType::Storage { read_only: false }
            },
            has_dynamic_offset: false,
            min_binding_size: None,
        },
        count: None,
    }
}

fn create_init(device: &Device, label: &str, bytes: &[u8], usage: BufferUsages) -> Buffer {
    use wgpu::util::DeviceExt;
    device.create_buffer_init(&wgpu::util::BufferInitDescriptor {
        label: Some(label),
        contents: bytes,
        usage,
    })
}

fn module(device: &Device, label: &str, body: &str) -> ShaderModule {
    let source = format!(
        "{}\n{}\n{}",
        include_str!("shaders/common.wgsl"),
        include_str!("shaders/particle_common.wgsl"),
        body
    );
    device.create_shader_module(wgpu::ShaderModuleDescriptor {
        label: Some(label),
        source: wgpu::ShaderSource::Wgsl(source.into()),
    })
}

fn pipeline(
    device: &Device,
    layout: &wgpu::PipelineLayout,
    module: &ShaderModule,
    entry: &str,
    label: &str,
) -> ComputePipeline {
    device.create_compute_pipeline(&wgpu::ComputePipelineDescriptor {
        label: Some(label),
        layout: Some(layout),
        module,
        entry_point: Some(entry),
        compilation_options: Default::default(),
        cache: None,
    })
}
