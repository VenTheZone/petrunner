use crate::door::{self, Event};
use crate::words::{self, Reply, Said};
use serde::{Deserialize, de::IgnoredAny};
use serde_json::{Value, json, value::RawValue};
use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

#[cfg(unix)]
mod own {
    use std::fs::{File, Metadata, OpenOptions, Permissions};
    use std::os::unix::{ffi::OsStringExt, fs::{MetadataExt, OpenOptionsExt, PermissionsExt}};
    pub fn me() -> u32 { crate::door::me() }
    pub fn by(m: &Metadata, user: u32) -> bool { m.uid() == user }
    pub fn same(a: &Metadata, b: &Metadata) -> bool { (a.dev(), a.ino()) == (b.dev(), b.ino()) }
    pub fn stamp(m: &Metadata) -> (u64, i64, i64, u64) { (m.ino(), m.mtime(), m.mtime_nsec(), m.len()) }
    pub fn mode(m: &Metadata) -> u32 { m.mode() & 0o777 }
    pub fn private(options: &mut OpenOptions, mode: u32) -> &mut OpenOptions { options.mode(mode) }
    pub fn set(file: &File, mode: u32) -> std::io::Result<()> { file.set_permissions(Permissions::from_mode(mode)) }
    pub fn path(bytes: Vec<u8>) -> std::path::PathBuf { std::ffi::OsString::from_vec(bytes).into() }
}
#[cfg(windows)]
mod own {
    use std::fs::{File, Metadata, OpenOptions};
    use std::os::windows::fs::MetadataExt;
    pub fn me() -> u32 { 0 }
    pub fn by(_: &Metadata, user: u32) -> bool { user == me() }
    pub fn same(a: &Metadata, b: &Metadata) -> bool { a.creation_time() == b.creation_time() }
    pub fn stamp(m: &Metadata) -> (u64, i64, i64, u64) { (m.creation_time(), m.last_write_time() as i64, 0, m.len()) }
    pub fn mode(_: &Metadata) -> u32 { 0 }
    pub fn private(options: &mut OpenOptions, _: u32) -> &mut OpenOptions { options }
    pub fn set(_: &File, _: u32) -> std::io::Result<()> { Ok(()) }
    pub fn path(bytes: Vec<u8>) -> std::path::PathBuf { String::from_utf8(bytes).unwrap_or_default().into() }
}

pub const LINK: u64 = u64::MAX;
const NAME: &str = "freebuff";
const HURRY: Duration = Duration::from_millis(35);
const TICK: Duration = Duration::from_secs(1);
const RESCAN: Duration = Duration::from_secs(5);
const QUIET: Duration = Duration::from_secs(600);
const INPUT_BYTES: u64 = 4 << 20;
const CHAT_BYTES: u64 = 16 << 20;
const HOOKS_BYTES: u64 = 1 << 20;
const ENTRIES: usize = 20_000;
const ANSWER: usize = 8000;
#[cfg(target_os = "linux")]
const REST: &str = r#"; p="$b/local/petrunner"; [ -x "$p" ] || p=$(printf '%s\n' "$b"/[0-9]*/petrunner | sort -V | tail -n 1); "$p" hook freebuff >/dev/null 2>&1 || true"#;
#[cfg(target_os = "macos")]
const REST: &str = r#"; p="$b/local/petrunner"; [ -x "$p" ] || p=$(ls -t "$b"/[0-9]*/Petrunner.app/Contents/MacOS/petrunner 2>/dev/null | head -n 1); "$p" hook freebuff >/dev/null 2>&1 || true"#;
#[cfg(windows)]
const REST: &str = r#"b="${LOCALAPPDATA//\\//}/petrunner"; p="$b/local/petrunner.exe"; [ -x "$p" ] || p=$(ls -t "$b"/[0-9]*/petrunner.exe 2>/dev/null | head -n 1); "$p" hook freebuff >/dev/null 2>&1 || true"#;
const DESK: usize = 0;
const TERM: usize = 1;
const ID: [&str; 2] = ["freebuff-desktop", "freebuff"];

pub fn hook() {
    let _ = std::thread::Builder::new().spawn(|| { std::thread::sleep(HURRY); std::process::exit(0) });
    let Some(said) = called(std::io::stdin().lock()) else { return };
    let _ = door::knock_saying(&door::folder(), words::OWN, &words::write(&said));
}

