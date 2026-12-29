pub const START: &str = "Start dictation";
pub const STOP: &str = "Stop dictation";
pub const BUSY: &str = "busy";
pub const TRANSCRIBING: &str = "transcribing";
pub const UNSURE: &str = "unsure";
pub fn mic(_wanted: Option<&'static str>) -> Result<&'static str, &'static str> { Err("not yet on Windows: Freebuff's microphone button can be pressed only on Linux") }
