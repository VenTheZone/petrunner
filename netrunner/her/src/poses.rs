use std::f64::consts::PI;
use std::ops::{Index, IndexMut};

pub fn smooth(t: f64) -> f64 { let t = t.clamp(0., 1.); t * t * (3. - 2. * t) }
pub fn mix(a: f64, b: f64, t: f64) -> f64 { a + (b - a) * t }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum K { Yaw, Pitch, Roll, Gx, Gy, EyeL, EyeR, Arc, Brow, BrowA, Mouth, MouthW, MouthC, Cat, Blush, Lean, Slant, Star, Gloom, Cry, Specs, Pep }
pub const COUNT: usize = 22;
use K::*;
pub const ALL: [K; COUNT] = [Yaw, Pitch, Roll, Gx, Gy, EyeL, EyeR, Arc, Brow, BrowA, Mouth, MouthW, MouthC, Cat, Blush, Lean, Slant, Star, Gloom, Cry, Specs, Pep];

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Params(pub [f64; COUNT]);
impl Index<K> for Params { type Output = f64; fn index(&self, k: K) -> &f64 { &self.0[k as usize] } }
impl IndexMut<K> for Params { fn index_mut(&mut self, k: K) -> &mut f64 { &mut self.0[k as usize] } }

pub const REST: Params = Params([0., 0., 0., 0., 0., 0.62, 0.62, 0., 0., 0., 0., 1., 0.4, 1., 0.3, 0., 0., 0., 0., 0., 0., 1.]);

pub type Name = &'static str;

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Look { pub p: Params, pub sym: Name }

#[derive(Clone, Copy, Debug)]
pub struct Face { p: [Option<f64>; COUNT], sym: Option<Name>, pub lips: Name }
impl Face {
    pub fn has(&self, k: K) -> bool { self.p[k as usize].is_some() }
    fn and(mut self, list: &[(K, f64)]) -> Face { for &(k, v) in list { self.p[k as usize] = Some(v); } self }
    fn sym(self, sym: Name) -> Face { Face { sym: Some(sym), ..self } }
    fn lips(self, lips: Name) -> Face { Face { lips, ..self } }
    pub fn on(&self, look: &mut Look) {
        for (to, v) in look.p.0.iter_mut().zip(self.p) { if let Some(v) = v { *to = v; } }
        if let Some(sym) = self.sym { look.sym = sym; }
    }
}
fn face(list: &[(K, f64)]) -> Face { Face { p: [None; COUNT], sym: None, lips: "" }.and(list) }