fn called(input: impl Read) -> Option<Said> {
    #[derive(Deserialize)]
    struct Call { hook_event_name: String, tool_name: String, #[serde(default)] cwd: PathBuf }
    let mut all = vec![];
    input.take(INPUT_BYTES).read_to_end(&mut all).ok()?;
    let call: Call = serde_json::from_slice(&all).ok()?;
    if call.tool_name != "Bash" { return None; }
    let e = match call.hook_event_name.as_str() {
        "PreToolUse" => "run",
        "PostToolUse" => "idle",
        _ => return None,
    };
    let name = call.cwd.file_name().unwrap_or_default().to_string_lossy().chars().take(64).collect();
    Some(Said::Hook { name, e: e.into() })
}

pub fn start(marker: Option<PathBuf>, emit: impl FnMut(Event) -> bool + Send + 'static) -> SyncSender<Said> {
    let (tell, told) = sync_channel(64);
    let _ = std::thread::Builder::new().name(NAME.into()).spawn(move || {
        let mut follow = Follow::new(marker, emit);
        loop {
            match told.recv_timeout(TICK) {
                Ok(Said::Hook { name, e }) => follow.hook(name, &e, Instant::now()),
                Ok(_) | Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break,
            }
            follow.tick(Instant::now());
        }
    });
    tell
}

pub fn marker(config: &Path) -> PathBuf { config.join("freebuff-chat") }

#[derive(Default)]
struct Chat { root: Option<PathBuf>, file: Option<PathBuf>, seen: Option<(u64, i64, i64, u64)>, scanned: Option<Instant>, looked: bool, fresh: u128, running: Option<String>, ended: Vec<String> }

struct Session { name: String, e: &'static str, since: Instant }

struct Follow<E> { emit: E, marker: Option<PathBuf>, link: Option<Receiver<String>>, state: bool, text: bool, sessions: [Option<Session>; 2], last: Instant, chat: Chat }

fn millis() -> u128 { SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis()) }

impl<E: FnMut(Event) -> bool> Follow<E> {
    fn new(marker: Option<PathBuf>, emit: E) -> Self {
        Follow { emit, marker, link: None, state: false, text: false, sessions: [None, None], last: Instant::now(), chat: Chat::default() }
    }

    fn say(&mut self, said: Said) { (self.emit)(Event::Said { id: LINK, said }); }

    fn join(&mut self) {
        if self.link.is_some() { return; }
        let (reply, wants) = sync_channel(64);
        if !(self.emit)(Event::Joined { id: LINK, from: NAME.into(), reply }) { return; }
        if let Ok(line) = wants.recv_timeout(Duration::from_millis(500)) { self.told(&line); }
        self.link = Some(wants);
    }

    fn told(&mut self, line: &str) {
        if let Ok(Reply::Want { state, text }) = serde_json::from_str(line) {
            (self.state, self.text) = (state, text);
        } else if let Ok(line) = serde_json::from_str::<Value>(line) && line["t"] == "prompt" && let Some(id) = line["id"].as_u64() {
            self.say(Said::Took { id, how: "no".into() });
        }
    }

    fn send(&mut self, at: usize, typed: bool, answer: Option<String>) {
        let Some((name, e)) = self.sessions[at].as_ref().map(|s| (s.name.clone(), s.e)) else { return };
        if !self.state { return; }
        let s = || ID[at].to_string();
        self.say(Said::Open { s: s(), name });
        if typed { self.say(Said::Typed { s: s() }); }
        if let Some(text) = answer { self.say(Said::Text { s: s(), text }); }
        self.say(Said::State { s: s(), e: e.into() });
    }

    fn show(&mut self, at: usize, name: String, e: &'static str, typed: bool, answer: Option<String>, now: Instant) {
        self.sessions[at] = Some(Session { name, e, since: now });
        self.last = now;
        self.join();
        self.send(at, typed, answer);
    }

    fn hook(&mut self, name: String, e: &str, now: Instant) {
        let run = e == "run";
        self.show(DESK, name, if run { "run" } else { "idle" }, run && self.chat.running.is_none(), None, now);
    }

    fn tick(&mut self, now: Instant) {
        let was = self.state;
        while let Some(line) = self.link.as_ref().and_then(|wants| wants.try_recv().ok()) { self.told(&line); }
        if self.state && !was && self.link.is_some() {
            (self.chat.seen, self.chat.fresh, self.chat.running) = (None, millis(), None);
            if let Some(term) = &mut self.sessions[TERM] { term.e = "idle"; }
            self.send(TERM, false, None);
            let busy = self.sessions[DESK].as_ref().is_some_and(|desk| desk.e == "run");
            self.send(DESK, busy, None);
        }
        self.read_chat(now);
        if self.link.is_some() && now.duration_since(self.last) >= QUIET {
            (self.link, self.state, self.text, self.sessions, self.chat.running) = (None, false, false, [None, None], None);
            (self.emit)(Event::Left { id: LINK });
        }
        for at in [DESK, TERM] {
            let Some(session) = &mut self.sessions[at] else { continue };
            if matches!(session.e, "idle" | "done" | "failed") || now.duration_since(session.since) < QUIET { continue; }
            session.e = "idle";
            if at == TERM { self.chat.running = None; }
            self.send(at, false, None);
        }
    }

    fn read_chat(&mut self, now: Instant) {
        let root = self.marker.as_ref().and_then(|m| fs::read(m).ok()).map(own::path);
        if root != self.chat.root {
            let open = std::mem::replace(&mut self.chat, Chat { root, fresh: millis(), ..Chat::default() }).running;
            if open.is_some() && let Some(name) = self.sessions[TERM].as_ref().map(|s| s.name.clone()) { self.show(TERM, name, "idle", false, None, now); }
        }
        let Some(root) = &self.chat.root else { return };
        if self.chat.scanned.is_none_or(|at| now.duration_since(at) >= RESCAN) { (self.chat.file, self.chat.scanned) = (newest(root, own::me()), Some(now)); }
        let first = !std::mem::replace(&mut self.chat.looked, true);
        let Some(file) = self.chat.file.clone() else { return };
        let Ok(m) = fs::symlink_metadata(&file) else { self.chat.scanned = None; return };
        let seen = Some(own::stamp(&m));
        if seen == self.chat.seen || m.modified().ok().and_then(|at| at.elapsed().ok()).is_some_and(|age| age >= QUIET) { return; }
        self.chat.seen = seen;
        if first && self.link.is_none() { return; }
        self.last = now;
        self.join();
        if !self.state { return; }
        let name: String = file.ancestors().nth(3).and_then(Path::file_name).unwrap_or_default().to_string_lossy().chars().take(64).collect();
        let turn = match read(&file, own::me()).and_then(|all| turn(&all, self.text)) {
            Ok(Some(turn)) => turn,
            Err(Trouble::Unknown | Trouble::Big) => {
                if self.chat.running.take().is_some() { self.show(TERM, name, "idle", false, None, now); }
                return;
            }
            Ok(None) | Err(Trouble::Half) => return,
        };
        let Some(end) = turn.end else {
            let typed = self.chat.running.as_ref() != Some(&turn.id);
            self.chat.running = Some(turn.id);
            return self.show(TERM, name, turn.doing, typed, None, now);
        };
        let saw = self.chat.running.take().as_ref() == Some(&turn.id);
        let new = turn.id.split('-').nth(1).and_then(|ms| ms.parse::<u128>().ok()).is_some_and(|ms| ms >= self.chat.fresh);
        if self.chat.ended.contains(&turn.id) || !(saw || new) { return; }
        self.chat.ended.push(turn.id);
        if self.chat.ended.len() > 16 { self.chat.ended.remove(0); }
        if !saw { self.show(TERM, name.clone(), "think", true, None, now); }
        self.show(TERM, name, end, false, turn.answer, now);
    }
}

fn real_folder(path: &Path, user: u32) -> bool { fs::symlink_metadata(path).is_ok_and(|m| m.is_dir() && own::by(&m, user)) }

fn folders(path: &Path, user: u32) -> impl Iterator<Item = PathBuf> + use<> {
    real_folder(path, user).then(|| fs::read_dir(path).ok()).flatten().into_iter().flatten().filter_map(|f| f.ok().filter(|f| f.file_type().is_ok_and(|t| t.is_dir())).map(|f| f.path()))
}

fn newest(root: &Path, user: u32) -> Option<PathBuf> {
    if !fs::metadata(root).is_ok_and(|m| own::by(&m, user)) { return None; }
    folders(&root.join("projects"), user).flat_map(|project| folders(&project.join("chats"), user)).take(ENTRIES)
        .filter_map(|chat| {
            let file = chat.join("chat-messages.json");
            let m = fs::symlink_metadata(&file).ok().filter(|m| m.is_file() && own::by(m, user))?;
            Some((m.modified().ok()?, file))
        }).max().map(|found| found.1)
}

#[derive(PartialEq, Debug)]
enum Trouble { Half, Big, Unknown }

fn read(file: &Path, user: u32) -> Result<Vec<u8>, Trouble> {
    #[cfg(test)]
    tests::READS.with(|reads| reads.set(reads.get() + 1));
    let plain = fs::symlink_metadata(file).ok().filter(|m| m.is_file()).ok_or(Trouble::Half)?;
    let open = File::open(file).map_err(|_| Trouble::Half)?;
    let held = open.metadata().map_err(|_| Trouble::Half)?;
    if !own::same(&held, &plain) || !own::by(&held, user) { return Err(Trouble::Half); }
    if held.len() > CHAT_BYTES { return Err(Trouble::Big); }
    let mut all = vec![];
    open.take(CHAT_BYTES).read_to_end(&mut all).map_err(|_| Trouble::Half)?;
    Ok(all)
}

#[derive(PartialEq, Debug)]
struct Turn { id: String, doing: &'static str, end: Option<&'static str>, answer: Option<String> }

#[derive(Deserialize)]
struct Head { id: String, variant: String }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Body<'a> { #[serde(default)] is_complete: bool, user_error: Option<IgnoredAny>, #[serde(borrow, default)] blocks: Vec<&'a RawValue> }
#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Block<'a> { r#type: String, text_type: Option<String>, tool_name: Option<String>, #[serde(borrow)] content: Option<&'a RawValue> }

