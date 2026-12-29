use crate::board::{self, Board, Sign};
use crate::chibi::{self, CHANCE, CLOUD, picture_at};
use crate::effects::{EFFECTS, Rgb, TONES, Tone};
use crate::list::PartsList;
use crate::parts::{Anim, Outfit};
use crate::poses::{self, EMOTIONS, GESTURES, K, Params};
use crate::puppet::{Dice, Puppet};
use std::collections::HashMap;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Frame { Stage, Side, Full, Small }
#[derive(Clone, Copy, Debug)]
pub struct Place { pub frame: Frame, pub width: f32, pub height: f32, pub lift: f32, pub k: f32 }

#[rustfmt::skip]
const MOODS: &[(&str, &str, &str, bool)] = &[
    ("none", "neutral", "", false), ("wave", "happy", "gold", false), ("thumbs_up", "proud", "", false), ("peace", "cheeky", "stars", false), ("think", "thinking", "", false), ("cheer", "starry", "", false),
    ("facepalm", "fried", "gloom", false), ("point", "lecturing", "", false), ("fist", "proud", "stars", false), ("tada", "cheeky", "", false), ("shrug", "meh", "", false), ("eek", "nervous", "gloom", false),
    ("hair", "smug", "", false), ("big", "delighted", "rays", false), ("okay", "grin", "dots", false), ("you", "daring", "", false), ("thumbs_two", "shouting", "pink", false), ("guts", "starry", "blue", false),
    ("side", "sly", "", false), ("tip", "cheeky", "", false), ("giggle", "giggly", "", false), ("brow", "aching", "glow", false), ("creep", "gloomy", "gloom", false), ("phone", "calm", "", false),
    ("eat", "smug", "gold", false), ("snack", "munching", "", false), ("oops", "nervous", "", false), ("coffee", "cozy", "", false), ("burger", "starry", "gold", false), ("nerd", "nerdy", "lime", false),
    ("tease", "teasing", "", true), ("peek", "calm", "", true), ("wink", "cheeky", "", true), ("puff", "cheeky", "", true), ("type", "neutral", "", false),
];
pub fn gestures() -> impl Iterator<Item = &'static str> { GESTURES.iter().map(|g| g.name) }

const WAIT: f64 = 0.4;
const NEAR: f64 = 1.9;
const FACE: f64 = 421.;
const EYES: f64 = 610.;
const HIGH: f64 = 0.42;
fn reach(gesture: &str) -> f64 {
    match gesture { "wave" => 420., "tip" => 366., "oops" => 410., "phone" => 346., "you" => 340., "think" => 440., "fist" => 367., "big" => -402., "hair" => -372., "snack" => -368., "eat" => -372., _ => 0. }
}

fn epoch() -> i64 { std::time::UNIX_EPOCH.elapsed().map_or(0, |t| t.as_millis() as i64) }
#[derive(Clone, Copy)]
pub struct Line<'a> { pub seq: u64, pub text: &'a str, pub ms: u64, pub mouth: Option<&'a str>, pub from: Option<i64> }
#[derive(Clone, Copy)]
pub struct Act<'a> { pub emotion: &'a str, pub gesture: &'a str, pub effect: Option<&'a str>, pub near: bool, pub tiny: Option<&'a [String]>, pub tone: &'a str, pub room: bool, pub work: Option<(&'a str, bool)>, pub say: Option<Line<'a>> }

#[derive(Clone, Copy)]
pub struct Hold<'a> { pub face: Params, pub arms: &'a str, pub hair: f64, pub tail: f64 }

