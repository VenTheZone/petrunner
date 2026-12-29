pub const START: &str = "Start dictation";
pub const STOP: &str = "Stop dictation";
pub const BUSY: &str = "busy";
pub const TRANSCRIBING: &str = "transcribing";
pub const UNSURE: &str = "unsure";
#[cfg(windows)]
const HERE: &str = "not yet on Windows: Freebuff's microphone button can be pressed only on Linux";
#[cfg(not(windows))]
const HERE: &str = "not yet on the Mac: Freebuff's microphone button can be pressed only on Linux";
pub fn mic(_wanted: Option<&'static str>) -> Result<&'static str, &'static str> { Err(HERE) }
