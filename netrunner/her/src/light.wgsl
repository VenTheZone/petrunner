struct One {
  view: vec4f, cut: vec4f, cam: vec4f,
  push: vec4f,
  area: vec4f, lid: vec4f,
  look: vec4f,
  neon: vec4f,
  eye: vec4f,
  foot: vec4f,
  status: vec4f,
  more: vec4f,
}
@group(0) @binding(0) var<uniform> u: One;
@group(1) @binding(0) var tex: texture_2d<f32>;
@group(1) @binding(1) var mask: texture_2d<f32>;
@group(1) @binding(2) var shape: texture_2d<f32>;
@group(1) @binding(3) var smooth_: sampler;

struct Point { @builtin(position) at: vec4f, @location(0) uv: vec2f, @location(1) soft: vec2f, @location(2) face: vec2f }
const FAR = 1900.;
const MID = vec2f(512., 700.);
const TRUE = 110.;
const END = 1280.;

fn seen(q: vec3f) -> vec2f {
  var p = vec3f(q.x * u.cam.x + q.z * u.cam.y, q.y, q.z * u.cam.x - q.x * u.cam.y);
  p = vec3f(p.x, p.y * u.cam.z + p.z * u.cam.w, p.z * u.cam.z - p.y * u.cam.w);
  return p.xy * FAR / (FAR + TRUE * u.push.z - p.z) + MID;
}
@vertex fn point(@location(0) a: vec4f, @location(1) soft: vec2f, @location(2) z: vec2f) -> Point {
  let p = vec3f(a.xy - MID, z.x * u.push.z);
  var q = seen(p);
  q.y += z.y * u.push.z * max(0., END + 24. - seen(vec3f(p.x, END - MID.y, p.z)).y);
  return Point(vec4f((q + u.push.xy) * u.view.xy + u.view.zw, 0., 1.), (soft - u.cut.xy) * u.cut.zw, soft, a.zw);
}
fn ramp(a: f32, b: f32, x: f32) -> f32 { let t = clamp((x - a) / (b - a), 0., 1.); return t * t * (3. - 2. * t); }
fn shade(at: vec2f) -> f32 { return textureSampleLevel(shape, smooth_, at, 0.).r; }
@fragment fn paint(p: Point) -> @location(0) vec4f {
  var o = textureSample(tex, smooth_, p.uv) * u.more.x;
  let cover = textureSample(mask, smooth_, (p.face - u.area.xy) / max(u.area.zw, vec2f(1.))).a;
  let light = u.more.y;
  if (u.look.y > 0.) { return vec4f(mix(vec3f(1.), select(vec3f(.62, .64, .86), vec3f(.88, .71, .71), u.look.z > 0.), ramp(.36, .46, shade(p.soft)) * u.look.y * light), 1.); }
  if (u.neon.b > 0.) { return vec4f(u.neon.rgb, 1.) * ramp(.2, .8, o.a) * step(o.r, o.b + .02 * o.a) * u.look.x * light; }
  if (u.area.z > 0.) { o *= cover; }
  if (u.eye.z > 0.) {
    let t = clamp((p.face.x - u.eye.x) / u.eye.y, -1., 1.);
    let below = p.face.y - (u.lid.x + t * (u.lid.y + t * (u.lid.z + t * u.lid.w)));
    o *= ramp(-.6, .6, below + 5.);
    if (u.eye.z > 1.) { o *= ramp(-.6, .6, u.foot.x + t * u.foot.y - p.face.y); }
  }
  if (o.a < .004) { discard; }
  let kind = u.more.w;
  if (kind == 0. || light <= 0.) { return o; }
  let c = o.rgb / o.a;
  var lit = c;
  let warm = ramp(.03, .10, c.r - c.b) * ramp(.55, .75, c.g);
  if (u.look.x > 0.) {
    let far = shade(p.soft + (vec2f(1., .7) + u.foot.zw * 1.6) * u.look.x / 4. / vec2f(textureDimensions(shape)));
    lit *= mix(vec3f(1.), mix(vec3f(.80, .82, .95), vec3f(.96, .84, .82), warm), ramp(.46, .36, far));
  }
  if (kind == 3.) { lit = mix(lit, u.status.rgb, (1. - ramp(1., 2.5, abs(p.face.y - 86. - .08 * p.face.x))) * ramp(27., 42., p.face.x) * (1. - ramp(248., 266., p.face.x))); }
  else { lit += vec3f(-.06, -.01, .04) * (1. - .6 * warm) * u.more.z * select(ramp(700., 960., p.face.y), .8, kind == 2.); }
  return vec4f(mix(c, lit, light) * o.a, o.a);
}