#[derive(Clone, Copy)]
struct Lamp { tone: &'static Tone, room: bool, at: f64, line: Rgb, screens: Rgb, edge: Rgb, sign: Rgb }

pub struct Her {
    pub(crate) puppet: Puppet, scenes: HashMap<String, usize>, dice: Dice, calm: bool, place: Place,
    gesture: String, near_wanted: bool, effect: Option<usize>, tone: (&'static Tone, bool), tilt: Option<[f64; 2]>, tiny: bool, aim: Params, work: Option<(String, f64)>,
    clock: f64, aside: f64, cam: [f64; 2], near: f64, face: f64, behind: (Option<usize>, f64), lamp: Lamp,
    want: Option<String>, form: Option<String>, before: Option<String>, acted: f64, waited: f64, puff: Option<f64>, line: chibi::Line,
    list: Vec<String>, rests: bool, said: Option<u64>, heard: Option<Option<i64>>, whole: bool,
    sign: Option<(Sign, Instant)>, lit: bool, rise: f64,
}

pub(crate) type Card = (String, usize, [f64; 4]);
pub(crate) struct Sky { pub t: f32, pub low: f32, pub screens: Rgb, pub edge: Rgb, pub sign: Rgb, pub bars: f32 }
pub(crate) struct Behind { pub number: usize, pub alpha: f32, pub t: f32, pub at: [f32; 2], pub unit: f32, pub soft: f32, pub low: f32 }
pub(crate) struct Scene { pub scale: f64, pub x: f64, pub y: f64, pub cam: [f64; 2], pub line: Rgb, pub cards: Vec<Card>, pub her: bool, pub sky: Option<Sky>, pub behind: Option<Behind> }

fn ease(t: f64) -> f64 { poses::smooth(t) }

impl Her {
    pub fn new(list: &PartsList, calm: bool, seed: u64) -> Her {
        let work = &TONES[0];
        Her {
            puppet: Puppet::new(if calm { 0.25 } else { 1. }, list.outfit, Dice::new(seed)), scenes: list.scenes.clone(), dice: Dice::new(seed ^ 0x5eed), calm,
            place: Place { frame: Frame::Stage, width: 1284., height: 1280., lift: 0., k: 1. },
            gesture: "none".into(), near_wanted: false, effect: None, tone: (work, false), tilt: None, tiny: true, aim: poses::REST, work: None,
            clock: 0., aside: 0., cam: [0., 0.], near: 0., face: 522., behind: (None, 0.), lamp: Lamp { tone: work, room: false, at: -1., line: work.line, screens: work.screens, edge: work.edge, sign: [0.; 3] },
            want: None, form: None, before: None, acted: 0., waited: 0., puff: None, line: (1, 0., 0.),
            list: vec![], rests: false, said: None, heard: None, whole: false, sign: None, lit: false, rise: 0.,
        }
    }
    pub fn outfit(&self) -> Outfit { self.puppet.outfit }
    pub fn stand(&mut self, place: Place) { 
        if place.frame == Frame::Small { self.near = 0.; }
        let height = place.height.max(1.);
        self.place = Place { width: place.width.max(1.), height, lift: place.lift.max(0.).min(height - 1.), ..place };
    }
    pub fn show(&mut self, gesture: &str, tone: &str) {
        let (hands, face, effect, near) = MOODS.iter().copied().find(|m| m.0 == gesture).or_else(|| EMOTIONS.iter().find(|e| e.0 == gesture).map(|e| ("none", e.0, "", false))).unwrap_or(MOODS[0]);
        self.pose(face, hands, effect, near, tone);
    }
    pub fn pose(&mut self, emotion: &str, gesture: &str, effect: &str, near: bool, tone: &str) {
        self.set(emotion, gesture, effect, near, tone);
        if gesture != self.gesture {
            self.gesture = gesture.into();
            let twin = self.tiny && self.scenes.contains_key(&self.own(gesture)) && self.before.as_deref() != Some(gesture) && self.dice.next() < CHANCE;
            self.want = twin.then(|| gesture.into());
            self.waited = 0.;
        }
    }
    pub fn hold(&mut self, hold: &Hold) {
        self.puppet.hold(hold.face, hold.arms, [hold.hair, hold.tail]);
        self.aim = self.puppet.target.p;
        (self.effect, self.near_wanted, self.tone, self.want) = (None, false, (&TONES[0], false), None);
        self.gesture = hold.arms.into();
        self.work(None);
    }
    fn set(&mut self, emotion: &str, gesture: &str, effect: &str, near: bool, tone: &str) {
        self.puppet.held_pose = None;
        self.puppet.apply(poses::mood(emotion, gesture));
        self.aim = self.puppet.target.p;
        self.effect = EFFECTS.iter().position(|e| e.0 == effect);
        self.near_wanted = near;
        let tone = TONES.iter().find(|t| t.name == tone).unwrap_or(&TONES[0]);
        self.tone = (tone, tone.name != "work");
    }
    pub fn act(&mut self, a: &Act) {
        self.set(a.emotion, a.gesture, a.effect.unwrap_or(""), a.near, a.tone);
        self.tone.1 = a.room;
        self.work(a.work.map(|w| w.0));
        self.rests = a.work.is_some_and(|w| !w.1);
        self.speak(a.say);
        self.choose(a.gesture, a.tiny);
        self.gesture = a.gesture.into();
    }
    pub fn speak(&mut self, line: Option<Line>) {
        if self.said != line.map(|s| s.seq) {
            self.said = line.map(|s| s.seq);
            self.puppet.say_with(line.map(|s| (s.text, s.ms as f64)), line.and_then(|s| s.mouth));
        }
        self.heard = line.map(|s| s.from);
    }
    fn choose(&mut self, gesture: &str, tiny: Option<&[String]>) {
        let (list, other) = (tiny.unwrap_or_default(), gesture != self.gesture);
        if tiny.is_none() {
            self.want = None;
        } else if if list.is_empty() { !self.list.is_empty() || other } else { self.list != list } {
            let comes = (!list.is_empty() || other) && self.dice.next() < CHANCE;
            let able: Vec<&str> = list.iter().map(String::as_str).chain([gesture]).filter(|n| comes && self.scenes.contains_key(&self.own(n))).collect();
            let others: Vec<&str> = able.iter().copied().filter(|n| self.before.as_deref() != Some(n)).collect();
            let left = if !list.is_empty() && others.is_empty() { able } else { others };
            self.want = (!left.is_empty()).then(|| left[(self.dice.next() * left.len() as f64) as usize % left.len()].to_owned());
            self.waited = 0.;
        }
        self.list = list.to_vec();
    }
    pub fn whole(&mut self, whole: bool) { self.whole = whole; if whole { self.near = 0.; } }
    pub fn work(&mut self, kind: Option<&str>) { self.rests = false; if kind != self.work.as_ref().map(|w| w.0.as_str()) { self.work = kind.map(|k| (k.into(), self.clock)); } }
    pub fn sign(&mut self, sign: Option<Sign>) {
        self.lit = sign.is_some();
        let Some(new) = sign else { return };
        let same = self.sign.as_ref().is_some_and(|(old, _)| *old == Sign { seconds: old.seconds, ..new.clone() });
        if !same { let from = Instant::now().checked_sub(Duration::try_from_secs_f32(new.seconds).unwrap_or_default()).unwrap_or_else(Instant::now); self.sign = Some((new, from)); }
    }
    pub fn board(&self, cell: f32) -> Option<Board> {
        let (sign, from) = self.sign.as_ref().filter(|_| self.rise > 0.)?;
        let Place { frame, width, height, lift, k } = self.place;
        let (w, h, lift, k, full) = (width as f64, height as f64, lift as f64, k as f64, frame == Frame::Full);
        let Scene { scale: s, x, y, cam, .. } = self.scene(w, h);
        let mut turn = 1.;
        let side = w / 2. / s;
        let edge = 562. - side;
        let (mut small, mut right, mut low, mut high, mut near) = (frame == Frame::Small || self.form.is_some() && frame == Frame::Stage, 640., 1150., 300., [270., 215.]);
        if frame == Frame::Small { (right, low, near) = (830., 600. + h / 2. / s - 12., [0., 0.]); }
        else if small { (right, low, near) = (1130., 1268., [0., 0.]); }
        else if full && self.form.is_some() {
            let (over, tall) = (h > w, Her::tiny_tall(frame, w, h, lift, k));
            let wide = tall * 900. / 1100.;
            right = if over { (512. + wide / s / 2.).min(512. + side - if self.whole { 12. } else { 56. } * k / s) } else { 512. - wide / s / 2. };
            near = [110., 110.];
            if over { (low, high) = (1280. - tall / s, ((h - lift - tall) / s - 30.).min(300.)); }
            if right - edge < 440. || high < 36. * k / s { (small, right, low, near) = (true, (1024. - edge).min(1130.), 1268., [0., 0.]); }
        }
        let wide = if small { 24. * k / s } else { (215. * k / s).clamp(440., 690.).min(right - edge) };
        let mut left = if full { (right - wide).max(edge + 160. * (-self.cam[0]).max(0.)) } else { right - wide };
        if small { high = wide; }
        if frame == Frame::Side {
            (left, right, low, near) = (512. - side + 12. * k / s, 512. + side - 56. * k / s, 200., [0., 0.]);
            high = (24. * k).max((150. * k).min(h - 1080. * s - 12. * k)) / s;
            turn = (1.6 * s / k).min(0.5);
        }
        let [[sx, cx], [sy, cy]] = [cam[0] * turn, cam[1] * turn].map(|a| [a.sin(), a.cos()]);
        let seen = |x: f64, y: f64, z: f64| {
            let (x, y) = (x - 512., y - 700.);
            let (x, z) = (x * cx + z * sx, z * cx - x * sx);
            let (y, z) = (y * cy + z * sy, z * cy - y * sy);
            [x, y].map(|v| v * 1900. / (1900. + 110. - z))
        };
        let [[l0, t0], [l1, u0], [r0, t1], [r1, u1]] = [seen(left, low - high, near[0]), seen(left, low, near[0]), seen(right, low - high, near[1]), seen(right, low, near[1])];
        let at = [x + (512. + (l0 + l1) / 2.) * s, y + (700. + (t0 + t1) / 2.) * s, (r0 + r1 - l0 - l1) / 2. * s, (u0 + u1 - t0 - t1) / 2. * s].map(|v| v as f32);
        if !at.iter().all(|v| v.is_finite()) || at[2] < 1. || at[3] < 1. { return None; }
        let seconds = if sign.end.is_some() { sign.seconds } else { (from.elapsed().as_secs_f32() * 10.).floor() / 10. };
        let still = 1900. / (2010. - (near[0] + near[1]) / 2.);
        let size = [right - left, high].map(|v| (v * s * still) as f32);
        let letter = (11. * k * if frame == Frame::Side { still } else { still / 1.07 }) as f32;
        let grown = (1. - (1. - self.rise).powi(3)) as f32;
        Some(Board { at, wide: width, letter, shapes: board::draw(sign, seconds, size, [at[2] / size[0], at[3] / size[1]], letter, cell, small, grown, self.calm) })
    }
    pub fn may_be_tiny(&mut self, may: bool) { self.tiny = may; if !may { self.want = None; } }
    pub fn be_tiny(&mut self, scene: &str) { if self.scenes.contains_key(&self.own(scene)) { self.want = Some(scene.into()); self.waited = 0.; } }
    pub fn say(&mut self, text: Option<&str>) { (self.said, self.heard) = (None, None); self.puppet.say(text.map(|t| (t, t.chars().count() as f64 * 1000. / 14.))); }
    pub fn turn(&mut self, around: Option<[f32; 2]>) { self.tilt = around.map(|a| a.map(|v| v.clamp(-1., 1.) as f64)); }

