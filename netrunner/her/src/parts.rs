use crate::poses::{Meal, Name};
use std::f64::consts::PI;

pub type P = [f64; 2];

#[derive(Clone, Copy)]
pub struct Outfit { pub folder: &'static str, pub locks: &'static [Lock], pub parts: fn(Layer) -> Vec<Part> }
impl PartialEq for Outfit { fn eq(&self, other: &Outfit) -> bool { self.folder == other.folder } }
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Layer {
    Behind,
    Fins,
    Under,
    Over,
    Band,
    Bow,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Side { L, R }
use Side::*;

#[derive(Clone, Copy)]
pub struct Lock { pub name: Name, pub j: &'static [P], pub k: f64, pub c: f64, pub soft: f64, pub amp: f64, pub pull: f64, pub hang: f64, pub w: f64, pub seed: f64 }
const PLAIN: Lock = Lock { name: "", j: &[], k: 0., c: 0., soft: 8., amp: 0.03, pull: 1., hang: 0., w: 0., seed: f64::NAN };
const LOCK: Lock = Lock { k: 90., c: 2.6, soft: 5., amp: 0.06, pull: 1.8, hang: 1., ..PLAIN };
const BACK: Lock = Lock { k: 70., c: 2.4, soft: 4.5, amp: 0.05, pull: 2., hang: 1., ..PLAIN };
const TUFT: Lock = Lock { k: 170., c: 4., soft: 5., amp: 0.045, pull: 1.6, ..PLAIN };
const AHOGE: Lock = Lock { name: "ahoge", k: 190., c: 2.4, soft: 4., amp: 0.05, pull: 2., ..PLAIN };
const FLUKE: Lock = Lock { k: 30., c: 2.6, soft: 6., amp: 0.02, pull: 1.5, seed: 0., ..PLAIN };
const BACKS: [Lock; 3] = [
    Lock { name: "backC", amp: 0.015, pull: 1.1, j: &[[522., 560.], [522., 740.], [522., 920.], [522., 1100.], [522., 1290.]], ..BACK },
    Lock { name: "backL", j: &[[262., 560.], [246., 720.], [200., 870.], [146., 1020.], [108., 1150.], [104., 1290.]], ..BACK },
    Lock { name: "backR", j: &[[800., 560.], [812., 720.], [844., 870.], [890., 1020.], [925., 1150.], [920., 1290.]], ..BACK },
];
const WHALE_HAIR: &[Lock] = &[
    Lock { name: "sideL", j: &[[312., 654.], [302., 735.], [322., 817.], [346., 892.], [338., 987.]], ..LOCK },
    Lock { name: "sideR", j: &[[733., 654.], [743., 735.], [723., 817.], [699., 892.], [707., 987.]], ..LOCK },
    BACKS[0], BACKS[1], BACKS[2],
    Lock { j: &[[612., 262.], [590., 130.], [500., 76.], [434., 180.]], ..AHOGE },
    Lock { name: "tuftL", w: 34., j: &[[280., 420.], [262., 600.], [324., 800.]], ..TUFT },
    Lock { name: "tuftL2", w: 26., j: &[[320., 420.], [306., 570.], [336., 700.]], ..TUFT },
    Lock { name: "streak", w: 30., j: &[[372., 400.], [342., 510.], [350., 588.]], ..TUFT },
    Lock { name: "bangL", w: 30., j: &[[430., 400.], [414., 490.], [420., 566.]], ..TUFT },
    Lock { name: "bangC", w: 56., j: &[[524., 390.], [530., 510.], [518., 640.]], ..TUFT },
    Lock { name: "bangR", w: 60., j: &[[650., 400.], [676., 500.], [668., 575.]], ..TUFT },
    Lock { name: "tuftR2", w: 26., j: &[[730., 420.], [744., 570.], [712., 700.]], ..TUFT },
    Lock { name: "tuftR", w: 34., j: &[[768., 420.], [784., 600.], [724., 800.]], ..TUFT },
    Lock { name: "finL", c: 3., amp: 0.07, seed: 1., j: &[[270., 520.], [205., 556.], [100., 622.]], ..TUFT },
    Lock { name: "finR", c: 3., amp: 0.07, seed: 3., j: &[[775., 520.], [840., 556.], [945., 622.]], ..TUFT },
    Lock { name: "flukeL", j: &[[522., 1240.], [518., 860.], NOTCH, [313., 403.], [154., 332.], [48., 237.], [5., 55.]], ..FLUKE },
    Lock { name: "flukeR", j: &[[522., 1240.], [518., 860.], NOTCH, [701., 447.], [872., 413.], [995., 345.], [1079., 177.]], ..FLUKE },
];
pub const NOTCH: P = [505., 516.];
pub const WHALE: Outfit = Outfit { folder: "whale", locks: WHALE_HAIR, parts: whale };
fn whale(layer: Layer) -> Vec<Part> {
    match layer {
        Layer::Behind => vec![Part { on: On::Body, dx: -128., chains: &["flukeL", "flukeR"], ..part("tail") }],
        Layer::Fins => vec![Part { chains: &["finL"], ..grouped("finL", Group::Fin, 0.1) }, Part { chains: &["finR"], ..grouped("finR", Group::Fin, 0.1) }],
        Layer::Under => vec![],
        Layer::Over => vec![Part { on: On::Body, ..part("jacket") }],
        Layer::Band => vec![grouped("band", Group::Hair, 0.4)],
        Layer::Bow => vec![Part { pin: Some([806., 478.]), ..grouped("ribbon", Group::Bow, 0.5) }],
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Anim { No, Cheer, Type, Pop, Wag, Pump, Spread, Lift, Shake, Flick, Tick, Creep, Nudge, Scratch, Poke, Muse }
#[derive(Clone, Copy)]
pub struct ArmPlan {
    pub name: Name, pub side: Side, pub anim: Anim, pub j: [P; 4], pub swing: Option<f64>, pub fold: Option<f64>, pub head: bool, pub mouth: Option<P>,
    pub meal: Option<Meal>, pub grip: P, pub held: P, pub axis: P, pub tilts: bool, pub with: Option<Name>, pub reach: bool,
    pub leads: Option<[P; 4]>, pub cuff: P, pub elbow: Option<f64>, pub turned: f64,
}
use Anim::*;
fn arm(name: Name, side: Side, anim: Anim, j: [P; 4]) -> ArmPlan {
    ArmPlan { name, side, anim, j, swing: None, fold: None, head: false, mouth: None, meal: None, grip: [0., 0.], held: [0., 0.], axis: [0., -1.], tilts: false, with: None, reach: false, leads: None, cuff: [0., 0.], elbow: None, turned: 0. }
}
fn front(name: Name, side: Side, [x, y]: P, lean: f64, anim: Anim) -> ArmPlan {
    let (a, out) = (lean * PI / 180., if side == L { -1. } else { 1. });
    let down = |d: f64| [x + out * a.sin() * d, y + a.cos() * d];
    arm(name, side, anim, [down(440.), down(250.), [x, y], down(-170.)])
}
pub const FLIP: f64 = 1045.;
fn over([x, y]: P) -> P { [FLIP - x, y] }
const BENT: [P; 3] = [[305., 1000.], [150., 1079.], [263., 817.]];
fn folded(a: ArmPlan, cuff: P, turned: f64) -> ArmPlan {
    let [s, e, w] = if a.side == L { BENT } else { BENT.map(over) };
    ArmPlan { reach: true, swing: Some(if a.side == L { -0.64 } else { 0.64 }), leads: Some(a.j), j: [s, e, w, a.j[3]], cuff, turned: turned * PI / 180., ..a }
}
pub fn arms() -> Vec<ArmPlan> {
    let raised = |a: ArmPlan, swing| ArmPlan { swing: Some(swing), ..a };
    let stuck = |a: ArmPlan| ArmPlan { head: true, ..a };
    let covers = |a: ArmPlan, mouth| ArmPlan { head: true, mouth: Some(mouth), ..a };
    let corn = |name, meal, grip, held| ArmPlan { meal: Some(meal), grip, held, tilts: true, ..front(name, L, [250., 880.], 14., No) };
    let bun = corn("armBunL", Meal::Burger, [438., 804.], [522., 948.]);
    let sticks = [470.5, 871.];
    let a = 8. * PI / 180.;
    vec![
        ArmPlan { reach: true, ..raised(arm("armDish", R, No, [[740., 1000.], [885., 1097.], [752., 1120.], [650., 1053.]]), 0.64) },
        ArmPlan { reach: true, meal: Some(Meal::Eat), grip: sticks, ..raised(arm("armChop", L, No, [BENT[0], BENT[1], BENT[2], sticks]), -0.64) },
        raised(arm("armCheerR", R, Cheer, [[740., 1000.], [877., 1105.], [829., 792.], [826., 610.]]), 0.73),
        raised(arm("armCheerL", L, Cheer, [[305., 1000.], [168., 1105.], [216., 792.], [219., 610.]]), -0.73),
        arm("armTypeL", L, Type, [[142., 1660.], [208., 1480.], [395., 1157.], [525., 1140.]]),
        arm("armTypeR", R, Type, [[1003., 1655.], [937., 1475.], [750., 1152.], [620., 1135.]]),
        front("armThumb", L, [286., 1010.], 12., Pop),
        front("armPoint", L, [262., 1020.], 8., Wag),
        folded(front("armPointR", R, [783., 980.], 8., Wag), [783., 946.], 0.),
        front("armFist", R, [775., 1010.], 14., Pump),
        front("armOpenR", R, [767., 1010.], -12., Spread),
        front("armTadaL", L, [306., 1030.], -20., Spread),
        front("armTadaR", R, [739., 1030.], -20., Spread),
        front("armShrugL", L, [322., 1112.], -34., Lift),
        front("armShrugR", R, [723., 1112.], -34., Lift),
        front("armEekL", L, [330., 1080.], 14., Shake),
        front("armEekR", R, [715., 1030.], 14., Shake),
        folded(stuck(front("armHair", L, [230., 936.], 8., Flick)), [230., 902.], 0.),
        front("armThumbR", R, [759., 1010.], 12., Pop),
        front("armVeeL", L, [270., 1010.], 6., Tick),
        front("armVeeR", R, [775., 1010.], 6., Tick),
        folded(front("armSnackR", R, [695., 1120.], 24., Pump), [690., 1086.], -8.),
        front("armGutsL", L, [350., 1120.], 24., Pump),
        front("armGutsR", R, [695., 1120.], 24., Pump),
        front("armCreepL", L, [276., 1190.], 10., Creep),
        front("armCreepR", R, [769., 1190.], 10., Creep),
        front("armSide", L, [362., 1060.], -14., Nudge),
        front("armTip", R, [790., 1020.], 12., Wag),
        front("armYou", R, [722., 1060.], 20., Pop),
        front("armBig", L, [278., 1125.], 24., Pop),
        front("armOkay", L, [286., 1080.], 24., Pop),
        folded(stuck(front("armPhone", L, [255., 980.], 10., No)), [281., 946.], 0.),
        folded(ArmPlan { axis: [a.sin(), -a.cos()], tilts: false, ..corn("armCorn", Meal::Snack, [317.5, 796.6], [262., 700.]) }, [254., 852.], 8.),
        folded(bun, [254., 852.], 8.),
        folded(ArmPlan { name: "armBunR", side: R, j: bun.j.map(over), with: Some("armBunL"), grip: over(bun.grip), ..bun }, [791., 852.], -8.),
        folded(corn("armCup", Meal::Coffee, [410., 728.], [500., 900.]), [250., 846.], 0.),
        ArmPlan { swing: Some(-2.32), fold: Some(-1.62), ..arm("armOops", L, Scratch, [[322., 1000.], [182., 792.], [327., 587.], [383., 509.]]) },
        stuck(front("armTease", L, [434., 1020.], 8., Poke)),
        covers(front("armGiggle", L, [470., 940.], 22., Shake), [522., 716.]),
        stuck(raised(arm("armBrow", L, No, [[305., 1000.], [162., 1045.], [250., 648.], [290., 478.]]), -0.73)),
        stuck(arm("armThink", L, Muse, [[264., 1470.], [330., 1290.], [505., 980.], [505., 800.]])),
        folded(ArmPlan { elbow: Some(1.), ..covers(arm("armFacepalm", L, No, [[250., 1470.], [300., 1220.], [403., 835.], [420., 630.]]), [470., 690.]) }, [420., 716.], 0.),
    ]
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum On { Head, Body, Neck, Laptop }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Group { Face, Hair, Back, Side, Fin, Bow, Neck }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Eye { White, Iris, Star, Shine, Low, Lash, Crease, Shut, Happy, Bar, Tight }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Half { Top, Low }
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Piece { Hand, Sleeve }

#[derive(Clone, Debug)]
pub struct Part {
    pub n: String, pub on: On, pub dx: f64, pub flip: bool, pub g: Option<Group>, pub z: f64, pub dome: f64, pub chains: &'static [Name], pub long: bool, pub pin: Option<P>,
    pub rest: Option<Side>, pub skin: bool, pub cheek: bool, pub side: Option<Side>, pub eye: Option<Eye>, pub mouth: bool, pub line: bool, pub brow: bool, pub specs: bool,
    pub sym: Option<P>, pub of: Name, pub wide: f64, pub step: Option<f64>,
    pub arm: Option<usize>, pub half: Option<Half>, pub casts: bool, pub piece: Option<Piece>, pub bite: Option<bool>, pub left: Option<i32>, pub eats: usize, pub turns: bool, pub grips: bool, pub wisp: Option<f64>,
}
pub fn part(n: impl Into<String>) -> Part {
    Part {
        n: n.into(), on: On::Head, dx: 0., flip: false, g: None, z: 0., dome: 1., chains: &[], long: false, pin: None, rest: None, skin: false, cheek: false, side: None, eye: None, mouth: false, line: false, brow: false,
        specs: false, sym: None, of: "", wide: 72., step: None, arm: None, half: None, casts: false, piece: None, bite: None, left: None, eats: 0, turns: false, grips: false, wisp: None,
    }
}
pub fn grouped(n: &str, g: Group, z: f64) -> Part { Part { g: Some(g), z, ..part(n) } }
const MOUTHS: [Name; 39] = ["cat", "smile", "flat", "frown", "catopen", "laugh", "big", "small", "meh", "round", "wavy", "caret", "yawn", "drool", "shout", "smirk", "tri", "wail", "groan", "lecture", "teeth", "catHalf", "smileHalf", "frownHalf", "flatHalf", "catA", "catE", "catI", "smileA", "smileE", "smileI", "frownA", "frownE", "frownI", "flatA", "flatE", "flatI", "mouthO", "mouthU"];
const SIGNS: [(Name, P, f64); 11] = [("question", [250., 180.], 72.), ("exclaim", [845., 190.], 72.), ("spark", [522., 250.], 72.), ("zzz", [210., 190.], 140.), ("anger", [278., 372.], 72.), ("sweat", [262., 410.], 72.),
    ("tear", [532., 690.], 72.), ("drops", [500., 260.], 72.), ("steam", [742., 170.], 112.), ("burst", [150., 640.], 96.), ("squiggle", [168., 620.], 110.)];

fn sleeve(n: &str) -> &'static str { if n == "armDish" { "armDish" } else { "armChop" } }
fn flipped(a: &ArmPlan) -> bool { a.leads.is_some() && a.side == R }
pub fn parts(arms: &[ArmPlan], outfit: Outfit) -> Vec<Part> {
    let id = |n: &str| arms.iter().position(|a| a.name == n).expect("an arm of ARMS");
    let of = |n: &str| Part { arm: Some(id(n)), dx: -128., ..part(n) };
    let both = [(L, "L"), (R, "R")];
    let half = |a: &ArmPlan, half| Part { half: Some(half), n: if half == Half::Low { format!("{}Upper", a.name) } else { a.name.into() }, ..of(a.name) };
    let raised = || arms.iter().filter(|a| a.swing.is_some() && a.fold.is_none());

    let mut list = (outfit.parts)(Layer::Behind);
    list.extend([
        Part { dome: 0.3, chains: &["backC"], long: true, ..grouped("backC", Group::Back, -1.) },
        Part { dome: 0.5, chains: &["backL"], long: true, ..grouped("backL", Group::Back, -0.8) },
        Part { dome: 0.5, chains: &["backR"], long: true, ..grouped("backR", Group::Back, -0.8) },
    ]);
    list.extend((outfit.parts)(Layer::Fins));
    list.extend([Part { on: On::Neck, ..grouped("neck", Group::Neck, -0.4) }, Part { on: On::Body, ..part("body") }]);
    for a in arms.iter().filter(|a| a.fold.is_some()) { list.extend([half(a, Half::Top), half(a, Half::Low)]); }
    list.extend((outfit.parts)(Layer::Under));
    for (side, s) in both { list.push(Part { on: On::Body, rest: Some(side), dx: -128., ..part(format!("rest{s}")) }); }
    list.extend(raised().map(|a| if a.reach { Part { n: format!("{}Upper", sleeve(a.name)), flip: flipped(a), ..half(a, Half::Low) } } else { half(a, Half::Low) }));
    list.extend((outfit.parts)(Layer::Over));
    list.extend([
        Part { chains: &["sideL"], long: true, ..grouped("sideL", Group::Side, -0.15) },
        Part { chains: &["sideR"], long: true, ..grouped("sideR", Group::Side, -0.15) },
        Part { pin: Some([506., 246.]), chains: &["ahoge"], ..grouped("ahoge", Group::Hair, 0.45) },
    ]);
    list.extend((outfit.parts)(Layer::Band));
    list.push(part("head"));
    list.extend(["blushL", "blushR", "strokes", "shade", "lines", "mole", "stream"].map(|n| Part { skin: true, side: (n == "mole").then_some(R), cheek: n == "strokes" || n.starts_with("blush"), ..part(n) }));
    list.push(Part { z: 0.3, ..part("nose") });
    list.extend(MOUTHS.map(|n| Part { mouth: true, line: ["cat", "smile", "flat", "frown", "meh", "wavy", "caret", "smirk"].contains(&n), z: 0.08, ..part(n) }));
    list.push(Part { skin: true, ..part("crumbs") });
    for (side, s) in both {
        let eyes = [("white", Eye::White), ("iris", Eye::Iris), ("star", Eye::Star), ("shine", Eye::Shine), ("low", Eye::Low), ("lash", Eye::Lash), ("crease", Eye::Crease), ("shut", Eye::Shut), ("happy", Eye::Happy), ("bar", Eye::Bar), ("tight", Eye::Tight)];
        list.extend(eyes.map(|(n, eye)| Part { eye: Some(eye), side: Some(side), z: 0.08, ..part(format!("{n}{s}")) }));
    }
    list.extend(["glint", "glasses"].map(|n| Part { specs: true, z: 0.3, ..part(n) }));
    list.push(Part { chains: &["tuftL", "tuftL2", "streak", "bangL", "bangC", "bangR", "tuftR2", "tuftR"], ..grouped("front", Group::Hair, 0.45) });
    for (side, s) in both { list.push(Part { brow: true, side: Some(side), z: 0.12, ..part(format!("brow{s}")) }); }
    list.extend((outfit.parts)(Layer::Bow));
    list.extend(SIGNS.map(|(n, at, wide)| Part { sym: Some(at), of: n, wide, ..if n == "tear" { grouped(n, Group::Face, 0.08) } else { grouped(n, Group::Hair, 0.5) } }));
    for (i, at) in [[716., 236.], [772., 168.], [868., 78.]].into_iter().enumerate() { list.push(Part { sym: Some(at), of: "bubbles", step: Some(i as f64), ..grouped(&format!("bubble{}", i + 1), Group::Hair, 0.5) }); }
    for (at, n) in [([168., 400.], "swirlL"), ([856., 214.], "swirlR")] { list.push(Part { sym: Some(at), of: "swirl", ..grouped(n, Group::Hair, 0.5) }); }
    list.push(Part { on: On::Laptop, ..part("laptopDeck") });
    list.extend(raised().filter(|a| !a.reach).map(|a| Part { casts: true, ..half(a, Half::Top) }));

    let holds = |a: &str, n: String, piece| Part { n, piece: Some(piece), ..of(a) };
    let food = |a: &'static str, n: &'static str| (1..=4).rev().map(move |left| Part { left: Some(left), eats: id(a), turns: true, ..holds(a, format!("{n}{left}"), Piece::Hand) });
    for a in arms.iter().filter(|a| a.swing.is_none() || a.reach) {
        let n = a.name;
        if n == "armTease" { list.push(Part { n: "armPoint".into(), dx: 44., ..of(n) }); continue; }
        if !a.reach {
            list.push(of(n));
            continue;
        }
        let cuff = |name: String| Part { flip: flipped(a), ..holds(n, name, Piece::Sleeve) };
        list.push(cuff(format!("{}Rim", sleeve(n))));
        match n {
            "armChop" => list.push(Part { bite: Some(true), ..holds(n, "armBite".into(), Piece::Hand) }),
            "armCorn" => { list.push(Part { grips: true, ..holds(n, "armCornBack".into(), Piece::Hand) }); list.extend(food(n, "armCorn")); }
            "armBunL" => list.extend(food(n, "armBun")),
            _ => {}
        }
        let hand = if n == "armBunL" || n == "armBunR" { "armCornHand".into() } else { format!("{n}Hand") };
        list.push(Part { bite: (n == "armChop").then_some(true), flip: n == "armBunR", ..holds(n, hand, Piece::Hand) });
        if n == "armChop" { list.push(Part { bite: Some(false), ..holds(n, "armChopOpen".into(), Piece::Hand) }); }
        if n == "armDish" { list.extend((1..=4).rev().map(|left| Part { left: Some(left), eats: id("armChop"), ..holds(n, format!("armEgg{left}"), Piece::Hand) })); }
        list.push(cuff(sleeve(n).into()));
        if n == "armCup" {
            list.push(Part { left: Some(0), eats: id(n), ..holds(n, "armCupDry".into(), Piece::Hand) });
            list.extend([0., 1., 2.].map(|wisp| Part { wisp: Some(wisp), ..holds(n, "armSteam".into(), Piece::Hand) }));
        }
    }
    list.push(Part { on: On::Laptop, ..part("laptop") });
    list
}
