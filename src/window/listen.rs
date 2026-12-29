use super::*;
use crate::mic::{self, Mic};
use crate::press;
use nr_rules::{Her as Named, is_answer, is_stop};
use std::sync::{Arc, atomic::{AtomicBool, Ordering::SeqCst}};

const SHOW: Duration = Duration::from_millis(500);
const BEAT: Duration = Duration::from_millis(500);
const UNSEEN: Duration = Duration::from_millis(1500);
const STOPPING: Duration = Duration::from_secs(5);
const LAST: Duration = Duration::from_secs(1);
const EVERY: Duration = Duration::from_millis(100);
const TAKEN: Duration = Duration::from_secs(5);
const NOD: Duration = Duration::from_millis(400);
const DIP: f32 = 6.;
const SPOKEN: &str = "\n\n(Spoken: this is speech-to-text and may hold mistakes.)";
const FREEBUFF: &str = "freebuff";
const NOTED: Duration = Duration::from_secs(8);

const OFF: &str = "My microphone is off. Turn it on in the settings, on the Voice page.";
const NOBODY: &str = "Nothing is open to take your words. Type once in your agent first, then talk to me.";
const SHORT: &str = "I heard nothing. Hold while you speak.";
const NOTHING: &str = "I heard nothing.";
const DEAF: &str = "I could not turn that into words.";
const QUIET: &str = "I am quiet. To stop the agent, do it in its own window.";
const NO_ANSWER: &str = "I do not answer approvals. Answer it on your screen.";
const ON_MY_OWN: &str = "I stopped listening on my own, so I did not send this.";
const WAITS: &str = "It waits for your approval, so I did not send this.";
const CLOSED: &str = "That session is gone, so I did not send this.";
const NOT_TAKEN: &str = "It did not take this.";
const UNANSWERED: &str = "I got no answer. Look before you paste this.";
const NONE_FOR_FREEBUFF: &str = "Freebuff takes no words from me.";
const BOX: &str = "I put it in the prompt box. Press Enter.";
const THEIRS: &str = "Freebuff is listening.";
const THEIRS_ALREADY: &str = "Freebuff is already listening. Stop it there.";
const THEIRS_DONE: &str = "Freebuff puts your words in its box. Press Enter there.";
const THEIRS_STOPPED: &str = "Freebuff had already stopped listening.";
const MAY_RECORD: &str = "Freebuff may still be recording. Look at its microphone.";
pub(super) const MUTE: &str = "I have no sound. Look at your sound output.";
const COPIED: &str = "Copied.";
const NO_COPY: &str = "This desktop does not let me copy.";

pub(super) enum Told {
    Mic { n: u64, did: mic::Did },
    Words { n: u64, text: Option<String> },
    Mics(Vec<(String, String)>),
    Pressed { n: u64, done: Result<&'static str, &'static str> },
    Stopped(Result<&'static str, &'static str>),
}

struct Talk { n: u64, to: Option<(u64, String)>, waited: bool, test: Option<u64>, pointer: bool, freebuff: bool, left_on: bool }
struct Sent { id: u64, link: u64, words: String, until: Instant }
enum Phase {
    Shown(Instant),
    Open { mic: Mic, asked: Instant, seen: Instant },
    Pressing(bool),
    Theirs(Instant),
}