    pub fn settled(&self) -> bool { self.form.is_none() && self.want.is_none() && self.puff.is_none() && (self.near == 0. || self.near == 1.) && !self.puppet.blinks() }

    pub fn step(&mut self, dt: f32) {
        let dt = (dt as f64).max(0.).min(0.1);
        self.busy();
        self.change(dt);
        if let Some(line) = self.form.as_ref().and_then(|f| if self.calm { Some(chibi::still_of(f)) } else { picture_at(f, self.count(f), self.acted) }) { self.line = line; }
        if let Some(from) = self.heard {
            self.puppet.follow(dt, from.map_or(f64::NEG_INFINITY, |from| (epoch() - from) as f64 / 1000.));
        }
        self.puppet.step(dt);
        self.clock += dt;
        self.camera(dt);
        self.light(dt);
        let up = self.lit && (self.place.frame == Frame::Small || self.puppet.laptop.x > 0.8 && self.near < 0.4);
        self.rise = (self.rise + if up { dt } else { -dt } * 5.).clamp(0., 1.);
        let half = match self.place { Place { frame: Frame::Full, width, height, lift, .. } => { let (w, h) = (width as f64, (height - lift) as f64); w / 2. / (w / 660.).min(h / 1280.) } _ => f64::INFINITY };
        self.puppet.half = half;
        self.puppet.off = self.aside;
        let reach = reach(&self.gesture);
        self.aside += ((reach.abs() - half).max(0.).copysign(reach) - self.aside) * 0.2;
    }
    fn busy(&mut self) {
        let (kind, t) = self.work.as_ref().map_or(("", 0.), |(k, from)| (k.as_str(), self.clock - from));
        let hands = matches!(kind, "" | "run" | "edit" | "tool");
        for a in self.puppet.arms.iter_mut().filter(|a| a.plan.anim == Anim::Type) { a.anim = if hands { Anim::Type } else { Anim::No }; }
        let to = &mut self.puppet.target.p;
        *to = self.aim;
        match kind {
            _ if self.calm || self.rests => {}
            "read" => to[K::Gx] = -0.6 + 1.1 * (t % 1.6 / 1.35).min(1.),
            "search" => { to[K::Gx] = (t * 1.3).sin() * 0.8; to[K::Yaw] += (t * 1.3).sin() * 0.35; }
            "fetch" => to[K::Lean] -= 0.5,
            _ => {}
        }
    }
    fn own(&self, scene: &str) -> String { format!("{}/chibi/{scene}", if scene == "poof" { "parts" } else { self.puppet.outfit.folder }) }
    fn count(&self, scene: &str) -> usize { self.scenes.get(&self.own(scene)).copied().unwrap_or(0) }
    fn change(&mut self, dt: f64) {
        self.acted += dt;
        self.waited += dt;
        if let Some(want) = self.want.as_ref().filter(|w| self.form.as_ref() == Some(w)) && picture_at(want, self.count(want), self.acted).is_none() { self.want = None; }
        let to = if self.want.is_some() && self.waited < WAIT { self.form.clone() } else { self.want.clone() };
        if self.calm { if self.form != to { self.become_(to); self.acted = 0.; } return; }
        let Some(had) = self.puff else { if self.form != to { self.puff = Some(0.); } return };
        let ([grows, covers, leaves], puff) = (CLOUD, had + dt);
        self.puff = (puff < grows + covers + leaves).then_some(puff);
        if had < grows && puff >= grows { self.become_(to); self.acted = grows - puff - covers; }
    }
    fn become_(&mut self, form: Option<String>) { if form.is_some() { self.before = form.clone(); } self.form = form; }
    fn camera(&mut self, dt: f64) {
        let ([x, y], sway, k) = (self.tilt.unwrap_or([0., 0.]), if self.calm { 0. } else { 1. }, (dt * if self.tilt.is_some() { 8. } else { 2. }).min(1.));
        for (around, to) in self.puppet.around.iter_mut().zip([x * 0.85, y * 0.7]) { *around += ((to - *around) * k).clamp(-4. * dt, 4. * dt); }
        self.cam[0] += ((self.clock / 1.9).sin() * 0.05 * sway + x * 0.108 - self.cam[0]) * k;
        self.cam[1] += ((self.clock / 2.7).sin() * 0.03 * sway + y * 0.06 - self.cam[1]) * k;
        let come = self.near_wanted && self.form.is_none() && self.puff.is_none() && !self.puppet.says() && self.work.is_none() && !self.calm && !self.whole && self.place.frame != Frame::Small;
        self.near = (self.near + if come { dt / 1.2 } else { -dt / 1.1 }).clamp(0., 1.);
        self.face += (self.puppet.on_head([522., 640.], None)[0] - self.face) * (dt * 4.).min(1.);
    }
    fn light(&mut self, dt: f64) {
        let (now, alpha) = &mut self.behind;
        if *alpha <= 0. { *now = self.effect; }
        *alpha = (*alpha + if now.is_some() && *now == self.effect { dt } else { -dt } * 3.).clamp(0., 1.);
        let l = &mut self.lamp;
        if (self.tone.0.name != l.tone.name || self.tone.1 != l.room) && (l.at < 0. || self.clock - l.at >= 1.) { (l.tone, l.room, l.at) = (self.tone.0, self.tone.1, self.clock); }
        let behind = if l.room { l.tone } else { &TONES[0] };
        let k = (dt * 10.).min(1.) as f32;
        let sign = ["good", "bad", "wait"].map(|n| (n == behind.name) as u8 as f32);
        for (from, to) in [(&mut l.line, l.tone.line), (&mut l.screens, behind.screens), (&mut l.edge, behind.edge), (&mut l.sign, sign)] { for (v, to) in from.iter_mut().zip(to) { *v += (to - *v) * k; } }
    }
    pub(crate) fn soon(&self) -> Vec<(String, usize)> {
        if self.want.is_none() && self.form.is_none() && self.puff.is_none() { return vec![]; }
        ["poof"].into_iter().chain(self.want.as_deref()).chain(self.form.as_deref()).map(|n| (self.own(n), self.count(n))).collect()
    }
    fn size(frame: Frame, w: f64, h: f64, lift: f64, k: f64) -> f64 {
        match frame { Frame::Small => w / 640., Frame::Full => (w / 660.).min((h - lift) / 1280.), Frame::Side => (w / 1067.).min((h / 1700.).max((h - 142. * k) / 1080.)), Frame::Stage => (w / 1284.).min(h / 1280.) }
    }
    fn tiny_tall(frame: Frame, w: f64, h: f64, lift: f64, k: f64) -> f64 {
        let full = frame == Frame::Full;
        (w * if full { 1.08 } else { 1. } * 1100. / 900.).min(if frame == Frame::Side { h - 142. * k } else { (h - lift) * if full && h > w { 0.86 } else { 1. } }).max(1.)
    }
    pub(crate) fn scene(&self, w: f64, h: f64) -> Scene {
        let Place { frame, lift, k, .. } = self.place;
        let (lift, k) = ((lift as f64).min(h - 1.), k as f64);
        let full = frame == Frame::Full;
        let mut s = Her::size(frame, w, h, lift, k);
        let (mut x, mut y) = match frame {
            Frame::Small => (w / 2. - 522. * s, h / 2. - 600. * s),
            Frame::Full => (w / 2. - (512. + self.aside) * s, h - lift - 1280. * s),
            Frame::Side => (w / 2. - 512. * s, h - 1280. * s),
            Frame::Stage => ((w - 1284. * s) / 2. + 130. * s, h - 1280. * s),
        };
        if self.near > 0. {
            let e = ease(self.near);
            let full = (s * NEAR).min(w / FACE);
            let z = s + (full - s) * e;
            let (mid, eyes) = (x + self.face * s, y + EYES * s);
            let to = ((h - lift) * HIGH).max(h - lift - (1280. - EYES) * full);
            (x, y, s) = (mid + (w / 2. - mid) * e - self.face * z, eyes + (to - eyes) * e - EYES * z, z);
        }
        let mut cards = vec![];
        let [grows, covers, _] = CLOUD;
        let cloud = self.puff.map_or(0, |p| if p < grows { 1 } else if p < grows + covers { 2 } else { 3 });
        if let Some(form) = self.form.as_ref().filter(|_| cloud != 2) {
            let tall = Her::tiny_tall(frame, w, h, lift, k);
            let (wide, low) = (tall * 900. / 1100., h - lift);
            let (n, _, side) = self.line;
            let left = (w - wide) / 2. + side * wide;
            cards.push((self.own(form), n, [(left - x) / s, (low - tall - y) / s, (left + wide - x) / s, (low - y) / s]));
        }
        if cloud > 0 { cards.push((self.own("poof"), cloud, [-44., -44., 1088., 1336.])); }
        let t = if self.calm { 0. } else { self.clock as f32 };
        let l = &self.lamp;
        Scene {
            scale: s, x, y, cam: self.cam, line: l.line, cards, her: self.form.is_none() && cloud != 2,
            sky: full.then(|| Sky { t, low: lift as f32, screens: l.screens, edge: l.edge, sign: l.sign, bars: self.bars() }),
            behind: self.behind.0.filter(|_| self.behind.1 > 0.004 && frame != Frame::Small).map(|number| Behind {
                number, alpha: self.behind.1 as f32, t, at: [(x + 522. * s) as f32, (y + 600. * s) as f32], unit: (560. * s) as f32, soft: if full { 0. } else { (w * 0.12) as f32 }, low: lift as f32,
            }),
        }
    }
    pub(crate) fn in_her_room(&self) -> bool { self.place.frame == Frame::Full }
    pub(crate) fn finest(&self, w: f64, h: f64) -> u32 {
        let Place { frame, lift, k, .. } = self.place;
        let mut most = Her::size(frame, w, h, (lift as f64).min(h - 1.), k as f64);
        if self.near_wanted || self.near > 0. { most = (most * NEAR).min(w / FACE); }
        (-(most * 1.2).log2()).round().clamp(0., 3.) as u32
    }
    fn bars(&self) -> f32 {
        let t = self.clock - self.lamp.at;
        if self.calm || !self.lamp.room || self.lamp.tone.name != "good" { 1. } else { (1. - 0.7 * ease(t / 0.25) * (1. - ease((t - 0.3) / 0.9))) as f32 }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::WHALE;
    fn her(calm: bool) -> Her {
        let files = |n: &str| std::fs::read(format!("{}/../art/{n}", env!("CARGO_MANIFEST_DIR"))).ok();
        Her::new(&PartsList::read(&files, WHALE).unwrap(), calm, 1)
    }
    fn wait(her: &mut Her, seconds: f32) { for _ in 0..(seconds * 30.) as u32 { her.step(1. / 30.); } }
    #[test]
    fn every_gesture_has_a_mood() { assert!(gestures().all(|g| MOODS.iter().any(|m| m.0 == g))); assert!(MOODS.iter().all(|m| EMOTIONS.iter().any(|e| e.0 == m.1) && (m.2.is_empty() || EFFECTS.iter().any(|e| e.0 == m.2)))); }
    #[test]
    fn tiny_comes_and_goes() {
        for calm in [false, true] {
            let mut h = her(calm);
            h.be_tiny("hello");
            assert_eq!(h.soon(), [("parts/chibi/poof".into(), 3), ("whale/chibi/hello".into(), 4)]);
            wait(&mut h, 1.);
            let s = h.scene(500., 700.);
            assert!(!s.her && s.cards.len() == 1 && s.cards[0].0 == "whale/chibi/hello", "calm {calm}");
            wait(&mut h, 5.);
            assert!(h.scene(500., 700.).her && h.soon().is_empty(), "calm {calm}");
        }
    }
    const ACT: Act = Act { emotion: "neutral", gesture: "none", effect: None, near: false, tiny: Some(&[]), tone: "work", room: false, work: None, say: None };
    #[test]
    fn in_a_call_she_is_tiny_by_chance() {
        let mut h = her(true);
        let (mut tiny, mut last) = (0, None);
        let list = ["you", "snack", "hello", "whale"].map(String::from);
        for n in 0..10_000 {
            let may: &[String] = if n % 2 == 0 { &list } else { &[] };
            let gesture = if n % 2 == 0 { "peek" } else { ["think", "wave", "coffee"][n / 2 % 3] };
            h.act(&Act { gesture, tiny: Some(may), ..ACT });
            let want = h.want.clone();
            h.act(&Act { gesture, tiny: Some(may), tone: "good", ..ACT });
            assert_eq!(h.want, want, "the dice fell again");
            h.step(0.1);
            if want.is_some() {
                assert_ne!(want, last);
                (tiny, last) = (tiny + 1, want);
                (h.before, h.want) = (last.clone(), None);
            }
        }
        assert!((2800..=3200).contains(&tiny), "{tiny} of 10,000");
        for n in 0..1000 {
            h.act(&Act { gesture: ["think", "wave"][n % 2], tiny: None, ..ACT });
            assert_eq!(h.want, None);
        }
    }
    static TRACK: std::sync::LazyLock<String> = std::sync::LazyLock::new(|| "0".repeat(50) + &"2".repeat(100) + &"1".repeat(100));
    #[test]
    fn in_a_call_mouth_room_and_camera_do_as_told() {
        let mut h = her(false);
        let line = |ago: Option<i64>| Some(Line { seq: 1, text: "All is well.", ms: 5000, mouth: Some(&TRACK), from: ago.map(|a| epoch() - a) });
        h.act(&Act { say: line(None), tone: "bad", ..ACT });
        wait(&mut h, 1.);
        assert_eq!(h.puppet.mouth(), "cat", "nothing is heard yet");
        for (ago, mouth) in [(100, "cat"), (1500, "catA"), (4000, "catHalf"), (1500, "catA")] {
            h.act(&Act { say: line(Some(ago)), ..ACT });
            wait(&mut h, 0.3);
            assert_eq!((h.puppet.mouth(), h.puppet.says()), (mouth, true), "{ago} ms into it");
        }
        h.act(&Act { tone: "bad", ..ACT });
        h.step(0.03);
        assert_eq!(h.puppet.mouth(), "catHalf", "cut, and on the way to shut");
        wait(&mut h, 0.2);
        assert_eq!(h.puppet.mouth(), "cat");
        h.act(&Act { say: line(Some(4000)), tone: "bad", ..ACT });
        wait(&mut h, 1.2);
        assert!(!h.lamp.room && h.lamp.tone.name == "bad", "only the laptop");
        h.act(&Act { say: line(Some(5100)), tone: "bad", ..ACT });
        h.step(0.03);
        assert!(!h.puppet.says(), "the same line does not begin again");
        h.act(&Act { gesture: "peek", near: true, tiny: None, room: true, ..ACT });
        wait(&mut h, 2.);
        assert!(h.near > 0.9 && h.lamp.room);
        h.whole(true);
        wait(&mut h, 2.);
        assert_eq!(h.near, 0.);
    }
    #[test]
    fn the_board_follows_her_laptop() {
        let sign = || Some(Sign { kind: "run".into(), text: "cargo test".into(), lines: vec![], seconds: 3., end: None });
        let words = |b: &Board| b.shapes.iter().filter(|s| matches!(s, board::Shape::Text { .. })).count();
        for (frame, width, height, k) in [(Frame::Stage, 412., 300., 1.), (Frame::Stage, 824., 600., 2.), (Frame::Side, 420., 900., 1.), (Frame::Full, 412., 915., 1.), (Frame::Full, 1280., 800., 1.), (Frame::Small, 96., 84., 1.)] {
            let mut h = her(false);
            h.stand(Place { frame, width, height, lift: if frame == Frame::Full { 46. } else { 0. }, k });
            h.act(&Act { gesture: "type", work: Some(("run", true)), tiny: None, ..ACT });
            wait(&mut h, 3.);
            assert_eq!(h.board(0.6), None, "nothing to show");
            h.sign(sign());
            for _ in 0..300 {
                h.step(1. / 30.);
                if h.rise < 1. { continue; }
                let b = h.board(0.6).unwrap();
                let [x, y, w, t] = b.at;
                assert!(x >= 0. && y >= 0. && x + w <= width + 0.5 && y + t <= height + 0.5, "{frame:?} {width} {height}: {:?}", b.at);
                assert_eq!(words(&b), if frame == Frame::Small { 0 } else { 3 });
            }
            if frame != Frame::Small {
                h.act(&Act { gesture: "wave", tiny: None, ..ACT });
                wait(&mut h, 1.);
                assert_eq!(h.board(0.6), None, "no laptop, no board");
                h.act(&Act { gesture: "type", work: Some(("run", true)), tiny: None, ..ACT });
                wait(&mut h, 2.);
                assert!(h.board(0.6).is_some());
                h.be_tiny("hello");
                wait(&mut h, 1.);
                let b = h.board(0.6).unwrap();
                assert_eq!(words(&b) == 0, frame == Frame::Stage || width == 412. && frame == Frame::Full && b.at[2] == b.at[3], "{frame:?} {width}: {:?}", b.at);
            }
            h.sign(None);
            wait(&mut h, 0.3);
            assert_eq!(h.board(0.6), None);
        }
    }
    #[test]
    fn no_row_of_the_board_breaks_anew_while_the_camera_sways() {
        for width in (1200..1300).step_by(7) {
            let mut h = her(false);
            h.stand(Place { frame: Frame::Full, width: width as f32, height: width as f32 / 1.6, lift: 46., k: 1. });
            h.act(&Act { gesture: "type", work: Some(("run", true)), tiny: None, ..ACT });
            h.sign(Some(Sign { kind: "run".into(), text: "cargo test --release --package nr-core && git status".into(), lines: vec![], seconds: 9., end: None }));
            wait(&mut h, 2.);
            let rows = |h: &Her| h.board(0.6).unwrap().shapes.into_iter().filter_map(|s| if let board::Shape::Text { text, .. } = s { Some(text) } else { None }).skip(2).collect::<Vec<_>>();
            let first = rows(&h);
            for _ in 0..200 { h.step(1. / 30.); assert_eq!(rows(&h), first, "{width}"); }
        }
    }
    #[test]
    fn held_in_a_pose_she_stays_there() {
        use crate::poses::REST;
        let mut face = REST;
        (face[K::Yaw], face[K::EyeL], face[K::Lean], face[K::Mouth]) = (-0.5, 0., 0.8, 1.);
        let held = |swing: f64| {
            let mut h = her(false);
            h.hold(&Hold { face, arms: "cheer", hair: swing, tail: swing });
            wait(&mut h, 4.);
            h
        };
        let mut h = held(0.);
        let numbers = |h: &Her| h.puppet.joints().split_off(h.puppet.joints().len() - crate::poses::COUNT);
        for k in [K::Yaw, K::EyeL, K::Lean, K::Mouth] { assert!((numbers(&h)[k as usize] - face[k]).abs() < 0.03, "{k:?}: {}", numbers(&h)[k as usize]); }
        assert!(h.puppet.arms.iter().filter(|a| a.rise.x > 0.95).count() == 2, "both arms of her cheer");
        let at = numbers(&h);
        for _ in 0..600 {
            h.step(1. / 30.);
            assert!(numbers(&h).iter().zip(&at).all(|(a, b)| (a - b).abs() < 0.05), "she does not turn by herself");
        }
        let ends = |swing: f64| {
            let mut h = held(swing);
            let (mut hair, mut tail) = (0., 0.);
            for _ in 0..90 {
                h.step(1. / 30.);
                hair += h.puppet.tip("sideL") + h.puppet.tip("sideR");
                tail += h.puppet.tip("flukeL") + h.puppet.tip("flukeR");
            }
            (hair / 180., tail / 180.)
        };
        let ((left, low), (middle, mid), (right, high)) = (ends(-1.), ends(0.), ends(1.));
        assert!(left + 20. < middle && middle + 20. < right, "hair {left} {middle} {right}");
        assert!(low + 20. < mid && mid + 20. < high, "tail {low} {mid} {high}");
        h.show("none", "work");
        wait(&mut h, 4.);
        assert!(h.puppet.held_pose.is_none() && (numbers(&h)[K::Mouth as usize]).abs() < 0.03 && h.puppet.arms.iter().all(|a| a.rise.x < 0.05));
        h.hold(&Hold { face: crate::poses::Params([f64::NAN; crate::poses::COUNT]), arms: "nobody knows", hair: f64::NAN, tail: 9. });
        wait(&mut h, 2.);
        assert!(h.puppet.joints().iter().all(|v| v.is_finite()));
    }
    #[test]
    fn her_open_mouth_has_the_shape_of_the_vowel() {
        let shown = |mood: &str, track: &str| {
            let mut h = her(false);
            h.act(&Act { emotion: mood, ..ACT });
            wait(&mut h, 2.);
            h.puppet.say_with(Some(("", track.len() as f64 * 20.)), Some(track));
            let mut all: Vec<&str> = vec![];
            for _ in 0..track.len() * 2 { h.step(0.01); if h.puppet.says() && all.last() != Some(&h.puppet.mouth()) { all.push(h.puppet.mouth()); } }
            all
        };
        let track: String = [("0", 20), ("1", 8), ("2", 9), ("1", 8), ("3", 9), ("1", 8), ("4", 9), ("1", 8), ("5", 9), ("1", 8), ("6", 9), ("4", 9), ("1", 8), ("0", 20)].map(|(d, n)| d.repeat(n)).concat();
        for (mood, kind) in [("neutral", "cat"), ("happy", "smile"), ("sad", "frown"), ("thinking", "flat")] {
            let half = format!("{kind}Half");
            let want: Vec<String> = [format!("{kind}A"), format!("{kind}E"), format!("{kind}I"), "mouthO".into(), "mouthU".into()].into_iter().flat_map(|v| [half.clone(), v]).chain([half.clone()]).collect();
            let all = shown(mood, &track);
            let from = all.iter().position(|m| m.ends_with('A')).unwrap() - 1;
            assert_eq!(all[from..from + 11], want, "{mood}");
        }
        for old in ["0001111111222222222211111110000000", "0001111111999999999911111110000000"] { assert_eq!(shown("neutral", old), ["cat", "catHalf", "catA", "catHalf", "cat"], "{old}"); }
    }
    #[test]
    fn strange_names_and_sizes_do_no_harm() {
        let mut h = her(false);
        h.show("nobody knows this", "nor this");
        h.be_tiny("nobody knows this");
        h.say(Some(""));
        h.work(Some("nobody knows this"));
        h.stand(Place { frame: Frame::Full, width: 0., height: 0., lift: 50., k: 1. });
        wait(&mut h, 1.);
        h.step(f32::NAN);
        h.stand(Place { frame: Frame::Side, width: 400., height: 100., lift: 0., k: 1. });
        wait(&mut h, 1.);
        assert!(h.scene(400., 100.).scale.is_finite() && h.puppet.joints().iter().all(|v| v.is_finite()));
    }
}
