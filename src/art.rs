use crate::{Figure, pose::Pose, words::State};
use nr_her::{Frame, Her, Offscreen, PartsList, Place, WHALE};
use std::sync::Arc;
use std::time::{Duration, Instant};

include!(concat!(env!("OUT_DIR"), "/her.rs"));

const EVERY: Duration = Duration::from_micros(33_400);

#[derive(PartialEq)]
pub struct Scene { name: &'static str, count: usize, steps: &'static [(usize, f64)], still: usize }
const IDLE: Scene = Scene { name: "whale", count: 3, steps: &[(3, 2.4), (2, 0.2), (3, 1.6), (1, 0.6)], still: 3 };
const THINK: Scene = Scene { name: "think", count: 2, steps: &[(1, 1.6), (2, 1.6)], still: 2 };
const TYPE: Scene = Scene { name: "type", count: 2, steps: &[(1, 0.15), (2, 0.15), (1, 0.15), (2, 0.15), (1, 0.15), (2, 0.15), (1, 1.2)], still: 1 };
const ASK: Scene = Scene { name: "you", count: 3, steps: &[(1, 0.5), (2, 0.1), (3, 2.4)], still: 3 };
const CHEER: Scene = Scene { name: "tada", count: 2, steps: &[(1, 0.4), (2, 60.)], still: 2 };
const SORRY: Scene = Scene { name: "sulk", count: 2, steps: &[(1, 0.4), (2, 0.4)], still: 1 };

fn premultiply(pixels: &mut [u8]) {
    for p in pixels.chunks_exact_mut(4) {
        let a = p[3] as u32;
        if a < 255 { for c in &mut p[..3] { *c = ((*c as u32 * a + 127) / 255) as u8; } }
    }
}

pub fn shrink(from: &[u8], (w, h): (usize, usize), (to_w, to_h): (usize, usize)) -> Vec<u8> {
    let mut to = vec![0; to_w * to_h * 4];
    for (i, out) in to.chunks_exact_mut(4).enumerate() {
        let (x, y) = (i % to_w, i / to_w);
        let (x0, y0) = (x * w / to_w, y * h / to_h);
        let (x1, y1) = (((x + 1) * w / to_w).max(x0 + 1), ((y + 1) * h / to_h).max(y0 + 1));
        let mut sum = [0u32; 4];
        for row in y0..y1 {
            for p in from[(row * w + x0) * 4..(row * w + x1) * 4].chunks_exact(4) { for (s, v) in sum.iter_mut().zip(p) { *s += *v as u32; } }
        }
        let n = ((x1 - x0) * (y1 - y0)) as u32;
        for (o, s) in out.iter_mut().zip(sum) { *o = ((s + n / 2) / n) as u8; }
    }
    to
}

fn drawing(name: &str) -> Option<Vec<u8>> { FILES.binary_search_by_key(&name, |f| f.0).ok().map(|i| FILES[i].1.to_vec()) }

pub fn sticker(name: &str) -> Result<(Vec<u8>, (usize, usize)), String> {
    let wrong = |why: &dyn std::fmt::Display| format!("{name}: {why}");
    let bytes = drawing(name).ok_or_else(|| wrong(&"not there"))?;
    let mut webp = image_webp::WebPDecoder::new(std::io::Cursor::new(bytes)).map_err(|e| wrong(&e))?;
    let ((w, h), alpha) = (webp.dimensions(), webp.has_alpha());
    let mut raw = vec![0; webp.output_buffer_size().ok_or_else(|| wrong(&"too large"))?];
    webp.read_image(&mut raw).map_err(|e| wrong(&e))?;
    let mut pixels: Vec<u8> = raw.chunks_exact(if alpha { 4 } else { 3 }).flat_map(|p| [p[2], p[1], p[0], *p.get(3).unwrap_or(&255)]).collect();
    premultiply(&mut pixels);
    Ok((pixels, (w as usize, h as usize)))
}

