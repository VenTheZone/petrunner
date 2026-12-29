use nr_her::{PartsList, WHALE, poses, puppet::{Dice, Puppet}};

const STEP: usize = 211;

#[test]
fn every_gesture_moves_as_it_did() {
    let theirs: Vec<f32> = include_bytes!("numbers.bin").chunks_exact(4).map(|b| f32::from_le_bytes(b.try_into().unwrap())).collect();
    let list = PartsList::read(&|n: &str| std::fs::read(format!("{}/../art/{n}", env!("CARGO_MANIFEST_DIR"))).ok(), WHALE).unwrap();
    let mut gestures: Vec<_> = poses::GESTURES.iter().map(|g| g.name).collect();
    gestures.sort_by_key(|g| *g == "snack");
    let mut at = 0;
    let mut check = |ours: f64, what: &dyn Fn() -> String| {
        if at % STEP == 0 {
            let theirs = theirs[at / STEP];
            assert!((ours as f32 - theirs).abs() < 0.05, "{}: {ours} here, {theirs} there", what());
        }
        at += 1;
    };
    for (i, gesture) in gestures.iter().enumerate() {
        let mut her = Puppet::new(if i % 7 == 6 { 0.25 } else { 1. }, WHALE, Dice::new(7 + i as u64));
        if i % 3 == 0 { (her.half, her.off) = (380., 20.); }
        let points: Vec<Vec<_>> = her.parts.iter().map(|p| list.parts.get(&p.n).map_or(vec![], |t| t.grid(p).0.into_iter().step_by(7).map(|[x, y]| (x, y, her.bind(p, x, y))).collect())).collect();
        for frame in 0..360 {
            if frame % 90 == 0 {
                her.apply(poses::mood(poses::EMOTIONS[(i + frame / 90) % poses::EMOTIONS.len()].0, if frame < 300 { gesture } else { "none" }));
                if i % 4 == 1 && frame == 90 { her.say(Some(("Well. That is done! What next?", 2600.))); }
                if i % 4 == 3 { her.say_with((frame < 270).then_some(("Well. That is done! What next?", 5200.)), Some(&"0122201x90000111144444441555555516666663333".repeat(4))); }
            }
            if i % 5 == 2 { her.around = [(frame as f64 / 20.).sin() * 0.8, (frame as f64 / 30.).cos() * 0.5]; }
            her.step(1. / 30.);
            if ![9, 20, 47, 75, 100, 150, 200, 260, 300, 330, 359].contains(&frame) { continue; }
            for (k, v) in her.joints().into_iter().enumerate() { check(v, &|| format!("{gesture} picture {frame} joint {k}")); }
            for (n, p) in her.parts.iter().enumerate() {
                let seen = her.visible(p);
                check(seen as u8 as f64, &|| format!("{gesture} picture {frame} shows {}", p.n));
                if !seen { continue; }
                check(her.alpha(p), &|| format!("{gesture} picture {frame} alpha of {}", p.n));
                for (x, y, bound) in &points[n] { for (k, v) in her.place(n, *x, *y, bound).into_iter().enumerate() { check(v as f64, &|| format!("{gesture} picture {frame} {} at {x} {y}, number {k}", p.n)); } }
            }
        }
    }
    assert_eq!(at.div_ceil(STEP), theirs.len());
}