type Emotion = (Name, &'static [(K, f64)], Name, Name, Name);
#[rustfmt::skip]
pub const EMOTIONS: &[Emotion] = &[
    ("neutral", &[], "", "", ""),
    ("happy", &[(Pep, 1.4), (Cat, 0.), (MouthC, 1.), (Mouth, 0.35), (Blush, 0.7), (Brow, 0.4), (EyeL, 0.85), (EyeR, 0.85)], "", "", ""),
    ("excited", &[(Pep, 2.), (Cat, 0.), (MouthC, 1.), (Mouth, 1.), (EyeL, 0.), (EyeR, 0.), (Arc, 1.), (Blush, 0.9), (Brow, 0.7)], "spark", "", ""),
    ("smug", &[(EyeL, 0.45), (EyeR, 0.45), (Brow, 0.2), (BrowA, -0.25), (Roll, 0.3), (Blush, 0.45)], "", "", ""),
    ("curious", &[(Cat, 0.), (Roll, 0.5), (Brow, 0.6), (Mouth, 0.1), (MouthW, 0.6), (MouthC, 0.), (EyeL, 0.95), (EyeR, 0.95)], "question", "", ""),
    ("surprised", &[(Pep, 1.3), (Cat, 0.), (EyeL, 1.15), (EyeR, 1.15), (Brow, 1.), (Mouth, 0.8), (MouthW, 0.6), (MouthC, -0.2)], "exclaim", "", ""),
    ("sad", &[(Pep, 0.7), (Cat, 0.), (BrowA, 1.), (MouthC, -0.8), (EyeL, 0.55), (EyeR, 0.55), (Pitch, 0.4), (Gy, 0.4)], "tear", "", ""),
    ("annoyed", &[(Cat, 0.), (BrowA, -1.), (Brow, -0.5), (MouthC, -0.6), (EyeL, 0.45), (EyeR, 0.45), (Gx, 0.5), (Yaw, 0.25)], "anger", "", ""),
    ("embarrassed", &[(Cat, 0.), (Blush, 1.), (BrowA, 0.8), (MouthC, -0.1), (MouthW, 0.7), (EyeL, 0.8), (EyeR, 0.8), (Gx, -0.7), (Gy, 0.4), (Yaw, -0.3), (Roll, -0.3)], "sweat", "", ""),
    ("sleepy", &[(Pep, 0.55), (Cat, 0.), (EyeL, 0.05), (EyeR, 0.05), (Roll, 0.5), (Pitch, 0.5), (Mouth, 0.1), (MouthW, 0.5), (MouthC, 0.)], "zzz", "", ""),
    ("cheeky", &[(Blush, 0.5), (Roll, 0.15), (Brow, 0.3)], "", "", ""),
    ("thinking", &[(Pep, 0.8), (Yaw, -0.3), (Pitch, -0.15), (Roll, 0.35), (Gx, -0.35), (Gy, -0.3), (Cat, 0.), (MouthC, 0.), (Blush, 0.2)], "bubbles", "", ""),
    ("proud", &[(Pep, 1.2), (Star, 1.), (BrowA, -1.), (Blush, 0.5), (EyeL, 0.75), (EyeR, 0.75), (Roll, -0.25)], "", "", ""),
    ("laughing", &[(Pep, 2.), (Arc, -1.), (EyeL, 0.), (EyeR, 0.), (MouthC, 1.), (Mouth, 1.), (Blush, 1.3), (Brow, 0.7)], "spark", "", ""),
    ("lecturing", &[(EyeL, 0.), (EyeR, 0.), (Cat, 0.), (Blush, 0.5), (Brow, 0.6), (Roll, -0.3)], "", "lecture", ""),
    ("nervous", &[(Pep, 1.5), (Arc, -1.), (EyeL, 0.), (EyeR, 0.), (Cat, 0.), (BrowA, 0.4), (Brow, -0.2), (MouthC, -0.8), (Blush, 0.4), (Roll, -0.7)], "drops", "", ""),
    ("meh", &[(Arc, -1.), (EyeL, 0.), (EyeR, 0.), (Cat, 0.), (MouthC, -0.7), (Mouth, 0.5), (Blush, 0.6), (Brow, 0.4), (Roll, -1.)], "", "", ""),
    ("delighted", &[(Pep, 1.6), (Arc, -1.), (EyeL, 0.), (EyeR, 0.), (Mouth, 0.8), (MouthC, 0.4), (Blush, 1.3), (BrowA, 0.9), (Brow, -0.3), (Roll, -0.3)], "", "", ""),
    ("grin", &[(Arc, -1.), (EyeL, 0.), (EyeR, 0.), (BrowA, -1.3), (Brow, -1.3), (Blush, 0.6), (Roll, -1.1)], "", "", ""),
    ("shouting", &[(Pep, 1.5), (Arc, -2.), (EyeL, 0.), (EyeR, 0.), (Cat, 0.), (BrowA, -1.3), (Brow, -1.2), (Blush, 0.4), (Roll, -0.4)], "", "shout", ""),
    ("starry", &[(Pep, 1.7), (Star, 1.), (Cat, 0.), (Mouth, 0.9), (MouthC, 1.), (EyeL, 0.85), (EyeR, 0.85), (Brow, 0.6), (Blush, 0.5)], "", "", ""),
    ("daring", &[(BrowA, -1.), (Brow, -1.2), (Mouth, 0.8), (MouthC, 0.4), (Roll, 0.5)], "", "", ""),
    ("sly", &[(Cat, 0.), (EyeL, 0.7), (EyeR, 0.7), (Brow, 0.3), (Roll, -0.8), (Gx, -0.25)], "", "smirk", ""),
    ("giggly", &[(Pep, 1.5), (EyeL, 0.55), (EyeR, 0.55), (Brow, 0.5), (Blush, 0.9)], "", "", ""),
    ("calm", &[(Pep, 0.75), (EyeL, 0.7), (EyeR, 0.7), (Brow, 0.5), (Blush, 0.5)], "", "", ""),
    ("munching", &[(EyeL, 0.55), (EyeR, 0.55), (Brow, 0.4)], "burst", "", ""),
    ("teary", &[(Pep, 0.8), (Arc, -1.), (EyeL, 0.), (EyeR, 0.), (BrowA, 1.), (Brow, -1.8), (Cry, 1.), (Blush, 0.5), (Roll, -0.6)], "", "", ""),
    ("ouch", &[(Arc, -2.), (EyeL, 0.), (EyeR, 0.), (Cat, 0.), (BrowA, -1.2), (Brow, -1.2), (Blush, 1.), (Roll, 1.)], "drops", "wail", ""),
    ("aching", &[(Pep, 0.7), (Arc, -1.), (EyeL, 0.), (EyeR, 0.), (Cat, 0.), (BrowA, -0.7), (Brow, -1.), (Blush, 0.4), (Roll, 1.)], "drops", "caret", ""),
    ("gloomy", &[(Pep, 0.6), (Cat, 0.), (Gloom, 1.), (EyeL, 0.62), (EyeR, 0.62), (BrowA, -0.7), (Brow, -1.2), (Roll, -0.8), (Pitch, 0.3), (Blush, 0.2)], "drops", "caret", ""),
    ("fried", &[(Pep, 0.6), (Arc, -1.), (EyeL, 0.), (EyeR, 0.), (Cat, 0.), (Gloom, 2.), (Pitch, 0.8), (Roll, -0.5), (BrowA, 0.4)], "steam", "groan", ""),
    ("yawning", &[(Pep, 0.6), (Arc, -1.), (EyeL, 0.), (EyeR, 0.), (Cat, 0.), (BrowA, 1.), (Brow, -0.4), (Blush, 0.5), (Roll, 0.7)], "squiggle", "yawn", ""),
    ("drowsy", &[(Pep, 0.55), (EyeL, 0.17), (EyeR, 0.17), (Cat, 0.), (Brow, 0.5), (Blush, 0.7), (Roll, -0.2)], "", "drool", ""),
    ("pout", &[(Cat, 0.), (MouthC, -0.8), (BrowA, 0.6), (Brow, -0.6), (EyeL, 0.66), (EyeR, 0.66), (Roll, 0.4), (Gy, 0.2)], "", "", ""),
    ("sheepish", &[(Pep, 1.2), (Arc, -1.), (EyeL, 0.), (EyeR, 0.), (BrowA, 1.), (Brow, 0.2), (Blush, 0.95)], "", "", ""),
    ("cozy", &[(Pep, 0.7), (Arc, -1.), (EyeL, 0.), (EyeR, 0.), (Brow, 0.5), (Blush, 0.8)], "", "", ""),
    ("nerdy", &[(Pep, 1.2), (Arc, -1.), (EyeL, 0.), (EyeR, 0.), (Brow, 0.9), (Blush, 0.5), (Specs, 1.)], "", "teeth", "nerd"),
    ("doomed", &[(Pep, 0.5), (Cat, 0.), (Gloom, 1.), (EyeL, 0.5), (EyeR, 0.5), (BrowA, 1.), (Brow, -0.5), (Roll, -0.5), (Pitch, 0.45), (Blush, 0.)], "swirl", "caret", "doom"),
    ("teasing", &[(Mouth, 0.6), (MouthC, 0.4), (EyeL, 0.5), (EyeR, 0.5), (Brow, 0.5), (Blush, 0.9)], "", "", ""),
    ("grumpy", &[(Arc, -1.), (EyeL, 0.), (EyeR, 0.), (Cat, 0.), (BrowA, -1.3), (Brow, -1.4), (Blush, 0.5), (Pitch, 0.3)], "", "tri", ""),
];

#[derive(Clone, Copy)]
pub struct Gesture {
    pub name: Name, pub arms: &'static [Name], at: Option<[f64; 4]>, face: &'static [(K, f64)], pub wide: f64,
    pub hi: bool, pub muse: bool, pub late: f64, pub laptop: bool, act: Name,
}
pub const NONE: Gesture = Gesture { name: "none", arms: &[], at: None, face: &[], wide: 0., hi: false, muse: false, late: 0., laptop: false, act: "" };
#[rustfmt::skip]
pub const GESTURES: &[Gesture] = &[
    Gesture { name: "none", ..NONE },
    Gesture { name: "wave", arms: &["armOpenR"], at: Some([0.9, -0.95, 0.6, -1.]), face: &[(Pitch, -0.4)], wide: 368., hi: true, ..NONE },
    Gesture { name: "thumbs_up", arms: &["armThumb"], at: Some([1., -1.1, -0.7, 1.2]), face: &[(EyeL, 0.), (Arc, -2.), (Pitch, 0.15)], ..NONE },
    Gesture { name: "peace", arms: &["armVeeL", "armVeeR"], at: Some([0.75, 0.9, -0.6, 0.]), face: &[(Mouth, 0.8), (Pitch, -0.45)], wide: 390., ..NONE },
    Gesture { name: "think", arms: &["armThink"], at: Some([-0.85, 0.8, -0.6, 0.]), face: &[(Gx, -0.4), (Gy, -0.5), (Pitch, -0.2)], muse: true, ..NONE },
    Gesture { name: "cheer", arms: &["armCheerL", "armCheerR"], at: Some([0.05, -0.8, -0.4, 0.]), face: &[(Pitch, -0.45)], wide: 434., ..NONE },
    Gesture { name: "facepalm", arms: &["armFacepalm"], at: Some([-0.5, -0.8, -1., -0.4]), face: &[(Pitch, 0.8), (EyeL, 0.), (EyeR, 0.3), (Brow, -0.3)], ..NONE },
    Gesture { name: "point", arms: &["armPoint"], at: Some([-0.9, -0.9, -0.8, 0.8]), face: &[(Pitch, -0.5)], ..NONE },
    Gesture { name: "fist", arms: &["armFist"], at: Some([1., -0.7, 0.8, -1.]), face: &[(Mouth, 0.8), (Pitch, 0.25)], ..NONE },
    Gesture { name: "tada", arms: &["armTadaL", "armTadaR"], at: Some([-0.7, 1.1, 0.8, 0.5]), face: &[(Pitch, -0.5)], wide: 352., ..NONE },
    Gesture { name: "shrug", arms: &["armShrugL", "armShrugR"], at: Some([-0.9, -1.4, -0.6, 0.8]), face: &[(Pitch, 0.1)], wide: 366., ..NONE },
    Gesture { name: "eek", arms: &["armEekL", "armEekR"], at: Some([0.6, -1.2, -0.6, 1.6]), face: &[(Pitch, 0.35)], ..NONE },
    Gesture { name: "hair", arms: &["armHair"], at: Some([0.65, -0.9, -0.9, 0.]), face: &[(Mouth, 0.8), (Pitch, -0.5)], ..NONE },
    Gesture { name: "big", arms: &["armBig"], at: Some([0.6, -0.6, -1., 1.]), face: &[(Pitch, 0.4)], ..NONE },
    Gesture { name: "okay", arms: &["armOkay"], at: Some([0.8, 0.7, -0.8, -0.8]), face: &[(Pitch, -0.2)], ..NONE },
    Gesture { name: "you", arms: &["armYou"], at: Some([-1., 1.2, 0.8, -1.2]), face: &[(Pitch, 0.3)], ..NONE },
    Gesture { name: "thumbs_two", arms: &["armThumb", "armThumbR"], at: Some([0.7, -1.1, 0.8, 0.]), face: &[(Pitch, -0.4)], wide: 352., ..NONE },
    Gesture { name: "guts", arms: &["armGutsL", "armGutsR"], at: Some([0.8, 0.7, -0.8, -0.4]), face: &[(Pitch, 0.)], ..NONE },
    Gesture { name: "side", arms: &["armSide"], at: Some([-1., -0.6, 0.6, 0.8]), face: &[(Pitch, -0.3)], ..NONE },
    Gesture { name: "tip", arms: &["armTip"], at: Some([0.8, 1.2, 0.8, -1.]), face: &[(EyeL, 0.), (EyeR, 0.), (Mouth, 0.8), (Brow, 0.3), (Pitch, -0.3)], ..NONE },
    Gesture { name: "giggle", arms: &["armGiggle"], at: Some([-0.65, -0.9, 0.6, 0.]), face: &[(Pitch, 0.4)], ..NONE },
    Gesture { name: "brow", arms: &["armBrow"], at: Some([1., -0.7, -1., 0.8]), face: &[(Pitch, 0.25)], ..NONE },
    Gesture { name: "creep", arms: &["armCreepL", "armCreepR"], at: Some([0.7, -1.2, 0.8, 0.]), face: &[(Pitch, 0.5)], wide: 358., ..NONE },
    Gesture { name: "phone", arms: &["armPhone", "armPointR"], at: Some([0.9, -1.2, -0.8, 0.8]), ..NONE },
    Gesture { name: "eat", arms: &["armChop", "armDish"], at: Some([-0.9, 1., -0.6, 0.8]), face: &[(Pitch, 0.3)], wide: 432., ..NONE },
    Gesture { name: "snack", arms: &["armCorn", "armSnackR"], at: Some([-0.6, 1.2, -0.7, 0.4]), face: &[(Pitch, 0.1)], late: 3., ..NONE },
    Gesture { name: "oops", arms: &["armOops"], at: Some([0.55, 0.9, -0.9, 1.4]), face: &[(Pitch, 0.35)], act: "oops", ..NONE },
    Gesture { name: "coffee", arms: &["armCup"], at: Some([0.35, 0.85, -0.4, 0.]), ..NONE },
    Gesture { name: "burger", arms: &["armBunL", "armBunR"], at: Some([0.2, -0.85, 0.3, 0.]), ..NONE },
    Gesture { name: "nerd", arms: &["armPoint"], at: Some([0.5, -1., -0.7, 1.]), face: &[(Pitch, -0.1)], ..NONE },
    Gesture { name: "tease", arms: &["armTease"], at: Some([0.15, 0.85, -0.5, 0.]), ..NONE },
    Gesture { name: "peek", act: "peek", ..NONE },
    Gesture { name: "wink", act: "wink", ..NONE },
    Gesture { name: "puff", act: "puff", ..NONE },
    Gesture { name: "type", arms: &["armTypeL", "armTypeR"], at: Some([-0.7, -0.7, 0.5, 0.]), face: &[(Gy, 0.6), (Pitch, 0.45)], laptop: true, ..NONE },
];

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Meal { Eat, Snack, Burger, Coffee }

#[derive(Clone, Copy, Debug)]
pub struct Bite {
    pub left: i32, pub piece: bool, pub near: f64, pub spot: usize, pub press: f64, pub arm: f64, pub wrist: f64, pub chew: f64, pub jaw: f64, pub face: Face,
    pub size: f64, pub low: f64, pub reach: f64, pub slide: f64, pub spin: f64, pub gone: f64, pub close: f64, pub crumbs: bool, pub steam: f64, pub both: bool,
}
fn bite(chew: f64, jaw: f64, face: Face) -> Bite {
    Bite { left: 0, piece: false, near: 0., spot: 0, press: 0., arm: 0., wrist: 0., chew, jaw, face, size: 1., low: 0., reach: 0., slide: 0., spin: 0., gone: 0., close: 0., crumbs: false, steam: 0., both: false }
}
fn opens() -> Face { face(&[(Mouth, 1.), (MouthW, 1.), (MouthC, 0.4), (Cat, 0.), (EyeL, 0.6), (EyeR, 0.6), (Brow, 0.5), (BrowA, 0.), (Gy, 0.45)]).sym("") }
fn content() -> Face { face(&[(Mouth, 0.), (MouthC, 1.), (Cat, 1.), (EyeL, 0.), (EyeR, 0.), (Arc, 1.), (BrowA, 0.), (Brow, 0.6), (Blush, 0.9)]).sym("") }
fn thrilled() -> Face { face(&[(Star, 1.), (Mouth, 0.7), (MouthW, 1.), (MouthC, 1.), (Cat, 1.), (EyeL, 1.), (EyeR, 1.), (Arc, 0.), (BrowA, 0.), (Brow, 0.7), (Blush, 0.8), (Gy, 0.45)]).sym("") }

const CHEW: f64 = 1.45;
const MUNCH: f64 = 0.19;
fn chewing(s: f64) -> Bite {
    let glad = s > 0.12 && s < 1.;
    let mut f = face(&[(Mouth, 0.), (MouthW, 1.), (MouthC, 0.4), (Cat, 1.), (BrowA, 0.), (Brow, if glad { 0.7 } else { 0.4 }), (Blush, 0.9)])
        .and(&if glad { [(EyeL, 0.), (EyeR, 0.), (Arc, 1.)] } else { [(EyeL, 0.62), (EyeR, 0.62), (Arc, 0.)] })
        .lips(if s < 1.33 && (s / MUNCH).floor() % 2. == 0. { "wavy" } else { "" })
        .sym(if s < 0.9 { "burst" } else { "" });
    if s > 1.2 && s < CHEW { f = f.and(&[(Pitch, 0.5)]); }
    bite(smooth(s / 0.12) * (1. - smooth((s - 1.2) / 0.25)), (s * PI / MUNCH).sin(), f)
}
fn along(a: [f64; 4], b: f64, step: f64) -> f64 { if b < 0. { a[0] } else { mix(a[b as usize], a[(b as usize + 1).min(3)], step) } }

impl Meal {
    pub fn at(self, t: f64) -> Bite {
        match self { Meal::Eat => eat(t), Meal::Snack => snack(t), Meal::Burger => burger(t), Meal::Coffee => coffee(t) }
    }
}
fn eat(t: f64) -> Bite {
    let n = (t / 2.).floor().min(3.);
    let p = t - n * 2.;
    let near = smooth((p - 0.35) / 0.5) * (1. - smooth((p - 1.12) / 0.5));
    let since = if p >= 1. { p - 1. } else if n > 0. { p + 1. } else { f64::INFINITY };
    let last = n == 3. && p > 1.1;
    let eats = if p > 0.62 && p < 1. { bite(0., 0., opens()) } else if since < CHEW { chewing(since) } else { bite(0., 0., if last { content() } else { opens().and(&[(Mouth, 0.), (Cat, 1.), (Gy, 0.6)]) }) };
    Bite {
        left: 4 - n as i32 - (p >= 0.3) as i32, piece: p >= 0.3 && p < 1., near, spot: n as usize + (p >= 1.05) as usize,
        press: if last { 0. } else { (((p + 0.1) / 0.5).clamp(0., 1.) * PI).sin() }, ..eats
    }
}
fn snack(t: f64) -> Bite {
    let (first, every) = (4.2, 1.8);
    let b = ((t - first) / every).floor().min(3.);
    let p = t - first - b * every;
    let turned = smooth((t - 1.1) / 0.8) * (1. - smooth((t - 2.9) / 0.5));
    let pop = if b == 3. { smooth(p / 0.2) } else { 0. };
    let s = if b == 3. { p - 0.2 } else { p };
    let near = smooth((t - 3.5) / 0.6) * if b < 0. { 1. } else { 1. - if b < 3. { 0.94 * smooth((p - 0.12) / 0.4) * (1. - smooth((p - every + 0.62) / 0.5)) } else { smooth((p - 0.24) / 0.45) } };
    let step = smooth((p - 0.15) / 0.6);
    let slide = [28., 62., 88., 78.];
    let stern = face(&[(Mouth, 0.), (MouthW, 1.), (MouthC, -0.45), (Cat, 0.), (EyeL, 0.45), (EyeR, 0.45), (Arc, 0.), (BrowA, -1.4), (Brow, -0.8), (Blush, 0.3)]).sym("sweat");
    let mut eats = if t > 3.75 && (b < 0. || b < 3. && p > every - 0.34 || b == 3. && p < 0.2) {
        let f = opens().and(&[(Yaw, -0.3), (Gx, -0.3)]);
        bite(0., 0., if b > 1. { f.and(&[(Cat, 1.), (MouthC, 1.)]) } else { f })
    } else if b < 0. {
        bite(0., 0., stern.and(if t < 1.5 { &[(Yaw, -0.75), (Gx, -0.95), (Gy, -0.35)] } else if t < 2.25 { &[(Yaw, -0.75), (Gx, -0.95), (Gy, 0.1)] }
            else if t < 2.9 { &[(Yaw, -0.1), (Gx, 0.1), (Gy, 0.), (EyeL, 0.62), (EyeR, 0.62), (Brow, -0.1)] } else { &[(Yaw, -0.3), (Gx, -0.3), (Gy, 0.2), (EyeL, 0.75), (EyeR, 0.75), (Pitch, 0.35)] }))
    } else if s < CHEW { chewing(s) } else { bite(0., 0., if b == 3. { content() } else { opens().and(&[(Mouth, 0.), (Cat, 1.)]) }) };
    if b >= 0. && !eats.face.has(Yaw) { eats.face = eats.face.and(&[(Yaw, -0.3)]); }
    Bite {
        left: if b < 0. { 4 } else if b < 3. { 3 - b as i32 } else { (p < 0.2) as i32 }, size: 1. - 0.6 * pop, near, low: 2. * smooth((t - 3.6) / 0.5),
        reach: along([158., 86., 26., 50.], b, step) - 28. * pop, slide: if b < 0. { slide[0] * smooth((t - 3.4) / 0.5) } else { along(slide, b, step) }, spin: -3.65 * turned,
        arm: mix(-0.08, 0.2, near), wrist: mix(-0.12 + 0.1 * turned, 0.34, near), gone: if b == 3. { smooth((p - 0.22) / 0.65) } else { 0. }, crumbs: b >= 0. && b < 3. && p < 1.3, ..eats
    }
}
fn burger(t: f64) -> Bite {
    let (first, every) = (2., 2.6);
    let b = ((t - first) / every).floor().min(3.);
    let p = t - first - b * every;
    let step = smooth((p - 0.3) / 0.5);
    let comes = smooth(if b < 0. { t - first + 0.6 } else if b < 3. { p - every + 0.6 } else { 0. } / 0.5);
    let near = comes.max(if b < 0. { 0. } else { 1. - smooth((p - 0.25) / 0.5) });
    let open = if b < 0. { t > first - 0.4 } else if b < 3. { p > every - 0.4 } else { p < 0.2 };
    let pop = if b == 3. { smooth(p / 0.2) } else { 0. };
    let eats = if b >= 0. && !open && p < CHEW + 0.2 {
        let c = chewing(p - if b == 3. { 0.2 } else { 0.1 });
        Bite { both: true, face: if p < 1.35 { c.face.and(&[(EyeL, 0.), (EyeR, 0.), (Arc, 1.)]).sym("") } else { c.face }, ..c }
    } else { bite(0., 0., if open { thrilled().and(&[(Mouth, 1.)]) } else if b == 3. { content() } else { thrilled() }) };
    Bite {
        left: if b < 0. { 4 } else if b < 3. { 3 - b as i32 } else { (p < 0.2) as i32 }, size: 1. - 0.5 * pop, near, reach: along([92., 34., -14., 50.], b, step) - 28. * pop, slide: along([0., 0., 0., 84.], b, step),
        close: along([0., 6., 26., 62.], b, step) - if b == 3. { 50. * smooth((p - 0.2) / 0.4) } else { 0. }, gone: if b == 3. { smooth((p - 0.3) / 0.6) } else { 0. }, crumbs: b == 3. && p > 0.3, ..eats
    }
}
fn coffee(t: f64) -> Bite {
    let every = 3.2;
    let n = (t / every).floor().min(2.);
    let p = t - n * every;
    let near = smooth((p - if n > 0. { 0. } else { 0.15 }) / 0.55) * (1. - smooth((p - 1.95) / 0.5));
    let sip = smooth((p - 1.25) / 0.25) * (1. - smooth((p - 1.85) / 0.25));
    let haa = p > 2.35 && p < 2.95;
    let f = face(&[(Mouth, if haa { 0.45 } else { 0. }), (MouthW, if haa { 0.7 } else { 1. }), (MouthC, 0.3), (Cat, 1.), (Arc, -1.), (EyeL, 0.), (EyeR, 0.), (BrowA, 0.),
        (Brow, if p > 0.5 && p < 1.25 { 0.9 } else { 0.5 }), (Blush, 0.85), (Pitch, if p > 0.5 && p < 1.2 { -0.3 } else if sip > 0.1 { -0.45 } else { 0.1 })]).sym("");
    let f = if n == 2. && p > 3. { f.and(&[(Mouth, 0.), (MouthC, 1.), (Cat, 1.), (EyeL, 0.), (EyeR, 0.), (Arc, 1.), (BrowA, 0.), (Brow, 0.6), (Blush, 0.9)]) } else if p > 2.3 { f.and(&[(EyeL, 0.4), (EyeR, 0.4), (Arc, 0.)]) } else { f };
    Bite {
        left: !(n == 2. && p > 1.7) as i32, steam: if n == 2. { 1. - smooth((p - 1.3) / 0.5) } else { 1. }, near, reach: -26. + 4. * sip, wrist: -0.05 - 0.42 * sip,
        gone: if n == 2. { smooth((p - 3.1) / 0.6) } else { 0. }, ..bite(0., 0., f)
    }
}

#[derive(Clone, Copy)]
pub struct Act { pub low: f64, pub cheeks: f64, pub face: Face }
fn between(t: f64, a: f64, b: f64) -> f64 { smooth((t - a) / 0.3) * (1. - smooth((t - b) / 0.3)) }
pub fn act(name: Name, t: f64) -> Option<Act> {
    let does = |low, cheeks, list: &[(K, f64)]| Some(Act { low, cheeks, face: face(list) });
    match name {
        "oops" => { let v = between(t % 3.6, 1.5, 2.); does(0.35 * v, 0., &[(Pitch, 0.3 + 0.5 * v)]) }
        "nerd" => does(0., 0., &[(Pitch, -0.15 + 0.4 * between(t % 2.8, 0.7, 0.85))]),
        "doom" => does(smooth((t - 1.5) / 1.4) - 0.6 * between(t, 0.5, 1.3), 0., if t > 1.5 && t < 2.6 { &[(EyeL, 0.12), (EyeR, 0.12)] } else { &[] }),
        "peek" => {
            let p = t % 3.4;
            let x = if p < 0.7 { 0. } else if p < 1.45 { -1. } else if p < 2.3 { 1. } else { 0. };
            does(0., 0., &[(Cat, 0.), (Mouth, 0.3), (MouthW, 0.6), (MouthC, 0.), (EyeL, 1.12), (EyeR, 1.12), (Brow, 0.8), (Blush, 0.5), (Gx, x), (Gy, if x != 0. { 0.1 } else { -0.05 }), (Yaw, x * 0.4), (Roll, -0.4 + x * 0.1)])
        }
        "wink" => {
            let shut = t > 1.1 && t < 2.3;
            let of = |a, b| if shut { a } else { b };
            does(0., 0., &[(Cat, 1.), (MouthC, 1.), (Mouth, of(0.6, 0.)), (Blush, 0.8), (Roll, of(0.7, 0.25)), (Brow, 0.5), (EyeL, of(0., 0.8)), (EyeR, 0.8), (Arc, of(1., 0.))])
        }
        "puff" if t < 2.1 => does(0., smooth(t / 0.35), &[(Cat, 1.), (Mouth, 0.), (BrowA, -0.6), (Brow, -0.4), (Blush, 1.), (EyeL, 0.75), (EyeR, 0.75), (Roll, -0.3)]),
        "puff" => does(0., 0., &[(Cat, 1.), (Mouth, 1.), (MouthC, 1.), (EyeL, 0.), (EyeR, 0.), (Arc, 1.), (Blush, 0.9), (Brow, 0.7), (Roll, 0.4)]),
        _ => None,
    }
}

#[derive(Clone)]
pub struct Say { pub text: Vec<char>, pub ms: f64, pub at: f64, pub track: Option<Vec<u8>> }
pub fn mouth_at(say: &Say, t: f64) -> Option<i8> {
    if !(t >= 0. && t < say.ms) { return None; }
    if let Some(track) = &say.track { return Some(match track.get((t / 20.) as usize) { Some(&c @ b'1'..=b'6') => (c - b'0') as i8, Some(b'7'..=b'9') => 2, _ => 0 }); }
    let c = say.text.get((t / say.ms * say.text.len() as f64) as usize).copied().unwrap_or(' ');
    Some(if matches!(c.to_ascii_lowercase(), 'a' | 'o' | 'u') { 2 } else { c.is_alphanumeric() as i8 })
}

pub struct Mood { pub look: Look, pub lips: Name, pub act: Name, pub gesture: &'static Gesture }
pub fn mood(emotion: &str, gesture: &str) -> Mood {
    let &(_, face, sym, lips, act) = EMOTIONS.iter().find(|e| e.0 == emotion).unwrap_or(&EMOTIONS[0]);
    let g = GESTURES.iter().find(|g| g.name == gesture).unwrap_or(&GESTURES[0]);
    let mut p = REST;
    for &(k, v) in face { p[k] = v; }
    if let Some([yaw, roll, slant, lean]) = g.at {
        (p[Yaw], p[Roll], p[Slant], p[Lean]) = (yaw, roll, slant, lean);
        p[Gx] -= p[Yaw] * 0.4;
    }
    let own = |k: K| g.face.iter().find(|f| f.0 == k).map(|f| f.1);
    for &(k, v) in g.face {
        if matches!(k, EyeL | EyeR | Arc) || k == Mouth && !lips.is_empty() { continue; }
        p[k] = (p[k] + v).clamp(-1., 1.);
    }
    p[EyeL] = own(EyeL).unwrap_or(p[EyeL]);
    p[EyeR] = own(EyeR).unwrap_or(p[EyeR]);
    if p[EyeR] > 0.1 { p[Arc] = own(Arc).unwrap_or(p[Arc]); }
    Mood { look: Look { p, sym }, lips, act: if g.act.is_empty() { act } else { g.act }, gesture: g }
}
