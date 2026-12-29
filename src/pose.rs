use nr_her::poses::{K, REST};
use serde::{Deserialize, Serialize};
use std::fs::{self, File};
use std::io::{ErrorKind, Read};
use std::path::PathBuf;

pub struct Handle { pub key: &'static str, pub label: &'static str, pub ends: (&'static str, &'static str), pub min: i32, pub max: i32, pub rest: i32 }
const fn handle(key: &'static str, label: &'static str, low: &'static str, high: &'static str, min: i32, max: i32, rest: i32) -> Handle { Handle { key, label, ends: (low, high), min, max, rest } }

pub const HANDLES: [Handle; 15] = [
    handle("turn", "Head turn", "left", "right", -100, 100, 0),
    handle("nod", "Head nod", "up", "down", -100, 100, 0),
    handle("tilt", "Head tilt", "left", "right", -100, 100, 0),
    handle("gaze_x", "Eyes across", "left", "right", -100, 100, 0),
    handle("gaze_y", "Eyes up and down", "up", "down", -100, 100, 0),
    handle("eye_l", "Eyelid, left side", "shut", "wide", 0, 115, 62),
    handle("eye_r", "Eyelid, right side", "shut", "wide", 0, 115, 62),
    handle("brow", "Brows", "low", "high", -100, 100, 0),
    handle("brow_slant", "Brow slant", "cross", "worried", -100, 100, 0),
    handle("mouth", "Mouth open", "shut", "open", 0, 100, 0),
    handle("smile", "Mouth shape", "frown", "smile", -100, 100, 40),
    handle("width", "Mouth width", "narrow", "wide", 50, 100, 100),
    handle("lean", "Body lean", "left", "right", -100, 100, 0),
    handle("hair", "Hair swing", "left", "right", -100, 100, 0),
    handle("tail", "Tail swing", "left", "right", -100, 100, 0),
];
pub const ARMS: [(&str, &str); 31] = [("none", "Down"), ("wave", "Waving"), ("thumbs_up", "Thumb up"), ("thumbs_two", "Two thumbs up"), ("peace", "Two peace signs"), ("cheer", "Cheering"), ("tada", "Ta-da"), ("shrug", "Shrug"), ("think", "Hand at chin"), ("point", "Finger wag"), ("fist", "Fist"), ("guts", "Fists up"), ("big", "Big thumbs up"), ("okay", "Okay"), ("you", "Pointing at you"), ("side", "Pointing aside"), ("tip", "Finger up"), ("hair", "Hand in hair"), ("oops", "Scratching head"), ("facepalm", "Facepalm"), ("brow", "Hand at forehead"), ("giggle", "Hand at mouth"), ("tease", "Poking cheek"), ("eek", "Eek"), ("creep", "Paws"), ("phone", "Phone call"), ("type", "Typing"), ("eat", "Chopsticks"), ("snack", "Cornet"), ("burger", "Burger"), ("coffee", "Coffee")];

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Pose { pub turn: i32, pub nod: i32, pub tilt: i32, pub gaze_x: i32, pub gaze_y: i32, pub eye_l: i32, pub eye_r: i32, pub brow: i32, pub brow_slant: i32, pub mouth: i32, pub smile: i32, pub width: i32, pub lean: i32, pub hair: i32, pub tail: i32, pub cat: bool, pub arms: String }
pub const MOST: usize = 100;
pub const NAME: usize = 40;
const FILE: u64 = 256 * 1024;

