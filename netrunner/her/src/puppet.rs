use crate::parts::*;
use crate::poses::K::*;
use crate::poses::*;
use std::f64::consts::PI;
use std::sync::OnceLock;

const H: f64 = 1. / 120.;
const SUB: usize = 8;
fn clamp(x: f64) -> f64 { x.clamp(0., 1.) }
fn wrap(a: f64) -> f64 { a - 2. * PI * (a / (2. * PI)).round() }
fn soft(x: f64, end: f64, room: f64) -> f64 { if x > end { end + room * ((x - end) / room).tanh() } else { x } }
fn stretched(x: f64, y: f64, dx: f64, dy: f64, more: f64) -> P { let k = clamp((x * dx + y * dy) / (dx * dx + dy * dy)) * more; [dx * k, dy * k] }
fn turned(&ArmPlan { axis: [ux, uy], grip, .. }: &ArmPlan, &Bite { spin, slide, close, size, .. }: &Bite, x: f64, y: f64) -> P {
    let (x, y, c, s) = (x - grip[0], y - grip[1], spin.cos() * size, spin.sin() * size);
    [x * c - y * s - x + ux * slide - close, x * s + y * c - y + uy * slide]
}
fn most(x: f64, free: f64, more: f64) -> f64 { x.signum() * soft(x.abs(), free, more) }

#[derive(Clone)]
pub struct Dice(u64);
impl Dice {
    pub fn new(seed: u64) -> Dice { Dice(seed % 2147483646 + 1) }
    pub fn next(&mut self) -> f64 { self.0 = self.0 * 16807 % 2147483647; self.0 as f64 / 2147483647. }
    fn between(&mut self, a: f64, b: f64) -> f64 { a + self.next() * (b - a) }
    fn side(&mut self) -> f64 { if self.next() < 0.5 { -1. } else { 1. } }
}

#[derive(Clone, Copy, Default)]
pub struct Spring { pub x: f64, pub v: f64 }
impl Spring {
    fn to(&mut self, target: f64, k: f64, c: f64) { self.v += (k * (target - self.x) - c * self.v) * H; self.x += self.v * H; }
}

pub struct Curve { n: usize, rest: Vec<P>, now: Vec<[f64; 4]> }
impl Curve {
    fn new(j: &[P]) -> Curve {
        let n = j.len() - 1;
        let at = |i: isize| j[i.clamp(0, n as isize) as usize];
        let rest: Vec<P> = (0..=n * SUB).map(|i| {
            let b = (n - 1).min(i / SUB);
            let (t, b) = (i as f64 / SUB as f64 - b as f64, b as isize);
            let (p, q, r, s) = (at(b - 1), at(b), at(b + 1), at(b + 2));
            [0, 1].map(|k| q[k] + 0.5 * t * (r[k] - p[k] + t * (2. * p[k] - 5. * q[k] + 4. * r[k] - s[k] + t * (3. * (q[k] - r[k]) + s[k] - p[k]))))
        }).collect();
        Curve { n, now: rest.iter().map(|&[x, y]| [x, y, 1., 0.]).collect(), rest }
    }
    fn bind(&self, x: f64, y: f64) -> [f64; 4] {
        let mut best = [0., 0., 0., f64::INFINITY];
        for (i, w) in self.rest.windows(2).enumerate() {
            let ([ax, ay], [bx, by]) = (w[0], w[1]);
            let (dx, dy) = (bx - ax, by - ay);
            let t = clamp(((x - ax) * dx + (y - ay) * dy) / (dx * dx + dy * dy));
            let (ox, oy) = (x - ax - dx * t, y - ay - dy * t);
            let d = ox.hypot(oy);
            if d < best[3] { best = [i as f64 + t, ox, oy, d]; }
        }
        best
    }
    fn pose(&mut self, turn: impl Fn(f64) -> f64, [mut x, mut y]: P) {
        let mut a = turn(0.);
        self.now[0] = [x, y, a.cos(), a.sin()];
        for i in 1..self.rest.len() {
            let ([px, py], [qx, qy]) = (self.rest[i - 1], self.rest[i]);
            let b = turn(i as f64 / SUB as f64);
            let ((s, c), dx, dy) = (((a + b) / 2.).sin_cos(), qx - px, qy - py);
            x += dx * c - dy * s;
            y += dx * s + dy * c;
            self.now[i] = [x, y, b.cos(), b.sin()];
            a = b;
        }
    }
    fn place(&self, [s, ox, oy]: [f64; 3]) -> P {
        let i = (self.rest.len() - 2).min(s as usize);
        let (t, a, b) = (s - i as f64, self.now[i], self.now[i + 1]);
        let (c, n) = (mix(a[2], b[2], t), mix(a[3], b[3], t));
        [mix(a[0], b[0], t) + ox * c - oy * n, mix(a[1], b[1], t) + ox * n + oy * c]
    }
}
fn three([a, b, c, _]: [f64; 4]) -> [f64; 3] { [a, b, c] }

#[derive(Clone, Copy)]
struct Bead { x: f64, y: f64, vx: f64, vy: f64 }
struct Chain { lock: Lock, seed: f64, most: f64, curve: Curve, bones: Vec<(f64, f64)>, p: Vec<Bead>, turn: Vec<f64>, on: On, roots: Option<[P; 4]>, home: P }
impl Chain {
    fn new(lock: Lock, part: &Part) -> Chain {
        let j = lock.j;
        Chain {
            seed: if lock.seed.is_nan() { j[0][0] * 0.013 } else { lock.seed }, most: 1.2, curve: Curve::new(j),
            bones: j.windows(2).map(|w| { let (dx, dy) = (w[1][0] - w[0][0], w[1][1] - w[0][1]); (dx.hypot(dy), dy.atan2(dx)) }).collect(),
            p: j.iter().map(|&[x, y]| Bead { x, y, vx: 0., vy: 0. }).collect(), turn: vec![0.; j.len() - 1],
            on: part.on, roots: part.g.map(|g| nets()[g as usize].each_ref().map(|net| moved(net, j[0][0], j[0][1]))), home: j[0], lock,
        }
    }
    fn step(&mut self, root: P, phi: f64, now: f64, idle: f64, bend: impl Fn(f64) -> f64) {
        let (l, seed, n) = (&self.lock, self.seed, self.bones.len());
        let [rx, ry] = [0, 1].map(|i| self.home[i] + (root[i] - self.home[i]) * l.pull);
        let p = &mut self.p;
        p[0] = Bead { x: rx, y: ry, vx: (rx - p[0].x) / H, vy: (ry - p[0].y) / H };
        let wind = (now * 0.61 + seed * 0.3).sin() * 0.7 + (now * 1.07 + 1.3 + seed * 0.3).sin() * 0.5 + (now * 2.63 + seed).sin() * 0.25;
        let damp = (-l.c * H).exp();
        for i in 0..n {
            let ((len, rest), up, mut q) = (self.bones[i], p[i], p[i + 1]);
            let f = (i + 1) as f64 / n as f64;
            let a = rest + phi * (1. - l.hang * f) + idle * l.amp * ((now * 1.7 + seed - i as f64 * 0.85).sin() + wind) * f + bend(f);
            let (k, ox, oy) = (l.k * (1. - 0.45 * i as f64 / n as f64), q.x, q.y);
            q.vx += (up.vx - q.vx) * l.soft * H;
            q.vy += (up.vy - q.vy) * l.soft * H;
            q.vx = (q.vx + k * (up.x + a.cos() * len - q.x) * H) * damp;
            q.vy = (q.vy + k * (up.y + a.sin() * len - q.y) * H) * damp;
            let (x, y) = (q.x + q.vx * H - up.x, q.y + q.vy * H - up.y);
            let d = match x.hypot(y) { 0. => 1., d => d };
            let (x, y) = (up.x + x / d * len, up.y + y / d * len);
            p[i + 1] = Bead { x, y, vx: (x - ox) / H, vy: (y - oy) / H };
            self.turn[i] = wrap((y - up.y).atan2(x - up.x) - rest - phi).clamp(-self.most, self.most);
        }
    }
    fn pose(&mut self) {
        let (t, n) = (&self.turn, self.turn.len());
        self.curve.pose(|u| {
            let v = u - 0.5;
            if v < 0. { return t[0] * u * 2.; }
            let i = v as usize;
            if i >= n - 1 { t[n - 1] } else { mix(t[i], t[i + 1], v - i as f64) }
        }, self.home);
    }
}

