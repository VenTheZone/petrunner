use tiny_skia::{Color, FillRule, LineCap, LineJoin, Mask, Paint, Path, PathBuilder, Pixmap, Rect, Stroke, Transform};

pub type Rgb = [f32; 3];
pub const EFFECTS: [(&str, f32, [u32; 3]); 9] = [
    ("rays", 0., [0xe6a076, 0xd4865f, 0xf8e2c4]), ("stars", 5., [0x1b1c48, 0x34457f, 0xf3dfa4]), ("pink", 1., [0xb8326f, 0xf0d4e2, 0x8c1f52]), ("gold", 1., [0xb98a35, 0xd9b45f, 0x94692a]), ("blue", 1., [0x4458a8, 0x6f84cf, 0x33448a]),
    ("gloom", 2., [0x0d1230, 0x4a5aa8, 0x1b2350]), ("glow", 3., [0x20264a, 0xc9b85a, 0x5a7a4a]), ("dots", 4., [0x59607a, 0x8b93ad, 0x3c4258]), ("lime", 7., [0x7fae6a, 0xd9dc8a, 0x5d7c50]),
];
pub fn rgb(hex: u32) -> Rgb { [16, 8, 0].map(|s| (hex >> s & 255) as f32 / 255.) }

#[derive(Clone, Copy)]
pub struct Tone { pub name: &'static str, pub line: Rgb, pub screens: Rgb, pub edge: Rgb }
pub const TONES: [Tone; 4] = [
    Tone { name: "work", line: [0.33, 0.95, 1.], screens: [0.22, 0.56, 0.74], edge: [0.36, 0.86, 0.96] },
    Tone { name: "good", line: [0.3, 0.92, 0.46], screens: [0.22, 0.62, 0.36], edge: [0.44, 0.88, 0.58] },
    Tone { name: "bad", line: [0.92, 0.3, 0.33], screens: [0.66, 0.2, 0.27], edge: [0.8, 0.38, 0.46] },
    Tone { name: "wait", line: [1., 0.7, 0.25], screens: [0.82, 0.54, 0.18], edge: [0.92, 0.7, 0.38] },
];

pub const ROOM: [u32; 2] = [720, 560];
const MONITORS: [([f32; 5], u8); 10] = [
    ([216., 150., 126., 92., -0.03], 1), ([512., 158., 136., 100., 0.03], 0), ([312., 52., 84., 50., 0.03], 2), ([424., 50., 92., 54., -0.03], 3), ([74., 118., 128., 96., 0.04], 2),
    ([650., 112., 122., 92., -0.04], 1), ([86., 222., 92., 56., -0.02], 0), ([634., 218., 104., 62., 0.02], 3), ([562., 48., 78., 46., 0.04], 2), ([146., 40., 74., 44., -0.04], 3),
];
pub fn shader() -> String {
    let on = |kind| MONITORS.iter().filter(move |m| m.1 == kind).map(move |([x, y, w, h, tilt], _)| format!("p = monitor(p, vec2f({x:?}, {y:?}), vec2f({w:?}, {h:?}), {tilt:?}, {});\n  ", kind == 0));
    let ([x, y, w, h, tilt], _) = MONITORS[3];
    include_str!("behind.wgsl").replace("MONITORS\n", &on(1).chain(on(0)).chain(["\n".into()]).collect::<String>())
        .replace("SIGN_AT", &format!("vec2f({x:?}, {y:?})")).replace("SIGN_TILT", &format!("({tilt:?})")).replace("SIGN_SIZE", &format!("vec2f({w:?}, {h:?})"))
}

struct Layer { pic: Pixmap, turn: Transform, clip: Option<Mask> }
impl Layer {
    fn paint(hex: u32) -> Paint<'static> { let [r, g, b] = rgb(hex); let mut p = Paint { anti_alias: true, ..Paint::default() }; p.set_color(Color::from_rgba(r, g, b, 1.).expect("a colour")); p }
    fn fill(&mut self, hex: u32, path: Option<Path>) { if let Some(path) = path { self.pic.fill_path(&path, &Self::paint(hex), FillRule::Winding, self.turn, self.clip.as_ref()); } }
    fn stroke(&mut self, hex: u32, width: f32, path: Option<Path>) {
        let stroke = Stroke { width, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Stroke::default() };
        if let Some(path) = path { self.pic.stroke_path(&path, &Self::paint(hex), &stroke, self.turn, self.clip.as_ref()); }
    }
    fn block(&mut self, hex: u32, x: f32, y: f32, w: f32, h: f32, r: f32) { self.fill(hex, rounded(x, y, w, h, r)); }
    fn line(&mut self, hex: u32, width: f32, points: impl IntoIterator<Item = [f32; 2]>) {
        let mut b = PathBuilder::new();
        for [x, y] in points { if b.is_empty() { b.move_to(x, y) } else { b.line_to(x, y) } }
        self.stroke(hex, width, b.finish());
    }
}
fn rounded(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<Path> {
    let r = r.min(w / 2.).min(h / 2.);
    if r <= 0. { return Rect::from_xywh(x, y, w, h).map(PathBuilder::from_rect); }
    let (c, x2, y2) = (r * 0.4477, x + w, y + h);
    let mut b = PathBuilder::new();
    b.move_to(x + r, y);
    b.line_to(x2 - r, y); b.cubic_to(x2 - c, y, x2, y + c, x2, y + r);
    b.line_to(x2, y2 - r); b.cubic_to(x2, y2 - c, x2 - c, y2, x2 - r, y2);
    b.line_to(x + r, y2); b.cubic_to(x + c, y2, x, y2 - c, x, y2 - r);
    b.line_to(x, y + r); b.cubic_to(x, y + c, x + c, y, x + r, y);
    b.close();
    b.finish()
}
pub fn room() -> Vec<u8> {
    let [w, h] = ROOM;
    let layer = || Layer { pic: Pixmap::new(w, h).expect("a size"), turn: Transform::identity(), clip: None };
    let (mut dark, mut lit) = (layer(), layer());
    let mut dice = crate::puppet::Dice::new(76);
    let mut rand = || dice.next() as f32;
    let (w, h) = (w as f32, h as f32);
    dark.block(0x171b3b, 0., 0., w, h, 0.);
    for x in (-20..w as i32).step_by(95) { dark.block(0x1b2045, x as f32, 0., 88., h, 0.); }
    for (y, h) in [(300., 62.), (386., 66.), (478., 74.)] {
        let mut x = -12.;
        while x < w {
            let (wide, tall) = (46. + rand() * 40., h * (0.62 + 0.38 * rand()));
            dark.block(if rand() < 0.5 { 0x232a55 } else { 0x29305e }, x, y - tall, wide, tall, 3.);
            dark.block(0x1b2045, x + 6., y - tall + 7., wide - 12., 5., 2.);
            for i in 0..3 { if rand() < 0.7 { dark.block([0x4fa39f, 0x4f86bf, 0x8f5a93][(rand() * 3.) as usize], x + 8. + i as f32 * 9., y - 13., 5., 4., 2.); } }
            x += wide + 5. + rand() * 12.;
        }
        dark.block(0x101430, 0., y, w, 9., 0.);
    }
    for [x, d, y] in [[176., 46., 118.], [246., -20., 64.], [330., 34., 40.], [404., -26., 42.], [470., 38., 70.], [560., -34., 124.], [70., 30., 90.], [650., 20., 90.]] {
        let mut b = PathBuilder::new();
        b.move_to(x, -5.);
        b.cubic_to(x - 6., y * 0.7, x + d, y * 0.6, x + d, y);
        dark.stroke(0x0f1330, 5., b.finish());
    }
    dark.line(0xa55f9c, 4., [[222., 24.], [232., 14.], [242., 24.], [252., 14.]]);
    for ([x, y, w, h, tilt], kind) in MONITORS {
        let turn = Transform::from_rotate(tilt.to_degrees()).post_translate(x, y);
        let (l, t) = (-w / 2., -h / 2.);
        dark.turn = turn;
        dark.block(0x0c0f27, l - 5., t - 5., w + 10., h + 10., 6.);
        lit.turn = turn;
        lit.block(0, l - 5., t - 5., w + 10., h + 10., 6.);
        lit.block(0x484848, l, t, w, h, 3.);
        lit.block(0x5c5c5c, l, t, w, 8., 3.);
        let mut clip = Mask::new(ROOM[0], ROOM[1]).expect("a size");
        if let Some(p) = rounded(l, t, w, h, 0.) { clip.fill_path(&p, FillRule::Winding, true, turn); }
        lit.clip = Some(clip);
        match kind {
            0 => for k in [0., 1.] { lit.line(if k > 0. { 0xc4c4c4 } else { 0x7c7c7c }, 4., (0..24).map(|i| { let i = i as f32; [l + 8. + i * (w - 16.) / 23., 8. - 14. * k + h * 0.16 * (i * (0.5 + 0.3 * k)).sin() * (i * 0.16 + k).sin()] })); },
            1 => for i in 0..7 { let (v, b) = ((0.25 + 0.65 * rand()) * (h - 26.), (w - 18.) / 7.); lit.block(if i % 4 > 0 { 0x8a8a8a } else { 0xc4c4c4 }, l + 11. + i as f32 * b, h / 2. - 8. - v, b - 5., v, 2.); },
            2 => for i in 0..4 { let (y, wide) = (t + 18. + i as f32 * (h - 22.) / 4., (w - 26.) * (0.4 + 0.5 * rand())); lit.line(if i % 3 > 0 { 0x7e7e7e } else { 0xb8b8b8 }, 5., [[l + 12. + 8. * (i % 3) as f32, y], [l + 12. + wide, y]]); },
            _ => for i in 0..18 { let (x, y) = (l + 7. + (rand() * (w - 16.) / 10.).floor() * 10., t + 13. + (rand() * (h - 20.) / 10.).floor() * 10.); lit.block(if i % 5 > 0 { 0x808080 } else { 0xc4c4c4 }, x, y, 6., 6., 2.); },
        }
        lit.clip = None;
    }
    let mut out = blurred(dark.pic.data());
    out.extend(blurred(lit.pic.data()));
    out
}
fn blurred(pic: &[u8]) -> Vec<u8> {
    let bell: Vec<f32> = (-5..=5).map(|i: i32| (-(i * i) as f32 / (2. * 1.6 * 1.6)).exp()).collect();
    let sum: f32 = bell.iter().sum();
    let [w, h] = ROOM.map(|v| v as i32);
    let along = |from: &[f32], dx: i32, dy: i32| -> Vec<f32> {
        (0..w * h * 3).map(|n| {
            let (c, x, y) = (n % 3, n / 3 % w, n / 3 / w);
            bell.iter().zip(-5..).map(|(b, i)| { let (x, y) = (x + dx * i, y + dy * i); if x < 0 || y < 0 || x >= w || y >= h { 0. } else { b / sum * from[((y * w + x) * 3 + c) as usize] } }).sum()
        }).collect()
    };
    let flat: Vec<f32> = pic.chunks_exact(4).flat_map(|p| [p[0] as f32, p[1] as f32, p[2] as f32]).collect();
    along(&along(&flat, 1, 0), 0, 1).chunks_exact(3).flat_map(|p| [(p[0] + 0.5) as u8, (p[1] + 0.5) as u8, (p[2] + 0.5) as u8, 255]).collect()
}
