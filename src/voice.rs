use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use petrunner::{Speaker, link};
use serde_json::{Value, json};
use std::collections::VecDeque;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, mpsc};
use std::time::{Duration, Instant};

pub const IDLE: Duration = Duration::from_secs(600);
pub const WAIT: Duration = Duration::from_secs(60);
const WARM: Duration = Duration::from_secs(110);
const REPLY: u64 = 16 << 20;
const STEP: Duration = Duration::from_millis(10);
const EARS: &str = "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8";
const LIGHT: &str = "sherpa-onnx-supertonic-3-tts-int8-2026-05-11";
#[cfg(unix)]
const UNFETCHED: &str = "My voice files are missing. Run get-voices.sh in my folder.";
#[cfg(windows)]
const UNFETCHED: &str = "My voice files are missing. Run get-voices.cmd in my folder.";

#[derive(Clone)]
pub struct Files { pub program: PathBuf, pub speech: PathBuf, pub voice4: PathBuf }

impl Files {
    pub fn find() -> Files {
        let set = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
        #[cfg(unix)]
        let data = set("XDG_DATA_HOME").or_else(|| set("HOME").map(|home| home.join(".local/share")));
        #[cfg(windows)]
        let data = set("LOCALAPPDATA").or_else(|| set("USERPROFILE").map(|home| home.join(r"AppData\Local")));
        let data = data.unwrap_or_default().join("netrunner");
        let program = std::env::current_exe().map(|exe| exe.with_file_name(format!("nr-voice{}", std::env::consts::EXE_SUFFIX))).unwrap_or_default();
        Files { program, speech: data.join("speech"), voice4: data.join("voice4") }
    }
    pub fn missing(&self) -> Option<&'static str> {
        if !self.program.is_file() { return Some("My voice program, nr-voice, has to lie beside me."); }
        let models = [EARS, LIGHT].iter().all(|model| self.speech.join(model).is_dir());
        (!models).then_some(UNFETCHED)
    }
    pub fn voice4(&self) -> bool { cfg!(target_os = "linux") && self.voice4.join("libnr-voice4.so").is_file() }
}

#[derive(Debug, PartialEq)]
pub enum Heard { Mouth { seq: u64, ms: u64, track: String }, Done { seq: u64 }, Gave, Mute }