struct EyePlan { cx: f64, hw: f64, white: P, gap: f64, foot: P, line: P, rest: [f64; 4], open: [f64; 4], shut: [f64; 4], brow: P }
const EYES: [EyePlan; 2] = [
    EyePlan { cx: 408., hw: 68., white: [351., 463.], gap: 9., foot: [667.9, -0.262], line: [401., 454.], rest: [600.5, -8.8, 1.8, 3.9], open: [561., -7.5, 41., 3.6], shut: [656., 1.8, -38., -7.6], brow: [418., 446.] },
    EyePlan { cx: 640., hw: 72., white: [705., 589.], gap: 5., foot: [665.9, 0.245], line: [595., 659.], rest: [601., 9.7, 1.7, -4.7], open: [562., 0.6, 48., -10.], shut: [656., -4., -40., 8.7], brow: [628., 446.] },
];
const BLUSH: [P; 2] = [[400., 730.], [645., 730.]];
const HALF: f64 = 0.62;
const SHUT: f64 = 0.1;
const LIPS: P = [522., 730.];
const NOSE: f64 = 673.;
const CHIN: f64 = 823.;
const HOLD: f64 = 0.13;
fn halves(shut: &str) -> Option<[Name; 6]> {
    Some(match shut {
        "cat" => ["catHalf", "catA", "catE", "catI", "mouthO", "mouthU"],
        "smile" => ["smileHalf", "smileA", "smileE", "smileI", "mouthO", "mouthU"],
        "frown" | "caret" => ["frownHalf", "frownA", "frownE", "frownI", "mouthO", "mouthU"],
        "flat" | "wavy" => ["flatHalf", "flatA", "flatE", "flatI", "mouthO", "mouthU"],
        _ => return None,
    })
}
fn speaks(lips: Name) -> Name {
    match lips { "smirk" | "teeth" | "drool" => "cat", "lecture" => "smile", "yawn" => "flat", "tri" | "wail" | "groan" | "shout" => "frown", _ => lips }
}
fn lid(side: Side, o: f64) -> [f64; 4] {
    let e = &EYES[side as usize];
    [0, 1, 2, 3].map(|i| if o < HALF { mix(e.shut[i], e.rest[i], o.max(0.) / HALF) } else { mix(e.rest[i], e.open[i], (o - HALF) / (1. - HALF)) })
}
fn curve_y(q: [f64; 4], t: f64) -> f64 { q[0] + t * (q[1] + t * (q[2] + t * q[3])) }
fn mouth_name(p: &Params) -> Name {
    let (open, wide, curl, cat) = (p[Mouth], p[MouthW], p[MouthC], p[Cat] > 0.5);
    if open < 0.08 { return if cat { "cat" } else if curl > 0.2 { "smile" } else if curl < -0.3 { "frown" } else if wide < 0.8 { "wavy" } else { "flat" }; }
    if curl < -0.5 { return "meh"; }
    if wide < 0.8 || curl < -0.1 && open > 0.4 { return "round"; }
    if cat { if curl > 0.8 { "laugh" } else { "catopen" } } else if open < 0.4 { "small" } else { "big" }
}
const CHEEK: [P; 9] = [[204., 600.], [192., 646.], [179., 690.], [162., 738.], [145., 767.], [118., 787.], [78., 804.], [38., 816.], [0., 822.]];
const BALL: P = [116., 706.];
fn ball(x: f64, y: f64, r: f64) -> P {
    let (x, y) = (x - BALL[0], y - BALL[1]);
    for w in CHEEK.windows(2) {
        let ([a, b], [c, d]) = (w[0], w[1]);
        let (ex, ey, px, py) = (c - a, d - b, a - BALL[0], b - BALL[1]);
        let on = x * ey - y * ex;
        let (k, t) = ((px * ey - py * ex) / on, (px * y - py * x) / on);
        if k > 0. && (0. ..=1.).contains(&t) {
            let from = x.hypot(y);
            let d = r - k * from;
            let go = (d + d.hypot(14.)) / 2. * smooth(1.15 / k) / from;
            return [x * go, y * go];
        }
    }
    [0., 0.]
}

const MID: f64 = 522.;
const ACROSS: [f64; 7] = [-1.25, -1., -0.5, 0., 0.5, 1., 1.25];
const OUT: [f64; 4] = [0., 0.5, 1., 1.25];
struct Keys { half: &'static [(f64, f64)], x: &'static [(f64, [f64; 7])], down: &'static [(f64, [f64; 4])], up: &'static [(f64, [f64; 4])] }
#[rustfmt::skip]
const KEYS: [Keys; 7] = [
    Keys {
        half: &[(300., 130.), (350., 182.), (400., 207.), (480., 220.), (600., 204.), (690., 179.), (740., 160.), (765., 148.)],
        x: &[(300., [26., 26., 25., 24., 23., 22., 22.]), (446., [26., 26., 48., 50., 28., 22., 22.]), (600., [26., 26., 50., 60., 28., 22., 22.]), (716., [26., 26., 50., 64., 40., 22., 22.]), (765., [26., 26., 25., 24., 23., 22., 22.]), (823., [24.; 7])],
        down: &[(300., [58.; 4]), (446., [82., 80., 58., 58.]), (600., [88., 82., 58., 58.]), (716., [82., 80., 58., 58.]), (765., [58.; 4])],
        up: &[(260., [-2.; 4]), (380., [-49., -48., -34., -34.]), (446., [-58., -56., -34., -34.]), (600., [-64., -58., -34., -34.]), (716., [-58., -56., -34., -34.]), (765., [-34.; 4])],
    },
    Keys {
        half: &[(240., 110.), (291., 195.), (331., 245.), (371., 274.), (411., 291.), (451., 304.), (491., 312.), (600., 335.)],
        x: &[(236., [2., 2., 8., 14., 8., 2., 2.]), (400., [2., 2., 32., 44., 26., 2., 2.]), (600., [6., 8., 34., 40., 24., 4., 2.]), (760., [6., 8., 30., 36., 22., 4., 2.])],
        down: &[(236., [32.; 4]), (400., [70., 64., 28., 26.]), (600., [86., 78., 26., 20.]), (760., [80., 72., 22., 18.])],
        up: &[(236., [10.; 4]), (400., [-36., -30., 0., 2.]), (600., [-58., -50., -6., -2.]), (760., [-52., -44., -6., -2.])],
    },
    Keys { half: &[(0., 300.)], x: &[(380., [0.; 7]), (700., [-16.; 7]), (1280., [-10.; 7])], down: &[(400., [18.; 4]), (600., [-8.; 4])], up: &[(380., [12.; 4]), (600., [12.; 4])] },
    Keys { half: &[(0., 200.)], x: &[(650., [14., 14., 14., 8., 0., 0., 0.]), (1280., [6., 6., 6., 0., -6., -6., -6.])], down: &[(650., [26.; 4]), (1000., [0.; 4])], up: &[(650., [-20.; 4]), (1000., [0.; 4])] },
    Keys { half: &[(0., 340.)], x: &[(560., [-4., -4., 0., 0., 0., -8., -16.])], down: &[(560., [12., 12., 12., 10.])], up: &[(560., [2., 2., 4., 6.])] },
    Keys { half: &[(0., 243.)], x: &[(455., [30., 30., 24., 18., 14., 10., 8.])], down: &[(455., [54., 46., 36., 34.])], up: &[(455., [-20., -14., -6., -4.])] },
    Keys { half: &[(0., 100.)], x: &[(780., [8.; 7])], down: &[(780., [16.; 4])], up: &[(780., [-16.; 4])] },
];
fn through(n: usize, at: impl Fn(usize) -> f64, v: impl Fn(usize) -> f64, x: f64) -> f64 {
    let n = n - 1;
    if x <= at(0) || n == 0 { return v(0); }
    if x >= at(n) { return v(n); }
    let mut i = 0;
    while x > at(i + 1) { i += 1; }
    let slope = |j: usize| if j > 0 && j < n { (v(j + 1) - v(j - 1)) / (at(j + 1) - at(j - 1)) } else { 0. };
    let h = at(i + 1) - at(i);
    let t = (x - at(i)) / h;
    v(i) + t * t * (3. - 2. * t) * (v(i + 1) - v(i)) + h * t * (1. - t) * ((1. - t) * slope(i) - t * slope(i + 1))
}
fn read<const N: usize>(rows: &[(f64, [f64; N])], us: [f64; N], u: f64, y: f64) -> f64 {
    through(rows.len(), |i| rows[i].0, |i| through(N, |k| us[k], |k| rows[i].1[k], u), y)
}
const NET: f64 = 40.;
const X0: f64 = 82.;
const Y0: f64 = 176.;
const NX: usize = 23;
const NY: usize = 29;
type Net = [[f32; 2]; NX * NY];
fn nets() -> &'static [[Net; 4]; 7] {
    static NETS: OnceLock<Box<[[Net; 4]; 7]>> = OnceLock::new();
    NETS.get_or_init(|| {
        let mut all = Box::new([[[[0f32; 2]; NX * NY]; 4]; 7]);
        for (n, k) in all.iter_mut().zip(&KEYS) {
            for o in 0..NX * NY {
                let y = Y0 + (o / NX) as f64 * NET;
                let u = (X0 + (o % NX) as f64 * NET - MID) / through(k.half.len(), |i| k.half[i].0, |i| k.half[i].1, y);
                let pairs = [(read(k.x, ACROSS, u, y), -read(k.x, ACROSS, -u, y)), (read(k.down, OUT, u.abs(), y), read(k.up, OUT, u.abs(), y))];
                for (m, (a, b)) in pairs.into_iter().enumerate() { n[m * 2][o][m] = ((a - b) / 2.) as f32; n[m * 2 + 1][o][m] = ((a + b) / 2.) as f32; }
            }
        }
        all
    })
}
fn moved(n: &Net, x: f64, y: f64) -> P {
    let (u, v) = (((x - X0) / NET).clamp(0., NX as f64 - 1.001), ((y - Y0) / NET).clamp(0., NY as f64 - 1.001));
    let (i, j) = (u as usize, v as usize);
    let (s, t, o) = (u - i as f64, v - j as f64, j * NX + i);
    let (a, b, c, d) = ((1. - s) * (1. - t), s * (1. - t), (1. - s) * t, s * t);
    [0, 1].map(|k| a * n[o][k] as f64 + b * n[o + 1][k] as f64 + c * n[o + NX][k] as f64 + d * n[o + NX + 1][k] as f64)
}
fn turned_by(yaw: f64, pitch: f64) -> [f64; 4] { let c = pitch * (1. - 0.2 * yaw * yaw); [yaw, yaw * yaw, c, c * pitch] }

