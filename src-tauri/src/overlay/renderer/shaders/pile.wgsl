// Snow drifts: a triangle strip of two vertices per column.

struct PileOut {
  @builtin(position) pos: vec4<f32>,
  // @location(0) d      : depth below the snow surface (negative above it)
  // @location(1) h      : total column thickness
  // @location(2) slope  : surface slope
  // @location(3) anchor : (local x, h - d) pseudo UV
  @location(0) d: f32,
  @location(1) h: f32,
  @location(2) slope: f32,
  @location(3) anchor: vec2<f32>,
};

@vertex
fn vs_pile(
  @location(0) pos: vec3<f32>,
  @location(1) data: vec4<f32>,
) -> PileOut {
  let ndc = to_ndc(pos.xy);
  var out: PileOut;
  out.pos = vec4<f32>(ndc, clamp(pos.z, 0.0, 1.0), 1.0);
  out.d = data.x;
  out.h = data.y;
  out.slope = data.z;
  out.anchor = vec2<f32>(data.w, data.y - data.x);
  return out;
}

@fragment
fn fs_pile(in: PileOut) -> @location(0) vec4<f32> {
  let p = px();
  let h = max(in.h, 0.0);
  let d = in.d;

  let present = smoothstep(0.05, 0.9, h);
  let top = smoothstep(-p * 0.9, p * 0.9, d);
  let inside = 1.0 - smoothstep(h - p * 0.6, h + p * 0.6, d);
  let snow_a = top * inside * present;

  // Body colour: white on top, blue-grey in the depth.
  let t = d / max(h, 1.5);
  let deep = vec3<f32>(0.80, 0.86, 0.95);
  var col = mix(vec3<f32>(1.0, 1.0, 1.0), deep, smoothstep(0.05, 1.0, t) * 0.62);

  // Light from the upper left, only near the skin.
  col += vec3<f32>(clamp(-in.slope, -1.5, 1.5) * 0.05 * (1.0 - smoothstep(5.0, 34.0, d)));
  // Sub-surface glow.
  col += vec3<f32>(0.02, 0.03, 0.05) * (1.0 - smoothstep(1.0, 5.0, d));
  // Contact darkening where the snow meets the window.
  col *= 1.0 - 0.14 * smoothstep(h - 3.5, h, d) * smoothstep(1.0, 5.0, h);

  // Grain.
  let g = fbm(in.anchor * vec2<f32>(0.55, 0.75));
  col *= 0.955 + 0.06 * g;

  // Rim highlight.
  let rim = 1.0 - smoothstep(0.0, 1.7, d);
  col = mix(col, vec3<f32>(1.0, 1.0, 1.0), rim * 0.55);

  // Shimmer: 2.2 DIP grid, ~2% of cells sparkle.
  let cell = floor(in.anchor / 2.2);
  let r = hash12(cell);
  if (r > 0.978) {
    let centre = (cell + vec2<f32>(0.5, 0.5)) * 2.2;
    let dist = length(in.anchor - centre) / 1.1;
    let twinkle = pow(max(0.0, sin(u.a.w * (1.2 + r * 2.8) + r * 73.0)), 18.0);
    let falloff = 1.0 - smoothstep(0.0, 1.0, dist);
    col += vec3<f32>(0.85, 0.95, 1.0) * twinkle * falloff * 1.6;
  }

  // Pale halo just above the shell so it reads on light wallpapers.
  let halo = (1.0 - top) * smoothstep(-2.4, -0.2, d) * present * (0.10 + 0.10 * u.b.y);

  // Contact shadow below the ledge.
  let below = d - h;
  let sh = pow(1.0 - smoothstep(0.0, 5.5, below), 2.0) * 0.30 * smoothstep(0.5, 6.0, h);
  let shadow_col = vec3<f32>(0.10, 0.14, 0.22);

  let rgb = col * snow_a + halo + shadow_col * sh * (1.0 - snow_a);
  let a = snow_a + sh * (1.0 - snow_a);
  return vec4<f32>(rgb, a);
}