fn part<'a, T: Deserialize<'a>>(raw: &'a RawValue) -> Result<T, Trouble> { serde_json::from_str(raw.get()).map_err(|_| Trouble::Unknown) }
fn words_of(block: &Block) -> Result<String, Trouble> { block.content.map_or(Ok(String::new()), part) }

fn turn(all: &[u8], text: bool) -> Result<Option<Turn>, Trouble> {
    let all: Vec<&RawValue> = serde_json::from_slice(all).map_err(|e| if e.is_data() { Trouble::Unknown } else { Trouble::Half })?;
    for message in all.iter().rev() {
        let head: Head = part(message)?;
        if head.variant != "ai" || !head.id.starts_with("ai-") { continue; }
        let body: Body = part(message)?;
        let last: Option<Block> = body.blocks.last().map(|b| part(b)).transpose()?;
        let doing = match &last {
            Some(b) if b.r#type == "tool" => match b.tool_name.as_deref() {
                Some("ask_user") => "wait",
                Some("write_file" | "str_replace" | "apply_patch") => "write",
                Some("read_files" | "code_search" | "glob" | "list_directory") => "read",
                _ => "run",
            },
            _ => "think",
        };
        let end = if !body.is_complete {
            None
        } else if body.user_error.is_some() {
            Some("failed")
        } else if let Some(b) = last.as_ref().filter(|b| b.r#type == "text") && words_of(b)?.ends_with("[response interrupted]") {
            Some("idle")
        } else {
            Some("done")
        };
        let mut answer = None;
        if text && end == Some("done") {
            let mut parts = vec![];
            for raw in body.blocks.iter().rev() {
                let block: Block = part(raw)?;
                if block.tool_name.as_deref() == Some("suggest_followups") { continue; }
                if block.r#type != "text" { break; }
                if block.text_type.as_deref() != Some("reasoning") { parts.push(words_of(&block)?); }
            }
            parts.reverse();
            answer = Some(parts.join("\n").trim().chars().take(ANSWER).collect::<String>()).filter(|a| !a.is_empty());
        }
        return Ok(Some(Turn { id: head.id, doing, end, answer }));
    }
    Ok(None)
}

fn set(name: &str) -> Option<PathBuf> { std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute()) }
fn home() -> Result<PathBuf, String> { let name = if cfg!(windows) { "USERPROFILE" } else { "HOME" }; set(name).ok_or(format!("{name} is not set")) }
fn config() -> Result<PathBuf, String> { crate::config_folder().ok_or("HOME is not set".into()) }
fn hooks_file() -> Result<PathBuf, String> { Ok(home()?.join(".agents/hooks.json")) }
fn wrong(what: &str) -> impl Fn(std::io::Error) -> String + '_ { move |e| format!("{what}: {}", e.kind()) }

pub fn command(word: &str) -> Result<String, String> {
    match word {
        "on" => on(),
        "off" => match fs::remove_file(marker(&config()?)) {
            Err(e) if e.kind() != ErrorKind::NotFound => Err(wrong("not turned off")(e)),
            _ => Ok("She no longer reads your Freebuff chats.".into()),
        },
        "status" => status(),
        "add-hooks" => {
            let base = installed()?;
            Ok(if hooks(&hooks_file()?, Some(&hook_command(&base)?))? {
                "Added to ~/.agents/hooks.json. In Freebuff Desktop open Settings > Hooks and turn both on.".into()
            } else {
                "Both hooks are in ~/.agents/hooks.json already.".into()
            })
        }
        "remove-hooks" => Ok(if hooks(&hooks_file()?, None)? {
            "Removed from ~/.agents/hooks.json. Check in Settings > Hooks that your own hooks are still turned on.".into()
        } else {
            "There was nothing of hers in ~/.agents/hooks.json.".into()
        }),
        _ => Err("freebuff: on, off, status, add-hooks or remove-hooks".into()),
    }
}