const WISP: P = [522., 600.];
const NECK: P = [522., 850.];
const DROP: f64 = 700.;
const UP: f64 = 0.06;
const STIFF: f64 = 0.85;
const WRIST: f64 = 0.3;
const HAIR: f64 = 0.3;
const TAIL: f64 = 0.18;
const SINK: f64 = 330.;
const NOD: f64 = 7e-5;
const LAPTOP: P = [212., 925.];
const SPOTS: [P; 5] = [[430., 1046.], [454., 1040.], [504., 1042.], [562., 1054.], [514., 1000.]];
fn speed(k: K) -> f64 {
    match k { Star | Gx | Gy | EyeL | EyeR | Arc => 420., Mouth | MouthW => 900., Blush | Slant => 30., Lean => 45., Yaw | Pitch => 22., Roll => 20., Pep => 6., Specs => 60., _ => 140. }
}

#[derive(Clone, Copy, Default)]
struct Reach { at: P, way: P, more: f64, long: f64 }
#[derive(Clone, Copy, Default)]
struct Stiff { at: P, cos: f64, sin: f64, joint: P, more: f64, end: P }
pub struct Arm {
    pub plan: ArmPlan, pub anim: Anim, pub rise: Spring, pub to: f64, at: f64, curve: Curve,
    t: f64, hush: Spring, eats: Bite, pull: P, upper: Reach, fore: Reach, halves: [Stiff; 2], with: Option<usize>,
    sleeve: Option<(Spring, f64)>,
    lead: Option<Curve>,
}

#[derive(Clone, Copy, Default)]
pub struct Warp { pub yaw: f64, pub pitch: f64, phi: f64, lean: f64, breath: f64, slant: f64, c: f64, s: f64 }
#[derive(Clone, Copy, Default)]
struct Sits { cx: f64, x: f64, w: f64, dy: f64, iris: f64, brow: f64, grow: f64 }
#[derive(Clone, Copy)]
struct Glance { x: f64, y: f64, head: f64, until: f64, next: f64 }
#[derive(Clone, Copy)]
struct Stand { s: [Spring; 4], to: [f64; 4], side: f64, next: f64 }

#[derive(Clone)]
pub enum Bound { Free, Arm([f64; 3]), Hair(Box<[(u8, f64, [f64; 3])]>) }
pub struct Lids { pub cx: f64, pub hw: f64, pub lid: [f64; 4], pub foot: P }

pub struct Puppet {
    pub outfit: Outfit, idle: f64, dice: Dice,
    pub half: f64, pub off: f64,
    pub around: P,
    pub parts: Vec<Part>, pub arms: Vec<Arm>, chains: Vec<Chain>,
    slim: f64, now: f64, left: f64, say: Option<Say>, talk: Option<i8>, blink_at: f64, next_blink: f64, slow: f64,
    pub target: Look, lips: Name, p: Params, s: [Spring; COUNT], aim: [f64; 3],
    pub(crate) held_pose: Option<[f64; 2]>,
    eyes: Glance, stand: Stand, calm: f64, level: i8, vowel: i8, gape: f64, air_at: f64, air: Spring, waist: Spring, held: f64, hi: Spring,
    wave: f64, sunk: Spring, pub laptop: Spring, pop: Spring, sym: Name, gest: &'static Gesture, meal: Option<Bite>, chew: f64, jaw: f64, full: [f64; 2],
    act: Name, act_at: f64, low: f64, wilt: Spring, ahoge: usize, flukes: Option<[usize; 2]>, droop: f64,
    pub warp: Warp, bent: Box<[Net; 7]>, look: [Sits; 2], lip: (P, f64), open: [f64; 2], lids: [[f64; 4]; 2], mouth: Name, mouth_at: f64, pins: Vec<P>,
}

impl Puppet {
    pub fn new(idle: f64, outfit: Outfit, mut dice: Dice) -> Puppet {
        let plans = arms();
        let parts: Vec<Part> = parts(&plans, outfit);
        let chains: Vec<Chain> = outfit.locks.iter().map(|&l| Chain::new(l, parts.iter().find(|p| p.chains.contains(&l.name)).expect("a part for each lock"))).collect();
        let named = |n: &str| chains.iter().position(|c| c.lock.name == n);
        let (ahoge, flukes) = (named("ahoge").expect("the lock on top"), named("flukeL").zip(named("flukeR")).map(|(l, r)| [l, r]));
        let j = chains[ahoge].lock.j;
        let with = |n: Name| plans.iter().position(|a| a.name == n);
        let side = dice.side();
        let mut her = Puppet {
            outfit, idle, dice, half: f64::INFINITY, off: 0., around: [0., 0.],
            arms: plans.iter().map(|&plan| Arm {
                plan, anim: plan.anim, rise: Spring::default(), to: 0., at: 0., t: 0., sleeve: None, lead: plan.leads.map(|j| Curve::new(&j)),
                curve: if plan.reach { let [_, e, w, _] = plan.j; Curve::new(&[e, [(e[0] + w[0]) / 2., (e[1] + w[1]) / 2.], w]) } else { Curve::new(&plan.j) },
                hush: Spring::default(), eats: plan.meal.unwrap_or(Meal::Eat).at(0.),
                pull: [0., 0.], upper: Reach::default(), fore: Reach::default(), halves: Default::default(), with: plan.with.and_then(with),
            }).collect(),
            slim: 0., now: 0., left: 0., say: None, talk: None, blink_at: -9., next_blink: 2., slow: 1.,
            target: Look { p: REST, sym: "" }, lips: "", p: REST, s: REST.0.map(|x| Spring { x, v: 0. }), aim: [0.; 3],
            held_pose: None,
            eyes: Glance { x: 0., y: 0., head: 0., until: 0., next: 1.5 }, stand: Stand { s: Default::default(), to: [0.; 4], side, next: 1. },
            calm: 1., level: -1, vowel: 0, gape: 1., air_at: 0., air: Spring::default(), waist: Spring::default(), held: 0., hi: Spring::default(),
            wave: 0., sunk: Spring::default(), laptop: Spring::default(), pop: Spring::default(), sym: "", gest: &GESTURES[0], meal: None, chew: 0., jaw: 0., full: [0., 0.],
            act: "", act_at: 0., low: 0., wilt: Spring::default(), ahoge, flukes, droop: (j[3][0] - j[0][0]).signum(),
            warp: Warp { c: 1., ..Warp::default() }, bent: Box::new([[[0.; 2]; NX * NY]; 7]), look: Default::default(), lip: (LIPS, 1.), open: [0.; 2], lids: [[0.; 4]; 2], mouth: "", mouth_at: -9., pins: vec![[0., 0.]; parts.len()],
            parts, chains,
        };
        her.frame();
        her
    }
    pub fn now(&self) -> f64 { self.now }
    pub fn says(&self) -> bool { self.say.as_ref().is_some_and(|s| self.now - s.at < s.ms / 1000.) }
    #[cfg(test)]
    pub(crate) fn mouth(&self) -> Name { self.mouth }
    pub(crate) fn blinks(&self) -> bool { self.now - self.blink_at < 0.5 * self.slow }
    fn blink(&mut self) { if self.idle > 0. && self.now - self.blink_at > 0.4 { self.blink_at = self.now; } }
    pub fn apply(&mut self, m: Mood) {
        if [Yaw, Cat, Star].iter().any(|&k| m.look.p[k] != self.target.p[k]) { self.blink(); }
        self.target = m.look;
        self.lips = m.lips;
        if m.act != self.act { self.act = m.act; self.act_at = self.now; }
        self.gest = m.gesture;
    }
    pub(crate) fn hold(&mut self, mut face: Params, arms: &str, swing: [f64; 2]) {
        for v in &mut face.0 { if !v.is_finite() { *v = 0.; } }
        (self.target, self.lips, self.act) = (Look { p: face, sym: "" }, "", "");
        self.gest = GESTURES.iter().find(|g| g.name == arms).unwrap_or(&GESTURES[0]);
        self.held_pose = Some(swing.map(|v| if v.is_finite() { v.clamp(-1., 1.) } else { 0. }));
    }
    pub fn say(&mut self, line: Option<(&str, f64)>) { self.say_with(line, None); }
    pub fn say_with(&mut self, line: Option<(&str, f64)>, track: Option<&str>) { self.say = line.map(|(text, ms)| Say { text: text.chars().collect(), ms, at: self.now, track: track.map(|t| t.into()) }); }
    pub fn follow(&mut self, dt: f64, t: f64) { if let Some(say) = &mut self.say { say.at = self.now + dt - t; } }

