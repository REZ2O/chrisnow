// Shared declarations for the particle compute passes.
// Compiled as `common.wgsl ++ particle_common.wgsl ++ <pass>.wgsl`.

const CAP: u32 = 14000u;
const DEP_CAP: u32 = 2048u;
const SPAWN_CAP: u32 = 1024u;
const MAX_ROOFS: u32 = 64u;
const PER_LAYER_CAP: u32 = 48u;

const INST_BACK_CAP: u32 = 4000u;
const INST_FRONT_CAP: u32 = 9000u;
const INST_ADD_CAP: u32 = 1500u;
/// vec4 slots per instance.
const INST_VECS: u32 = 4u;
const INST_BACK_BASE: u32 = 0u;
const INST_FRONT_BASE: u32 = INST_BACK_CAP * INST_VECS;
const INST_ADD_BASE: u32 = (INST_BACK_CAP + INST_FRONT_CAP) * INST_VECS;

// Particle kinds (same numbering as `sim::spawn`).
const KIND_FAR: u32 = 0u;
const KIND_MID: u32 = 1u;
const KIND_NEAR: u32 = 2u;
const KIND_CLUMP: u32 = 3u;
const KIND_POWDER: u32 = 4u;
const KIND_SMOKE: u32 = 5u;
const KIND_SPARK: u32 = 6u;

struct Particle {
  pos: vec2<f32>,
  vel: vec2<f32>,
  ext: vec2<f32>,
  size: f32,
  alpha: f32,
  rot: f32,
  vrot: f32,
  life: f32,
  max_life: f32,
  mass: f32,
  seed: f32,
  z: f32,
  grow: f32,
  kind: u32,
  tex: u32,
  alive: u32,
  queued: u32,
};

// 5 x 16 B groups, so the offsets are unambiguous (80 B total). Arrays of atomics
// inside a struct get surprising padding, so every slot is spelled out.
struct Counters {
  // 0x00: free-list stack, deposit append, spawn request count, pad
  free_count: atomic<u32>,
  deposit_count: atomic<u32>,
  spawn_count: u32,
  pad0: u32,
  // 0x10: per-layer emission claims
  alloc0: atomic<u32>,
  alloc1: atomic<u32>,
  alloc2: atomic<u32>,
  pad1: u32,
  // 0x20: per-batch instance counts (back / front / add)
  inst0: atomic<u32>,
  inst1: atomic<u32>,
  inst2: atomic<u32>,
  pad2: u32,
  // 0x30: emission accumulators
  acc0: f32,
  acc1: f32,
  acc2: f32,
  pad3: f32,
  // 0x40: per-layer emission plan
  plan0: u32,
  plan1: u32,
  plan2: u32,
  pad4: u32,
};

fn acc_get(L: u32) -> f32 {
  if (L == 0u) { return counters.acc0; }
  if (L == 1u) { return counters.acc1; }
  return counters.acc2;
}

fn acc_set(L: u32, v: f32) {
  if (L == 0u) { counters.acc0 = v; } else if (L == 1u) { counters.acc1 = v; } else { counters.acc2 = v; }
}

fn plan_get(L: u32) -> u32 {
  if (L == 0u) { return counters.plan0; }
  if (L == 1u) { return counters.plan1; }
  return counters.plan2;
}

fn plan_set(L: u32, v: u32) {
  if (L == 0u) { counters.plan0 = v; } else if (L == 1u) { counters.plan1 = v; } else { counters.plan2 = v; }
}

fn alloc_reset(L: u32) {
  if (L == 0u) { atomicStore(&counters.alloc0, 0u); } else if (L == 1u) { atomicStore(&counters.alloc1, 0u); } else { atomicStore(&counters.alloc2, 0u); }
}

fn alloc_add(L: u32) -> u32 {
  if (L == 0u) { return atomicAdd(&counters.alloc0, 1u); }
  if (L == 1u) { return atomicAdd(&counters.alloc1, 1u); }
  return atomicAdd(&counters.alloc2, 1u);
}

fn inst_reset(L: u32) {
  if (L == 0u) { atomicStore(&counters.inst0, 0u); } else if (L == 1u) { atomicStore(&counters.inst1, 0u); } else { atomicStore(&counters.inst2, 0u); }
}

fn inst_add(L: u32) -> u32 {
  if (L == 0u) { return atomicAdd(&counters.inst0, 1u); }
  if (L == 1u) { return atomicAdd(&counters.inst1, 1u); }
  return atomicAdd(&counters.inst2, 1u);
}

fn inst_sub(L: u32) {
  if (L == 0u) { atomicSub(&counters.inst0, 1u); } else if (L == 1u) { atomicSub(&counters.inst1, 1u); } else { atomicSub(&counters.inst2, 1u); }
}

struct SpawnReq {
  kind: u32,
  x: f32,
  y: f32,
  vx: f32,
  vy: f32,
  size: f32,
  jitter: f32,
  mass: f32,
  z: f32,
  n: u32,
  claimed: atomic<u32>,
  pad: u32,
};

struct Deposit {
  roof_id: u32,
  lx: f32,
  mass: f32,
  size: f32,
};

