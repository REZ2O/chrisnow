// Window-corner frost. Drawn as a single full-screen quad (no vertex buffer).

@vertex
fn vs_frost(@builtin(vertex_index) index: u32) -> @builtin(position) vec4<f32> {
  var corners = array<vec2<f32>, 4>(
    vec2<f32>(-1.0, -1.0),
    vec2<f32>(1.0, -1.0),
    vec2<f32>(-1.0, 1.0),
    vec2<f32>(1.0, 1.0),
  );
  // Clip-space square; the scissor handles the taskbar cut-out.
  return vec4<f32>(corners[index], 0.0, 1.0);
}

@fragment
fn fs_frost(@builtin(position) frag: vec4<f32>) -> @location(0) vec4<f32> {
  let amount = u.d.y;
  if (amount < 0.01) {
    discard;
  }
  let res = resolution();
  let p = frag.xy / dpr();

  // Distance to the nearest corner, normalised by the short side.
  let m = min(res.x, res.y);
  let d0 = length(p - vec2<f32>(0.0, 0.0)) / m;
  let d1 = length(p - vec2<f32>(res.x, 0.0)) / m;
  let d2 = length(p - vec2<f32>(0.0, res.y)) / m;
  let d3 = length(p - vec2<f32>(res.x, res.y)) / m;
  let r = min(min(d0, d1), min(d2, d3));

  let reach = amount * 0.36;
  let wobble = (fbm(p / 85.0) - 0.5) * 0.14;
  let corner_mask = 1.0 - smoothstep(reach * 0.62, reach, r + wobble);

  // Edges: a thin band along the screen border.
  let edge_reach = amount * 0.035;
  let ex = min(p.x, res.x - p.x) / m;
  let ey = min(p.y, res.y - p.y) / m;
  let edge = 1.0 - smoothstep(0.0, edge_reach, min(ex, ey));

  var mask = clamp(max(corner_mask, edge * 0.85), 0.0, 1.0);
  if (mask <= 0.001) {
    discard;
  }

  // Needles radiating from the corners.
  let ang = atan2(p.y - res.y * 0.5, p.x - res.x * 0.5);
  let radial = fbm(vec2<f32>(ang * 34.0, length(p) / m * 2.2));
  let ridge = pow(1.0 - abs(2.0 * radial - 1.0), 12.0);

  // Feathery branches.
  let fine = fbm(p / 26.0 + vec2<f32>(11.0, 3.0));
  let fern = pow(1.0 - abs(2.0 * fine - 1.0), 11.0);
  let hair = pow(1.0 - abs(2.0 * fbm(p / 9.0) - 1.0), 16.0);

  let detail = ridge * 0.55 + fern * 0.35 + hair * 0.18;
  mask *= 0.55 + 0.75 * detail;

  let tint = mix(vec3<f32>(0.78, 0.89, 1.0), vec3<f32>(1.0, 1.0, 1.0), detail);
  let alpha = clamp(mask * 0.78, 0.0, 0.78);

  // A few frozen sparkles.
  let cell = floor(p / 18.0);
  let rr = hash12(cell);
  var boost = 0.0;
  if (rr > 0.994) {
    boost = 0.25;
  }

  return vec4<f32>(tint * alpha + vec3<f32>(boost), alpha + boost);
}
