struct Effect {
  colours: array<vec4f, 3>,
  size: vec2f, at: vec2f,
  unit: f32, t: f32, alpha: f32, soft: f32,
  low: f32, kind: f32,
}
@group(0) @binding(0) var<uniform> e: Effect;
struct Room {
  size: vec2f, pan: vec2f, screens: vec4f,
  sign: vec4f,
  t: f32, light: f32, low: f32, bars: f32,
}
@group(0) @binding(0) var<uniform> r: Room;
@group(1) @binding(0) var room: texture_2d<f32>;
@group(1) @binding(3) var smooth_: sampler;

@vertex fn all(@builtin(vertex_index) i: u32) -> @builtin(position) vec4f { return vec4f(f32(i & 1u) * 4. - 1., f32(i >> 1u) * 4. - 1., 0., 1.); }
fn ramp(a: f32, b: f32, x: f32) -> f32 { let t = clamp((x - a) / (b - a), 0., 1.); return t * t * (3. - 2. * t); }
fn wrap(a: f32, b: f32) -> f32 { return a - b * floor(a / b); }
fn turned(a: f32) -> mat2x2f { return mat2x2f(cos(a), sin(a), -sin(a), cos(a)); }

const PI = 3.14159265;
fn hash(n: f32) -> f32 { return fract(sin(n * 127.1) * 43758.5453); }
fn edge(d: f32) -> f32 { return clamp(.5 - d / max(fwidth(d), 1e-5), 0., 1.); }
fn star(p: vec2f, r: f32) -> f32 {
  let s = PI / 5.;
  let a = abs(wrap(atan2(p.x, -p.y) + s, 2. * s) - s);
  let q = length(p) * vec2f(cos(a), sin(a));
  let n = .45 * r * vec2f(cos(s), sin(s)) - vec2f(r, 0.);
  return dot(q - vec2f(r, 0.), normalize(vec2f(n.y, -n.x)));
}
fn stars(grid: vec2f) -> f32 {
  let h = hash(dot(floor(grid), vec2f(7., 113.)));
  let q = fract(grid) - .5 + .2 * sin(vec2f(31., 13.) * h);
  return edge(star(turned(3. * h + e.t * .2 * (h - .5)) * q, .05 + .2 * h * h)) * (.8 + .2 * sin(e.t * 2. + h * 43.));
}
@fragment fn effect(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let p = at.xy;
  let d = (p - e.at) / e.unit;
  let far = length(d);
  let y = p.y / e.size.y;
  let t = e.t;
  let c = array(e.colours[0].rgb, e.colours[1].rgb, e.colours[2].rgb);
  var seen = 1.;
  var k = c[0];
  if (e.kind == 0.) {
    let a = atan2(d.y, d.x) / (2. * PI);
    let wide = abs(fract(a * 18. + .05 * t) - .5) - .25;
    let thin = abs(fract(a * 47. - .11 * t) - .5) - .06;
    k = mix(k, c[1], edge(wide * far / 3.));
    k = mix(k, c[2], .45 * edge(thin * far / 7.) * ramp(.75, 1.3, far));
    k = mix(c[2], k, ramp(.35, 1.15, far));
  } else if (e.kind == 5.) {
    k = mix(c[1], c[0], ramp(.3, 1.4, far));
    k = mix(k, vec3f(.50, .66, .88), .5 * stars(d * 5.4 + t * vec2f(.035, .086)));
    k = mix(k, c[2], stars(d * 2.8 + t * vec2f(-.05, .1)));
  } else if (e.kind == 1.) {
    var q = mat2x2f(.97, .24, -.24, .97) * (p - e.at) / e.unit * .95 + t * vec2f(.07, .045);
    q.x += .5 * wrap(floor(q.y), 2.);
    let s = star(turned(.5 * hash(dot(floor(q), vec2f(7., 31.))) - .25) * (fract(q) - .5), .5);
    k = mix(k, c[2], edge(s) * (1. - edge(s + .055)));
    k = mix(k, c[1], edge(s + .1));
  } else if (e.kind == 2.) {
    let i = floor(p.x / e.unit * 26.);
    let h = hash(i);
    k = mix(c[0], c[1], ramp(.1, 1.1, y));
    k = mix(k, c[2], .55 * step(.45, h) * ramp(.3 + .5 * hash(i + 7.) + .04 * sin(t * 1.5 + h * 30.), 0., y));
  } else if (e.kind == 7.) {
    var q = d * 1.9 + t * vec2f(.02, .1);
    q.x += .5 * wrap(floor(q.y), 2.);
    let h = hash(dot(floor(q), vec2f(7., 113.)));
    let s = .16 + .2 * h;
    k = mix(c[0], c[1], step(.6, fract(h * 9.)));
    seen = .5 * step(.35, h) * ramp(s, s - .035, length(fract(q) - .5));
  } else if (e.kind == 3.) { k = mix(c[1], mix(c[2], c[0], ramp(.9, 2., far)), ramp(.3, 1.3 + .1 * sin(t * 2.6), far)); }
  else {
    var q = p / e.unit * 9. + t * vec2f(.25, 0.);
    q.x += .5 * wrap(floor(q.y), 2.);
    k = mix(k, c[1], edge(length(fract(q) - .5) - .46 * ramp(.75, 0., y)));
    k = mix(k, c[2], .5 * ramp(.4, 1.1, y));
  }
  let side = select(1., ramp(0., e.soft, min(min(p.x, e.size.x - p.x), p.y)), e.soft > 0.);
  let a = e.alpha * side * seen * step(p.y, e.size.y - e.low);
  return vec4f(k * a, a);
}