struct RoofGpu {
  x: f32,
  y: f32,
  w: f32,
  win_h: f32,
  max_h: f32,
  depth: f32,
  base: f32,
  count: f32,
  z: f32,
  kind: u32,
  /// Stable roof id (0 = ground); written back with every deposit.
  id: u32,
  pad1: u32,
};

@group(1) @binding(0) var<storage, read_write> particles: array<Particle>;
@group(1) @binding(1) var<storage, read_write> free_list: array<u32>;
@group(1) @binding(2) var<storage, read_write> counters: Counters;
@group(1) @binding(3) var<storage, read_write> spawn_req: array<SpawnReq>;
@group(1) @binding(4) var<storage, read_write> deposits: array<Deposit>;
@group(1) @binding(5) var<storage, read> roofs: array<RoofGpu>;
@group(1) @binding(6) var<storage, read> columns: array<f32>;
@group(1) @binding(7) var<storage, read_write> instances: array<vec4<f32>>;

// ------------------------------------------------------------------ helpers

/// Pop a free slot; returns -1 when the pool is exhausted.
fn take_free() -> i32 {
  let prev = atomicSub(&counters.free_count, 1u);
  if (prev == 0u) {
    atomicAdd(&counters.free_count, 1u);
    return -1;
  }
  let idx = free_list[prev - 1u];
  particles[idx].queued = 0u;
  return i32(idx);
}

fn layer_coef(kind: u32) -> f32 {
  if (kind == KIND_FAR) { return 0.45; }
  if (kind == KIND_NEAR) { return 1.7; }
  return 1.0;
}

fn seed_u(seed: f32) -> u32 {
  return u32(seed * 1000.0) % 7u;
}

/// Snow surface height at local x, in DIP above the ledge line.
fn sample_columns(R: RoofGpu, lx: f32) -> f32 {
  let count = max(R.count, 1.0);
  let f = clamp(lx / 2.5, 0.0, max(count - 1.0, 0.0));
  let i0 = u32(floor(f));
  let i1 = min(i0 + 1u, u32(count - 1.0));
  let base = u32(R.base);
  let a = columns[base + i0];
  let b = columns[base + i1];
  return mix(a, b, f - floor(f));
}

/// True when `px,py` is hidden: outside the drawable clip rect (under the
/// taskbar) or under a window nearer than depth `pz`.
fn occluded(px: f32, py: f32, pz: f32) -> bool {
  if (clip_enabled() && !inside_clip(vec2<f32>(px, py))) {
    return true;
  }
  let n = min(u.i.x, MAX_ROOFS);
  for (var r = 0u; r < n; r++) {
    let R = roofs[r];
    if (R.kind != 1u) { continue; }
    if (R.z >= pz) { continue; }
    if (px >= R.x && px <= R.x + R.w && py >= R.y && py <= R.y + R.win_h) {
      return true;
    }
  }
  return false;
}

/// Atlas UV for a region index (must match `renderer::atlas`).
fn atlas_uv(tex: u32) -> vec4<f32> {
  var px = vec2<f32>(0.0, 0.0);
  var sz = vec2<f32>(64.0, 64.0);
  switch tex {
    case 0u: { px = vec2<f32>(680.0, 0.0); sz = vec2<f32>(64.0, 64.0); }
    case 1u: { px = vec2<f32>(880.0, 0.0); sz = vec2<f32>(128.0, 128.0); }
    case 2u: { px = vec2<f32>(1030.0, 0.0); sz = vec2<f32>(128.0, 128.0); }
    case 3u: { px = vec2<f32>(1180.0, 0.0); sz = vec2<f32>(128.0, 128.0); }
    case 4u: { px = vec2<f32>(760.0, 0.0); sz = vec2<f32>(96.0, 96.0); }
    case 5u: { px = vec2<f32>(1330.0, 0.0); sz = vec2<f32>(64.0, 64.0); }
    case 6u: { px = vec2<f32>(1410.0, 0.0); sz = vec2<f32>(64.0, 64.0); }
    case 7u: { px = vec2<f32>(1490.0, 0.0); sz = vec2<f32>(128.0, 128.0); }
    case 8u: { px = vec2<f32>(1640.0, 0.0); sz = vec2<f32>(128.0, 128.0); }
    case 9u: { px = vec2<f32>(1790.0, 0.0); sz = vec2<f32>(96.0, 96.0); }
    case 10u: { px = vec2<f32>(540.0, 140.0); sz = vec2<f32>(160.0, 48.0); }
    case 11u: { px = vec2<f32>(720.0, 140.0); sz = vec2<f32>(256.0, 128.0); }
    case 12u: { px = vec2<f32>(0.0, 0.0); sz = vec2<f32>(512.0, 288.0); }
    case 13u: { px = vec2<f32>(540.0, 0.0); sz = vec2<f32>(112.0, 112.0); }
    default: { px = vec2<f32>(680.0, 0.0); sz = vec2<f32>(64.0, 64.0); }
  }
  let atlas = vec2<f32>(2048.0, 1024.0);
  return vec4<f32>(
    (px.x + 0.5) / atlas.x,
    (px.y + 0.5) / atlas.y,
    (px.x + sz.x - 0.5) / atlas.x,
    (px.y + sz.y - 0.5) / atlas.y,
  );
}
