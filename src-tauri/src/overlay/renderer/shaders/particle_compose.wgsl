// Pass 4: turn live particles into render instances.
// Three regions of one buffer: back (behind windows), front, additive.

@compute @workgroup_size(256)
fn compose(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = gid.x;
  if (i >= CAP) {
    return;
  }
  let p = particles[i];
  if (p.alive == 0u) {
    return;
  }
  if (p.size <= 0.2 || p.alpha <= 0.002) {
    return;
  }

  var base = INST_FRONT_BASE;
  var cap = INST_FRONT_CAP;
  var bucket = 1u;
  if (p.kind == KIND_FAR) {
    base = INST_BACK_BASE;
    cap = INST_BACK_CAP;
    bucket = 0u;
  } else if (p.kind == KIND_SPARK) {
    base = INST_ADD_BASE;
    cap = INST_ADD_CAP;
    bucket = 2u;
  }

  let k = clamp(p.life / max(p.max_life, 0.0001), 0.0, 1.0);
  var alpha = p.alpha;
  if (p.kind == KIND_POWDER) {
    alpha *= 1.0 - k;
  } else if (p.kind == KIND_SMOKE) {
    alpha *= (1.0 - k) * min(1.0, k * 8.0);
  } else if (p.kind == KIND_SPARK) {
    alpha *= (1.0 - k) * (1.0 - k);
  }
  if (alpha <= 0.002) {
    return;
  }

  let slot = inst_add(bucket);
  if (slot >= cap) {
    inst_sub(bucket);
    return;
  }

  let w = p.size;
  let off = base + slot * INST_VECS;
  instances[off] = vec4<f32>(p.pos.x, p.pos.y, w, w);
  instances[off + 1u] = vec4<f32>(p.rot, p.z, 0.0, 0.0);
  instances[off + 2u] = atlas_uv(p.tex);
  instances[off + 3u] = vec4<f32>(alpha, alpha, alpha, alpha);
}
