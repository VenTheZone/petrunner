mod hear;
mod light;
mod mouth;
mod rules;
mod speech;
mod voice4;

pub use hear::Ear;
pub use light::{Audio, Light};
pub use mouth::mouth_track;
pub use rules::{Her, TooLong, aloud, is_answer, is_stop, speakable};
pub use speech::{Said, Speech, Voice};
pub use voice4::Voice4;
use data_encoding::HEXLOWER;
use sha2::{Digest, Sha256};
use std::fmt;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::SystemTime;

const THREADS: i32 = 4;

#[derive(Debug, PartialEq)]
pub enum Error {
    Missing(PathBuf),
    Damaged(PathBuf),
    Load(PathBuf),
    NoCard,
    NoRoom,
    RanOn,
    Broken,
    Nothing,
    TooLong,
    Cancelled,
}

impl Error {
    pub fn kind(&self) -> &'static str {
        match self {
            Error::Missing(_) => "Missing",
            Error::Damaged(_) => "Damaged",
            Error::Load(_) => "Load",
            Error::NoCard => "NoCard",
            Error::NoRoom => "NoRoom",
            Error::RanOn => "RanOn",
            Error::Broken => "Broken",
            Error::Nothing => "Nothing",
            Error::TooLong => "TooLong",
            Error::Cancelled => "Cancelled",
        }
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Error::Missing(file) => write!(f, "model file missing: {}", file.display()),
            Error::Damaged(file) => write!(f, "not the file it should be: {}", file.display()),
            Error::Load(folder) => write!(f, "cannot load the model in {}", folder.display()),
            Error::NoCard => f.write_str("no graphics card with Vulkan"),
            Error::NoRoom => f.write_str("too little free memory"),
            Error::RanOn => f.write_str("the line did not end"),
            Error::Broken => f.write_str("the engine failed"),
            Error::Nothing => f.write_str("nothing came out"),
            Error::TooLong => f.write_str("too long"),
            Error::Cancelled => f.write_str("cancelled"),
        }
    }
}

impl std::error::Error for Error {}

type Pinned = (&'static str, &'static [(u64, &'static str)]);

fn files<const N: usize>(folder: &Path, pinned: [Pinned; N]) -> Result<[Option<String>; N], Error> {
    let mut found = [const { None }; N];
    for (slot, (name, known)) in found.iter_mut().zip(pinned) {
        let file = folder.join(name);
        let length = file.metadata().ok().filter(|m| m.is_file()).map(|m| m.len()).ok_or_else(|| Error::Missing(file.clone()))?;
        if !known.iter().any(|k| k.0 == length) {
            return Err(Error::Damaged(file));
        }
        *slot = Some(file.to_str().ok_or_else(|| Error::Missing(file.clone()))?.to_owned());
    }
    Ok(found)
}

fn whole<const N: usize>(found: &[Option<String>; N], pinned: [Pinned; N]) -> Result<(), Error> {
    for (file, (_, known)) in found.iter().flatten().map(Path::new).zip(pinned) {
        if !known.iter().any(|&(length, sum)| is_whole(file, length, sum)) {
            return Err(Error::Damaged(file.into()));
        }
    }
    Ok(())
}

fn is_whole(file: &Path, length: u64, sum: &str) -> bool {
    type Seen = (PathBuf, u64, SystemTime, String);
    static SEEN: Mutex<Vec<Seen>> = Mutex::new(Vec::new());
    let look = || -> std::io::Result<bool> {
        let about = file.metadata()?;
        if about.len() != length {
            return Ok(false);
        }
        let changed = about.modified()?;
        let mut seen = SEEN.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((.., found)) = seen.iter().find(|(f, l, c, _)| f == file && *l == length && *c == changed) {
            return Ok(found == sum);
        }
        let (mut input, mut hash, mut part) = (std::fs::File::open(file)?, Sha256::new(), vec![0; 1 << 20]);
        loop {
            match input.read(&mut part)? {
                0 => break,
                n => hash.update(&part[..n]),
            }
        }
        let found = HEXLOWER.encode(&hash.finalize());
        let same = found == sum;
        seen.retain(|(f, ..)| f != file);
        seen.push((file.into(), length, changed, found));
        Ok(same)
    };
    look().unwrap_or(false)
}
