// Pass 1: retire dead particles and push them onto the free list.

@compute @workgroup_size(256)
fn recycle(@builtin(global_invocation_id) gid: vec3<u32>) {
  let i = gid.x;
  if (i >= CAP) {
    return;
  }
  var p = particles[i];

  // Lifetime expiry for the short-lived kinds.
  if (p.alive == 1u && p.max_life > 0.0 && p.life >= p.max_life) {
    p.alive = 0u;
  }

  // Only enqueue a slot the first time it is seen dead.
  if (p.alive == 0u && p.queued == 0u) {
    let slot = atomicAdd(&counters.free_count, 1u);
    if (slot < CAP) {
      free_list[slot] = i;
      p.queued = 1u;
    } else {
      atomicSub(&counters.free_count, 1u);
    }
  }
  particles[i] = p;
}