    fn wander(&mut self, now: f64, talks: bool, led: bool) -> [(K, f64); 5] {
        let (dice, muse) = (&mut self.dice, self.gest.muse);
        let e = &mut self.eyes;
        if now > e.next {
            if muse { (e.x, e.y, e.head) = (dice.between(-1., 1.), dice.between(-0.9, 0.1), 0.3); e.until = now + dice.between(0.35, 1.6); }
            else { let side = dice.side(); (e.x, e.y) = (side * dice.between(0.25, 0.65), dice.between(-0.4, 0.3)); e.head = if dice.next() < 0.55 { 0.4 } else { 0. }; e.until = now + dice.between(0.5, 1.3); }
            e.next = e.until + if muse { dice.between(0.1, 0.8) } else { dice.between(1.2, 4.5) };
        }
        let st = &mut self.stand;
        if now > st.next {
            let rest = st.to[2] != 0. && dice.next() < 0.75;
            let k = if rest { 0.25 } else { 1. };
            if !rest { st.side = -st.side; }
            st.to = [dice.between(-0.5, 0.5), dice.between(-0.4, 0.4) * k, if rest { 0. } else { st.side * dice.between(0.5, 0.75) }, dice.between(-0.26, 0.24) * k];
            st.next = now + if rest { dice.between(1.6, 3.6) } else { dice.between(2.4, 5.) } / self.p[Pep];
        }
        for (q, to) in st.s.iter_mut().zip(st.to) { q.to(to, 5., 4.); }
        let [_, roll, yaw, pitch] = st.s.map(|q| q.x);
        let (x, y) = if now < e.until && !led { (e.x, e.y) } else { (0., 0.) };
        self.calm += (if talks { 0.3 } else { 1. } - self.calm) * H / 0.6;
        let calm = self.calm;
        let (t, p) = (&self.target.p, &self.p);
        let still = 1. - 0.6 * self.held;
        let (k, room) = (still * calm * self.idle, 1. - t[Yaw].abs());
        let turn = ((yaw + (now * 0.53).sin() * 0.05 + (now * 0.9 + 1.).sin() * 0.03) * k * room + x * e.head * calm * still).clamp(-0.8, 0.8);
        [
            (Gx, x + (t[Yaw] + turn - p[Yaw]) * 0.6 - turn * 0.2), (Gy, y - (p[Pitch] - t[Pitch]) * 0.25),
            (Yaw, turn), (Pitch, ((pitch + (now * 0.41).sin() * 0.05) * k + y * e.head * calm * 0.8 * still).clamp(-0.38, 0.38)),
            (Roll, (roll + (now * 0.47 + 2.).sin() * 0.07) * still),
        ]
    }
    pub fn step(&mut self, dt: f64) {
        self.left += dt.clamp(0., 0.1);
        while self.left >= H { self.left -= H; self.tick(); }
        self.frame();
    }
    fn tick(&mut self) {
        self.now += H;
        let (now, idle) = (self.now, self.idle);
        let talk = self.say.as_ref().and_then(|s| mouth_at(s, (now - s.at) * 1000.));
        let alive = idle > 0.5 && self.held_pose.is_none();
        let meal = if talk.is_none() && alive { self.arms.iter().find(|a| a.to != 0. && a.plan.meal.is_some() && a.with.is_none()).map(|a| a.eats) } else { None };
        self.meal = meal;
        let does = if alive { act(self.act, now - self.act_at) } else { None };
        let mut t = self.target;
        if let Some(d) = &does { d.face.on(&mut t); }
        self.talk = talk;
        if talk.is_none() && let Some(m) = &meal { m.face.on(&mut t); }
        if t.p[Mouth] > 0.08 { self.gape = t.p[Mouth]; }
        let led = meal.map(|m| m.face).or(does.map(|d| d.face)).is_some_and(|f| f.has(Gx));
        if self.held_pose.is_some() { for q in &mut self.stand.s { q.to(0., 5., 4.); } }
        let more = if idle > 0. && self.held_pose.is_none() { self.wander(now, talk.is_some(), led) } else { [Gx, Gy, Yaw, Pitch, Roll].map(|k| (k, 0.)) };
        for k in ALL {
            let f = speed(k);
            let mut to = t.p[k] + more.iter().find(|m| m.0 == k).map_or(0., |m| m.1) * idle - match k { Gx => self.around[0] * 0.75, Gy => self.around[1] * 0.4, _ => 0. };
            if matches!(k, Yaw | Pitch | Gx | Gy) { to = to.clamp(-1., 1.); }
            if k == Yaw && alive && (to - self.p[Yaw]).abs() > 0.6 && now - self.blink_at > 2. { self.blink(); }
            let head = matches!(k, Yaw | Pitch | Roll);
            if head { let aim = &mut self.aim[k as usize]; *aim += ((to - *aim) / 0.12).clamp(-2., 2.) * H; to = *aim; }
            self.s[k as usize].to(to, f, if head { 1.25 } else { 1.8 } * f.sqrt());
            self.p[k] = self.s[k as usize].x;
        }
        if idle > 0. && now > self.next_blink {
            self.blink();
            self.slow = if self.dice.next() < 0.12 { 2.4 } else { 1. };
            self.next_blink = now + if self.dice.next() < 0.15 { 0.45 } else { 2.5 + self.dice.next() * 3.5 };
        }
        self.chew += (meal.map_or(0., |m| m.chew) - self.chew) * H / 0.03;
        self.jaw = meal.map_or(0., |m| m.jaw) * self.chew;
        let puff = if talk.is_some() { 0. } else { does.map_or(0., |d| d.cheeks) };
        for (full, to) in self.full.iter_mut().zip([puff, meal.filter(|m| m.both).map_or(puff, |m| m.chew)]) { *full += (to - *full) * H / 0.05; }
        self.low += (does.map_or(0., |d| d.low) - self.low) * H / 0.03;
        self.wilt.to((self.act == "doom") as u8 as f64, 5., 3.6);
        self.chains[self.ahoge].most = 1.2 + 0.7 * clamp(self.wilt.x);
        self.hi.to(self.gest.hi as u8 as f64, 60., 14.);
        let cheer = clamp(self.arms.iter().find(|a| a.plan.name == "armCheerR").expect("her cheering arm").rise.x) * mix(0.3, 1., idle);
        let p = &self.p;
        self.air_at += H * 1.6 * p[Pep] * (1. + 0.15 * (now * 0.23).sin());
        let a = self.air_at;
        let breath = (0.95 + 0.45 * p[Pep]) * (1. - (a - 0.35 * a.cos()).cos()) / 2.;
        self.air.to(breath * 1.15, 90., 17.);
        let yaw = most(p[Yaw] + self.around[0], 1., 0.3);
        self.waist.to(yaw, 14., 6.);
        let waist = self.waist.x;
        let mut w = Warp {
            yaw, pitch: most(p[Pitch] + self.around[1] + idle * ((self.s[Yaw as usize].v.abs() * 0.11).min(0.2) + (breath - self.air.x) * 0.12) + cheer * ((now * 9.).sin() - 1.) * 0.15, 0.7, 0.25),
            phi: p[Roll] * 0.2 + p[Lean] * 0.05 + waist * 0.045, lean: p[Lean] + waist * 0.4 + idle * ((now * 0.47 + 1.2).sin() * 0.12 + self.stand.s[0].x), breath: idle * breath - self.low * 5., slant: p[Slant], c: 1., s: 0.,
        };
        (w.s, w.c) = w.phi.sin_cos();
        self.warp = w;
        let (mut wag, mut glad, mut down) = (0., 0., 0.);
        if self.flukes.is_some() {
            glad = clamp(p[Pep] * 1.6 - 1.6) * clamp(p[MouthC] * 2.5) * clamp(idle * 1.4 - 0.4);
            down = self.sunk.x;
            self.sunk.to(if idle > 0. { smooth((0.9 - t.p[Pep]) / 0.25) } else { 0. }, 12., 7.);
            self.wave += (1.3 + 3.2 * glad - 0.5 * down) * H;
            wag = idle * (0.045 + 0.2 * glad - 0.025 * down);
        }
        let part = turned_by(w.yaw, w.pitch);
        let (wave, wilt, droop) = (self.wave, self.wilt.x, self.droop);
        let [hair, tail] = self.held_pose.unwrap_or_default();
        for i in 0..self.chains.len() {
            let c = &self.chains[i];
            let root = match c.roots {
                None => [c.home[0] + w.lean * 26., c.home[1]],
                Some(r) => self.tilt([0, 1].map(|i| (0..4).fold(c.home[i], |sum, m| sum + part[m] * r[m][i]))),
            };
            let phi = if c.on == On::Body { 0. } else { w.phi };
            let out = self.flukes.and_then(|f| f.iter().position(|&n| n == i)).map(|n| n as f64 * 2. - 1.);
            let c = &mut self.chains[i];
            match out {
                Some(out) => c.step(root, phi, now, idle, |f| {
                    let u = (f * 1.5 - 0.5).max(0.);
                    wag * ((wave - f * 2.).sin() * (0.35 + u) + out * 0.6 * (wave * 0.5 - u * 1.5).sin() * u) + down * if out < 0. { -1.15 } else { 0.7 } * u.sqrt() + out * glad * 0.2 * u + tail * TAIL * f
                }),
                None if i == self.ahoge => c.step(root, phi, now, idle, |f| droop * wilt * (2.1 - 1.05 * f) - hair * HAIR * f),
                None => c.step(root, phi, now, idle, |f| -hair * HAIR * f),
            }
        }
        self.held = 0.;
        for i in 0..self.arms.len() {
            let side = self.arms[i].plan.side;
            let busy = self.arms.iter().enumerate().any(|(n, b)| n != i && b.plan.side == side && b.rise.x > UP);
            let a = &mut self.arms[i];
            let to = (self.gest.arms.contains(&a.plan.name) && !busy) as u8 as f64;
            if to > a.to { a.at = now; a.t = 0.; }
            a.to = to;
            a.rise.to(to, 95., 17.);
            if let Some(m) = a.plan.meal && a.rise.x > 0.01 {
                if to != 0. && talk.is_none() && alive { a.t += H; }
                a.eats = m.at(a.t);
                a.hush.to(talk.is_some() as u8 as f64, 90., 18.);
            }
            if a.plan.head || a.plan.meal.is_some() || a.anim == Anim::Type { self.held = self.held.max(clamp(a.rise.x)); }
        }
        let sym = if talk.is_some() && ["question", "zzz", "spark", "burst"].contains(&self.target.sym) { "" } else { t.sym };
        if self.pop.x < 0.05 && sym != self.sym {
            self.sym = sym;
            if !sym.is_empty() { for q in &mut self.chains[self.ahoge].p[1..] { q.vy -= 420. * idle; } }
        }
        self.pop.to((!self.sym.is_empty() && self.sym == sym) as u8 as f64, 260., 17.);
        self.laptop.to(self.gest.laptop as u8 as f64, 70., 14.);
        self.slim += ((self.gest.wide - self.half).max(0.) - self.slim) * (H * 9.).min(1.);
    }
    fn speak(&mut self) -> Name {
        let lips = self.meal.as_ref().map_or(self.lips, |m| m.face.lips);
        let own = if !lips.is_empty() && self.p[Mouth] < 0.08 { lips } else { mouth_name(&self.p) };
        let rest = if halves(own).is_some() { 0 } else { 2 };
        if self.level < 0 {
            if self.talk.is_none() { return own; }
            (self.level, self.vowel) = (rest, 0);
        }
        let to = self.talk.map_or(rest, |t| t.min(2));
        if to != self.level && self.now - self.mouth_at >= HOLD { self.level += (to - self.level).signum(); self.mouth_at = self.now; self.vowel = self.talk.unwrap_or(0); }
        if self.talk.is_none() && to == self.level { self.level = -1; return own; }
        let shut = if self.lips.is_empty() { let mut p = self.p; p[Mouth] = 0.; mouth_name(&p) } else { speaks(self.lips) };
        if self.level == 2 && self.vowel < 2 { return own; }
        let shape = if self.level == 2 { self.vowel } else { self.level };
        if shape == 0 { shut } else { halves(shut).expect("a shut mouth")[shape as usize - 1] }
    }
    fn frame(&mut self) {
        self.shape();
        let b = (self.now - self.blink_at) / self.slow;
        let shut = if b < 0.07 { smooth(b / 0.07) } else if b < 0.1 { 1. } else { 1. - smooth((b - 0.1) / 0.14) };
        self.open = [EyeL, EyeR].map(|k| self.p[k].clamp(0., 1.15) * (1. - shut));
        self.lids = [lid(Side::L, self.open[0]), lid(Side::R, self.open[1])];
        self.lids[0][1] -= self.p[BrowA] * 8.;
        self.lids[1][1] += self.p[BrowA] * 8.;
        self.mouth = self.speak();
        for c in &mut self.chains { c.pose(); }
        for i in 0..self.parts.len() { if let Some(pin) = self.parts[i].pin { self.pins[i] = self.on_head(pin, self.parts[i].g); } }
        for i in 0..self.arms.len() {
            let a = &self.arms[i];
            if a.rise.x <= 0.01 { continue; }
            if a.plan.reach { self.reach(i) } else if a.plan.meal.is_some() { self.serve(i) } else if a.plan.fold.is_some() { self.fling(i) } else { self.bend_arm(i) }
        }
    }
    fn bend_arm(&mut self, i: usize) {
        let (now, idle, a) = (self.now, self.idle, &self.arms[i]);
        let (plan, rise) = (a.plan, a.rise.x);
        let side = plan.swing.unwrap_or(1.).signum();
        let (t, low, up) = (now * 8., 1. - rise, clamp(rise) * mix(0.3, 1., idle));
        let sin = |x: f64| x.sin();
        let mut s = plan.swing.unwrap_or(0.25) * low + idle * sin(now * 1.6) * 0.012;
        let mut w = idle * sin(now * 1.6 - 0.8) * 0.02;
        let mut tap = 0.;
        let (g, out) = (now - a.at, if plan.side == Side::R { 1. } else { -1. });
        let bump = |from: f64, long: f64| (clamp((g - from) / long) * PI).sin() * up;
        match a.anim {
            Anim::Cheer => { s += sin(t) * 0.05 * side * up; w += (sin(t - 1.) * 0.12 - 0.05) * side * up; }
            Anim::Type => tap = sin(now * 17. + if plan.side == Side::L { 0. } else { 2.5 }).max(0.) * -9. * up * idle,
            Anim::Pop => tap = -34. * bump(0.3, 0.32),
            Anim::Pump => { let late = self.gest.late; tap = -46. * bump(0.35 + late, 0.3) - 40. * bump(0.75 + late, 0.3) + sin(now * 3.) * 3. * up; }
            Anim::Wag => w += (sin(now * 9.) * 0.1 * (1. - smooth((g - 1.6) / 0.6)) + sin(now * 2.6) * 0.03) * up,
            Anim::Spread => {
                let hi = self.hi.x;
                s += sin(t) * 0.09 * up * hi;
                w += mix(out * (0.22 * bump(0.3, 0.5) + sin(now * 5.) * 0.035 * up), sin(t - 0.9) * 0.2 * up, hi);
                tap = mix(-20. * bump(0.3, 0.4), -70. * up, hi);
            }
            Anim::Lift => tap = -30. * bump(0.3, 0.7) + sin(now * 1.9) * 3. * up,
            Anim::Shake => { w += sin(now * 29. + out) * 0.022 * up; s += sin(now * 13. + out) * 0.008 * up; tap = sin(now * 23.) * 2.5 * up; }
            Anim::Flick => w += (-0.34 * sin(clamp((g % 3.2 - 0.55) / 0.4) * PI) + sin(now * 2.2) * 0.03) * up,
            Anim::Nudge => s += -0.1 * bump(0.3, 0.3) - 0.1 * bump(0.7, 0.3) + sin(now * 2.4) * 0.015 * up,
            Anim::Tick => w += out * (0.16 * sin(now * 6.) * (1. - smooth((g - 1.8) / 0.6)) + sin(now * 2.3) * 0.03) * up,
            Anim::Creep => { tap = -34. * (0.5 + 0.5 * sin(now * 1.7 + out)) * up; w += out * sin(now * 1.7 + out) * 0.06 * up; }
            Anim::Poke => tap = -(42. + 9. * sin(now * 2.6).max(0.).powi(3)) * rise,
            Anim::Muse => w += sin(now * 2.1) * 0.02 * up,
            Anim::No | Anim::Scratch => {}
        }
        let [mid, y] = self.on_body(plan.j[0]);
        let at = [mid - out * self.slim * rise, y + if plan.swing.is_some() { 0. } else { low * DROP } + tap];
        let turns = [s, s, s + w];
        let mouth = plan.mouth.unwrap_or(plan.j[3]);
        let q = if plan.head { self.on_head(mouth, None) } else { mouth };
        let a = &mut self.arms[i];
        a.curve.pose(|u| { let v = (u - 0.5).clamp(0., 2.); let i = (v as usize).min(1); mix(turns[i], turns[i + 1], smooth(v - i as f64)) }, at);
        if plan.swing.is_some() {
            let [e, h] = [SUB, 2 * SUB].map(|i| [a.curve.now[i][0], a.curve.now[i][1]]);
            let way = |p: P, q: P, more| { let long = (q[0] - p[0]).hypot(q[1] - p[1]); Reach { at: p, way: [(q[0] - p[0]) / long, (q[1] - p[1]) / long], more, long } };
            a.upper = way(at, e, 0.8 * low);
            a.fore = way(e, h, -clamp(1.05 * clamp(low).powf(2.5)));
        }
        a.pull = [q[0] - mouth[0], q[1] - mouth[1]];
    }
    fn fling(&mut self, i: usize) {
        let (now, a) = (self.now, &self.arms[i]);
        let (plan, low, g) = (a.plan, 1. - a.rise.x, now - a.at);
        let (out, up) = (if plan.side == Side::R { 1. } else { -1. }, clamp(a.rise.x) * mix(0.3, 1., self.idle));
        let rub = (g * 13.).sin() * up * smooth((g - 0.4) / 0.2) * (1. - smooth((g % 3.6 - 1.5) / 0.3));
        let s = mix(rub * 0.045 * out, plan.swing.unwrap_or(0.), low);
        let e = mix(-rub * 0.12 * out, plan.fold.unwrap_or(0.), low);
        let ([sh, el, ..], [x, y]) = (plan.j, self.on_body(plan.j[0]));
        let ((n, c), dx, dy) = (s.sin_cos(), el[0] - sh[0], el[1] - sh[1]);
        self.arms[i].halves = [
            Stiff { at: [x + dx * c - dy * n, y + dx * n + dy * c], cos: (s + e).cos(), sin: (s + e).sin(), joint: el, ..Stiff::default() },
            Stiff { at: [x, y], cos: c, sin: n, joint: sh, ..Stiff::default() },
        ];
    }
    fn shoulder(&self, ArmPlan { side, j: [s, e, ..], .. }: ArmPlan) -> (P, f64, f64) {
        let long = (e[0] - s[0]).hypot(e[1] - s[1]);
        let t = (((e[0] - s[0]).abs() - self.slim) / long).clamp(0.3, 1.).acos();
        (self.on_body(s), if side == Side::L { PI - t } else { t }, long)
    }
    fn reach(&mut self, i: usize) {
        let a = &self.arms[i];
        let (plan, m, rise, hush) = (a.plan, a.eats, a.rise.x, clamp(a.hush.x));
        let ([s, e, w, _], grip, meal, led) = (plan.j, plan.grip, plan.meal.is_some(), plan.leads.is_some());
        let way = |p: P, q: P| (q[1] - p[1]).atan2(q[0] - p[0]);
        let long = |p: P, q: P| (q[0] - p[0]).hypot(q[1] - p[1]);
        let step = |[x, y]: P, l: f64, t: f64| [x + l * t.cos(), y + l * t.sin()];
        let (mut low, rest, fore) = (1. - smooth(rise / 0.9) * (1. - m.gone), way(s, e), way(e, w));
        let down = wrap(PI / 2. - fore);
        let (at, mut lies, mut upper) = self.shoulder(plan);
        let half = if meal && !led { 4. * m.near * (1. - m.near) * (1. - hush) } else { 0. };
        let short = 1. - 0.12 * half;
        let (forearm, idle) = (long(e, w) * short, self.idle * (self.now * 1.6).sin() * 0.012);
        let (mut turn, mut hand, mut stretch) = (0., 0., None);
        if led {
            let ([x, y], held) = self.led(i);
            let y = y + if plan.tilts { (1. - rise) * DROP } else { -m.gone * DROP };
            let inward = (x - at[0]) * if plan.side == Side::L { 1. } else { -1. };
            let t = plan.elbow.unwrap_or_else(|| mix(0.35, mix(1.4, 0.8, clamp((inward + 80.) / 140.)), smooth((y - at[1] + 140.) / 160.)));
            let v = t.max(clamp((self.half - (s[0] - 512.).abs() - 60.) / upper).acos());
            lies = if plan.side == Side::L { PI - v } else { v };
            if plan.tilts { lies = mix(lies, rest + plan.swing.unwrap_or(0.), low); low = 0.; }
            let [ox, oy] = step(at, upper, lies);
            let d = long([ox, oy], [x, y]);
            let k = d.clamp(200., 400. + if plan.tilts { (1. - rise + m.gone).max(0.) * DROP } else { 0. }) / d;
            let elbow = [x + (ox - x) * k, y + (oy - y) * k];
            lies = way(at, elbow);
            if plan.side == Side::L && lies < 0. { lies += 2. * PI; }
            upper = mix(long(at, elbow), upper, low);
            turn = wrap(way(elbow, [x, y]) - fore);
            hand = mix(wrap(held + plan.turned - PI / 2. - fore), down, if meal { 0. } else { low });
            stretch = Some(mix(d * k, forearm, low));
        } else if meal {
            let near = m.near * (1. - hush);
            let dish = self.arms.iter().find(|a| a.plan.name == "armDish").expect("her plate").plan;
            let (from, lying, l) = self.shoulder(dish);
            let elbow = step(from, l, lying);
            let egg = [0, 1].map(|k| elbow[k] + SPOTS[m.spot][k] - dish.j[1][k]);
            let lips = self.on_head(LIPS, None);
            let to = [mix(egg[0], lips[0], near), mix(egg[1] - 34. * (1. - m.press), lips[1], near)];
            let (tip, bent) = (long(w, grip), way(w, grip) - fore);
            let lift = |goal: P| {
                let (l, d) = (long(e, w), long(step(at, upper, lies), goal));
                let turn = ((d * d - l * l - tip * tip) / (2. * l * tip)).clamp(-1., 1.).acos() - bent;
                let (most, far, toward) = (turn.clamp(-WRIST, WRIST), long(at, goal), way(at, goal));
                if most == turn { return lies; }
                let k = ((upper * upper + far * far - l * l - tip * tip - 2. * l * tip * (bent + most).cos()) / (2. * upper * far)).clamp(-1., 1.).acos();
                let [i, j] = [toward + k, toward - k].map(|v| wrap(v - PI));
                PI + if i.abs() < j.abs() { i } else { j }.max(lies - PI).min(mix(0.4, lies - PI, clamp(self.slim / 60.)))
            };
            lies = mix(lift(egg), lift(lips), near);
            let elbow = step(at, upper, lies);
            let d = long(elbow, to);
            let go = way(elbow, to) - ((forearm * forearm + d * d - tip * tip) / (2. * forearm * d)).clamp(-1., 1.).acos();
            let wrist = step(elbow, forearm, go);
            turn = wrap(go - fore);
            hand = mix(wrap(way(wrist, to) - way(w, grip)), down, low);
        }
        let up = mix(lies, rest + plan.swing.unwrap_or(0.), low) + idle * low;
        turn = mix(turn, down, low);
        let b = (hand - turn - ((hand - turn) * 0.2).clamp(-0.2, 0.2)).clamp(-1., 1.) * if meal && led { 1. - low * low } else { 1. };
        let now = self.now;
        let a = &mut self.arms[i];
        let (sleeve, seen) = a.sleeve.get_or_insert((Spring { x: b, v: 0. }, now));
        let mut left = (now - *seen).min(0.1);
        while left > 1e-9 { let h = left.min(H); sleeve.v += (220. * (b - sleeve.x) - 19. * sleeve.v) * h; sleeve.x += sleeve.v * h; left -= H; }
        *seen = now;
        let (bend, elbow) = (sleeve.x, step(at, upper, up));
        let curve = &mut a.curve;
        let mut pose = |t: f64| curve.pose(|u| t + bend * smooth((u - 0.2) / 1.8), elbow);
        pose(0.);
        let end = curve.now.len() - 1;
        let lean = way([curve.now[0][0], curve.now[0][1]], [curve.now[end][0], curve.now[end][1]]);
        curve.pose(|u| turn + fore - lean + bend * smooth((u - 0.2) / 1.8), elbow);
        let [x, y, ..] = curve.now[0];
        for (i, q) in curve.now.iter_mut().enumerate() {
            let big = 1. + 0.07 * half * smooth(i as f64 / SUB as f64 - 1.);
            *q = [x + (q[0] - x) * short, y + (q[1] - y) * short, q[2] * big, q[3] * big];
        }
        if let Some(to) = stretch {
            let [ex, ey, ..] = curve.now[end];
            let d = long([x, y], [ex, ey]);
            for (i, q) in curve.now.iter_mut().enumerate() {
                let k = (to / d - 1.) * (i as f64 / end as f64 * d / (d - 120.)).min(1.);
                q[0] += (ex - x) * k;
                q[1] += (ey - y) * k;
            }
        }
        let [ex, ey, ..] = curve.now[end];
        let drop = if meal { 0. } else { 80. * low.powi(3) };
        let (turned, joint) = if led { (hand + fore + PI / 2. - plan.turned, plan.cuff) } else { (hand, w) };
        a.halves = [Stiff { at: [ex, ey + drop], cos: turned.cos(), sin: turned.sin(), joint, ..Stiff::default() },
            Stiff { at, cos: (up - rest).cos(), sin: (up - rest).sin(), joint: s, more: upper / long(s, e) - 1., end: e }];
        a.pull = [0., 0.];
    }
    fn led(&mut self, i: usize) -> (P, f64) {
        let a = &mut self.arms[i];
        let (plan, rise) = (a.plan, a.rise.x);
        let lead = a.lead.take().expect("the forearm of a folded arm");
        let own = std::mem::replace(&mut a.curve, lead);
        (a.plan, a.rise.x) = (ArmPlan { reach: false, swing: None, j: plan.leads.expect("its joints"), ..plan }, 1.);
        if plan.meal.is_some() { self.serve(i) } else { self.bend_arm(i) }
        let a = &mut self.arms[i];
        (a.plan, a.rise.x) = (plan, rise);
        let lead = std::mem::replace(&mut a.curve, own);
        let ([x, y, c, s], [ex, ey]) = (lead.now[lead.now.len() - 1], lead.rest[lead.rest.len() - 1]);
        let ([u, v], pull) = ([plan.cuff[0] - ex, plan.cuff[1] - ey], a.pull);
        a.lead = Some(lead);
        ([x + pull[0] + u * c - v * s, y + pull[1] + u * s + v * c], s.atan2(c))
    }
    fn serve(&mut self, i: usize) {
        let a = &self.arms[i];
        let lead = &self.arms[a.with.unwrap_or(i)];
        let (plan, m, rise) = (a.plan, lead.eats, a.rise.x);
        let hush = clamp(lead.hush.x);
        let calm = plan.meal.expect("an arm with a meal").at(0.);
        let near = m.near * (1. - hush);
        let s = mix(m.arm, calm.arm, hush) + self.idle * (self.now * 1.6).sin() * 0.012 + if plan.tilts { near * self.warp.phi } else { 0. };
        let w = mix(m.wrist, calm.wrist, hush);
        let to = self.on_body([plan.held[0], plan.held[1] + 130. * m.low]);
        let lips = self.on_head(LIPS, None);
        let curve = &mut self.arms[i].curve;
        curve.pose(|u| s + w * smooth((u - 1.9) / 0.25), plan.j[0]);
        let end = curve.n * SUB;
        let [ex, ey] = curve.rest[end];
        let at = |x: f64, y: f64| curve.place([end as f64, x - ex, y - ey]);
        let ([gx, gy], [ux, uy]) = (plan.grip, plan.axis);
        let p = at(gx, gy);
        let reach = m.reach + m.slide;
        let q = at(gx + ux * reach, gy + uy * reach);
        let close = m.close * if plan.with.is_some() { -1. } else { 1. };
        let dx = mix(to[0] - p[0], lips[0] - q[0], near) + close * s.cos();
        let dy = mix(to[1] - p[1], lips[1] - q[1], near) + close * s.sin() + (1. - rise + m.gone) * DROP;
        for c in &mut curve.now { c[0] += dx; c[1] += dy; }
        self.arms[i].pull = [0., 0.];
    }
    fn on_body(&self, [x, y]: P) -> P {
        let Warp { lean, yaw, breath, slant, .. } = self.warp;
        let (t, dx) = (clamp((1280. - y) / 430.), x - NECK[0]);
        let u = dx / 300.;
        [x + (lean * 26. + yaw * (6. + 42. * (-u * u).exp() - dx * dx * 3.6e-4)) * t, y - (breath * 6. + (yaw * 0.07 + slant * 0.2) * dx) * t]
    }
    fn shape(&mut self) {
        let (a, b) = (self.warp.yaw, self.warp.pitch);
        let k = turned_by(a, b);
        for (to, net) in self.bent.iter_mut().zip(nets()) {
            for (i, to) in to.iter_mut().enumerate() { *to = [0, 1].map(|x| (0..4).map(|m| k[m] * net[m][i][x] as f64).sum::<f64>() as f32); }
        }
        let sits = |cx: f64, cy: f64, far: f64| { let ([x, y], w) = (self.bend(Group::Face, [cx, cy]), (1. - 0.17 * far).min(1.02)); Sits { cx, x, w, dy: y - cy, iris: mix(w, 1., 0.4) / w, ..Sits::default() } };
        let ([nx, ny], [cx, cy], at) = (self.bend(Group::Face, [LIPS[0], NOSE]), self.bend(Group::Face, [LIPS[0], CHIN]), (LIPS[1] - NOSE) / (CHIN - NOSE));
        let lip = (self.tilt([mix(nx, cx, at), mix(ny, cy, at)]), (1. - 0.1 * a.abs()).min((1. + (cy - ny) / (CHIN - NOSE)) / 2.).min(1.));
        let eye = |e: &EyePlan, far| {
            let mut q = sits(e.cx, e.rest[0], far);
            q.brow = self.bend(Group::Face, [e.cx, e.brow[1]])[1] - e.brow[1];
            let [out, nose] = e.white;
            let goes = self.p[Gx] * 13. * (nose - out).signum();
            q.grow = 1. + ((goes + 46. * (q.iris - 1.) + 4. - e.gap).max(0.) + goes.min(0.) * 0.7) / (nose - out).abs();
            q
        };
        self.look = [eye(&EYES[0], -a), eye(&EYES[1], a)];
        self.lip = lip;
    }
    fn bend(&self, g: Group, [x, y]: P) -> P { let [dx, dy] = moved(&self.bent[g as usize], x, y); [x + dx, y + dy] }
    pub fn on_head(&self, at: P, g: Option<Group>) -> P { self.tilt(self.bend(g.unwrap_or(Group::Face), at)) }
    fn tilt(&self, q: P) -> P {
        let Warp { yaw, pitch, c, s, lean, breath, .. } = self.warp;
        let x = (q[0] - NECK[0]) * (1. + pitch * if q[1] < 800. { 600. - q[1] } else { (q[1] - 1000.).min(0.) } * NOD);
        let y = q[1] - NECK[1];
        [x * c - y * s + NECK[0] + lean * 26. + yaw * 14., x * s + y * c + NECK[1] - breath * 6.]
    }
    pub fn visible(&self, p: &Part) -> bool {
        if let (Some(eye), Some(side)) = (p.eye, p.side) {
            let (star, closed) = (self.p[Star] > 0.5, self.open[side as usize] < SHUT);
            let arc = if self.p[if side == Side::L { EyeL } else { EyeR }] < SHUT { self.p[Arc] } else { 0. };
            let shape = if arc > 0.5 { Eye::Happy } else if arc < -1.5 { Eye::Tight } else if arc < -0.5 { Eye::Bar } else { Eye::Shut };
            return match eye {
                Eye::Shut | Eye::Happy | Eye::Bar | Eye::Tight => closed && eye == shape,
                Eye::Crease => !(closed && shape == Eye::Happy),
                Eye::Star => !closed && star,
                Eye::Iris | Eye::Shine => !closed && !star,
                _ => !closed,
            };
        }
        if p.mouth { return p.n == self.mouth && !(p.line && self.arms.iter().any(|a| a.plan.name == "armGiggle" && a.rise.x > 0.8)); }
        if p.sym.is_some() { return p.of == self.sym && self.pop.x > 0.05; }
        if let Some(i) = p.arm {
            let a = &self.arms[i];
            if p.grips && a.eats.left == 0 || p.wisp.is_some() && a.eats.steam <= 0.01 { return false; }
            if p.left.is_some_and(|left| self.arms[p.eats].eats.left != left) || p.bite.is_some_and(|piece| a.eats.piece != piece) { return false; }
            return a.rise.x > if p.half.is_some() && !a.plan.reach { UP } else { 0.01 };
        }
        if p.specs { return self.p[Specs] > 0.02 && (p.n == "glasses" || self.glint()); }
        if p.n == "crumbs" { return self.meal.is_some_and(|m| m.crumbs); }
        if let Some(side) = p.rest { return !self.arms.iter().any(|a| a.plan.swing.is_some() && a.plan.side == side && a.rise.x > if a.plan.reach { 0.01 } else { UP }); }
        if p.on == On::Laptop { return self.laptop.x > 0.01; }
        true
    }
    fn glint(&self) -> bool { let t = self.now - self.act_at; self.act == "nerd" && self.idle > 0. && t > 0.75 && t < 0.97 }
    pub fn eye(&self, side: Side) -> Lids { let e = &EYES[side as usize]; Lids { cx: self.in_white(side, e.cx), hw: e.hw / self.look[side as usize].grow, lid: self.lids[side as usize], foot: [e.foot[0], e.foot[1] * e.hw] } }
    fn in_white(&self, side: Side, x: f64) -> f64 { let out = EYES[side as usize].white[0]; out + (x - out) / self.look[side as usize].grow }
    pub fn alpha(&self, p: &Part) -> f64 {
        let (blush, gloom) = (self.p[Blush], self.p[Gloom]);
        if let (Some(wisp), Some(arm)) = (p.wisp, p.arm) { return self.arms[arm].eats.steam * clamp(2.4 * (self.steam(wisp) * PI).sin()); }
        match p.n.as_str() { "blushL" | "blushR" => clamp(blush), "strokes" => clamp(blush * 4. - 4.), "shade" => clamp(gloom) * clamp(2. - gloom), "lines" => clamp(gloom - 1.), "stream" => clamp(self.p[Cry]), _ => 1. }
    }
    fn steam(&self, wisp: f64) -> f64 { (self.now * 0.42 + wisp / 3.) % 1. }

