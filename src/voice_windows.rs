use petrunner::Speaker;
use std::time::Duration;

pub const IDLE: Duration = Duration::from_secs(600);
pub const WAIT: Duration = Duration::from_secs(60);
pub const HEARD: usize = 4000;
const NOT_YET: &str = "not yet on Windows: her voice";

#[derive(Clone)]
pub struct Files;
impl Files {
    pub fn find() -> Files { Files }
    pub fn missing(&self) -> Option<&'static str> { Some(NOT_YET) }
    pub fn voice4(&self) -> bool { false }
}

#[allow(dead_code)]
pub enum Heard { Mouth { seq: u64, ms: u64, track: String }, Done { seq: u64 }, Gave, Mute }

pub struct Voice;
impl Voice {
    pub fn start(_: Files, _: Duration, _: Duration, _: u32, _: impl Fn(Heard) + Send + 'static) -> Voice { Voice }
    pub fn say(&self, _: u64, _: Speaker, _: &str) {}
    pub fn prepare(&self, _: Speaker) {}
    pub fn wake(&self, _: Speaker) {}
    pub fn stop(&self) {}
    pub fn off(&self) {}
    pub fn volume(&self, _: u32) {}
}

pub struct Ear;
impl Ear {
    pub fn start(_: Files, _: Duration, _: Duration, _: impl Fn(u64, Option<String>) + Send + 'static) -> Ear { Ear }
    pub fn wake(&self) {}
    pub fn hear(&self, _: u64, _: Vec<f32>) {}
    pub fn gone(&self) -> bool { false }
}