struct Line { seq: u64, speaker: Speaker, mood: Option<&'static str>, lines: Vec<String> }
enum Do { Say(Line), Prepare(Speaker), Wake(Speaker), Off }

struct Shared { on: AtomicBool, live: AtomicU64, volume: AtomicU32, child: Mutex<Option<std::process::Child>> }

pub struct Voice { tell: mpsc::Sender<Do>, shared: Arc<Shared> }

pub const HEARD: usize = 4000;

pub struct Ear { tell: mpsc::Sender<Option<(u64, Vec<f32>)>>, shared: Arc<Shared> }

impl Ear {
    pub fn start(files: Files, wait: Duration, idle: Duration, heard: impl Fn(u64, Option<String>) + Send + 'static) -> Ear {
        let shared = Arc::new(Shared { on: AtomicBool::new(true), live: AtomicU64::new(0), volume: AtomicU32::new(0), child: Mutex::new(None) });
        let (tell, told) = mpsc::channel::<Option<(u64, Vec<f32>)>>();
        let held = shared.clone();
        let worker = move || {
            let mut child: Option<Child> = None;
            loop {
                match told.recv_timeout(idle) {
                    Ok(None) => if child.is_none() || ended(&held) {
                        drop(child.take());
                        child = Child::start(&files, &held, true).ok();
                    },
                    Ok(Some((n, samples))) => {
                        let mut words = None;
                        for _ in 0..2 {
                            if child.is_none() { child = Child::start(&files, &held, true).ok(); }
                            match child.as_mut().ok_or(()).and_then(|child| hear(child, n, &samples, wait)) {
                                Ok(said) => { words = said; break; }
                                Err(()) => child = None,
                            }
                        }
                        heard(n, words);
                    }
                    Err(mpsc::RecvTimeoutError::Timeout) => child = None,
                    Err(mpsc::RecvTimeoutError::Disconnected) => return,
                }
            }
        };
        if let Err(e) = std::thread::Builder::new().name("ear".into()).spawn(worker) { eprintln!("petrunner: no ear: {}", e.kind()); }
        Ear { tell, shared }
    }
    pub fn wake(&self) { let _ = self.tell.send(None); }
    pub fn hear(&self, n: u64, samples: Vec<f32>) { let _ = self.tell.send(Some((n, samples))); }
    pub fn gone(&self) -> bool { ended(&self.shared) }
}

fn ended(shared: &Shared) -> bool { lock(&shared.child).as_mut().is_some_and(|child| !matches!(child.try_wait(), Ok(None))) }

fn hear(child: &mut Child, id: u64, samples: &[f32], wait: Duration) -> Result<Option<String>, ()> {
    let pcm = data_encoding::BASE64.encode(&samples.iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>());
    writeln!(child.into, "{}", json!({ "id": id, "op": "hear", "pcm": pcm })).map_err(drop)?;
    let end = Instant::now() + wait;
    loop {
        let reply = child.replies.recv_timeout(end.saturating_duration_since(Instant::now())).map_err(drop)?;
        if reply["id"] == id { return Ok(reply["text"].as_str().map(|text| text.chars().take(HEARD).collect())); }
    }
}

impl Voice {
    pub fn start(files: Files, wait: Duration, idle: Duration, volume: u32, heard: impl Fn(Heard) + Send + 'static) -> Voice {
        let shared = Arc::new(Shared { on: AtomicBool::new(true), live: AtomicU64::new(0), volume: AtomicU32::new(volume), child: Mutex::new(None) });
        let (tell, told) = mpsc::channel();
        let worker = Worker { files, wait, shared: shared.clone(), child: None, broken: false, used: None, asked: 0, sound: None, mute: false, heard: Box::new(heard) };
        if let Err(e) = std::thread::Builder::new().name("voice".into()).spawn(move || worker.run(told, idle)) { eprintln!("petrunner: no voice: {}", e.kind()); }
        Voice { tell, shared }
    }
    pub fn say(&self, seq: u64, speaker: Speaker, said: &str) {
        self.shared.on.store(true, SeqCst);
        self.shared.live.store(seq, SeqCst);
        let lines = nr_rules::pieces(&said.replace('\n', " "));
        let _ = self.tell.send(Do::Say(Line { seq, speaker, mood: mood(said), lines }));
    }
    pub fn prepare(&self, speaker: Speaker) {
        self.shared.on.store(true, SeqCst);
        let _ = self.tell.send(Do::Prepare(speaker));
    }
    pub fn wake(&self, speaker: Speaker) { let _ = self.tell.send(Do::Wake(speaker)); }
    pub fn stop(&self) { self.shared.live.store(0, SeqCst); }
    pub fn off(&self) {
        self.stop();
        self.shared.on.store(false, SeqCst);
        if let Some(child) = lock(&self.shared.child).as_mut() { let _ = child.kill(); }
        let _ = self.tell.send(Do::Off);
    }
    pub fn volume(&self, volume: u32) { self.shared.volume.store(volume, SeqCst); }
}

pub fn mood(said: &str) -> Option<&'static str> {
    let low = said.to_lowercase().replace('’', "'").replace(". ", "\n").replace("! ", "\n").replace("? ", "?\n");
    let mut sure = vec![];
    for sentence in low.split('\n').filter(|sentence| !sentence.trim_end().ends_with('?')) {
        let (mut turned, mut before) = (false, "");
        for word in sentence.split(|c: char| !c.is_alphanumeric() && c != '\'').filter(|w| !w.is_empty()) {
            if !turned && !matches!(before, "0" | "zero") { sure.push(word); }
            turned |= matches!(word, "no" | "not" | "nothing" | "never" | "none" | "without" | "cannot" | "if" | "unless" | "until" | "when" | "once" | "whether" | "how") || word.ends_with("n't");
            before = word;
        }
    }
    let has = |list: &[&str]| sure.iter().any(|w| list.contains(w));
    let good = has(&["done", "fixed", "passed", "passes", "pass", "works", "ready", "success", "succeeded"]);
    let bad = has(&["sorry", "unfortunately", "failed", "fails", "fail", "cannot", "can't", "couldn't"]);
    if good && bad { None }
    else if bad { Some("sorry") }
    else if has(&["surprise", "surprisingly", "unexpected", "unexpectedly", "strange", "weird"]) { Some("surprised") }
    else if has(&["careful", "warning", "caution", "danger", "delete", "deleted", "irreversible"]) { Some("calm") }
    else if good { Some("happy") }
    else { None }
}