    pub fn bind(&self, p: &Part, x: f64, y: f64) -> Bound {
        if let Some(i) = p.arm {
            let Arm { plan: ArmPlan { j, fold, reach, .. }, curve, .. } = &self.arms[i];
            if fold.is_some() || *reach && p.piece != Some(Piece::Sleeve) { return Bound::Free; }
            return Bound::Arm(match p.piece.filter(|_| !reach) {
                Some(piece) => { let i = if piece == Piece::Hand { 3 } else { 1 }; [(i * SUB) as f64, x - j[i][0], y - j[i][1]] }
                None => three(curve.bind(x, y)),
            });
        }
        if p.chains.is_empty() { return Bound::Free; }
        let chain = |n: Name| self.chains.iter().position(|c| c.lock.name == n).expect("a lock of this outfit");
        if p.n == "tail" {
            let far = |[a, b]: P| (a - NOTCH[0]).hypot(b - NOTCH[1]);
            let (d, right) = (far([x, y]), smooth((x - NOTCH[0] + 40.) / 80.));
            return Bound::Hair([("flukeL", 1. - right), ("flukeR", right)].into_iter().filter(|q| q.1 > 0.01).map(|(n, w)| {
                let c = chain(n);
                let rest = &self.chains[c].curve.rest;
                let mut i = 2 * SUB;
                while i < rest.len() - 2 && far(rest[i + 1]) < d { i += 1; }
                let (a, b) = (rest[i], rest[i + 1]);
                let t = clamp((d - far(a)) / (far(b) - far(a)));
                (c as u8, w, [i as f64 + t, x - mix(a[0], b[0], t), y - mix(a[1], b[1], t)])
            }).collect());
        }
        let near: Vec<_> = p.chains.iter().map(|&n| {
            let i = chain(n);
            let (c, h) = (&self.chains[i], self.chains[i].curve.bind(x, y));
            (i as u8, h[3] - c.lock.w * (1. - h[0] / (c.curve.n * SUB) as f64), three(h))
        }).collect();
        let least = near.iter().fold(f64::INFINITY, |a, q| a.min(q.1));
        let weight = |d: f64| ((least - d) / 10.).exp();
        let sum: f64 = near.iter().map(|q| weight(q.1)).sum();
        Bound::Hair(near.into_iter().map(|(i, d, h)| (i, weight(d) / sum, h)).filter(|q| q.1 > 0.01).collect())
    }
    fn inside(&self, q: P, wide: f64) -> P { let (r, mid) = (self.half - wide, 512. + self.off); [(mid + r).min(q[0]).max(mid - r), q[1]] }
    fn sway(&self, bound: &Bound, x: f64, y: f64, q: &mut P) {
        if let Bound::Hair(list) = bound { for &(c, w, h) in list { let [a, b] = self.chains[c as usize].curve.place(h); q[0] += w * (a - x); q[1] += w * (b - y); } }
    }
    pub fn place(&self, n: usize, x: f64, y: f64, bound: &Bound) -> [f32; 4] {
        let (p, now, idle) = (&self.parts[n], self.now, self.idle);
        let (mut fx, mut fy) = (x, y);
        let mut on = None;
        let mut q;
        if p.n == "tail" {
            let Warp { lean, yaw, breath, .. } = self.warp;
            q = [x + lean * 26. - yaw * 34., y - breath * 6. + self.sunk.x * SINK];
            self.sway(bound, x, y, &mut q);
            q[0] = mix(q[0], 505., self.sunk.x * 0.12);
            q = [soft(-soft(-q[0], 86., 36.), 1110., 36.), -soft(-q[1], -44., 38.)];
        } else if p.on == On::Body {
            q = self.on_body([x, y]);
            self.sway(bound, x, y, &mut q);
        } else if p.on == On::Neck {
            let (a, b, t) = (self.on_body([x, y]), self.on_head([x, y], p.g), smooth((960. - y) / 140.));
            q = [mix(a[0], b[0], t), mix(a[1], b[1], t)];
        } else if let Some(arm) = p.arm {
            let a = &self.arms[arm];
            if let Some(wisp) = p.wisp {
                let Stiff { at, cos: c, sin: s, joint, .. } = a.halves[0];
                let (u, w) = (a.plan.grip[0] - joint[0], a.plan.grip[1] - joint[1]);
                let (gx, gy) = (at[0] + u * c - w * s, at[1] + u * s + w * c);
                let t = self.steam(wisp);
                let (k, v) = (0.7 + 0.5 * t, y - WISP[1]);
                q = [gx + (wisp - 1.) * 34. + (x - WISP[0]) * k + (v / 26. + now * 2.2 + wisp * 2.).sin() * 5., gy - 6. + v * k - 95. * t];
            } else if let Bound::Arm(h) = *bound {
                let top = p.half == Some(Half::Top);
                let k = if a.plan.head && p.half != Some(Half::Low) { smooth((h[0] / SUB as f64 - if top { 1.3 } else { 0.6 }) / if top { 0.7 } else { 1. }) } else { 0. };
                q = a.curve.place(h);
                q[0] += a.pull[0] * k;
                q[1] += a.pull[1] * k;
                let mut longer = |r: Option<P>, by: Reach, most: f64| { let r = r.unwrap_or(q); let d = ((r[0] - by.at[0]) * by.way[0] + (r[1] - by.at[1]) * by.way[1]).max(0.).min(most) * by.more; q[0] += by.way[0] * d; q[1] += by.way[1] * d; };
                if top { longer(None, a.fore, a.fore.long - 100.); longer(Some(a.fore.at), a.upper, 1e4); } else if p.half.is_some() { longer(None, a.upper, a.upper.long); }
            } else {
                let Stiff { at, cos: c, sin: s, joint, more, end } = a.halves[p.half.map_or(0, |h| h as usize)];
                let [ox, oy] = if p.turns { turned(&a.plan, &a.eats, x, y) } else if more != 0. { stretched(x - joint[0], y - joint[1], end[0] - joint[0], end[1] - joint[1], more) } else { [0., 0.] };
                let (u, v) = (x + ox - joint[0], y + oy - joint[1]);
                q = [at[0] + u * c - v * s, at[1] + u * s + v * c];
            }
        } else if let Some([cx, cy]) = p.sym {
            let t = (now + 0.6) % 4.4 - p.step.unwrap_or(0.) * 0.5;
            let k = self.pop.x * match p.step { Some(step) if idle > 0. => smooth((t - 0.3) / 0.25) * (1. - smooth((t + step * 0.5 - 3.9) / 0.3)), _ => 1. };
            if p.n == "tear" {
                let e = self.look[(x >= cx) as usize];
                q = self.tilt([e.x + (cx + (x - cx) * k - e.cx) * (e.w * 0.4 + 0.6), cy + (y - cy) * k + e.dy]);
            } else if p.of == "swirl" {
                let t = now * 1.1 + cx;
                let a = idle * (t * 0.8).sin() * 0.22;
                let (c, s) = (a.cos() * k, a.sin() * k);
                q = self.inside(self.on_head([cx, cy], p.g), p.wide);
                q[0] += (x - cx) * c - (y - cy) * s + idle * (t * 0.6).sin() * 7.;
                q[1] += (x - cx) * s + (y - cy) * c + idle * t.sin() * 15.;
            } else {
                q = self.inside(self.on_head([cx, cy], p.g), p.wide);
                q[0] += (x - cx) * k;
                q[1] += (y - cy) * k + idle * (now * 2.4).sin() * 5.;
            }
        } else if p.on == On::Laptop {
            q = [x + LAPTOP[0], y + LAPTOP[1] + (1. - self.laptop.x) * 380. + clamp(self.laptop.x) * idle * (now * 17.).sin().max(0.) * 2.5];
        } else if p.specs {
            let [l, r] = self.look;
            q = self.tilt([l.x + (x - l.cx) * (r.x - l.x) / (r.cx - l.cx), y + (l.dy + r.dy) / 2. - 330. * (1. - self.p[Specs])]);
        } else {
            let f = &self.p;
            if let (Some(eye), Some(side)) = (p.eye, p.side) {
                let (e, plan) = (self.look[side as usize], &EYES[side as usize]);
                match eye {
                    Eye::Iris | Eye::Shine | Eye::Star => { fx = e.cx + (x - e.cx) * e.iris + f[Gx] * 13.; fy += f[Gy] * 9.; on = Some([self.in_white(side, fx), fy]); }
                    Eye::Low => {
                        let ([a, b], go) = (plan.line, f[Gx] * 13.);
                        fx = e.cx + (x - e.cx) * e.iris + go * mix(if go > 0. { 0.3 } else { 1. }, if go > 0. { 1. } else { 0.3 }, clamp((x - a) / (b - a)));
                        fy += (fx - x) * plan.foot[1];
                        on = Some([self.in_white(side, fx), fy]);
                    }
                    Eye::White => { on = Some([x, y]); fx = plan.white[0] + (x - plan.white[0]) * e.grow; }
                    Eye::Lash | Eye::Crease => {
                        let t = ((x - plan.cx) / plan.hw).clamp(-1.05, 1.05);
                        let d = curve_y(self.lids[side as usize], t) - curve_y(plan.rest, t);
                        fy += if eye == Eye::Lash { d } else { d.min(0.) };
                    }
                    _ => {}
                }
            } else if p.mouth {
                let full = self.chew.max(self.full[1]);
                if f[Mouth] > 0.08 && self.level < 0 { let o = clamp(self.gape); fy = 716. + (y - 716.) * (0.6 + o * if p.n == "small" { 1.4 } else { 0.45 }); }
                else if full > 0.01 { fx += (522. - fx) * full * if p.n == "cat" { 0.36 } else { -0.1 } - self.chew * 12. - self.jaw * 5.; fy += self.jaw * 8.; }
                else if p.n == self.lips { fy = 716. + (y - 716.) * (1. + idle * 0.05 * (now * 3.).sin()); }
            } else if let (true, Some(side)) = (p.brow, p.side) {
                let [cx, cy] = EYES[side as usize].brow;
                let ((s, c), dx, dy) = ((f[BrowA] * 0.42 * if side == Side::L { -1. } else { 1. }).sin_cos(), x - cx, y - cy);
                fx = cx + dx * c - dy * s;
                fy = cy + dx * s + dy * c - f[Brow] * 16.;
            }
            let mut h = [fx, fy];
            if p.n == "head" {
                for (side, much) in [(1., self.full[1]), (-1., self.chew.max(self.full[0]))] { if much > 0.01 { let [a, b] = ball((x - MID) * side, y, 87. - 6. * self.jaw); h[0] += a * side * much; h[1] += b * much; } }
                h[1] += self.jaw * 7. * smooth((y - 730.) / 80.) * (-((x - MID) / 130.).powi(2)).exp();
            }
            self.sway(bound, x, y, &mut h);
            if p.mouth {
                let (([a, b], size), Warp { c, s, .. }) = (self.lip, self.warp);
                let k = if self.level >= 0 && self.target.p[Pep] > 1.45 { size * 1.15 } else { size };
                let (x, y) = ((fx - LIPS[0]) * k, (fy - LIPS[1]) * k);
                q = [a + x * c - y * s, b + x * s + y * c];
            } else if let Some(side) = p.side {
                let e = self.look[side as usize];
                q = self.tilt([e.x + (fx - e.cx) * e.w, fy + if p.brow { e.brow } else { e.dy }]);
            } else if p.cheek {
                let c = BLUSH[(x >= MID) as usize];
                let ([a, b], puff) = (self.bend(Group::Face, c), self.full[(x > MID) as usize] * 9. * if x == MID { 0. } else { (x - MID).signum() });
                q = self.tilt([x + a - c[0] + puff, y + b - c[1]]);
            } else { q = self.on_head(h, p.g); }
            if let Some(pin) = p.pin {
                let ([ax, ay], Warp { c, s, yaw, .. }) = (self.pins[n], self.warp);
                let k = if p.g == Some(Group::Bow) { 1. - 0.07 * yaw } else { 1. };
                let dx = (h[0] - pin[0]) * k;
                let dy = (h[1] - pin[1]) * k;
                q = [mix(q[0], ax + dx * c - dy * s, STIFF), mix(q[1], ay + dx * s + dy * c, STIFF)];
            }
            if p.long && q[1] < y { q[1] = mix(q[1], y, smooth((y - 1000.) / 280.)); }
        }
        let [a, b] = on.unwrap_or([fx, fy]);
        [q[0] as f32, q[1] as f32, a as f32, b as f32]
    }
    #[cfg(test)]
    pub(crate) fn tip(&self, name: &str) -> f64 { self.chains.iter().find(|c| c.lock.name == name).map_or(f64::NAN, |c| c.p[c.p.len() - 1].x) }
    #[doc(hidden)]
    pub fn joints(&self) -> Vec<f64> { self.chains.iter().flat_map(|c| c.p.iter().flat_map(|b| [b.x, b.y])).chain(self.arms.iter().map(|a| a.rise.x)).chain(self.p.0).collect() }
}
