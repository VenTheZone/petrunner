pub fn hook() {}

pub fn command(_word: &str) -> Result<String, String> { Err(format!("Freebuff is not there on {} yet.", if cfg!(windows) { "Windows" } else { "the Mac" })) }