struct Clip { samples: Vec<f32>, rate: u32, mouth: String }
type Wave = Option<Clip>;
enum End { Gone, Off }

struct Child { into: std::process::ChildStdin, replies: mpsc::Receiver<Value>, shared: Arc<Shared> }

impl Child {
    fn start(files: &Files, shared: &Arc<Shared>, hears: bool) -> std::io::Result<Child> {
        let mut command = Command::new(&files.program);
        command.arg(&files.speech);
        if !hears { command.arg("--raised"); }
        if hears || files.voice4() { command.arg("--voice4").arg(&files.voice4); }
        #[cfg(windows)]
        std::os::windows::process::CommandExt::creation_flags(&mut command, windows_sys::Win32::System::Threading::CREATE_NO_WINDOW);
        let mut process = command.env_clear().envs(link::env()).current_dir("/").stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn()?;
        let (Some(into), Some(out)) = (process.stdin.take(), process.stdout.take()) else { return Err(std::io::ErrorKind::BrokenPipe.into()) };
        *lock(&shared.child) = Some(process);
        let (reply, replies) = mpsc::channel();
        std::thread::Builder::new().name("nr-voice".into()).spawn(move || {
            let (mut out, mut line) = (BufReader::new(out), vec![]);
            loop {
                line.clear();
                if Read::by_ref(&mut out).take(REPLY).read_until(b'\n', &mut line).is_err() || !line.ends_with(b"\n") { break; }
                let Ok(value) = serde_json::from_slice(&line) else { break };
                if reply.send(value).is_err() { break; }
            }
        })?;
        Ok(Child { into, replies, shared: shared.clone() })
    }
}

impl Drop for Child {
    fn drop(&mut self) {
        let Some(mut process) = lock(&self.shared.child).take() else { return };
        let _ = process.kill();
        let _ = process.wait();
    }
}

fn wave(reply: &Value) -> Wave {
    let bytes = data_encoding::BASE64.decode(reply["pcm"].as_str()?.as_bytes()).ok()?;
    let rate = u32::try_from(reply["rate"].as_u64()?).ok().filter(|r| (8000..=192_000).contains(r))?;
    let samples: Vec<f32> = bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).map(|x| if x.is_finite() { x.clamp(-1., 1.) } else { 0. }).collect();
    (!samples.is_empty()).then(|| Clip { samples, rate, mouth: reply["mouth"].as_str().unwrap_or_default().into() })
}

struct Sound { _stream: cpal::Stream, rate: u32, samples: Arc<Mutex<VecDeque<f32>>>, late: Arc<AtomicU64>, lost: Arc<AtomicBool> }

fn lock<T>(held: &Mutex<T>) -> MutexGuard<'_, T> { held.lock().unwrap_or_else(PoisonError::into_inner) }

