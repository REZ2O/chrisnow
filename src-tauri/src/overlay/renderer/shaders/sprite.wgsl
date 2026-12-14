// Instanced quads: snowflakes, crystals, clumps, powder, smoke, sparks and plow sprites.

struct SpriteOut {
  @builtin(position) pos: vec4<f32>,
  @location(0) uv: vec2<f32>,
  @location(1) color: vec4<f32>,
};

@vertex
fn vs_sprite(
  @location(0) corner: vec2<f32>,
  @location(1) rect: vec4<f32>,
  @location(2) rotz: vec2<f32>,
  @location(3) uv4: vec4<f32>,
  @location(4) color: vec4<f32>,
) -> SpriteOut {
  let c = cos(rotz.x);
  let s = sin(rotz.x);
  let local = vec2<f32>(corner.x * rect.z, corner.y * rect.w);
  let rotated = vec2<f32>(local.x * c - local.y * s, local.x * s + local.y * c);
  let world = vec2<f32>(rect.x + rotated.x, rect.y + rotated.y);
  let ndc = to_ndc(world);

  var out: SpriteOut;
  // Depth is a 0..1 distance (0 = nearest). WebGPU clip-space z must stay in
  // [0, 1]; anything below zero is clipped away entirely.
  out.pos = vec4<f32>(ndc, clamp(rotz.y, 0.0, 1.0), 1.0);
  out.uv = mix(uv4.xy, uv4.zw, corner + vec2<f32>(0.5, 0.5));
  out.color = color;
  return out;
}

@fragment
fn fs_sprite(in: SpriteOut) -> @location(0) vec4<f32> {
  let t = textureSample(atlas_tex, atlas_smp, in.uv);
  // Premultiplied output: instance colour is already premultiplied, the texture
  // is straight alpha, so multiply rgb by the texture alpha as well.
  let a = in.color.a * t.a;
  return vec4<f32>(in.color.rgb * t.rgb * t.a, a);
}
