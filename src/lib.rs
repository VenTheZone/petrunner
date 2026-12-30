pub mod art;
pub mod desktop;
pub mod door;
#[cfg_attr(not(target_os = "linux"), path = "freebuff_none.rs")]
pub mod freebuff;
pub mod link;
pub mod pose;
pub mod setup;
pub mod words;

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use words::Change;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Figure { #[default] Puppet, Chibi }
impl Figure {
    pub fn half(self) -> bool { self == Figure::Puppet }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Speaker { #[default] Voice4, Light }

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings { pub size: u32, pub figure: Figure, pub place: Option<(i32, i32)>, pub see_through: u32, pub hidden: bool, pub voice: bool, pub speaker: Speaker, pub volume: u32, pub listen: bool, pub mic: String }
impl Default for Settings { fn default() -> Settings { Settings { size: 320, figure: Figure::Puppet, place: None, see_through: 100, hidden: false, voice: false, speaker: Speaker::Voice4, volume: 80, listen: false, mic: String::new() } } }

pub const SIZES: std::ops::RangeInclusive<u32> = 80..=1000;
pub const SEE_THROUGH: std::ops::RangeInclusive<u32> = 25..=100;

impl Settings {
    pub fn load(path: &Path) -> Settings {
        let mut s: Settings = std::fs::read(path).ok().and_then(|all| serde_json::from_slice(&all).ok()).unwrap_or_default();
        s.size = s.size.clamp(*SIZES.start(), *SIZES.end());
        s.see_through = s.see_through.clamp(*SEE_THROUGH.start(), *SEE_THROUGH.end());
        s.volume = s.volume.min(100);
        s
    }
    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if let Some(folder) = path.parent() { std::fs::create_dir_all(folder)?; }
        let new = path.with_extension(format!("{}.new", std::process::id()));
        std::fs::write(&new, serde_json::to_vec(self)?)?;
        std::fs::rename(&new, path)
    }
    pub fn apply(&mut self, change: &Change) {
        if let Some(size) = change.size { self.size = size; }
        if let Some(figure) = change.figure { self.figure = figure; }
        if let Some(see_through) = change.see_through { self.see_through = see_through; }
        if let Some(hidden) = change.hidden { self.hidden = hidden; }
        if let Some(voice) = change.voice { self.voice = voice; }
        if let Some(speaker) = change.speaker { self.speaker = speaker; }
        if let Some(volume) = change.volume { self.volume = volume; }
        if let Some(listen) = change.listen { self.listen = listen; }
        if let Some(mic) = &change.mic { self.mic = mic.clone(); }
    }
}

#[cfg(unix)]
pub fn config_folder() -> Option<PathBuf> {
    let set = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    set("XDG_CONFIG_HOME").or_else(|| set("HOME").map(|home| home.join(".config"))).map(|folder| folder.join("petrunner"))
}

#[cfg(windows)]
pub fn config_folder() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(PathBuf::from).filter(|p| p.is_absolute()).map(|folder| folder.join("petrunner"))
}

pub const ABOUT: &str = concat!("Petrunner ", env!("CARGO_PKG_VERSION"), ". Fan-made, not from DeepSeek.
Whale-girl design: 上善无形. Maid version: ZipZipPipe. Redrawn with changes.
Pictures: CC BY-NC-SA 4.0, never for money. Code: MIT.");