impl Default for Pose {
    fn default() -> Pose {
        let mut pose = Pose { turn: 0, nod: 0, tilt: 0, gaze_x: 0, gaze_y: 0, eye_l: 0, eye_r: 0, brow: 0, brow_slant: 0, mouth: 0, smile: 0, width: 0, lean: 0, hair: 0, tail: 0, cat: true, arms: "none".into() };
        for (number, handle) in pose.numbers().into_iter().zip(&HANDLES) { *number = handle.rest; }
        pose
    }
}
impl Pose {
    pub fn numbers(&mut self) -> [&mut i32; 15] {
        [&mut self.turn, &mut self.nod, &mut self.tilt, &mut self.gaze_x, &mut self.gaze_y, &mut self.eye_l, &mut self.eye_r, &mut self.brow, &mut self.brow_slant, &mut self.mouth, &mut self.smile, &mut self.width, &mut self.lean, &mut self.hair, &mut self.tail]
    }
    pub fn number(&self, n: usize) -> i32 { *self.clone().numbers()[n] }
    pub fn check(&self) -> Result<(), String> {
        for (n, h) in HANDLES.iter().enumerate() { if !(h.min..=h.max).contains(&self.number(n)) { return Err(format!("{}: from {} to {}", h.key, h.min, h.max)); } }
        if ARMS.iter().any(|a| a.0 == self.arms) { Ok(()) } else { Err("there are no such arms".into()) }
    }
    pub fn held(&self) -> nr_her::Hold<'_> {
        let part = |n: i32| n as f64 / 100.;
        let mut face = REST;
        (face[K::Yaw], face[K::Pitch], face[K::Roll], face[K::Lean]) = (part(self.turn), part(self.nod), part(self.tilt) * 1.2, part(self.lean) * 1.5);
        (face[K::Gx], face[K::Gy], face[K::EyeL], face[K::EyeR]) = (part(self.gaze_x), part(self.gaze_y), part(self.eye_l), part(self.eye_r));
        (face[K::Brow], face[K::BrowA]) = (part(self.brow) * 1.2, part(self.brow_slant) * 1.2);
        (face[K::Mouth], face[K::MouthC], face[K::MouthW], face[K::Cat]) = (part(self.mouth), part(self.smile), part(self.width), self.cat as u8 as f64);
        nr_her::Hold { face, arms: &self.arms, hair: part(self.hair), tail: part(self.tail) }
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Saved { pub name: String, pub pose: Pose }
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct All { poses: Vec<Saved> }

pub struct Poses { path: Option<PathBuf>, list: Vec<Saved>, unread: Unread }
enum Unread { No, Damaged, Closed }

impl Poses {
    pub fn load(path: Option<PathBuf>) -> (Poses, Option<String>) {
        let mut poses = Poses { path, list: vec![], unread: Unread::No };
        let Some(path) = &poses.path else { return (poses, None) };
        let name = path.display();
        let mut all = vec![];
        let warning = match File::open(path).and_then(|f| f.take(FILE + 1).read_to_end(&mut all)) {
            Err(e) if e.kind() == ErrorKind::NotFound => None,
            Err(e) => { poses.unread = Unread::Closed; Some(format!("The saved poses cannot be read ({}): {name}. Nothing is written there.", e.kind())) }
            Ok(_) => match understood(&all) {
                Some(list) => { poses.list = list; None }
                None => { poses.unread = Unread::Damaged; Some(format!("The saved poses are damaged: {name}. The file is kept, and the list starts empty.")) }
            }
        };
        (poses, warning)
    }
    pub fn list(&self) -> &[Saved] { &self.list }
    pub fn save(&mut self, name: &str, pose: &Pose) -> Result<Option<String>, String> {
        pose.check()?;
        let name = self.free(name)?;
        if self.list.len() >= MOST { return Err(format!("There are {MOST} saved poses. Delete one first.")); }
        let mut list = self.list.clone();
        list.push(Saved { name, pose: pose.clone() });
        self.write(list)
    }
    pub fn rename(&mut self, from: &str, to: &str) -> Result<Option<String>, String> {
        let at = self.at(from)?;
        if to.trim() == from { return Ok(None); }
        let mut list = self.list.clone();
        list[at].name = self.free(to)?;
        self.write(list)
    }
    pub fn delete(&mut self, name: &str) -> Result<Option<String>, String> {
        let at = self.at(name)?;
        let mut list = self.list.clone();
        list.remove(at);
        self.write(list)
    }
    fn at(&self, name: &str) -> Result<usize, String> { self.list.iter().position(|s| s.name == name).ok_or_else(|| "That pose is not there any more.".into()) }
    fn free(&self, name: &str) -> Result<String, String> {
        let name = named(name).ok_or_else(|| format!("A name has 1 to {NAME} letters."))?;
        if self.list.iter().any(|s| s.name == name) { return Err("There is a pose with this name already.".into()); }
        Ok(name)
    }
    fn write(&mut self, list: Vec<Saved>) -> Result<Option<String>, String> {
        let path = self.path.as_ref().ok_or("There is no home folder to save in.")?;
        let wrong = |e: std::io::Error| format!("Not saved: {}", e.kind());
        if let Unread::Closed = self.unread { return Err("Not saved: the file of the saved poses cannot be read.".into()); }
        if let Some(folder) = path.parent() { fs::create_dir_all(folder).map_err(wrong)?; }
        let new = path.with_extension(format!("{}.new", std::process::id()));
        fs::write(&new, serde_json::to_vec_pretty(&All { poses: list.clone() }).map_err(|e| e.to_string())?).map_err(wrong)?;
        let mut kept = None;
        if let Unread::Damaged = self.unread {
            let beside = |n: u32| path.with_file_name(if n == 1 { "poses.json.damaged".into() } else { format!("poses.json.damaged.{n}") });
            let to = (1..1000).map(beside).find(|p| fs::symlink_metadata(p).is_err()).ok_or("Not saved: there is no room for the damaged file.")?;
            fs::rename(path, &to).map_err(wrong)?;
            self.unread = Unread::No;
            kept = Some(format!("The damaged file is now {}.", to.display()));
        }
        fs::rename(&new, path).map_err(wrong)?;
        self.list = list;
        Ok(kept)
    }
}

fn named(name: &str) -> Option<String> {
    let name = name.trim();
    let steers = |c: char| c.is_control() || matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}');
    ((1..=NAME).contains(&name.chars().count()) && !name.contains(steers)).then(|| name.into())
}

