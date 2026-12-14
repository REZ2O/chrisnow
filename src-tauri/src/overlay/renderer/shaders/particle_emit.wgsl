// Pass 2: plan the per-layer emission count (single thread), then expand the
// plan plus the CPU spawn requests in parallel.

@compute @workgroup_size(1)
fn emit_plan() {
  let h = u.a.y;
  for (var L = 0u; L < 3u; L++) {
    let budget = u.f[L];
    var speed = 37.0;
    if (L == 1u) { speed = 75.0; }
    if (L == 2u) { speed = 205.0; }
    let life = max((h + 60.0) / speed, 1.0);
    let width = max(u.h[L], 1.0);
    var acc = acc_get(L);
    acc += (budget / life) * u.b.w * width / max(u.a.x, 1.0);
    let n = u32(acc);
    acc_set(L, acc - f32(n));
    plan_set(L, min(n, PER_LAYER_CAP));
    alloc_reset(L);
    inst_reset(L);
  }
}

fn rnd2(a: f32, b: f32) -> vec2<f32> {
  return vec2<f32>(
    hash12(vec2<f32>(a, b)),
    hash12(vec2<f32>(b + 13.7, a + 7.3)),
  );
}

fn spawn_flake(L: u32, idx: u32, j: u32) -> Particle {
  let r = rnd2(f32(idx) * 0.731 + f32(j) * 3.77, u.a.w * 0.13 + f32(L) * 5.1);
  var p: Particle;
  p.alive = 1u;
  p.queued = 0u;
  p.kind = L;
  p.life = 0.0;
  p.max_life = 0.0;
  p.grow = 0.0;
  p.rot = r.x * 6.283;
  p.ext = vec2<f32>(0.0, 0.0);
  p.seed = r.y * 97.0;
  p.z = 0.0;

  if (L == KIND_FAR) {
    p.pos = vec2<f32>(u.g[0] + u.h[0] * r.x, -12.0 - 40.0 * r.y);
    p.vel = vec2<f32>(0.0, 26.0 + 22.0 * r.y);
    p.size = 1.1 + 1.5 * r.x;
    p.alpha = 0.35 + 0.35 * r.y;
    p.tex = 0u;
    p.vrot = 0.0;
    p.mass = 0.35;
    p.z = 0.995;
  } else if (L == KIND_MID) {
    p.pos = vec2<f32>(u.g[1] + u.h[1] * r.x, -10.0 - 60.0 * r.y);
    p.vel = vec2<f32>(0.0, 52.0 + 46.0 * r.y);
    if (r.y > 0.74) {
      // Snowflakes with visible arms: a quarter of the mid layer carries the
      // snowflake silhouette, the rest are soft specks that only fill space.
      p.size = 9.0 + 8.0 * r.x;
      p.alpha = 0.9 + 0.1 * r.x;
      p.tex = 1u + u32(r.x * 2.999);
      p.mass = 3.2;
      p.vrot = (r.x - 0.5) * 1.2;
    } else {
      p.size = 3.4 + 3.4 * r.x;
      p.alpha = 0.7 + 0.26 * r.y;
      p.tex = 0u;
      p.mass = 0.6 + 1.2 * r.x;
      p.vrot = (r.y - 0.5) * 1.6;
    }
  } else {
    p.pos = vec2<f32>(u.g[2] + u.h[2] * r.x, -50.0 - 60.0 * r.y);
    p.vel = vec2<f32>(0.0, 150.0 + 110.0 * r.y);
    p.size = 18.0 + 26.0 * r.x;
    p.alpha = 0.09 + 0.13 * r.y;
    p.tex = 4u;
    p.vrot = 0.0;
    p.mass = 0.0;
  }
  return p;
}

fn spawn_from_request(q: u32, m: u32) -> Particle {
  // Read members individually: the element contains an atomic, so it cannot be copied.
  let req_kind = spawn_req[q].kind;
  let req_x = spawn_req[q].x;
  let req_y = spawn_req[q].y;
  let req_vx = spawn_req[q].vx;
  let req_vy = spawn_req[q].vy;
  let req_size = spawn_req[q].size;
  let req_jitter = spawn_req[q].jitter;
  let req_mass = spawn_req[q].mass;
  let req_z = spawn_req[q].z;
  let r = rnd2(f32(q) * 0.917 + f32(m) * 1.37, u.a.w * 0.21);
  var p: Particle;
  p.alive = 1u;
  p.queued = 0u;
  p.kind = req_kind;
  p.life = 0.0;
  p.max_life = 0.0;
  p.grow = 0.0;
  p.alpha = 1.0;
  p.mass = req_mass;
  p.z = req_z;
  p.seed = r.x * 97.0;
  p.tex = 5u;
  p.size = req_size;
  p.rot = r.y * 6.283;
  p.vrot = (r.y - 0.5) * 2.0;
  p.ext = vec2<f32>(0.0, 0.0);
  p.pos = vec2<f32>(
    req_x + (r.x - 0.5) * req_jitter * 2.0,
    req_y + (r.y - 0.5) * req_jitter,
  );

  if (req_kind == KIND_CLUMP) {
    p.size = clamp(sqrt(max(req_mass, 1.0)) * 1.25, 2.6, 10.0);
    p.vel = vec2<f32>(req_vx * (0.6 + 0.8 * r.x), req_vy * (0.7 + 0.6 * r.y));
    p.tex = select(5u, 6u, r.x > 0.5);
    p.vrot = (r.y - 0.5) * 3.0;
  } else if (req_kind == KIND_POWDER) {
    let a = r.x * 6.283;
    let sp = 40.0 + 90.0 * r.y;
    p.vel = vec2<f32>(cos(a) * sp, sin(a) * sp - 30.0);
    p.size = req_size * (1.0 + r.y);
    p.max_life = 0.35 + 0.6 * r.y;
    p.tex = 7u;
    p.alpha = 0.9;
  } else if (req_kind == KIND_SMOKE) {
    p.vel = vec2<f32>((r.x - 0.5) * 20.0, -30.0 - 20.0 * r.y);
    p.size = req_size * 2.6;
    p.grow = req_size * 2.4;
    p.max_life = 0.9 + 0.5 * r.y;
    p.tex = 8u;
    p.alpha = 0.42;
  } else {
    let a = r.y * 6.283;
    let sp = 60.0 + 140.0 * r.x;
    p.vel = vec2<f32>(cos(a) * sp, sin(a) * sp);
    p.max_life = 0.45 + 0.4 * r.y;
    p.tex = 9u;
    p.alpha = 1.0;
  }
  return p;
}

@compute @workgroup_size(256)
fn emit_write(@builtin(global_invocation_id) gid: vec3<u32>) {
  let k = gid.x;

  if (k < 3u * PER_LAYER_CAP) {
    let L = k / PER_LAYER_CAP;
    let j = alloc_add(L);
    if (j >= plan_get(L)) {
      return;
    }
    let idx = take_free();
    if (idx < 0) {
      return;
    }
    particles[u32(idx)] = spawn_flake(L, u32(idx), j);
    return;
  }

  let q = k - 3u * PER_LAYER_CAP;
  if (q >= counters.spawn_count) {
    return;
  }
  if (atomicAdd(&spawn_req[q].claimed, 1u) != 0u) {
    return;
  }
  let n = min(spawn_req[q].n, 36u);
  for (var m = 0u; m < n; m++) {
    let idx = take_free();
    if (idx < 0) {
      break;
    }
    particles[u32(idx)] = spawn_from_request(q, m);
  }
}