impl Sound {
    fn open(shared: &Arc<Shared>, seq: u64, rate: u32) -> Option<Sound> {
        let device = cpal::default_host().default_output_device()?;
        let (samples, late) = (Arc::new(Mutex::new(VecDeque::<f32>::new())), Arc::new(AtomicU64::new(0)));
        let lost = Arc::new(AtomicBool::new(false));
        let build = |buffer_size| {
            let (shared, samples, late, lost) = (shared.clone(), samples.clone(), late.clone(), lost.clone());
            device.build_output_stream(cpal::StreamConfig { channels: 1, sample_rate: rate, buffer_size }, move |out: &mut [f32], info: &cpal::OutputCallbackInfo| {
                let mut samples = lock(&samples);
                if shared.live.load(SeqCst) != seq { samples.clear(); }
                let loud = shared.volume.load(SeqCst).min(100) as f32 / 100.;
                for x in out { *x = samples.pop_front().map_or(0., |s| s * loud); }
                late.store(info.timestamp().playback.duration_since(info.timestamp().callback).as_millis() as u64, SeqCst);
            }, move |e: cpal::Error| if matches!(e.kind(), cpal::ErrorKind::DeviceNotAvailable | cpal::ErrorKind::BackendError | cpal::ErrorKind::StreamInvalidated) { lost.store(true, SeqCst) }, None)
        };
        let stream = build(cpal::BufferSize::Fixed(rate / 50)).or_else(|_| build(cpal::BufferSize::Default)).ok()?;
        stream.play().ok()?;
        Some(Sound { _stream: stream, rate, samples, late, lost })
    }
}

struct Worker { files: Files, wait: Duration, shared: Arc<Shared>, child: Option<Child>, broken: bool, used: Option<Instant>, asked: u64, sound: Option<Sound>, mute: bool, heard: Box<dyn Fn(Heard) + Send> }

impl Worker {
    fn run(mut self, told: mpsc::Receiver<Do>, idle: Duration) {
        loop {
            match told.recv_timeout(idle) {
                Ok(Do::Say(line)) => self.say(line),
                Ok(Do::Prepare(speaker)) => {
                    self.broken = false;
                    if matches!(self.synth("Ready.", speaker, None, None), Ok(None)) { (self.heard)(Heard::Gave); }
                }
                Ok(Do::Wake(speaker)) => if !self.broken && (self.child.is_none() || self.used.is_none_or(|used| used.elapsed() > WARM)) {
                    let _ = self.synth("Ready.", speaker, None, None);
                },
                Ok(Do::Off) => (self.child, self.broken) = (None, false),
                Err(mpsc::RecvTimeoutError::Timeout) => self.child = None,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            }
        }
    }
    fn stale(&self, seq: Option<u64>) -> bool { seq.is_some_and(|seq| self.shared.live.load(SeqCst) != seq) }

    fn say(&mut self, line: Line) {
        let seq = line.seq;
        if self.stale(Some(seq)) { return; }
        if !self.broken { self.speak(&line); }
        self.sound = None;
        (self.heard)(Heard::Done { seq });
    }
    fn speak(&mut self, line: &Line) {
        let (mut any, mut again) = (false, false);
        for text in &line.lines {
            if self.stale(Some(line.seq)) { return; }
            let Ok(wave) = self.synth(text, line.speaker, line.mood, Some(line.seq)) else { return };
            let Some(Clip { samples, rate, mouth }) = wave else { continue };
            any = true;
            if !self.drain(line.seq, &mut again) { return; }
            if self.sound.as_ref().is_none_or(|s| s.rate != rate) {
                self.sound = Sound::open(&self.shared, line.seq, rate).or_else(|| if std::mem::replace(&mut again, true) { None } else { Sound::open(&self.shared, line.seq, rate) });
            }
            let Some(sound) = &self.sound else { return self.no_sound() };
            let ms = samples.len() as u64 * 1000 / rate as u64;
            lock(&sound.samples).extend(samples);
            (self.heard)(Heard::Mouth { seq: line.seq, ms, track: mouth });
        }
        if !any && !self.stale(Some(line.seq)) { (self.heard)(Heard::Gave); }
        if !self.drain(line.seq, &mut again) { return; }
        self.mute &= !any;
        let Some(tail) = self.sound.as_ref().map(|s| Duration::from_millis(100 + s.late.load(SeqCst).min(2000))) else { return };
        let end = Instant::now() + tail;
        while Instant::now() < end && !self.stale(Some(line.seq)) { std::thread::sleep(STEP); }
    }
    fn no_sound(&mut self) {
        if !std::mem::replace(&mut self.mute, true) { (self.heard)(Heard::Mute); }
    }
    fn drain(&mut self, seq: u64, again: &mut bool) -> bool {
        let Some(mut sound) = self.sound.as_ref() else { return true };
        let length = |sound: &Sound| Duration::from_secs_f64(lock(&sound.samples).len() as f64 / sound.rate as f64) + Duration::from_secs(5);
        let mut end = Instant::now() + length(sound);
        while !lock(&sound.samples).is_empty() {
            if self.stale(Some(seq)) { return false; }
            if sound.lost.load(SeqCst) || Instant::now() > end {
                let (rest, rate) = (std::mem::take(&mut *lock(&sound.samples)), sound.rate);
                self.sound = if std::mem::replace(again, true) { None } else { Sound::open(&self.shared, seq, rate) };
                let Some(anew) = self.sound.as_ref() else { self.no_sound(); return false };
                sound = anew;
                lock(&sound.samples).extend(rest);
                end = Instant::now() + length(sound);
            }
            std::thread::sleep(STEP);
        }
        !self.stale(Some(seq))
    }