pub enum Art {
    Puppet(Box<(Her, Offscreen)>),
    Chibi { scene: &'static Scene, sheets: Vec<Vec<u8>>, loaded: (&'static str, u32, u32), shown: Option<usize>, began: Instant, calm: bool },
}
impl Art {
    pub fn new(figure: Figure, calm: bool) -> Result<Art, String> {
        Ok(match figure {
            Figure::Puppet => {
                let files: nr_her::Files = Arc::new(drawing);
                let mut her = Her::new(&PartsList::read(&*files, WHALE).map_err(|e| e.to_string())?, calm, std::process::id() as u64);
                her.may_be_tiny(false);
                her.whole(true);
                her.show("none", "work");
                Art::Puppet(Box::new((her, Offscreen::new(files).map_err(|e| e.to_string())?)))
            }
            Figure::Chibi => Art::Chibi { scene: &IDLE, sheets: vec![], loaded: ("", 0, 0), shown: None, began: Instant::now(), calm },
        })
    }
    pub fn size(figure: Figure, size: u32) -> (i32, i32) {
        let (w, h) = match figure { Figure::Puppet => (1284, 1280), Figure::Chibi => (900, 1100) };
        (((size * w + h / 2) / h) as i32, size as i32)
    }
    pub fn show(&mut self, state: State) {
        match self {
            Art::Puppet(p) => {
                let (gesture, tone, work) = match state {
                    State::Idle => ("none", "work", None),
                    State::Think => ("think", "work", None),
                    State::Read => ("type", "work", Some("read")),
                    State::Write => ("type", "work", Some("edit")),
                    State::Run => ("type", "work", Some("run")),
                    State::Wait => ("point", "wait", None),
                    State::Done => ("cheer", "good", None),
                    State::Failed => ("oops", "bad", None),
                };
                match state { State::Done => p.0.pose("happy", gesture, "", false, tone), State::Failed => p.0.pose("embarrassed", gesture, "", false, tone), _ => p.0.show(gesture, tone) }
                p.0.work(work);
            }
            Art::Chibi { scene, began, shown, .. } => {
                *scene = match state { State::Idle => &IDLE, State::Think => &THINK, State::Read | State::Write | State::Run => &TYPE, State::Wait => &ASK, State::Done => &CHEER, State::Failed => &SORRY };
                (*began, *shown) = (Instant::now(), None);
            }
        }
    }
    pub fn speak(&mut self, line: Option<(u64, u64, &str)>) {
        if let Art::Puppet(p) = self {
            let from = std::time::UNIX_EPOCH.elapsed().ok().map(|t| t.as_millis() as i64);
            p.0.speak(line.map(|(seq, ms, mouth)| nr_her::Line { seq, text: "", ms, mouth: Some(mouth), from }));
        }
    }
    pub fn hold(&mut self, pose: &Pose) {
        if let Art::Puppet(p) = self { p.0.hold(&pose.held()); }
    }
    fn now_on(scene: &Scene, began: Instant) -> (usize, Duration) {
        let mut t = began.elapsed().as_secs_f64() % scene.steps.iter().map(|c| c.1).sum::<f64>();
        for &(picture, seconds) in scene.steps { if t < seconds { return (picture, Duration::from_secs_f64(seconds - t)); } t -= seconds; }
        (scene.still, Duration::ZERO)
    }
    pub fn due(&self, since: Duration, awake: bool) -> Option<Duration> {
        match self {
            Art::Puppet(p) => (awake || !p.0.settled()).then(|| EVERY.saturating_sub(since)),
            Art::Chibi { scene, shown, began, calm, .. } => {
                let moves = awake && !calm;
                let (now, left) = Art::now_on(scene, *began);
                let want = if moves { now } else { scene.still };
                if *shown != Some(want) { Some(Duration::ZERO) } else { moves.then_some(left) }
            }
        }
    }
    pub fn draw(&mut self, (w, h): (u32, u32), scale: u32, since: Duration, awake: bool) -> Result<Vec<u8>, String> {
        match self {
            Art::Puppet(p) => {
                let (her, paper) = &mut **p;
                her.stand(Place { frame: Frame::Stage, width: w as f32, height: h as f32, lift: 0., k: scale as f32 });
                her.step(since.as_secs_f32());
                let mut pixels = paper.picture(her, w, h).to_vec();
                if pixels.len() != w as usize * h as usize * 4 { return Err("the graphics device was lost".into()); }
                premultiply(&mut pixels);
                Ok(pixels)
            }
            Art::Chibi { scene, sheets, loaded, shown, began, calm } => {
                if *loaded != (scene.name, w, h) {
                    sheets.clear();
                    for n in 1..=scene.count {
                        let (pixels, from) = sticker(&format!("whale/chibi/{}-{n}.webp", scene.name))?;
                        sheets.push(shrink(&pixels, from, (w as usize, h as usize)));
                    }
                    *loaded = (scene.name, w, h);
                }
                let picture = if awake && !*calm { Art::now_on(scene, *began).0 } else { scene.still };
                *shown = Some(picture);
                Ok(sheets[picture - 1].clone())
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_clear_pixel_lends_no_colour_to_the_rim() {
        let mut pixels = vec![255, 255, 255, 0, 10, 20, 200, 255, 0, 255, 0, 0, 10, 20, 200, 255];
        premultiply(&mut pixels);
        assert_eq!(shrink(&pixels, (2, 2), (1, 1)), [5, 10, 100, 128], "half as red, half as solid, nothing of the others");
        let mut half = vec![200, 100, 50, 128];
        premultiply(&mut half);
        assert_eq!(half, [100, 50, 25, 128]);
    }

    #[test]
    fn every_scene_of_her_small_self_is_there() {
        for scene in [IDLE, THINK, TYPE, ASK, CHEER, SORRY] {
            for n in 1..=scene.count { assert_eq!(sticker(&format!("whale/chibi/{}-{n}.webp", scene.name)).unwrap().1, (900, 1100), "{} {n}", scene.name); }
            assert!(scene.steps.iter().all(|s| (1..=scene.count).contains(&s.0)) && (1..=scene.count).contains(&scene.still), "{}", scene.name);
        }
    }
}