pub(super) struct Listen {
    talk: Option<(Talk, Phase)>,
    after: Vec<(Talk, bool)>,
    count: u64,
    stopping: Option<(Arc<AtomicBool>, std::thread::JoinHandle<()>)>,
    ear: voice::Ear,
    told: sys::Tx<Told>,
    note: Option<(&'static str, Instant)>,
    sent: Vec<Sent>,
    said: Option<(String, Instant)>,
    nod: Option<Instant>,
    kept: Option<(String, &'static str)>,
    pub(super) mics: Vec<(String, String)>,
    pub(super) ask: bool,
    told_level: Instant,
}

impl Listen {
    pub(super) fn new(files: voice::Files, told: sys::Tx<Told>) -> Listen {
        let words = told.clone();
        let ear = voice::Ear::start(files, voice::WAIT, voice::IDLE, move |n, text| { let _ = words.send(Told::Words { n, text }); });
        Listen { talk: None, after: vec![], count: 0, stopping: None, ear, told, note: None, sent: vec![], said: None, nod: None, kept: None, mics: vec![], ask: false, told_level: Instant::now() }
    }
    pub(super) fn keeps(&self) -> bool { self.kept.is_some() }
    pub(super) fn busy(&self) -> bool { self.talk.is_some() }
    pub(super) fn teller(&self) -> sys::Tx<Told> { self.told.clone() }
}

impl Win {
    pub(super) fn noted(&mut self, note: &'static str) {
        self.listen.note = Some((note, Instant::now() + NOTED));
        self.stirred = Instant::now();
    }
    pub(super) fn talk(&mut self, test: Option<u64>, pointer: bool) -> Result<(), &'static str> {
        if let Some((talk, _)) = &self.listen.talk { return if talk.test.is_some() == test.is_some() { Ok(()) } else { Err("my microphone is in use") }; }
        if cfg!(windows) { return Err("not yet on Windows: her microphone"); }
        if !self.settings.listen { self.noted(OFF); return Err("my microphone is off"); }
        if self.settings.hidden { return Err("I am hidden, so my microphone stays closed"); }
        let freebuff = test.is_none() && self.pet.chosen() == Some(FREEBUFF);
        if test.is_none() && !freebuff && let Some(why) = self.files.missing() { self.noted(why); return Err(why); }
        self.pet.pin();
        let to = self.pet.followed().map(|(link, session, _)| (link, session));
        if test.is_none() && !freebuff && to.is_none() { self.noted(NOBODY); return Err("nothing is open to take your words"); }
        self.hush();
        self.pet.read();
        self.listen.count += 1;
        let left_on = freebuff && self.listen.stopping.take().is_some_and(|(give_up, watch)| { give_up.store(true, SeqCst); !watch.is_finished() });
        let talk = Talk { n: self.listen.count, to, waited: self.pet.waits(), test, pointer, freebuff, left_on };
        (self.listen.note, self.listen.said) = (None, None);
        let phase = if freebuff { self.press(talk.n); Phase::Pressing(false) } else { self.open_hers(test) };
        self.listen.talk = Some((talk, phase));
        (self.menu, self.stirred, self.dirty) = (None, Instant::now(), true);
        Ok(())
    }
    fn open_hers(&mut self, test: Option<u64>) -> Phase {
        if test.is_none() { self.listen.ear.wake(); }
        (self.listen.ask, self.dirty, self.waiting) = (true, true, false);
        Phase::Shown(Instant::now())
    }
    fn press(&self, n: u64) {
        let told = self.listen.told.clone();
        let _ = std::thread::Builder::new().name("press".into()).spawn(move || { let _ = told.send(Told::Pressed { n, done: press::mic(Some(press::START)) }); });
    }
    fn stop_theirs(&mut self) {
        if let Some((give_up, _)) = self.listen.stopping.take() { give_up.store(true, SeqCst); }
        let (give_up, told) = (Arc::new(AtomicBool::new(false)), self.listen.told.clone());
        let theirs = give_up.clone();
        let watch = std::thread::Builder::new().name("stop".into()).spawn(move || {
            let done = watch_stop(&theirs);
            if !theirs.load(SeqCst) { let _ = told.send(Told::Stopped(done)); }
        });
        self.listen.stopping = watch.ok().map(|watch| (give_up, watch));
    }
    pub(super) fn farewell(&mut self) {
        if matches!(self.listen.talk, Some((_, Phase::Theirs(_) | Phase::Pressing(_)))) { self.listen.talk = None; self.stop_theirs(); }
        let Some((_, watch)) = &self.listen.stopping else { return };
        let end = Instant::now() + LAST;
        while !watch.is_finished() && Instant::now() < end { std::thread::sleep(Duration::from_millis(10)); }
    }
    fn pressed(&mut self, n: u64, done: Result<&'static str, &'static str>) {
        let Some((talk, Phase::Pressing(let_go))) = self.listen.talk.take_if(|t| t.0.n == n) else {
            if done == Ok(press::START) || done == Err(press::UNSURE) { self.stop_theirs(); }
            return;
        };
        let done = if talk.left_on && done == Ok(press::STOP) { Ok(press::START) } else { done };
        match done {
            Ok(press::START) if let_go => self.stop_theirs(),
            Ok(press::START) => {
                self.noted(THEIRS);
                self.listen.note = Some((THEIRS, Instant::now() + mic::MOST));
                self.listen.talk = Some((talk, Phase::Theirs(Instant::now())));
            }
            Ok(_) => self.noted(THEIRS_ALREADY),
            Err(why) if why == press::UNSURE => { self.noted(why); self.stop_theirs(); }
            Err(why) if why == press::BUSY || why == press::TRANSCRIBING => self.noted(why),
            Err(_) if let_go => self.noted(SHORT),
            Err(_) => match self.files.missing() {
                Some(why) => self.noted(why),
                None => { let phase = self.open_hers(None); self.listen.talk = Some((talk, phase)); }
            },
        }
    }
    pub(super) fn talk_end(&mut self) {
        match self.listen.talk.take() {
            Some((talk, phase)) if talk.test.is_some() => self.listen.talk = Some((talk, phase)),
            Some((_, Phase::Shown(_))) => self.noted(SHORT),
            Some((talk, Phase::Open { .. })) => self.listen.after.push((talk, true)),
            Some((talk, Phase::Pressing(_))) => self.listen.talk = Some((talk, Phase::Pressing(true))),
            Some((_, Phase::Theirs(_))) => { self.listen.note = None; self.stop_theirs(); }
            None => {}
        }
        self.dirty = true;
    }
    pub(super) fn sign_up(&mut self, let_go: bool) {
        if !self.listen.talk.as_ref().is_some_and(|t| t.0.pointer) { return; }
        if let_go { self.talk_end() } else { self.stopped() }
    }
    pub(super) fn test_end(&mut self, id: u64) {
        if self.listen.talk.take_if(|t| t.0.test == Some(id)).is_some() { self.dirty = true; }
    }
    pub(super) fn stopped(&mut self) {
        match self.listen.talk.take() {
            Some((talk, Phase::Open { .. })) if talk.test.is_none() => self.listen.after.push((talk, false)),
            Some((_, Phase::Theirs(_))) => { self.listen.note = None; self.stop_theirs(); }
            _ => {}
        }
        self.dirty = true;
    }
    pub(super) fn sign_seen(&mut self) {
        let now = Instant::now();
        match self.listen.talk.take() {
            Some((talk, Phase::Shown(_))) => {
                let (n, told) = (talk.n, self.listen.told.clone());
                let mic = Mic::open(self.settings.mic.clone(), move |did| { let _ = told.send(Told::Mic { n, did }); });
                self.listen.talk = Some((talk, Phase::Open { mic, asked: now, seen: now }));
            }
            Some((talk, Phase::Open { mic, asked, .. })) => self.listen.talk = Some((talk, Phase::Open { mic, asked, seen: now })),
            other => self.listen.talk = other,
        }
    }
    pub(super) fn listening(&mut self) {
        if self.listen.talk.is_none() { return; }
        if self.settings.hidden || !self.settings.listen || !self.sign_can_be_seen() {
            if let Some((_, Phase::Theirs(_))) = self.listen.talk.take() { self.listen.note = None; self.stop_theirs(); }
            self.dirty = true;
            return;
        }
        let waits = self.pet.waits() || self.listen.talk.as_ref().is_some_and(|t| self.target(&t.0).is_some_and(|to| to.1));
        if let Some((talk, _)) = &mut self.listen.talk { talk.waited |= waits; }
    }
    fn target(&self, talk: &Talk) -> Option<(String, bool)> { talk.to.as_ref().and_then(|to| self.pet.named(to.0, &to.1)) }
    pub(super) fn listen_tick(&mut self, now: Instant) {
        if self.listen.note.is_some_and(|note| now >= note.1) { self.listen.note = None; }
        self.listening();
        let deaf = self.listen.ear.gone();
        if self.listen.nod.is_some() { self.dirty = true; }
        self.listen.nod.take_if(|at| now - *at >= NOD);
        if self.listen.said.as_ref().is_some_and(|said| now >= said.1) { self.listen.said = None; }
        while let Some(at) = self.listen.sent.iter().position(|sent| now >= sent.until) {
            let words = self.listen.sent.remove(at).words;
            self.listen.said = None;
            self.keep_words(words, UNANSWERED);
        }
        let mut end = false;
        match &mut self.listen.talk {
            Some((_, Phase::Shown(since))) => if now - *since >= SHOW { (self.listen.talk, self.dirty) = (None, true); },
            Some((talk, Phase::Open { mic, asked, seen })) => {
                end = now.saturating_duration_since(*seen) >= UNSEEN || deaf && talk.test.is_none();
                if now - *asked >= BEAT { (*asked, self.listen.ask, self.dirty) = (now, true, true); }
                if let Some(id) = talk.test && now - self.listen.told_level >= EVERY {
                    let level = mic.level();
                    self.listen.told_level = now;
                    self.send(id, &Reply::Level { level });
                }
            }
            Some((_, Phase::Theirs(since))) => end = now - *since >= mic::MOST,
            Some((_, Phase::Pressing(_))) | None => {}
        }
        if end { self.stopped(); }
    }
    pub(super) fn listen_due(&self, now: Instant) -> Option<Duration> {
        let left = |at: Instant| at.saturating_duration_since(now);
        let talk = match &self.listen.talk { Some((_, Phase::Shown(since))) => Some(left(*since + SHOW)), Some((_, Phase::Open { .. })) => Some(EVERY), Some((_, Phase::Theirs(since))) => Some(left(*since + mic::MOST)), _ => None };
        let nod = self.listen.nod.map(|_| Duration::from_millis(16));
        let sent = self.listen.sent.iter().map(|sent| left(sent.until)).min();
        [talk, nod, sent, self.listen.note.map(|note| left(note.1)), self.listen.said.as_ref().map(|said| left(said.1))].into_iter().flatten().min()
    }
    pub(super) fn mic_told(&mut self, told: Told) {
        match told {
            Told::Mic { n, did } => {
                let now_open = self.listen.talk.as_ref().is_some_and(|t| t.0.n == n);
                match did {
                    mic::Did::Failed(why) => {
                        if now_open { self.listen.talk = None; }
                        let before = self.listen.after.len();
                        self.listen.after.retain(|t| t.0.n != n);
                        if now_open || before != self.listen.after.len() { self.noted(why); }
                    }
                    mic::Did::Closed(samples) => {
                        if now_open { self.stopped(); }
                        if self.listen.after.iter().any(|t| t.0.n == n && t.0.test.is_none()) { self.listen.ear.hear(n, samples); }
                    }
                }
            }
            Told::Words { n, text } => {
                if let Some(at) = self.listen.after.iter().position(|t| t.0.n == n) {
                    let (talk, let_go) = self.listen.after.remove(at);
                    self.words(talk, let_go, text);
                }
            }
            Told::Mics(mics) => self.listen.mics = mics,
            Told::Pressed { n, done } => self.pressed(n, done),
            Told::Stopped(done) => self.noted(done.unwrap_or_else(|why| why)),
        }
        self.dirty = true;
        self.follow();
    }
    fn words(&mut self, talk: Talk, let_go: bool, text: Option<String>) {
        let Some(text) = text else { return self.noted(DEAF) };
        let text = text.split_whitespace().collect::<Vec<_>>().join(" ");
        if text.is_empty() { return self.noted(NOTHING); }
        let her = Named { name: "Petrunner", default: "Petrunner" };
        if is_stop(&text, &her) { self.hush(); return self.noted(QUIET); }
        let waits = self.target(&talk).is_some_and(|to| to.1);
        if (talk.waited || waits || self.pet.waits()) && is_answer(&text, &her) { return self.noted(NO_ANSWER); }
        let why = if !let_go { ON_MY_OWN }
            else if talk.freebuff { NONE_FOR_FREEBUFF }
            else if waits { WAITS }
            else if let Some((link, s)) = talk.to.filter(|to| self.pet.has(to.0, &to.1)) { return self.prompt(link, s, talk.n, text) }
            else { CLOSED };
        self.keep_words(text, why);
    }
    fn prompt(&mut self, link: u64, s: String, id: u64, words: String) {
        let words: String = words.chars().take(voice::HEARD - SPOKEN.chars().count()).collect();
        self.send(link, &Reply::Prompt { s, id, text: format!("{words}{SPOKEN}") });
        if !self.peers.contains_key(&link) { return self.keep_words(words, NOT_TAKEN); }
        let shown = pet::masked(&words);
        let time = Duration::from_millis(60 * shown.chars().count() as u64).clamp(Duration::from_secs(6), Duration::from_secs(20));
        self.listen.said = Some((shown, Instant::now() + time));
        self.listen.sent.push(Sent { id, link, words, until: Instant::now() + TAKEN });
    }
    pub(super) fn took(&mut self, link: u64, id: u64, how: &str) {
        let Some(at) = self.listen.sent.iter().position(|sent| sent.id == id && sent.link == link) else { return };
        let words = self.listen.sent.remove(at).words;
        match how {
            "sent" | "steered" => if !self.calm { self.listen.nod = Some(Instant::now()); },
            "box" => { self.listen.said = None; self.noted(BOX); }
            _ => { self.listen.said = None; self.keep_words(words, NOT_TAKEN); }
        }
        self.dirty = true;
    }
    pub(super) fn link_gone(&mut self, link: u64) {
        while let Some(at) = self.listen.sent.iter().position(|sent| sent.link == link) {
            let words = self.listen.sent.remove(at).words;
            self.listen.said = None;
            self.keep_words(words, UNANSWERED);
        }
    }
    pub(super) fn dip(&self) -> i32 {
        self.listen.nod.map_or(0, |at| (DIP * (std::f32::consts::PI * at.elapsed().as_secs_f32() / NOD.as_secs_f32()).sin().max(0.)).round() as i32)
    }
    fn keep_words(&mut self, text: String, why: &'static str) {
        let text = match self.listen.kept.take() { Some((before, _)) => format!("{before} {text}"), None => text };
        (self.listen.kept, self.stirred) = (Some((text, why)), Instant::now());
    }
    pub(super) fn copy(&mut self) {
        let Some((text, _)) = self.listen.kept.clone() else { return };
        if !self.clipboard(text) { return self.noted(NO_COPY); }
        self.listen.kept = None;
        self.noted(COPIED);
    }
    pub(super) fn close_card(&mut self) {
        match self.card.as_ref().map(|c| &c.0.0) {
            Some(Content::Note(_)) => self.listen.note = None,
            Some(Content::Said(_)) => self.listen.said = None,
            Some(Content::Kept(_)) => self.listen.kept = None,
            _ => self.pet.hush(),
        }
    }
    pub(super) fn heard_card(&self) -> Option<Content> {
        if let Some((note, _)) = self.listen.note.filter(|note| ![THEIRS, MUTE].contains(&note.0) || self.pet.asking().is_none()) { return Some(Content::Note(note.into())); }
        if self.pet.answer().is_some() { return None; }
        let part = |text: &str, heavy| (text.to_string(), heavy);
        if self.pet.asking().is_some() { return None; }
        if let Some((said, _)) = &self.listen.said { return Some(Content::Said(vec![part("You said", true), part(said, false)])); }
        let (text, why) = self.listen.kept.as_ref()?;
        Some(Content::Kept(vec![part("You said", true), part(&pet::masked(text), false), part(why, false)]))
    }
    pub(super) fn sign_says(&self) -> Option<(bool, String)> {
        if cfg!(windows) || !self.settings.listen || self.settings.hidden { return None; }
        let name = self.pet.followed().map(|s| s.2).unwrap_or_default();
        Some(match &self.listen.talk {
            Some((talk, _)) if talk.test.is_some() => (true, "microphone test".into()),
            Some((talk, Phase::Shown(_) | Phase::Open { .. })) => (true, self.target(talk).map(|to| to.0).unwrap_or_default()),
            _ => (false, name),
        })
    }
}

fn watch_stop(give_up: &AtomicBool) -> Result<&'static str, &'static str> {
    let (end, mut pressed) = (Instant::now() + STOPPING, false);
    loop {
        let seen = press::mic(Some(if pressed { "" } else { press::STOP }));
        let done = if pressed { THEIRS_DONE } else { THEIRS_STOPPED };
        match seen {
            Ok(press::STOP) if !pressed => pressed = true,
            Ok(press::START) if pressed => return Ok(done),
            Err(press::TRANSCRIBING) => return Ok(done),
            Err(press::UNSURE) => pressed = true,
            _ => {}
        }
        if give_up.load(SeqCst) || Instant::now() >= end {
            return if !pressed && seen == Ok(press::START) { Ok(done) } else { Err(MAY_RECORD) };
        }
        std::thread::sleep(EVERY);
    }
}