fn plain(path: &Path) -> String { path.display().to_string().trim_start_matches(r"\\?\").into() }

fn on() -> Result<String, String> {
    let root = match std::env::var_os("FREEBUFF_CONFIG_DIR").filter(|v| !v.is_empty()) {
        Some(set) => Some(PathBuf::from(set)).filter(|p| p.is_absolute()).ok_or("FREEBUFF_CONFIG_DIR has to be a path from the root")?,
        None => home()?.join(".config/manicode"),
    };
    let root = fs::canonicalize(&root).map_err(|e| format!("{}: {}. Start Freebuff once, then try again.", root.display(), e.kind()))?;
    if !fs::metadata(&root).is_ok_and(|m| m.is_dir() && own::by(&m, own::me())) { return Err(format!("{} is not a folder of yours", root.display())); }
    let folder = config()?;
    let (marker, new) = (marker(&folder), folder.join("freebuff-chat.new"));
    let write = || own::private(File::options().write(true).create(true).truncate(true), 0o600).open(&new)?.write_all(root.as_os_str().as_encoded_bytes());
    fs::create_dir_all(&folder).and_then(|()| write()).and_then(|()| fs::rename(&new, &marker)).map_err(wrong("not turned on"))?;
    Ok(format!("While she runs, she now reads your newest Freebuff chat under {}.\nThat file holds the whole chat. Turn it off with: petrunner freebuff off", plain(&root)))
}

fn status() -> Result<String, String> {
    let chat = match fs::read(marker(&config()?)) {
        Err(_) => "off".to_string(),
        Ok(root) => {
            let root = own::path(root);
            let found = match newest(&root, own::me()).map(|file| read(&file, own::me()).and_then(|all| turn(&all, false))) {
                None => "no chat there yet",
                Some(Ok(_)) => "the newest chat is understood",
                Some(Err(Trouble::Half)) => "the newest chat cannot be read just now",
                Some(Err(Trouble::Big)) => "the newest chat is larger than 16 MiB: she shows nothing for it",
                Some(Err(Trouble::Unknown)) => "the newest chat has a format she does not know: she shows nothing for it",
            };
            format!("on, {} ({found})", plain(&root))
        }
    };
    let added = match fs::read(hooks_file()?) {
        Err(e) if e.kind() == ErrorKind::NotFound => "not added",
        Err(_) => "hooks.json cannot be read",
        Ok(all) => match serde_json::from_slice::<Value>(&all) {
            Err(_) => "hooks.json is not valid JSON",
            Ok(doc) if ["PreToolUse", "PostToolUse"].iter().all(|event| doc["hooks"][event].as_array().is_some_and(|groups| groups.iter().any(|g| g["hooks"].as_array().is_some_and(|all| all.iter().any(ours))))) => "added (Freebuff runs them only once turned on in Settings > Hooks)",
            Ok(_) => "not added",
        },
    };
    let running = if door::knock(&door::folder(), words::OWN)?.is_some() { "running" } else { "not running" };
    Ok(format!("Terminal chat: {chat}\nDesktop hooks: {added}\nShe is {running}."))
}

fn installed() -> Result<PathBuf, String> {
    let base = if cfg!(windows) { set("LOCALAPPDATA").ok_or("LOCALAPPDATA is not set")? } else if let Some(data) = set("XDG_DATA_HOME") { data } else { home()?.join(".local/share") }.join("petrunner");
    let name = format!("petrunner{}", std::env::consts::EXE_SUFFIX);
    let inside = if cfg!(target_os = "macos") { format!("Petrunner.app/Contents/MacOS/{name}") } else { name.clone() };
    let local = base.join("local").join(name);
    let version = fs::read_dir(&base).into_iter().flatten().flatten().any(|f| f.file_name().as_encoded_bytes().first().is_some_and(u8::is_ascii_digit) && f.path().join(&inside).is_file());
    if local.is_file() || version { Ok(base) } else { Err(format!("There is no program at {} yet. Put or link petrunner there first.", local.display())) }
}

fn hook_command(base: &Path) -> Result<String, String> {
    if cfg!(windows) { return Ok(REST.into()); }
    base.to_str().filter(|p| p.bytes().all(|b| (b' '..=b'~').contains(&b) && b != b'\'') && !p.contains("         "))
        .map(|b| format!("b='{b}'{REST}"))
        .ok_or("Freebuff cannot run a hook from this path: your data folder needs a plain name".into())
}

fn ours(entry: &Value) -> bool { if cfg!(windows) { return entry["command"] == REST; } entry["command"].as_str().and_then(|c| c.strip_prefix("b='")?.split_once('\'')).is_some_and(|(_, rest)| rest == REST) }

fn hooks(path: &Path, add: Option<&str>) -> Result<bool, String> {
    let refuse = |why: &str| format!("{} {why}. It is left as it is.", path.display());
    let (before, mode) = match fs::symlink_metadata(path) {
        Err(e) if e.kind() == ErrorKind::NotFound => (None, 0o600),
        Err(e) => return Err(wrong("hooks.json")(e)),
        Ok(m) if m.is_symlink() => return Err(refuse("is a link: change the file it points to by hand")),
        Ok(m) if !m.is_file() || m.len() > HOOKS_BYTES => return Err(refuse("is not a file of at most 1 MiB")),
        Ok(m) => (Some(fs::read(path).map_err(wrong("hooks.json"))?), own::mode(&m)),
    };
    let mut doc: Value = match &before { Some(all) => serde_json::from_slice(all).map_err(|_| refuse("is not valid JSON"))?, None => json!({}) };
    let old = doc.clone();
    let top = doc.as_object_mut().ok_or_else(|| refuse("is not a hooks file"))?;
    if add.is_none() && !top.contains_key("hooks") { return Ok(false); }
    let events = top.entry("hooks").or_insert_with(|| json!({})).as_object_mut().ok_or_else(|| refuse("is not a hooks file"))?;
    for event in ["PreToolUse", "PostToolUse"] {
        let mut took = false;
        if let Some(groups) = events.get_mut(event) {
            let groups = groups.as_array_mut().ok_or_else(|| refuse("is not a hooks file"))?;
            if add.is_some_and(|line| groups.iter().any(|g| g["hooks"].as_array().is_some_and(|all| all.iter().any(|h| h["command"] == line)))) { continue; }
            groups.retain_mut(|group| {
                let Some(entries) = group.get_mut("hooks").and_then(Value::as_array_mut) else { return true };
                let count = entries.len();
                entries.retain(|entry| !ours(entry));
                let lost = entries.len() != count;
                took |= lost;
                !(lost && entries.is_empty())
            });
        }
        match add {
            Some(line) => if let Some(groups) = events.entry(event).or_insert_with(|| json!([])).as_array_mut() {
                groups.push(json!({ "matcher": "Bash", "hooks": [{ "type": "command", "command": line, "timeout": 5 }] }));
            },
            None => if took && events[event].as_array().is_some_and(Vec::is_empty) { events.shift_remove(event); },
        }
    }
    if doc == old { return Ok(false); }
    replace(path, before.as_deref(), &doc, mode)?;
    Ok(true)
}

fn replace(path: &Path, before: Option<&[u8]>, doc: &Value, mode: u32) -> Result<(), String> {
    let text = before.map(String::from_utf8_lossy).unwrap_or_default();
    let indent = text.lines().map(|line| &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]).find(|i| !i.is_empty()).unwrap_or("  ");
    let mut body = vec![];
    let mut writer = serde_json::Serializer::with_formatter(&mut body, serde_json::ser::PrettyFormatter::with_indent(indent.as_bytes()));
    serde::Serialize::serialize(doc, &mut writer).map_err(|_| "hooks.json could not be written".to_string())?;
    body.push(b'\n');
    if body.len() as u64 > HOOKS_BYTES { return Err("hooks.json would pass 1 MiB. It is left as it is.".into()); }
    let folder = path.parent().ok_or("hooks.json has no folder")?;
    fs::create_dir_all(folder).map_err(wrong("the folder of hooks.json"))?;
    let write = |to: &Path, all: &[u8]| own::private(File::options().write(true).create_new(true), mode).open(to)
        .and_then(|mut f| { own::set(&f, mode)?; f.write_all(all)?; f.sync_all() });
    if let Some(all) = before { write(&folder.join(format!("hooks.json.petrunner-{}.bak", millis())), all).map_err(wrong("no backup, so nothing is changed"))?; }
    let new = folder.join(format!("hooks.json.petrunner-{}.tmp", std::process::id()));
    let done = write(&new, &body).map_err(wrong("hooks.json")).and_then(|()| {
        if fs::read(path).ok().as_deref() != before { return Err("hooks.json changed meanwhile. Try again.".into()); }
        fs::rename(&new, path).map_err(wrong("hooks.json"))
    });
    if done.is_err() { let _ = fs::remove_file(&new); }
    done
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    thread_local! { pub static READS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) }; }
    fn reads() -> u32 { READS.with(|reads| reads.replace(0)) }

    const SECRET: &str = "XSECRETX";
    type Heard = Arc<Mutex<Vec<Said>>>;
    type Wants = Arc<Mutex<Option<SyncSender<String>>>>;

    fn place(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("pr-fb-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        folder
    }

    fn follow(marker: Option<PathBuf>, state: bool, text: bool) -> (Follow<impl FnMut(Event) -> bool>, Heard, Wants) {
        let (heard, wants) = (Heard::default(), Wants::default());
        let (into, keep) = (heard.clone(), wants.clone());
        let follow = Follow::new(marker, move |event| {
            match event {
                Event::Joined { id, from, reply } => {
                    assert_eq!((id, from.as_str()), (LINK, "freebuff"));
                    reply.send(words::write(&Reply::Want { state, text })).unwrap();
                    *keep.lock().unwrap() = Some(reply);
                }
                Event::Said { said, .. } => into.lock().unwrap().push(said),
                Event::Left { .. } => into.lock().unwrap().push(Said::Close { s: "left".into() }),
            }
            true
        });
        (follow, heard, wants)
    }

    fn lines(heard: &Heard) -> Vec<String> {
        heard.lock().unwrap().drain(..).map(|said| {
            let desk = |s: &str| if s == "freebuff-desktop" { "desk " } else { assert_eq!(s, "freebuff"); "" };
            match said {
                Said::Open { s, name } => format!("{}open {name}", desk(&s)),
                Said::Typed { s } => format!("{}typed", desk(&s)),
                Said::State { s, e } => format!("{}{e}", desk(&s)),
                Said::Text { s, text } => format!("{}text {text}", desk(&s)),
                Said::Took { id, how } => format!("took {id} {how}"),
                Said::Close { .. } => "left".into(),
                other => panic!("{other:?}"),
            }
        }).collect()
    }

    fn want(wants: &Wants, state: bool) { wants.lock().unwrap().as_ref().unwrap().send(words::write(&Reply::Want { state, text: true })).unwrap(); }

    fn call(event: &str, response: &str) -> String {
        format!(r#"{{"hook_event_name":"{event}","tool_name":"Bash","tool_input":{{"command":"cat {SECRET}.env","file_path":"{SECRET}"}},"cwd":"/home/{SECRET}/my-project"{response}}}"#)
    }

    #[test]
    fn a_hook_says_only_run_and_idle() {
        let post = |code: i32| format!(r#","tool_response":[{{"type":"json","value":{{"command":"{SECRET}","stdout":"{SECRET}","stderr":"{SECRET}","exitCode":{code}}}}}]"#);
        let said = |input: String| called(input.as_bytes()).map(|s| words::write(&s));
        for (input, e) in [(call("PreToolUse", ""), "run"), (call("PostToolUse", &post(0)), "idle"), (call("PostToolUse", &post(1)), "idle"), (call("PostToolUse", &post(127)), "idle"), (call("PostToolUse", r#","tool_response":null"#), "idle")] {
            assert_eq!(said(input), Some(format!("{{\"t\":\"hook\",\"name\":\"my-project\",\"e\":\"{e}\"}}\n")));
        }
        let huge = call("PostToolUse", &format!(r#","tool_response":"{}""#, "x".repeat(INPUT_BYTES as usize)));
        for broken in ["".into(), "{".into(), "[1]".into(), call("Stop", ""), call("PreToolUse", "").replace("Bash", "Read"), huge] {
            assert_eq!(said(broken), None);
        }
    }

    #[test]
    fn a_hook_is_passed_on_only_as_she_wants() {
        let now = Instant::now();
        let (mut f, heard, wants) = follow(None, true, false);
        f.hook("p".into(), "run", now);
        f.hook("p".into(), "idle", now);
        f.hook("p".into(), "failed", now);
        assert_eq!(lines(&heard), ["desk open p", "desk typed", "desk run", "desk open p", "desk idle", "desk open p", "desk idle"]);
        wants.lock().unwrap().as_ref().unwrap().send(r#"{"t":"prompt","s":"freebuff","id":7,"text":"rm it"}"#.into()).unwrap();
        f.tick(now);
        assert_eq!(lines(&heard), ["took 7 no"]);
        f.hook("p".into(), "run", now);
        lines(&heard);
        f.tick(now + QUIET);
        assert_eq!(lines(&heard), ["left"]);
        assert!(f.link.is_none() && !f.state && !f.text && f.sessions.iter().all(Option::is_none) && f.chat.running.is_none(), "nothing is left over");

        let (mut f, heard, wants) = follow(None, false, false);
        f.hook("p".into(), "run", now);
        f.tick(now);
        assert_eq!(lines(&heard), [""; 0]);
        want(&wants, true);
        f.tick(now);
        assert_eq!(lines(&heard), ["desk open p", "desk typed", "desk run"]);
    }

    fn chat(root: &Path, project: &str, when: &str, messages: &str) -> PathBuf {
        let folder = root.join("projects").join(project).join("chats").join(when);
        fs::create_dir_all(&folder).unwrap();
        let (new, file) = (folder.join("new.tmp"), folder.join("chat-messages.json"));
        fs::write(&new, messages).unwrap();
        fs::rename(&new, &file).unwrap();
        file
    }

    fn talk(id: u128, block: &str, more: &str) -> String {
        format!(r#"[{{"id":"user-1","variant":"user","content":"{SECRET} prompt","blocks":[],"textAttachments":[{{"content":"{SECRET}"}}]}},
            {{"id":"ai-{id}-ab","variant":"ai","content":"{SECRET}","blocks":[
              {{"type":"text","textType":"reasoning","content":"{SECRET} thought"}},
              {{"type":"text","content":"{SECRET} before the tool"}},
              {{"type":"tool","toolCallId":"t1","toolName":"run_terminal_command","input":{{"command":"{SECRET}"}},"output":"{SECRET}"}},
              {{"type":"agent","status":"complete","content":"{SECRET} helper","blocks":[{{"type":"text","content":"{SECRET}"}}]}},
              {block}]{more}}},
            {{"id":"sys-1","variant":"ai","content":"{SECRET}"}}]"#)
    }

    const ASKING: &str = r#"{"type":"tool","toolCallId":"t2","toolName":"ask_user","input":{"questions":[{"question":"q","options":[]}]}}"#;
    const ANSWERED: &str = r#"{"type":"ask-user","toolCallId":"t2","questions":[{"question":"q","options":[]}],"answers":[{"questionIndex":0,"selectedOption":"a"}]}"#;
    const RUNS: &str = r#"{"type":"tool","toolCallId":"t3","toolName":"run_terminal_command","input":{}}"#;
    const SAYS: &str = r#"{"type":"text","content":"All good."}"#;
    const NEXT: &str = r#"{"type":"tool","toolCallId":"t4","toolName":"suggest_followups","input":{"followups":[{"prompt":"more"}]},"output":"ok"}"#;
    const DONE: &str = r#","isComplete":true"#;

    struct Desk<E> { folder: PathBuf, root: PathBuf, marker: PathBuf, f: Follow<E>, heard: Heard, wants: Wants, now: Instant }

    impl<E: FnMut(Event) -> bool> Desk<E> {
        fn on(&self) { fs::write(&self.marker, self.root.as_os_str().as_encoded_bytes()).unwrap(); }
        fn tick(&mut self, after: Duration) -> Vec<String> {
            self.now += after;
            self.f.tick(self.now);
            lines(&self.heard)
        }
        fn saved(&mut self, id: u128, block: &str, more: &str) -> Vec<String> {
            chat(&self.root, "proj", "c1", &talk(id, block, more));
            self.tick(RESCAN)
        }
    }

    fn desk(name: &str, state: bool, text: bool) -> Desk<impl FnMut(Event) -> bool + use<>> {
        let folder = place(name);
        let (root, marker) = (folder.join("manicode"), folder.join("on"));
        fs::create_dir_all(&root).unwrap();
        let (f, heard, wants) = follow(Some(marker.clone()), state, text);
        let mut desk = Desk { folder, root, marker, f, heard, wants, now: Instant::now() };
        desk.on();
        assert_eq!(desk.tick(TICK), [""; 0]);
        reads();
        desk
    }

    #[test]
    fn a_turn_from_the_chat_file_and_nothing_secret_with_it() {
        for (n, (state, text, end)) in [(false, true, &[][..]), (true, false, &["open proj", "done"]), (true, true, &["open proj", "text All good.", "done"])].into_iter().enumerate() {
            let mut d = desk(&format!("turn{n}"), state, text);
            let _ = fs::remove_file(&d.marker);
            assert_eq!(d.saved(1, SAYS, DONE), [""; 0], "off");
            assert_eq!(reads(), 0, "off: the file is not opened");
            d.on();
            assert_eq!(d.tick(TICK), [""; 0]);
            let id = millis() + 1000;
            let wanted = |all: &[&str]| all.iter().filter(|_| state).map(|s| s.to_string()).collect::<Vec<_>>();
            assert_eq!(d.saved(id, r#"{"type":"tool","toolName":"str_replace"}"#, ""), wanted(&["open proj", "typed", "write"]));
            assert_eq!(d.saved(id, ASKING, ""), wanted(&["open proj", "wait"]));
            assert_eq!(d.saved(id, ANSWERED, ""), wanted(&["open proj", "think"]));
            assert_eq!(d.saved(id, RUNS, ""), wanted(&["open proj", "run"]));
            reads();
            assert_eq!(d.tick(TICK), [""; 0]);
            assert_eq!(reads(), 0, "an unchanged file is not opened again");
            assert_eq!(d.saved(id, &format!("{SAYS},{NEXT}"), DONE), end);
            assert_eq!(reads(), u32::from(state), "not chosen: the file is not opened");
            assert_eq!(d.saved(id, SAYS, r#","isComplete":true,"credits":1"#), [""; 0], "once a turn");
            fs::remove_dir_all(d.folder).unwrap();
        }
    }

    #[test]
    fn an_old_chat_neither_joins_nor_speaks() {
        let folder = place("first");
        let (root, marker) = (folder.join("manicode"), folder.join("on"));
        fs::create_dir_all(&root).unwrap();
        chat(&root, "proj", "c1", &talk(1, SAYS, DONE));
        fs::write(&marker, root.as_os_str().as_encoded_bytes()).unwrap();
        let (mut f, heard, _wants) = follow(Some(marker), true, true);
        let mut now = Instant::now();
        f.tick(now);
        now += TICK;
        f.tick(now);
        assert!(f.link.is_none() && lines(&heard).is_empty(), "a finished chat from before is no sign");
        chat(&root, "proj", "c1", &talk(1, SAYS, DONE));
        now += RESCAN;
        f.tick(now);
        assert!(f.link.is_some() && lines(&heard).is_empty(), "saved again: it joins, and the old answer stays unsaid");
        fs::remove_dir_all(folder).unwrap();

        let mut d = desk("aged", true, true);
        let file = chat(&d.root, "proj", "c1", &talk(millis() + 1000, RUNS, ""));
        File::options().write(true).open(&file).unwrap().set_modified(SystemTime::now() - QUIET - TICK).unwrap();
        assert_eq!(d.tick(RESCAN), [""; 0], "a file that has not changed for long");
        assert!(d.f.link.is_none());
        assert_eq!(d.saved(millis() + 1000, RUNS, ""), ["open proj", "typed", "run"]);
        let newer = chat(&d.root, "other", "c2", &talk(millis() + 2000, RUNS, ""));
        File::options().write(true).open(newer).unwrap().set_modified(SystemTime::now() + TICK).unwrap();
        assert_eq!(d.tick(TICK), [""; 0], "other chats are looked for only every five seconds");
        assert_eq!(d.tick(RESCAN), ["open other", "typed", "run"]);
        fs::remove_dir_all(d.folder).unwrap();
    }

    #[test]
    fn off_or_elsewhere_in_a_turn() {
        let mut d = desk("off", true, true);
        assert_eq!(d.saved(millis() + 1000, ASKING, ""), ["open proj", "typed", "wait"]);
        fs::remove_file(&d.marker).unwrap();
        assert_eq!(d.tick(TICK), ["open proj", "idle"]);
        assert_eq!(d.tick(TICK), [""; 0]);
        fs::remove_dir_all(d.folder).unwrap();

        let mut d = desk("away", true, true);
        let id = millis() + 1000;
        assert_eq!(d.saved(id, RUNS, ""), ["open proj", "typed", "run"]);
        want(&d.wants, false);
        assert_eq!(d.saved(id, SAYS, DONE), [""; 0]);
        std::thread::sleep(Duration::from_millis(1100));
        want(&d.wants, true);
        assert_eq!(d.tick(TICK), ["open proj", "idle"], "an answer long over is not said late");
        assert_eq!(d.tick(RESCAN), [""; 0]);
        want(&d.wants, false);
        let during = millis();
        assert_eq!(d.saved(during, SAYS, DONE), [""; 0]);
        std::thread::sleep(Duration::from_millis(5));
        want(&d.wants, true);
        assert_eq!(d.tick(TICK), ["open proj", "idle"], "nor one that began and ended meanwhile");
        want(&d.wants, false);
        assert_eq!(d.saved(millis() + 5000, RUNS, ""), [""; 0]);
        want(&d.wants, true);
        assert_eq!(d.tick(TICK), ["open proj", "idle", "open proj", "typed", "run"], "a turn still open shows again");
        fs::remove_dir_all(d.folder).unwrap();
    }

    #[test]
    fn desktop_and_terminal_do_not_overwrite_each_other() {
        let mut d = desk("both", true, true);
        let id = millis() + 1000;
        assert_eq!(d.saved(id, ASKING, ""), ["open proj", "typed", "wait"]);
        d.f.hook("other".into(), "run", d.now);
        d.f.hook("other".into(), "idle", d.now);
        assert_eq!(lines(&d.heard), ["desk open other", "desk run", "desk open other", "desk idle"], "no typed: the waiting turn stays on show");
        assert_eq!(d.saved(id, SAYS, DONE), ["open proj", "text All good.", "done"]);
        d.f.hook("other".into(), "run", d.now);
        assert_eq!(lines(&d.heard), ["desk open other", "desk typed", "desk run"]);
        want(&d.wants, false);
        d.tick(TICK);
        want(&d.wants, true);
        assert_eq!(d.tick(TICK), ["open proj", "idle", "desk open other", "desk typed", "desk run"]);
        d.tick(QUIET - RESCAN);
        d.f.hook("third".into(), "idle", d.now);
        lines(&d.heard);
        fs::remove_dir_all(d.folder).unwrap();
    }

    #[test]
    fn a_session_that_hears_no_more_goes_idle_while_the_other_is_at_work() {
        let mut d = desk("stale", true, true);
        assert_eq!(d.saved(millis() + 1000, RUNS, ""), ["open proj", "typed", "run"]);
        d.tick(QUIET - TICK);
        d.f.hook("other".into(), "idle", d.now);
        lines(&d.heard);
        assert_eq!(d.tick(TICK), ["open proj", "idle"]);
        assert!(d.f.chat.running.is_none());
        d.f.hook("other".into(), "run", d.now);
        assert_eq!(lines(&d.heard), ["desk open other", "desk typed", "desk run"]);
        fs::remove_dir_all(d.folder).unwrap();
    }

    #[test]
    fn how_a_turn_ends() {
        let end = |block: &str, more: &str| turn(talk(5, block, more).as_bytes(), true).unwrap().unwrap();
        let ok = end(r#"{"type":"text","content":"a"},{"type":"text","textType":"reasoning","content":"no"},{"type":"text","content":"b"}"#, DONE);
        assert_eq!((ok.end, ok.answer.as_deref()), (Some("done"), Some("a\nb")));
        let usual = end(&format!("{SAYS},{NEXT}"), DONE);
        assert_eq!((usual.end, usual.answer.as_deref()), (Some("done"), Some("All good.")), "suggestions stand after the answer");
        assert_eq!((end(ASKING, "").doing, end(ANSWERED, "").doing), ("wait", "think"));
        let failed = end(SAYS, &format!(r#","isComplete":true,"userError":"{SECRET}""#));
        assert_eq!((failed.end, failed.answer), (Some("failed"), None));
        let stopped = end(r#"{"type":"text","content":"a\n\n[response interrupted]"}"#, DONE);
        assert_eq!((stopped.end, stopped.answer), (Some("idle"), None));
        let long = end(&format!(r#"{{"type":"text","content":"{}"}}"#, "é".repeat(9000)), DONE);
        assert_eq!(long.answer.unwrap().chars().count(), ANSWER);
        assert_eq!(turn(b"[]", true), Ok(None));
        for half in ["", "[{\"id\":\"a", "\0\0\0"] { assert_eq!(turn(half.as_bytes(), true), Err(Trouble::Half), "{half:?}"); }
        for other in ["{}", "null", "[1]", "[{\"role\":\"assistant\"}]", "[{\"id\":\"ai-1\",\"variant\":\"ai\",\"blocks\":{}}]", "[{\"id\":\"ai-1\",\"variant\":\"ai\",\"blocks\":[5]}]"] {
            assert_eq!(turn(other.as_bytes(), true), Err(Trouble::Unknown), "{other}");
        }
    }

    #[test]
    fn huge_vanished_changed_linked_and_foreign_chats() {
        let mut d = desk("odd", true, true);
        let file = chat(&d.root, "proj", "c1", &talk(millis() + 1000, RUNS, ""));
        assert_eq!(d.tick(RESCAN), ["open proj", "typed", "run"]);
        let (me, other) = (own::me(), own::me() + 1);
        assert_eq!((newest(&d.root, me), newest(&d.root, other)), (Some(file.clone()), None), "of another user");
        assert!(read(&file, me).is_ok() && read(&file, other).is_err());
        fs::write(&file, "[{\"id\"").unwrap();
        assert_eq!(d.tick(TICK), [""; 0], "half written");
        fs::write(&file, "{\"version\":2}").unwrap();
        assert_eq!(d.tick(TICK), ["open proj", "idle"], "a format she does not know");
        fs::write(&file, vec![b' '; CHAT_BYTES as usize + 1]).unwrap();
        assert_eq!(read(&file, me), Err(Trouble::Big));
        fs::remove_file(&file).unwrap();
        assert_eq!(d.tick(TICK), [""; 0], "vanished");

        #[cfg(unix)]
        {
            let outside = d.folder.join("outside");
            let secret = chat(&outside, "p", "c", "[]");
            std::os::unix::fs::symlink(&secret, &file).unwrap();
            assert_eq!(newest(&d.root, me), None, "a linked file");
            assert!(read(&file, me).is_err());
            std::os::unix::fs::symlink(outside.join("projects/p"), d.root.join("projects/q")).unwrap();
            assert_eq!(newest(&d.root, me), None, "a linked project");
            fs::create_dir_all(d.root.join("projects/r")).unwrap();
            std::os::unix::fs::symlink(outside.join("projects/p/chats"), d.root.join("projects/r/chats")).unwrap();
            assert_eq!(newest(&d.root, me), None, "a linked chats folder");
        }
        fs::remove_dir_all(d.folder).unwrap();
    }

    fn file(path: &Path) -> Value { serde_json::from_slice(&fs::read(path).unwrap()).unwrap() }
    fn beside(path: &Path, end: &str) -> usize { fs::read_dir(path.parent().unwrap()).unwrap().filter(|f| f.as_ref().unwrap().file_name().to_string_lossy().ends_with(end)).count() }

    #[test]
    fn hooks_are_added_beside_others_and_taken_out_alone() {
        let folder = place("hooks");
        let path = folder.join(".agents/hooks.json");
        let line = hook_command(Path::new("/opt/my tools/petrunner")).unwrap();
        #[cfg(target_os = "linux")]
        assert_eq!(line, r#"b='/opt/my tools/petrunner'; p="$b/local/petrunner"; [ -x "$p" ] || p=$(printf '%s\n' "$b"/[0-9]*/petrunner | sort -V | tail -n 1); "$p" hook freebuff >/dev/null 2>&1 || true"#);
        #[cfg(unix)]
        for bad in ["/it's/petrunner", "/ü/petrunner", "/a\nb", "/nine         spaces"] { assert!(hook_command(Path::new(bad)).is_err(), "{bad:?}"); }
        assert!(hook_command(Path::new("/eight        spaces")).is_ok());
        assert_eq!(hooks(&path, None), Ok(false));
        assert!(!path.exists(), "nothing to take out, nothing is made");
        assert_eq!(hooks(&path, Some(&line)), Ok(true));
        let entry = json!([{ "matcher": "Bash", "hooks": [{ "type": "command", "command": line, "timeout": 5 }] }]);
        assert_eq!(file(&path), json!({ "hooks": { "PreToolUse": entry, "PostToolUse": entry } }));
        assert_eq!(beside(&path, ".bak"), 0, "there was nothing to keep");

        let mine = "{\n\t\"zeta\": 1,\n\t\"hooks\": {\n\t\t\"Stop\": [{\"hooks\": [{\"type\": \"command\", \"command\": \"a\"}]}],\n\t\t\"PreToolUse\": [{\"matcher\": \"Bash\", \"more\": null, \"hooks\": [{\"type\": \"command\", \"command\": \"b\"}]}, {\"hooks\": []}]\n\t},\n\t\"alpha\": [2.5, \"é\"]\n}\n";
        fs::write(&path, mine).unwrap();
        own::set(&File::open(&path).unwrap(), 0o640).unwrap();
        let mine_value = file(&path);
        assert_eq!(hooks(&path, Some(&line)), Ok(true));
        let both = file(&path);
        assert_eq!(both["hooks"]["PreToolUse"].as_array().unwrap()[..2], mine_value["hooks"]["PreToolUse"].as_array().unwrap()[..]);
        assert_eq!(both["hooks"]["PreToolUse"][2]["hooks"][0]["command"], line.as_str());
        assert_eq!((&both["hooks"]["Stop"], &both["zeta"], &both["alpha"]), (&mine_value["hooks"]["Stop"], &mine_value["zeta"], &mine_value["alpha"]));
        let written = fs::read_to_string(&path).unwrap();
        assert!(written.find("zeta") < written.find("Stop") && written.find("Stop") < written.find("alpha") && written.contains("\n\t\"hooks\""), "order and indent: {written}");
        assert_eq!(own::mode(&fs::metadata(&path).unwrap()), if cfg!(unix) { 0o640 } else { 0 });
        let kept = fs::read_dir(path.parent().unwrap()).unwrap().map(|f| f.unwrap().path()).find(|p| p.extension().is_some_and(|e| e == "bak")).unwrap();
        assert_eq!(fs::read_to_string(kept).unwrap(), mine, "the backup");
        assert_eq!(hooks(&path, Some(&line)), Ok(false), "twice changes nothing");
        #[cfg(unix)]
        assert_eq!(hooks(&path, Some(&line.replace("my tools", "new"))), Ok(true), "a moved program");
        assert_eq!(file(&path)["hooks"]["PreToolUse"].as_array().unwrap().len(), 3);
        assert_eq!(hooks(&path, None), Ok(true));
        assert_eq!(file(&path), mine_value);
        assert_eq!(beside(&path, ".tmp"), 0);

        let guarded = json!({ "hooks": { "PreToolUse": [{ "matcher": "Bash", "hooks": [{ "type": "command", "command": line.replace("; p=", "; my-guard; p=") }] }] } });
        fs::write(&path, serde_json::to_vec(&guarded).unwrap()).unwrap();
        assert_eq!(hooks(&path, None), Ok(false), "a line someone made their own is not ours");

        fs::write(&path, "{\"mine\":1}").unwrap();
        for before in [Some(&b"{}"[..]), None] {
            let why = replace(&path, before, &json!({}), 0o600).unwrap_err();
            assert!(why.contains("changed meanwhile"), "{why}");
            assert_eq!((fs::read_to_string(&path).unwrap(), beside(&path, ".tmp")), ("{\"mine\":1}".into(), 0));
        }
        for big in [format!("{{\"a\":\"{}\"}}", "x".repeat(HOOKS_BYTES as usize)), format!("{{\"a\":[{}1]}}", "1,".repeat(300_000)), format!("{{}}{}", " ".repeat(HOOKS_BYTES as usize))] {
            fs::write(&path, &big).unwrap();
            let why = hooks(&path, Some(&line)).unwrap_err();
            assert!(why.contains("1 MiB"), "{why}");
            assert!(fs::read_to_string(&path).unwrap() == big);
        }

        for broken in ["{", "[]", "{\"hooks\":[]}", "{\"hooks\":{\"PreToolUse\":{}}}", "// c\n{}"] {
            fs::write(&path, broken).unwrap();
            assert!(hooks(&path, Some(&line)).is_err() && hooks(&path, None).is_err() || broken == "[]" && hooks(&path, Some(&line)).is_err(), "{broken}");
            assert_eq!(fs::read_to_string(&path).unwrap(), broken);
        }
        #[cfg(unix)]
        {
            fs::remove_file(&path).unwrap();
            fs::write(folder.join("dotfile"), "{}").unwrap();
            std::os::unix::fs::symlink(folder.join("dotfile"), &path).unwrap();
            assert!(hooks(&path, Some(&line)).is_err(), "a link");
            assert_eq!(fs::read_to_string(folder.join("dotfile")).unwrap(), "{}");
        }
        fs::remove_dir_all(folder).unwrap();
    }
}