const ART = vec2f(720., 560.);
fn stroke(p: vec2f, a: vec2f, b: vec2f) -> f32 { let q = p - a; let d = b - a; return ramp(3.6, 1.8, length(q - d * clamp(dot(q, d) / dot(d, d), 0., 1.))); }
fn monitor(p: vec2f, mid: vec2f, size: vec2f, tilt: f32, wave: bool) -> vec2f {
  let m = turned(tilt);
  var l = (p - mid) * m;
  if (abs(l.x) >= size.x / 2. - 1. || l.y <= 10. - size.y / 2. || l.y >= size.y / 2. - 1.) { return p; }
  let foot = size.y / 2. - 8.;
  l.y = select(foot - (foot - l.y) / r.bars, l.y + r.sign.y * 22. * (abs(fract(l.x / 17.) - .5) - .25), wave);
  l.y = clamp(l.y, 10. - size.y / 2., size.y / 2. - 2.);
  return mid + m * l;
}
@fragment fn den(@builtin(position) at: vec4f) -> @location(0) vec4f {
  let d = vec2f(at.x - .5 * r.size.x, at.y);
  var q = d * .94 * min(ART.x / r.size.x, ART.y / (r.size.y - r.low)) / ART + vec2f(.5, .02) + r.pan;
  let dim = mix(.5, 1., ramp(.10, .36, length((q - vec2f(.5, .42)) * vec2f(1.25, .8))));
  var p = vec2f(1. - abs(1. - wrap(q.x, 2.)), clamp(q.y, .004, .996)) * ART;
  MONITORS
  let l = (p - SIGN_AT) * turned(SIGN_TILT) - vec2f(0., 3.);
  let good = max(stroke(l, vec2f(-12., 1.), vec2f(-4., 9.)), stroke(l, vec2f(-4., 9.), vec2f(13., -10.)));
  let bad = max(stroke(l, vec2f(-9.), vec2f(9.)), stroke(l, vec2f(-9., 9.), vec2f(9., -9.)));
  let said = max(r.sign.x * good, r.sign.y * bad);
  let plain = (r.sign.x + r.sign.y) * step(abs(l.x), SIGN_SIZE.x / 2. - 1.) * step(abs(l.y + 1.), SIGN_SIZE.y / 2. - 6.);
  q = p / ART * vec2f(1., .5);
  let shown = mix(mix(textureSampleLevel(room, smooth_, vec2f(q.x, q.y + .5), 0.).r, .28, min(1., plain)), .85, said);
  let glow = shown * (.92 + .08 * sin(r.t * .8 + floor(q.x * 5.) * 2.1)) * (1. + .3 * r.sign.z * sin(r.t * 2.));
  let c = (textureSampleLevel(room, smooth_, q, 0.).rgb + glow * r.screens.rgb) * dim;
  return vec4f(c, 1.) * r.light * step(r.low, r.size.y - at.y);
}
