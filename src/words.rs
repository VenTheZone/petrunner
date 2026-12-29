use crate::{Figure, Speaker, pose::Pose};
use serde::{Deserialize, Serialize};
use std::io::{self, BufRead, Read};

pub const OWN: &str = "petrunner";
pub const LINE: usize = 32 * 1024;

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum State { Think, Read, Write, Run, Wait, Done, Failed, #[default] Idle }
impl State {
    pub fn named(word: &str) -> Option<State> {
        use State::*;
        [("think", Think), ("read", Read), ("write", Write), ("run", Run), ("wait", Wait), ("done", Done), ("failed", Failed), ("idle", Idle)].into_iter().find(|s| s.0 == word).map(|s| s.1)
    }
}

#[derive(Clone, PartialEq, Eq, Debug, Default, Serialize, Deserialize)]
pub struct Change {
    #[serde(default, skip_serializing_if = "Option::is_none")] pub size: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub figure: Option<Figure>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub see_through: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub monitor: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub hidden: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub voice: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub speaker: Option<Speaker>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub volume: Option<u32>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub listen: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")] pub mic: Option<String>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Said {
    Hello { v: u32, from: String, #[serde(default)] app: String, key: String },
    Open { s: String, #[serde(default)] name: String },
    Typed { s: String },
    State { s: String, e: String },
    Text { s: String, text: String },
    Close { s: String },
    Took { id: u64, how: String },
    Get,
    Set(Change),
    Connect { to: String },
    Quit,
    Quiet,
    Talk { #[serde(default)] end: bool },
    Test { #[serde(default)] end: bool },
    Copy,
    Pose { #[serde(default, skip_serializing_if = "Option::is_none")] pose: Option<Box<Pose>> },
    Hook { name: String, e: String },
}
const KNOWN: [&str; 17] = ["hello", "open", "typed", "state", "text", "close", "took", "get", "set", "connect", "quit", "quiet", "talk", "test", "copy", "pose", "hook"];

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
pub struct Now {
    pub size: u32,
    pub figure: Figure,
    pub see_through: u32,
    pub monitor: Option<String>,
    pub monitors: Vec<String>,
    pub hidden: bool,
    pub harnesses: Vec<String>,
    pub chosen: Option<String>,
    #[serde(default)] pub version: String,
    #[serde(default)] pub posed: bool,
    #[serde(default)] pub voice: bool,
    #[serde(default)] pub speaker: Speaker,
    #[serde(default)] pub volume: u32,
    #[serde(default)] pub voice4: bool,
    #[serde(default)] pub missing: Option<String>,
    #[serde(default)] pub gave: bool,
    #[serde(default)] pub listen: bool,
    #[serde(default)] pub mic: String,
    #[serde(default)] pub mics: Vec<(String, String)>,
}

#[derive(Clone, PartialEq, Eq, Debug, Serialize, Deserialize)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Reply {
    Want { state: bool, text: bool },
    Settings(Now),
    Prompt { s: String, id: u64, text: String },
    Level { level: u32 },
    No { why: String },
}

pub fn write(line: &impl Serialize) -> String {
    serde_json::to_string(line).expect("words of her own") + "\n"
}

pub fn line(from: &mut impl BufRead) -> io::Result<Option<String>> {
    let broken = |why| Err(io::Error::new(io::ErrorKind::InvalidData, why));
    let mut all = vec![];
    Read::by_ref(from).take(LINE as u64 + 1).read_until(b'\n', &mut all)?;
    if all.pop_if(|end| *end == b'\n').is_none() { return if all.len() > LINE { broken("a line was too long") } else { Ok(None) }; }
    all.pop_if(|end| *end == b'\r');
    match String::from_utf8(all) { Ok(line) => Ok(Some(line)), Err(_) => broken("a line was not UTF-8") }
}

pub fn read(line: &str) -> Result<Option<Said>, ()> {
    let value: serde_json::Value = serde_json::from_str(line).map_err(drop)?;
    let kind = value.get("t").and_then(|t| t.as_str()).ok_or(())?;
    if !KNOWN.contains(&kind) { return Ok(None); }
    let took = kind == "took";
    match serde_json::from_value(value) {
        Ok(said) => Ok(Some(said)),
        Err(_) if took => Ok(None),
        Err(_) => Err(()),
    }
}

pub fn harness(name: &str) -> bool {
    (1..=32).contains(&name.len()) && name != OWN && name.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_lines_of_a_harness() {
        let all = [
            (r#"{"t":"hello","v":1,"from":"claude","app":"1.0.0","key":"ab"}"#, Said::Hello { v: 1, from: "claude".into(), app: "1.0.0".into(), key: "ab".into() }),
            (r#"{"t":"open","s":"a1","name":"my-project","more":1}"#, Said::Open { s: "a1".into(), name: "my-project".into() }),
            (r#"{"t":"open","s":"a1"}"#, Said::Open { s: "a1".into(), name: "".into() }),
            (r#"{"t":"typed","s":"a1"}"#, Said::Typed { s: "a1".into() }),
            (r#"{"t":"state","s":"a1","e":"run"}"#, Said::State { s: "a1".into(), e: "run".into() }),
            (r#"{"t":"text","s":"a1","text":"Done.\nBye"}"#, Said::Text { s: "a1".into(), text: "Done.\nBye".into() }),
            (r#"{"t":"close","s":"a1"}"#, Said::Close { s: "a1".into() }),
            (r#"{"t":"set","size":260,"see_through":50}"#, Said::Set(Change { size: Some(260), see_through: Some(50), ..Change::default() })),
            (r#"{"t":"set","figure":"chibi","hidden":true,"monitor":"DP-1"}"#, Said::Set(Change { figure: Some(Figure::Chibi), hidden: Some(true), monitor: Some("DP-1".into()), ..Change::default() })),
            (r#"{"t":"took","id":7,"how":"no"}"#, Said::Took { id: 7, how: "no".into() }),
            (r#"{"t":"hook","name":"my-project","e":"run"}"#, Said::Hook { name: "my-project".into(), e: "run".into() }),
            (r#"{"t":"get"}"#, Said::Get),
            (r#"{"t":"connect","to":"pi"}"#, Said::Connect { to: "pi".into() }),
            (r#"{"t":"quit"}"#, Said::Quit),
            (r#"{"t":"quiet"}"#, Said::Quiet),
            (r#"{"t":"talk"}"#, Said::Talk { end: false }),
            (r#"{"t":"talk","end":true}"#, Said::Talk { end: true }),
            (r#"{"t":"test","end":true}"#, Said::Test { end: true }),
            (r#"{"t":"copy"}"#, Said::Copy),
            (r#"{"t":"set","listen":true,"mic":"a.b"}"#, Said::Set(Change { listen: Some(true), mic: Some("a.b".into()), ..Change::default() })),
            (r#"{"t":"set","voice":true,"speaker":"light","volume":40}"#, Said::Set(Change { voice: Some(true), speaker: Some(Speaker::Light), volume: Some(40), ..Change::default() })),
            (r#"{"t":"pose","pose":{"turn":-40,"arms":"cheer"}}"#, Said::Pose { pose: Some(Box::new(Pose { turn: -40, arms: "cheer".into(), ..Pose::default() })) }),
            (r#"{"t":"pose"}"#, Said::Pose { pose: None }),
        ];
        for (line, said) in all {
            assert_eq!(read(line), Ok(Some(said.clone())), "{line}");
            assert_eq!(read(write(&said).trim_end()), Ok(Some(said)), "and back");
        }
        assert_eq!(write(&Reply::Want { state: true, text: false }), "{\"t\":\"want\",\"state\":true,\"text\":false}\n");
        assert_eq!(write(&Reply::Prompt { s: "a1".into(), id: 7, text: "do it".into() }), "{\"t\":\"prompt\",\"s\":\"a1\",\"id\":7,\"text\":\"do it\"}\n");
    }

    #[test]
    fn what_she_does_not_know_she_passes_over() {
        for line in [r#"{"t":"took"}"#, r#"{"t":"took","id":"7","how":"sent"}"#, r#"{"t":"dance"}"#, r#"{"t":""}"#] { assert_eq!(read(line), Ok(None), "{line}"); }
    }

    #[test]
    fn a_broken_line() {
        for line in ["", "{", "[1]", "\"hello\"", "{}", r#"{"t":5}"#, r#"{"t":"open"}"#, r#"{"t":"open","s":5}"#, r#"{"t":"set","size":"big"}"#, r#"{"t":"set","size":-1}"#, r#"{"t":"set","figure":"anime"}"#, "{\"t\":\"get\"} x", r#"{"t":"pose","pose":5}"#, r#"{"t":"pose","pose":{"turn":"left"}}"#, r#"{"t":"pose","pose":{"turn":1.5}}"#, r#"{"t":"pose","pose":{"turn":1e999}}"#, r#"{"t":"pose","pose":{"cat":1}}"#] {
            assert_eq!(read(line), Err(()), "{line}");
        }
    }

    #[test]
    fn a_line_has_a_limit() {
        let next = |bytes: &[u8]| line(&mut io::BufReader::new(bytes)).map_err(|e| e.kind());
        let full = "x".repeat(LINE);
        assert_eq!(next(format!("{full}\n").as_bytes()), Ok(Some(full.clone())));
        assert_eq!(next(format!("{full}y\n").as_bytes()), Err(io::ErrorKind::InvalidData), "one byte more");
        assert_eq!(next("x".repeat(10 * LINE).as_bytes()), Err(io::ErrorKind::InvalidData), "a line with no end");
        assert_eq!(next(b"{\"t\":\"qu"), Ok(None), "cut off");
        assert_eq!(next(b""), Ok(None));
        assert_eq!(next(b"\xff\n"), Err(io::ErrorKind::InvalidData));
        let mut two = io::BufReader::new(&b"a\r\nb\n"[..]);
        assert_eq!((line(&mut two).unwrap(), line(&mut two).unwrap(), line(&mut two).unwrap()), (Some("a".into()), Some("b".into()), None));
    }

    #[test]
    fn names_of_harnesses() {
        for good in ["claude", "open-code", "pi", "a2"] { assert!(harness(good), "{good}"); }
        for bad in ["", "petrunner", "Claude", "a b", "../x", "a\n", &"a".repeat(33)] { assert!(!harness(bad), "{bad:?}"); }
    }
}
