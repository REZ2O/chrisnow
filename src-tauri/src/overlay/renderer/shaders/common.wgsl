// Shared preamble: uniforms, atlas bindings and the noise library.
// Every shader file is compiled as `common.wgsl ++ <file>`.

struct Uniforms {
  // res.xy (DIP), dpr, time
  a: vec4<f32>,
  // wind, light, cursor_on, dt
  b: vec4<f32>,
  // cursor.xy, cursor velocity.xy
  c: vec4<f32>,
  // deposit_mul, frost, far_enabled, shimmer
  d: vec4<f32>,
  // clip: x, y, w, h  (w <= 0 => disabled)
  e: vec4<f32>,
  // emission targets for the three layers
  f: vec4<f32>,
  // emission x origins
  g: vec4<f32>,
  // emission extents
  h: vec4<f32>,
  // roof_count, flags, seed, pad
  i: vec4<u32>,
};

@group(0) @binding(0) var<uniform> u: Uniforms;
@group(0) @binding(1) var atlas_tex: texture_2d<f32>;
@group(0) @binding(2) var atlas_smp: sampler;

fn resolution() -> vec2<f32> { return u.a.xy; }
fn dpr() -> f32 { return max(u.a.z, 0.0001); }
fn px() -> f32 { return 1.0 / dpr(); }

fn hash12(p: vec2<f32>) -> f32 {
  var p3 = fract(vec3<f32>(p.x, p.y, p.x) * 0.1031);
  p3 += dot(p3, vec3<f32>(p3.y, p3.z, p3.x) + 33.33);
  return fract((p3.x + p3.y) * p3.z);
}

fn vnoise(p: vec2<f32>) -> f32 {
  let i = floor(p);
  let f = fract(p);
  let a = hash12(i);
  let b = hash12(i + vec2<f32>(1.0, 0.0));
  let c = hash12(i + vec2<f32>(0.0, 1.0));
  let d = hash12(i + vec2<f32>(1.0, 1.0));
  let uv = f * f * (3.0 - 2.0 * f);
  return mix(mix(a, b, uv.x), mix(c, d, uv.x), uv.y);
}

fn fbm(p0: vec2<f32>) -> f32 {
  var p = p0;
  var a = 0.5;
  var sum = 0.0;
  for (var i = 0; i < 5; i++) {
    sum += vnoise(p) * a;
    p = p * 2.03 + vec2<f32>(17.1, 9.2);
    a *= 0.5;
  }
  return sum;
}

// --- shared small helpers -------------------------------------------------

fn clip_enabled() -> bool { return u.e.z > 0.5 && u.e.w > 0.5; }

fn inside_clip(p: vec2<f32>) -> bool {
  if (!clip_enabled()) { return true; }
  return p.x >= u.e.x && p.y >= u.e.y && p.x <= u.e.x + u.e.z && p.y <= u.e.y + u.e.w;
}

fn to_ndc(p: vec2<f32>) -> vec2<f32> {
  let r = resolution();
  return vec2<f32>(p.x / r.x * 2.0 - 1.0, 1.0 - p.y / r.y * 2.0);
}
