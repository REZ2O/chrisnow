// Pass 3: integrate motion, resolve collisions and write deposits back to the CPU.

fn deposit_at(r: u32, lx: f32, mass: f32, size: f32) {
  let slot = atomicAdd(&counters.deposit_count, 1u);
  if (slot < DEP_CAP) {
    deposits[slot] = Deposit(r, lx, mass * u.d.x, size);
  } else {
    atomicSub(&counters.deposit_count, 1u);
  }
}

/// Returns true when the particle landed (and has been killed).
/// `radius` is the deposit kernel width, exactly as the original passes it
/// (3 for flakes, 4 for crystals, max(4, size*1.2) for clumps).
fn try_hit(px: f32, y0: f32, y1: f32, mass: f32, radius: f32, i: u32) -> bool {
  let n = min(u.i.x, MAX_ROOFS);
  for (var r = 0u; r < n; r++) {
    let R = roofs[r];
    if (R.max_h < 2.5) {
      continue;
    }
    let lx = px - R.x;
    if (lx < 0.0 || lx > R.w) {
      continue;
    }
    let surface = sample_columns(R, lx);
    let sy = R.y - surface;
    if (R.kind == 0u) {
      if (y1 >= sy) {
        deposit_at(R.id, lx, mass, radius);
        particles[i].alive = 0u;
        return true;
      }
    } else if (y0 <= sy + 1.0 && y1 >= sy - 0.5) {
      // Only a ledge that is actually visible catches snow: a nearer window
      // covering this edge both hides its pile and keeps it out of the way.
      if (occluded(px, sy - 1.0, R.z)) {
        continue;
      }
      deposit_at(R.id, lx, mass, radius);
      particles[i].alive = 0u;
      return true;
    }
  }
  return false;
}

@compute @workgroup_size(256)
fn simulate(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = gid.x;
  if (i >= CAP) {
    return;
  }
  var p = particles[i];
  if (p.alive == 0u) {
    return;
  }
  let dt = u.b.w;
  let kind = p.kind;
  p.life += dt;

  if (kind <= KIND_NEAR) {
    let layer = layer_coef(kind);
    let sway_f = 0.6 + f32(seed_u(p.seed)) * 0.11;
    var sway_a = 14.0;
    if (kind == KIND_NEAR) {
      sway_a = 26.0;
    }
    if (kind == KIND_FAR) {
      sway_a = 6.0;
    }
    let sway = cos(u.a.w * sway_f + p.seed) * sway_a * sway_f * 0.5;

    var ex = p.ext;
    if (u.b.z > 0.5 && kind != KIND_FAR) {
      let d = distance(p.pos, u.c.xy);
      if (d < 120.0) {
        let f = pow(1.0 - d / 120.0, 2.0);
        let dir = normalize(p.pos - u.c.xy + vec2<f32>(0.001, 0.001));
        ex += (u.c.zw * 0.85 * f + dir * 260.0 * f) * dt * 5.0;
      }
    }

    let nx = p.pos.x + (u.b.x * layer + sway + ex.x) * dt;
    let ny = p.pos.y + (p.vel.y + ex.y) * dt;
    p.rot += p.vrot * dt;
    p.ext = ex * exp(-2.4 * dt);

    if (kind == KIND_MID && try_hit(nx, p.pos.y, ny, p.mass, select(3.0, 4.0, p.tex != 0u), i)) {
      return;
    }
    if (ny > u.a.y + 40.0 || nx < -u.a.x - 100.0 || nx > 2.0 * u.a.x + 100.0) {
      p.alive = 0u;
      particles[i] = p;
      return;
    }
    p.pos = vec2<f32>(nx, ny);
  } else if (kind == KIND_CLUMP) {
    p.vel.y += 1250.0 * dt;
    p.vel.x *= exp(-0.6 * dt);
    let nx = p.pos.x + p.vel.x * dt;
    let ny = p.pos.y + p.vel.y * dt;
    if (p.vel.y > 0.0) {
      if (try_hit(nx, p.pos.y, ny, p.mass, max(4.0, p.size * 1.2), i)) {
        return;
      }
    }
    if (ny > u.a.y + 40.0) {
      p.alive = 0u;
      particles[i] = p;
      return;
    }
    p.pos = vec2<f32>(nx, ny);
    p.rot += p.vrot * dt;
  } else {
    var drag = 2.0;
    if (kind == KIND_SMOKE) {
      drag = 1.2;
      p.size += p.grow * dt * 0.4;
    }
    if (kind == KIND_SPARK) {
      p.vel.y += 320.0 * dt;
    }
    let k = exp(-drag * dt);
    p.vel *= k;
    p.pos += p.vel * dt;
    p.rot += p.vrot * dt;
    if (p.max_life > 0.0 && p.life >= p.max_life) {
      p.alive = 0u;
      particles[i] = p;
      return;
    }
    if (p.pos.y > u.a.y + 60.0 || p.pos.y < -200.0) {
      p.alive = 0u;
      particles[i] = p;
      return;
    }
  }
  particles[i] = p;
}