fn understood(all: &[u8]) -> Option<Vec<Saved>> {
    if all.len() as u64 > FILE { return None; }
    let All { poses } = serde_json::from_slice(all).ok()?;
    let good = |(n, s): (usize, &Saved)| named(&s.name).as_ref() == Some(&s.name) && s.pose.check().is_ok() && !poses[..n].iter().any(|o| o.name == s.name);
    (poses.len() <= MOST && poses.iter().enumerate().all(good)).then_some(poses)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("pr-pose-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        folder
    }
    fn file(folder: &Path) -> PathBuf { folder.join("petrunner/poses.json") }
    fn names(p: &Poses) -> Vec<&str> { p.list().iter().map(|s| s.name.as_str()).collect() }

    #[test]
    fn every_handle_is_a_number_of_its_name() {
        for (n, h) in HANDLES.iter().enumerate() {
            let mut pose = Pose::default();
            assert_eq!(pose.number(n), h.rest, "{}", h.key);
            assert!(h.min <= h.rest && h.rest <= h.max, "{}", h.key);
            *pose.numbers()[n] = h.max;
            assert_eq!(serde_json::to_value(&pose).unwrap()[h.key], serde_json::json!(h.max), "{}", h.key);
        }
        let rest = Pose::default();
        assert_eq!((rest.cat, rest.arms.as_str(), rest.check()), (true, "none", Ok(())));
        assert_eq!(serde_json::from_str::<Pose>("{}").unwrap(), rest, "what is not said rests");
    }

    #[test]
    fn a_number_beyond_its_limits_is_refused() {
        for (n, h) in HANDLES.iter().enumerate() {
            for (value, good) in [(h.min, true), (h.max, true), (h.min - 1, false), (h.max + 1, false), (i32::MIN, false), (i32::MAX, false)] {
                let mut pose = Pose::default();
                *pose.numbers()[n] = value;
                assert_eq!(pose.check().is_ok(), good, "{} {value}", h.key);
            }
        }
        for (arms, _) in ARMS { assert!(Pose { arms: arms.into(), ..Pose::default() }.check().is_ok(), "{arms}"); }
        for arms in ["", "dance", "peek", "None"] { assert!(Pose { arms: arms.into(), ..Pose::default() }.check().is_err(), "{arms:?}"); }
    }

    #[test]
    fn the_arms_are_hers() {
        for (gesture, _) in ARMS { assert!(nr_her::poses::GESTURES.iter().any(|g| g.name == gesture && (gesture == "none" || !g.arms.is_empty())), "{gesture}"); }
        let with_arms: std::collections::BTreeSet<_> = nr_her::poses::GESTURES.iter().filter(|g| !g.arms.is_empty()).map(|g| g.arms).collect();
        let ours: std::collections::BTreeSet<_> = nr_her::poses::GESTURES.iter().filter(|g| !g.arms.is_empty() && ARMS.iter().any(|a| a.0 == g.name)).map(|g| g.arms).collect();
        assert_eq!(ours, with_arms, "no arm pose that exists is left out");
    }

    #[test]
    fn saved_loaded_renamed_deleted() {
        let folder = folder("round");
        let (mut poses, warning) = Poses::load(Some(file(&folder)));
        assert_eq!((names(&poses).len(), warning), (0, None), "no file yet");
        let wink = Pose { eye_l: 0, turn: -30, arms: "none".into(), cat: false, ..Pose::default() };
        assert_eq!(poses.save("  Wink ", &wink), Ok(None));
        assert_eq!(poses.save("Calm", &Pose::default()), Ok(None));
        let (again, warning) = Poses::load(Some(file(&folder)));
        assert_eq!((names(&again), &again.list()[0].pose, warning), (vec!["Wink", "Calm"], &wink, None));
        assert!(poses.save("Wink", &Pose::default()).is_err(), "a name is not written over");
        assert!(poses.rename("Calm", "Wink").is_err());
        assert_eq!(poses.rename("Calm", "Quiet"), Ok(None));
        assert!(poses.rename("Calm", "x").is_err() && poses.delete("Calm").is_err(), "not there any more");
        assert_eq!(poses.delete("Wink"), Ok(None));
        assert_eq!(names(&Poses::load(Some(file(&folder))).0), ["Quiet"]);
        assert_eq!(fs::read_dir(file(&folder).parent().unwrap()).unwrap().count(), 1, "nothing is left beside it");
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn names_and_how_many_have_limits() {
        let folder = folder("limits");
        let (mut poses, _) = Poses::load(Some(file(&folder)));
        let rest = Pose::default();
        for bad in ["", "   ", "a\nb", "a\tb", "\u{202e}x", &"名".repeat(NAME + 1)] { assert!(poses.save(bad, &rest).is_err(), "{bad:?}"); }
        assert!(poses.save(&"名".repeat(NAME), &rest).is_ok());
        assert!(poses.save("out", &Pose { turn: 101, ..Pose::default() }).is_err(), "a pose beyond its limits");
        for n in 1..MOST { poses.save(&n.to_string(), &rest).unwrap(); }
        assert!(poses.save("one more", &rest).is_err());
        assert_eq!(Poses::load(Some(file(&folder))).0.list().len(), MOST);
        fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_damaged_file_is_told_and_kept() {
        let big = format!("{{\"poses\":[],\"x\":\"{}\"}}", "x".repeat(300_000));
        let two = r#"{"poses":[{"name":"a","pose":{}},{"name":"a","pose":{}}]}"#;
        for (n, damaged) in ["", "{", "[]", "{\"poses\":5}", r#"{"poses":[{"name":"a","pose":{"turn":500}}]}"#, r#"{"poses":[{"name":"","pose":{}}]}"#, two, &big].into_iter().enumerate() {
            let folder = folder(&format!("damaged{n}"));
            fs::create_dir_all(file(&folder).parent().unwrap()).unwrap();
            fs::write(file(&folder), damaged).unwrap();
            let (mut poses, warning) = Poses::load(Some(file(&folder)));
            assert!(poses.list().is_empty() && warning.is_some_and(|w| w.contains("poses.json")), "{n}");
            assert_eq!(fs::read_to_string(file(&folder)).unwrap(), damaged, "looking changes nothing");
            let kept = file(&folder).with_file_name("poses.json.damaged");
            fs::write(&kept, "an older one").unwrap();
            let told = poses.save("new", &Pose::default()).unwrap().expect("where the old one went");
            let moved = file(&folder).with_file_name("poses.json.damaged.2");
            assert!(told.contains("poses.json.damaged.2"), "{told}");
            assert_eq!((fs::read_to_string(&moved).unwrap().as_str(), fs::read_to_string(&kept).unwrap().as_str()), (damaged, "an older one"), "{n}");
            assert_eq!(names(&Poses::load(Some(file(&folder))).0), ["new"]);
            assert_eq!(poses.save("more", &Pose::default()), Ok(None), "moved once");
            fs::remove_dir_all(folder).unwrap();
        }
    }

    #[test]
    fn a_file_that_cannot_be_read_is_never_written() {
        let folder = folder("closed");
        fs::create_dir_all(file(&folder)).unwrap();
        let (mut poses, warning) = Poses::load(Some(file(&folder)));
        assert!(warning.is_some() && poses.save("a", &Pose::default()).is_err() && poses.list().is_empty());
        assert!(file(&folder).is_dir());
        fs::remove_dir_all(folder).unwrap();
        let (mut nowhere, _) = Poses::load(None);
        assert!(nowhere.save("a", &Pose::default()).is_err(), "with no home there is nowhere to write");
    }
}
