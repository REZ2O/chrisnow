// Occluders: window rectangles written to the depth buffer only.
// Compiled as `common.wgsl ++ occ.wgsl`.

struct OccOut {
  @builtin(position) pos: vec4<f32>,
};

@vertex
fn vs_occ(@location(0) p: vec3<f32>) -> OccOut {
  var out: OccOut;
  // p.z is a 0..1 distance (0 = nearest), which is also WebGPU's clip-space z.
  out.pos = vec4<f32>(to_ndc(p.xy), clamp(p.z, 0.0, 1.0), 1.0);
  return out;
}

// Depth-only pass: the colour attachment exists (the pass has one) but nothing is written.
@fragment
fn fs_occ() -> @location(0) vec4<f32> {
  return vec4<f32>(0.0, 0.0, 0.0, 0.0);
}
