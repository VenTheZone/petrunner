use std::time::Duration;

pub const MOST: Duration = Duration::from_secs(60);

#[allow(dead_code)]
pub enum Did { Closed(Vec<f32>), Failed(&'static str) }

pub struct Mic;
impl Mic {
    pub fn open(_: String, tell: impl FnOnce(Did) + Send + 'static) -> Mic {
        tell(Did::Failed("not yet on Windows: her microphone"));
        Mic
    }
    pub fn level(&self) -> u32 { 0 }
}

pub fn devices() -> Vec<(String, String)> { vec![] }