    fn synth(&mut self, text: &str, speaker: Speaker, mood: Option<&str>, seq: Option<u64>) -> Result<Wave, ()> {
        for _ in 0..2 {
            if !self.shared.on.load(SeqCst) { return Err(()); }
            if self.child.is_none() { self.child = Child::start(&self.files, &self.shared, false).ok(); }
            match self.ask(text, speaker, mood, seq) {
                Ok(wave) => { self.used = Some(Instant::now()); return Ok(wave); }
                Err(End::Off) => { self.child = None; return Err(()); }
                Err(End::Gone) => self.child = None,
            }
            if self.stale(seq) { return Err(()); }
        }
        self.broken = true;
        (self.heard)(Heard::Gave);
        Err(())
    }
    fn ask(&mut self, text: &str, speaker: Speaker, mood: Option<&str>, seq: Option<u64>) -> Result<Wave, End> {
        self.asked += 1;
        let id = self.asked;
        let child = self.child.as_mut().ok_or(End::Gone)?;
        let request = json!({ "id": id, "op": "say", "text": text, "voice": speaker, "mood": mood });
        writeln!(child.into, "{request}").map_err(|_| End::Gone)?;
        let (begin, mut cancelled) = (Instant::now(), false);
        loop {
            match child.replies.recv_timeout(STEP) {
                Ok(reply) if reply["id"] == id => return Ok(wave(&reply)),
                Ok(_) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => return Err(End::Gone),
                Err(mpsc::RecvTimeoutError::Timeout) => {}
            }
            if !self.shared.on.load(SeqCst) { return Err(End::Off); }
            if begin.elapsed() > self.wait { return Err(End::Gone); }
            if !cancelled && seq.is_some_and(|seq| self.shared.live.load(SeqCst) != seq) {
                self.asked += 1;
                writeln!(child.into, "{}", json!({ "id": self.asked, "op": "cancel" })).map_err(|_| End::Gone)?;
                (self.sound, cancelled) = (None, true);
            }
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::path::Path;

    fn stand_in(name: &str, script: &str) -> (PathBuf, Files) {
        let folder = std::env::temp_dir().join(format!("pr-voice-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let program = folder.join("nr-voice");
        let mut writer = Command::new("sh").args(["-c", "cat > \"$0\" && chmod 755 \"$0\""]).arg(&program).stdin(Stdio::piped()).spawn().unwrap();
        writeln!(writer.stdin.take().unwrap(), "#!/bin/sh\necho $$ >> \"$(dirname \"$0\")/runs\"\n{script}").unwrap();
        assert!(writer.wait().unwrap().success());
        (folder.clone(), Files { program, speech: folder.join("speech"), voice4: folder.join("voice4") })
    }
    fn heard(files: Files, idle: Duration) -> (Voice, mpsc::Receiver<Heard>) {
        let (tell, told) = mpsc::channel();
        (Voice::start(files, WAIT, idle, 80, move |h| { let _ = tell.send(h); }), told)
    }
    fn runs(folder: &Path) -> Vec<u32> { std::fs::read_to_string(folder.join("runs")).unwrap_or_default().lines().map(|l| l.parse().unwrap()).collect() }
    #[cfg(target_os = "linux")]
    fn alive(pid: u32) -> bool { std::fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.contains(") Z ")) }
    #[cfg(not(target_os = "linux"))]
    fn alive(pid: u32) -> bool { Command::new("ps").args(["-o", "stat=", "-p", &pid.to_string()]).output().is_ok_and(|out| out.stdout.first().is_some_and(|&state| state != b'Z')) }
    #[track_caller]
    fn until(what: &str, mut ok: impl FnMut() -> bool) {
        let begin = Instant::now();
        while !ok() {
            assert!(begin.elapsed() < Duration::from_secs(10), "waited for {what}");
            std::thread::sleep(STEP);
        }
    }
    const ANSWERS: &str = r#"while read -r line; do id=${line#*\"id\":}; echo "{\"id\":${id%%,*},\"error\":\"ValueError\"}"; done"#;

    #[test]
    fn a_child_that_dies_is_tried_once_more_and_then_left_alone() {
        let (folder, files) = stand_in("dies", "exit 1");
        let (voice, told) = heard(files, IDLE);
        for seq in [1, 2] {
            voice.say(seq, Speaker::Voice4, "Hello.");
            if seq == 1 { assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Gave)); }
            assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Done { seq }));
        }
        assert_eq!(runs(&folder).len(), 2, "one retry, then silent");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_child_that_died_between_answers_is_started_again() {
        let (folder, files) = stand_in("again", ANSWERS);
        let (voice, told) = heard(files, IDLE);
        voice.say(1, Speaker::Light, "Hello.");
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Gave), "it made no sound at all");
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Done { seq: 1 }));
        let first = runs(&folder)[0];
        assert!(Command::new("kill").args(["-9", &first.to_string()]).status().unwrap().success());
        voice.say(2, Speaker::Light, "Hello.");
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Gave));
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Done { seq: 2 }));
        assert_eq!(runs(&folder).len(), 2);
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_missing_program_ends_in_silence() {
        let folder = std::env::temp_dir().join(format!("pr-voice-{}-none", std::process::id()));
        let (voice, told) = heard(Files { program: folder.join("nr-voice"), speech: folder.clone(), voice4: folder.clone() }, IDLE);
        voice.say(1, Speaker::Voice4, "Hello.");
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Gave));
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Done { seq: 1 }));
    }

    #[test]
    fn unused_or_switched_off_the_child_is_ended() {
        let (folder, files) = stand_in("idle", ANSWERS);
        let (voice, _told) = heard(files.clone(), Duration::from_millis(300));
        voice.prepare(Speaker::Voice4);
        until("the child", || runs(&folder).len() == 1);
        until("the idle child to be ended", || !alive(runs(&folder)[0]));
        drop(voice);

        let (folder, files) = stand_in("off", "while read line; do :; done");
        let (voice, _told) = heard(files, IDLE);
        voice.prepare(Speaker::Voice4);
        until("the child", || runs(&folder).len() == 1);
        voice.off();
        until("the child that does not answer to be ended", || !alive(runs(&folder)[0]));
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(runs(&folder).len(), 1, "and no other is started");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn she_is_made_ready_once_before_a_line_and_not_after_she_gave_up() {
        let (folder, files) = stand_in("wake", &format!("exec 3>>\"$(dirname \"$0\")/asked\"\n{}", ANSWERS.replace("do id=", "do echo \"$line\" >&3; id=")));
        let (voice, told) = heard(files, IDLE);
        for _ in 0..3 { voice.wake(Speaker::Voice4); }
        voice.say(1, Speaker::Voice4, "Hello.");
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Gave), "of the line; making ready says nothing");
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Done { seq: 1 }));
        let asked = std::fs::read_to_string(folder.join("asked")).unwrap();
        assert_eq!((runs(&folder).len(), asked.matches("Ready.").count(), asked.matches("Hello.").count()), (1, 1, 1), "{asked}");
        std::fs::remove_dir_all(folder).unwrap();

        let (folder, files) = stand_in("wake-dies", "exit 1");
        let (voice, told) = heard(files, IDLE);
        voice.say(1, Speaker::Voice4, "Hello.");
        for wanted in [Heard::Gave, Heard::Done { seq: 1 }] { assert_eq!(told.recv_timeout(WAIT), Ok(wanted)); }
        voice.wake(Speaker::Voice4);
        voice.say(2, Speaker::Voice4, "Hello.");
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Done { seq: 2 }));
        assert_eq!(runs(&folder).len(), 2, "no more than the one retry");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_newer_answer_wins() {
        let (folder, files) = stand_in("newer", &format!("sleep 0.3\n{ANSWERS}"));
        let (voice, told) = heard(files, IDLE);
        voice.say(1, Speaker::Light, "Hello.");
        until("the child", || runs(&folder).len() == 1);
        voice.say(2, Speaker::Light, "Second.");
        voice.say(3, Speaker::Light, "Third.");
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Done { seq: 1 }));
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Gave));
        assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Done { seq: 3 }), "the second was never begun");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_line_that_takes_too_long_ends_the_child() {
        let (folder, files) = stand_in("stuck", "while read -r line; do :; done");
        let (tell, told) = mpsc::channel();
        let voice = Voice::start(files, Duration::from_millis(300), IDLE, 80, move |h| { let _ = tell.send(h); });
        voice.say(1, Speaker::Voice4, "Hello.");
        assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(Heard::Gave));
        assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(Heard::Done { seq: 1 }));
        assert_eq!(runs(&folder).len(), 2);
        assert!(runs(&folder).into_iter().all(|pid| !alive(pid)), "both were ended");
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_voice_that_only_answers_with_errors_is_told_of() {
        let (folder, files) = stand_in("errors", ANSWERS);
        let (voice, told) = heard(files, IDLE);
        voice.prepare(Speaker::Voice4);
        assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(Heard::Gave));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_line_that_is_stopped_is_cancelled_and_the_child_stays() {
        let (folder, files) = stand_in("cancel", r#"d=${0%/*}
while read -r line; do
  echo "$line" >> "$d/asked"; id=${line#*\"id\":}; id=${id%%[,\}]*}
  case $line in *'"cancel"'*) echo "{\"id\":$id}"; echo "{\"id\":$say,\"error\":\"Cancelled\"}";; *) say=$id;; esac
done"#);
        let (voice, told) = heard(files, IDLE);
        let asked = || std::fs::read_to_string(folder.join("asked")).unwrap_or_default();
        for seq in [1, 2] {
            voice.say(seq, Speaker::Voice4, "Hello.");
            until("the line to be asked for", || asked().matches("\"say\"").count() == seq as usize);
            voice.stop();
            assert_eq!(told.recv_timeout(Duration::from_secs(10)), Ok(Heard::Done { seq }), "a stopped line is no failure");
        }
        assert_eq!((asked().matches("\"cancel\"").count(), runs(&folder).len()), (2, 1));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn switched_off_the_child_is_ended_while_the_thread_hangs_in_the_sound() {
        let (folder, files) = stand_in("hung", ANSWERS);
        let (free, held) = mpsc::channel::<()>();
        let (tell, told) = mpsc::channel();
        let voice = Voice::start(files, WAIT, IDLE, 80, move |_| { let _ = tell.send(()); let _ = held.recv(); });
        voice.say(1, Speaker::Voice4, "Hello.");
        told.recv_timeout(Duration::from_secs(10)).expect("the thread to hang");
        assert!(alive(runs(&folder)[0]));
        voice.off();
        until("the child to be ended", || !alive(runs(&folder)[0]));
        drop(free);
        std::fs::remove_dir_all(folder).unwrap();
    }

    const WHERE_ERRORS_GO: &str = if cfg!(target_os = "linux") { "readlink /proc/$$/fd/2" } else { "/usr/sbin/lsof -a -p $$ -d 2 -Fn | sed -n 's/^n//p'" };

    #[test]
    fn the_child_gets_her_short_environment_no_stderr_the_mood_and_voice_4_when_there() {
        let (folder, files) = stand_in("given", &format!("d=${{0%/*}}\nenv > \"$d/env\"; {WHERE_ERRORS_GO} > \"$d/errors\"; echo \"$*\" > \"$d/args\"\nexec 3>>\"$d/asked\"\n{}", ANSWERS.replace("do id=", "do echo \"$line\" >&3; id=")));
        let (voice, told) = heard(files.clone(), IDLE);
        let read = |name: &str| std::fs::read_to_string(folder.join(name)).unwrap_or_default();
        let said = |seq| {
            voice.say(seq, Speaker::Voice4, "All tests passed.");
            assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Gave));
            assert_eq!(told.recv_timeout(WAIT), Ok(Heard::Done { seq }));
        };
        said(1);
        assert!(std::env::var_os("CARGO_MANIFEST_DIR").is_some() && !read("env").contains("CARGO_MANIFEST_DIR"), "{}", read("env"));
        assert_eq!(read("errors"), "/dev/null\n");
        assert!(read("args").ends_with("speech --raised\n"), "{}", read("args"));
        assert!(read("asked").contains("\"mood\":\"happy\""), "{}", read("asked"));
        std::fs::create_dir_all(&files.voice4).unwrap();
        std::fs::write(files.voice4.join("libnr-voice4.so"), "").unwrap();
        voice.off();
        said(2);
        let with = if cfg!(target_os = "linux") { format!("--raised --voice4 {}\n", files.voice4.display()) } else { "speech --raised\n".into() };
        assert!(read("args").ends_with(&with), "{}", read("args"));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_clip_is_read_with_the_mouth_that_came_with_it() {
        let pcm = data_encoding::BASE64.encode(&[0.5f32, f32::NAN, -7.].iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<_>>());
        let clip = wave(&json!({ "pcm": pcm, "rate": 24_000, "mouth": "021" })).unwrap();
        assert_eq!((clip.samples, clip.rate, clip.mouth.as_str()), (vec![0.5, 0., -1.], 24_000, "021"));
        assert_eq!(wave(&json!({ "pcm": pcm, "rate": 24_000 })).unwrap().mouth, "");
        for wrong in [json!({ "error": "ValueError" }), json!({ "pcm": "***", "rate": 24_000 }), json!({ "pcm": pcm, "rate": 1 }), json!({ "pcm": "", "rate": 24_000 })] { assert!(wave(&wrong).is_none(), "{wrong}"); }
    }

    #[test]
    fn the_mood_fits_what_happened() {
        for (said, mood_of) in [
            ("All tests passed.", Some("happy")), ("Sorry, the build failed.", Some("sorry")), ("It ran with no errors.", None),
            ("Surprisingly, the file was empty.", Some("surprised")), ("Careful, this deletes files.", Some("calm")),
            ("I couldn’t find it.", Some("sorry")), ("Here is the plan.", None),
            ("I fixed the error in the login. All tests passed.", Some("happy")), ("All errors are gone and the build works.", Some("happy")),
            ("It ran without any errors.", None), ("The login no longer fails.", None), ("Nothing failed.", None),
            ("The tests do not pass.", None), ("The build is not ready.", None), ("It is not done yet.", None),
            ("All 12 tests passed, 0 failed.", Some("happy")), ("The build succeeded.", Some("happy")),
            ("Done! The new button is in the toolbar.", Some("happy")), ("The branch is ready for review.", Some("happy")),
            ("I added error handling to the upload path.", None), ("I rewrote the error messages so they are clearer.", None),
            ("Let me know if you want me to fix the failing test.", None), ("Two tests still fail.", Some("sorry")),
            ("I couldn't run the tests because the compiler is not installed.", Some("sorry")),
            ("Unfortunately, the API does not support that.", Some("sorry")), ("Sorry, I misread the config.", Some("sorry")),
            ("Warning: this migration drops the old table.", Some("calm")), ("I removed the old function and updated its callers.", None),
            ("Here is a summary of the changes.", None), ("I fixed one bug, but the second test failed.", None),
            ("Should I delete the old branch?", None), ("Is it done? Not yet.", None), ("Tell me when you are ready.", None),
            ("That is how the cache works.", None), ("Exit code 0. All checks pass.", Some("happy")),
        ] { assert_eq!(mood(said), mood_of, "{said}"); }
    }
}
