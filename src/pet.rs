use crate::words::{Said, State};
use std::time::{Duration, Instant};

const AFTER: Duration = Duration::from_secs(5);
const SESSIONS: usize = 32;
const ID: usize = 128;
const NAME: usize = 64;

pub const APPROVAL: &str = "I need your approval. It's on your screen.";
pub const DONE: &str = "All done.";
pub const FAILED: &str = "That did not work. Sorry.";
const REST: &str = "\nThe rest is on screen.";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { Wait(u64), Done, Failed, Answer(u64), Note }
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Bubble { pub kind: Kind, pub title: String, pub text: String, pub until: Option<Instant> }

struct Session { id: String, name: String, state: State, since: Instant, opened: u64, ask: u64 }
struct Link { id: u64, from: String, sessions: Vec<Session> }

type Seen = Option<((u64, String), State)>;

pub struct Pet {
    links: Vec<Link>,
    chosen: Option<String>,
    picked: Option<String>,
    typed: Option<(u64, String)>,
    opened: u64,
    answers: u64,
    seen: Seen,
    bubble: Option<Bubble>,
    empty_since: Option<Instant>,
}

impl Pet {
    pub fn new(now: Instant) -> Pet { Pet { links: vec![], chosen: None, picked: None, typed: None, opened: 0, answers: 0, seen: None, bubble: None, empty_since: Some(now) } }

    pub fn join(&mut self, id: u64, from: &str, _now: Instant) {
        self.links.push(Link { id, from: from.into(), sessions: vec![] });
        if self.picked.as_deref() == Some(from) { self.chosen = self.picked.clone(); }
        self.chosen.get_or_insert_with(|| from.into());
        self.empty_since = None;
        self.look();
    }
    pub fn leave(&mut self, id: u64, now: Instant) {
        self.links.retain(|l| l.id != id);
        if !self.links.iter().any(|l| Some(&l.from) == self.chosen.as_ref()) { self.chosen = self.links.first().map(|l| l.from.clone()); }
        if self.links.is_empty() { self.empty_since.get_or_insert(now); }
        self.gone();
    }

    pub fn hear(&mut self, id: u64, said: Said, now: Instant) {
        match said {
            Said::Open { s, name } => if let Some(session) = self.session(id, &s, now) { session.name = clean(&name).replace('\n', " ").chars().take(NAME).collect(); },
            Said::Typed { s } => if self.session(id, &s, now).is_some() && self.follows(id) { (self.typed, self.bubble) = (Some((id, s)), None); },
            Said::State { s, e } => {
                self.answers += 1;
                let number = self.answers;
                let (Some(state), Some(session)) = (State::named(&e), self.session(id, &s, now)) else { return };
                let new = session.state != state;
                if new { (session.state, session.since, session.ask) = (state, now, number); }
                self.look();
                if !new { return; }
                let Some((name, true)) = self.current().map(|(link, c)| (c.name.clone(), link == id && c.id == s)) else { return };
                let (kind, text, long) = match state { State::Done => (Kind::Done, DONE, 6), State::Failed => (Kind::Failed, FAILED, 8), _ => return };
                if self.bubble.as_ref().is_none_or(|b| !matches!(b.kind, Kind::Answer(_))) { self.bubble = Some(Bubble { kind, title: name, text: text.into(), until: Some(now + Duration::from_secs(long)) }); }
            }
            Said::Text { s, text } => {
                let Some(title) = self.current().filter(|(link, c)| *link == id && c.id == s).map(|(_, c)| c.name.clone()) else { return };
                let text = brief(&masked(&text));
                if text.is_empty() { return; }
                self.answers += 1;
                self.bubble = Some(Bubble { kind: Kind::Answer(self.answers), title, until: Some(now + reading(&text)), text });
                return;
            }
            Said::Close { s } => {
                if let Some(link) = self.links.iter_mut().find(|l| l.id == id) { link.sessions.retain(|c| c.id != s); }
                return self.gone();
            }
            _ => {}
        }
        self.look();
    }

    fn session(&mut self, id: u64, s: &str, now: Instant) -> Option<&mut Session> {
        let link = self.links.iter_mut().find(|l| l.id == id).filter(|_| s.len() <= ID)?;
        let at = link.sessions.iter().position(|c| c.id == s).unwrap_or_else(|| {
            if link.sessions.len() == SESSIONS { link.sessions.remove(0); }
            self.opened += 1;
            link.sessions.push(Session { id: s.into(), name: String::new(), state: State::Idle, since: now, opened: self.opened, ask: 0 });
            link.sessions.len() - 1
        });
        Some(&mut link.sessions[at])
    }
    fn current(&self) -> Option<(u64, &Session)> {
        let mine = || self.links.iter().filter(|l| Some(&l.from) == self.chosen.as_ref()).flat_map(|l| l.sessions.iter().map(|c| (l.id, c)));
        let typed = self.typed.as_ref().and_then(|(link, s)| mine().find(|(l, c)| l == link && &c.id == s));
        typed.or_else(|| mine().max_by_key(|(_, c)| c.opened))
    }
    fn gone(&mut self) {
        let spoken = self.bubble.clone().filter(|b| matches!(b.kind, Kind::Answer(_)) && b.until.is_none());
        self.look();
        self.bubble = self.bubble.take().or(spoken);
    }
    fn look(&mut self) {
        let current = self.current().map(|(link, c)| (((link, c.id.clone()), c.state), c.name.clone(), c.ask));
        let seen: Seen = current.as_ref().map(|c| c.0.clone());
        if seen == self.seen { return; }
        let moved = seen.as_ref().map(|s| &s.0) != self.seen.as_ref().map(|s| &s.0);
        self.bubble.take_if(|b| matches!(b.kind, Kind::Wait(_)) || moved && b.kind != Kind::Note);
        if let Some(((_, State::Wait), name, ask)) = current { self.bubble = Some(Bubble { kind: Kind::Wait(ask), title: name, text: APPROVAL.into(), until: None }); }
        self.seen = seen;
    }

    pub fn choose(&mut self, harness: &str, _now: Instant) -> bool {
        if !self.links.iter().any(|l| l.from == harness) { return false; }
        self.chosen = Some(harness.into());
        self.picked = self.chosen.clone();
        self.look();
        true
    }
    pub fn chosen(&self) -> Option<&str> { self.chosen.as_deref() }
    pub fn followed(&self) -> Option<(u64, String, String)> { self.current().map(|(link, c)| (link, c.id.clone(), c.name.clone())) }
    pub fn named(&self, id: u64, s: &str) -> Option<(String, bool)> { self.links.iter().filter(|l| l.id == id).flat_map(|l| &l.sessions).find(|c| c.id == s).map(|c| (c.name.clone(), c.state == State::Wait)) }
    pub fn waits(&self) -> bool { self.current().is_some_and(|(_, c)| c.state == State::Wait) }
    pub fn pin(&mut self) { if let Some((link, s, _)) = self.followed() { self.typed = Some((link, s)); } }
    pub fn has(&self, id: u64, s: &str) -> bool { self.links.iter().any(|l| l.id == id && l.sessions.iter().any(|c| c.id == s)) }
    pub fn read(&mut self) { self.bubble.take_if(|b| matches!(b.kind, Kind::Answer(_))); }
    pub fn harnesses(&self) -> Vec<String> {
        let mut all: Vec<String> = vec![];
        for l in &self.links { if !all.contains(&l.from) { all.push(l.from.clone()); } }
        all
    }
    pub fn follows(&self, id: u64) -> bool { self.links.iter().any(|l| l.id == id && Some(&l.from) == self.chosen.as_ref()) }
    pub fn state(&self, now: Instant) -> State {
        match self.current() {
            Some((_, c)) if !(matches!(c.state, State::Done | State::Failed) && now >= c.since + AFTER) => c.state,
            _ => State::Idle,
        }
    }
    pub fn bubble(&self) -> Option<&Bubble> { self.bubble.as_ref() }
    pub fn say(&mut self, bubble: Bubble) { self.bubble = Some(bubble); }
    pub fn hush(&mut self) { self.bubble = None; }
    pub fn answer(&self) -> Option<(u64, &str)> {
        self.bubble.as_ref().and_then(|b| match b.kind { Kind::Answer(seq) => Some((seq, b.text.as_str())), _ => None })
    }
    pub fn asking(&self) -> Option<u64> {
        self.bubble.as_ref().and_then(|b| match b.kind { Kind::Wait(seq) => Some(seq), _ => None })
    }
    pub fn keep(&mut self, seq: u64) {
        if let Some(b) = self.bubble.as_mut().filter(|b| b.kind == Kind::Answer(seq)) { b.until = None; }
    }
    pub fn done(&mut self, seq: u64, now: Instant) {
        if let Some(b) = self.bubble.as_mut().filter(|b| b.kind == Kind::Answer(seq)) { b.until = Some(now + reading(&b.text)); }
    }
    pub fn expire(&mut self, now: Instant) { self.bubble.take_if(|b| b.until.is_some_and(|end| now >= end)); }
    pub fn next(&self, now: Instant) -> Option<Instant> {
        let pose = self.current().filter(|(_, c)| matches!(c.state, State::Done | State::Failed)).map(|(_, c)| c.since + AFTER).filter(|end| *end > now);
        [pose, self.bubble.as_ref().and_then(|b| b.until)].into_iter().flatten().min()
    }
    pub fn alone(&self, now: Instant) -> Option<Duration> { self.empty_since.map(|t| now.saturating_duration_since(t)) }
}

fn reading(text: &str) -> Duration { Duration::from_millis(60 * text.chars().count() as u64).clamp(Duration::from_secs(6), Duration::from_secs(20)) }

fn clean(text: &str) -> String {
    let mut out = String::new();
    for c in text.trim().chars() {
        match c {
            '\n' => if !out.ends_with('\n') { out.truncate(out.trim_end_matches(' ').len()); out.push('\n'); },
            '\t' => out.push(' '),
            c if c.is_control() || steers(c) => {}
            c => out.push(c),
        }
    }
    out
}

fn steers(c: char) -> bool { matches!(c, '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}') }

pub fn masked(answer: &str) -> String {
    let unseen = |c: char| steers(c) || matches!(c, '\u{ad}' | '\u{200b}'..='\u{200d}' | '\u{2060}' | '\u{feff}') || c.is_control() && !c.is_whitespace();
    let plain: String = answer.chars().filter(|&c| !unseen(c)).map(|c| if c.is_control() && !matches!(c, '\n' | '\t') { ' ' } else { c }).collect();
    nr_rules::aloud(&plain, &[]).map(|lines| lines.join(" ")).unwrap_or_default()
}

fn brief(text: &str) -> String {
    let text = clean(text);
    let (mut sentences, mut letters) = (0, text.char_indices().peekable());
    let mut count = 0;
    while let Some((at, c)) = letters.next() {
        count += 1;
        let end = at + c.len_utf8();
        if matches!(c, '。' | '！' | '？') || matches!(c, '.' | '!' | '?') && letters.peek().is_none_or(|n| n.1.is_whitespace()) {
            sentences += 1;
            if sentences == 3 && end < text.len() { return format!("{}{REST}", &text[..end]); }
        }
        if count == 400 && end < text.len() { return format!("{}…{REST}", text[..end].trim_end()); }
    }
    text
}

#[cfg(test)]
mod tests {
    use super::*;

    fn open(p: &mut Pet, id: u64, s: &str, name: &str, now: Instant) { p.hear(id, Said::Open { s: s.into(), name: name.into() }, now); }
    fn state(p: &mut Pet, id: u64, s: &str, e: &str, now: Instant) { p.hear(id, Said::State { s: s.into(), e: e.into() }, now); }
    fn typed(p: &mut Pet, id: u64, s: &str, now: Instant) { p.hear(id, Said::Typed { s: s.into() }, now); }
    fn answer(p: &mut Pet, id: u64, s: &str, text: &str, now: Instant) { p.hear(id, Said::Text { s: s.into(), text: text.into() }, now); }
    fn said(p: &Pet) -> Option<(&str, &str)> { p.bubble().map(|b| (b.title.as_str(), b.text.as_str())) }
    const S: fn(u64) -> Duration = Duration::from_secs;

    #[test]
    fn the_first_harness_is_chosen_until_another_is() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        assert_eq!((p.chosen(), p.harnesses().len()), (None, 0));
        for (id, from) in [(1, "claude"), (2, "pi"), (3, "claude")] { p.join(id, from, t); }
        assert_eq!((p.chosen(), p.follows(1), p.follows(2), p.follows(3), p.follows(9)), (Some("claude"), true, false, true, false));
        assert_eq!(p.harnesses(), ["claude", "pi"]);
        assert!(!p.choose("opencode", t) && p.choose("pi", t));
        assert_eq!((p.follows(1), p.follows(2)), (false, true));
        p.leave(2, t);
        assert_eq!((p.chosen(), p.follows(1)), (Some("claude"), true), "the chosen one is gone");
    }

    #[test]
    fn the_harness_you_picked_is_taken_back_when_it_returns() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        p.join(1, "claude", t);
        p.join(2, "freebuff", t);
        assert!(p.choose("freebuff", t));
        p.leave(2, t);
        assert_eq!(p.chosen(), Some("claude"), "another while it is away");
        p.join(3, "pi", t);
        p.join(2, "freebuff", t);
        assert_eq!((p.chosen(), p.follows(2), p.follows(1)), (Some("freebuff"), true, false));
        for id in [1, 2, 3] { p.leave(id, t); }
        p.join(4, "pi", t);
        assert_eq!(p.chosen(), Some("pi"), "alone, the one that is there");
        p.join(5, "freebuff", t);
        assert_eq!(p.chosen(), Some("freebuff"));
        assert!(p.choose("pi", t));
        p.leave(5, t);
        p.join(5, "freebuff", t);
        assert_eq!(p.chosen(), Some("pi"), "the last pick counts");
    }

    #[test]
    fn she_follows_the_session_where_you_typed_last() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        p.join(1, "claude", t);
        p.join(2, "pi", t);
        open(&mut p, 1, "a", "one", t);
        open(&mut p, 1, "b", "two", t);
        state(&mut p, 1, "a", "run", t);
        assert_eq!(p.state(t), State::Idle, "before anything was typed: the newest session");
        state(&mut p, 1, "b", "think", t);
        assert_eq!(p.state(t), State::Think);
        typed(&mut p, 1, "a", t);
        assert_eq!(p.state(t), State::Run);
        state(&mut p, 1, "b", "write", t);
        state(&mut p, 2, "a", "read", t);
        typed(&mut p, 2, "a", t);
        assert_eq!(p.state(t), State::Run, "a harness she does not listen to changes nothing");
        state(&mut p, 1, "a", "dance", t);
        assert_eq!(p.state(t), State::Run, "a state she does not know");
        p.hear(1, Said::Close { s: "a".into() }, t);
        assert_eq!(p.state(t), State::Write);
        p.leave(1, t);
        assert_eq!(p.state(t), State::Read, "now the other harness is the one");
    }

    #[test]
    fn a_session_new_with_its_first_state_is_the_newest() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        p.join(1, "claude", t);
        state(&mut p, 1, "a", "wait", t);
        state(&mut p, 1, "b", "idle", t);
        assert_eq!(said(&p), None, "what the other said does not stay");
    }

    #[test]
    fn what_she_says_and_for_how_long() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        p.join(1, "claude", t);
        open(&mut p, 1, "a", "my-project", t);
        state(&mut p, 1, "a", "run", t);
        assert_eq!(said(&p), None, "work is quiet");
        state(&mut p, 1, "a", "wait", t);
        assert_eq!(said(&p), Some(("my-project", APPROVAL)));
        p.expire(t + S(3600));
        assert!(p.bubble().is_some(), "as long as it waits");
        p.hush();
        state(&mut p, 1, "a", "wait", t);
        assert_eq!(said(&p), None, "what was closed stays closed");
        state(&mut p, 1, "a", "run", t);
        state(&mut p, 1, "a", "wait", t);
        state(&mut p, 1, "a", "run", t);
        assert_eq!(said(&p), None, "the approval was given");
        state(&mut p, 1, "a", "done", t);
        assert_eq!((said(&p), p.state(t + S(4)), p.state(t + S(5))), (Some(("my-project", DONE)), State::Done, State::Idle));
        assert_eq!(p.next(t), Some(t + AFTER), "her pose ends first");
        p.expire(t + S(5));
        assert!(p.bubble().is_some());
        p.expire(t + S(6));
        assert_eq!((said(&p), p.next(t + S(6))), (None, None));
        state(&mut p, 1, "a", "think", t);
        state(&mut p, 1, "a", "failed", t);
        assert_eq!(said(&p), Some(("my-project", FAILED)));
        typed(&mut p, 1, "a", t);
        assert_eq!(said(&p), None, "typing makes her quiet");

        open(&mut p, 1, "b", "other", t);
        state(&mut p, 1, "b", "wait", t);
        assert_eq!(said(&p), None);
        typed(&mut p, 1, "b", t);
        assert_eq!(said(&p), Some(("other", APPROVAL)));
        p.hear(1, Said::Close { s: "b".into() }, t);
        assert_eq!(said(&p), None);
    }

    #[test]
    fn an_answer_is_cut_short() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        p.join(1, "claude", t);
        p.join(2, "pi", t);
        open(&mut p, 1, "a", "x", t);
        open(&mut p, 2, "a", "y", t);
        let answered = |p: &mut Pet, text: &str| { answer(p, 1, "a", text, t); p.bubble().unwrap().text.clone() };
        assert_eq!(answered(&mut p, "One. Two."), "One. Two.");
        assert_eq!(answered(&mut p, "Version 1.5 is out! It works. Really? More. Still more."), format!("Version 1.5 is out! It works. Really?{REST}"));
        assert_eq!(answered(&mut p, "鲸鱼。很好！是吗？还有。"), format!("鲸鱼。很好！是吗？{REST}"));
        let long = answered(&mut p, &"word ".repeat(2000));
        assert!(long.ends_with(&format!("…{REST}")) && long.chars().count() <= 400 + 1 + REST.len(), "{}", long.len());
        assert_eq!(answered(&mut p, "  a\u{1b}[31m\u{202e}b\u{0}c\n\n\n\nd  "), "a[31mbc. d", "nothing that steers the letters");
        state(&mut p, 1, "a", "done", t);
        assert_eq!(said(&p), Some(("x", "a[31mbc. d")), "done does not wipe the answer");
        p.expire(t + S(21));
        assert_eq!(said(&p), None);
        answer(&mut p, 2, "a", "not the harness she listens to", t);
        answer(&mut p, 1, "nobody", "nor a session that is not there", t);
        answer(&mut p, 1, "a", " \n ", t);
        assert_eq!(said(&p), None);
    }

    #[test]
    fn a_session_that_is_talked_to_keeps_your_words() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        p.join(1, "claude", t);
        assert_eq!(p.followed(), None);
        open(&mut p, 1, "a", "one", t);
        p.pin();
        open(&mut p, 1, "b", "two", t);
        assert_eq!(p.followed(), Some((1, "a".into(), "one".into())), "a newer one does not take over");
        assert!(p.has(1, "a") && !p.has(1, "c") && !p.has(2, "a"));
        typed(&mut p, 1, "b", t);
        assert_eq!(p.followed().unwrap().2, "two", "but what you type does");
        assert!(!p.waits());
        state(&mut p, 1, "b", "wait", t);
        assert!(p.waits());
        p.read();
        assert!(p.bubble().is_some(), "the approval stays");
        answer(&mut p, 1, "b", "Done.", t);
        p.read();
        assert_eq!(said(&p), None);
        p.hear(1, Said::Close { s: "b".into() }, t);
        assert!(!p.has(1, "b"));
    }

    #[test]
    fn a_planted_secret_is_not_in_the_bubble() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        p.join(1, "claude", t);
        open(&mut p, 1, "a", "x", t);
        for (secret, around) in planted() {
            answer(&mut p, 1, "a", &around, t);
            let shown = said(&p).expect("something is shown").1.to_string();
            assert!(shown.starts_with("Look."), "{around:?}: {shown:?}");
            for part in secret.as_bytes().windows(5) { assert!(!shown.contains(std::str::from_utf8(part).unwrap()), "{around:?} shows {shown:?}"); }
        }
    }

    fn planted() -> Vec<(String, String)> {
        let word = "hunter2horse";
        let openai = ["sk", "-", "Zq8vK3mN7pR2tY6w"].concat();
        let github = ["gh", "p_", "R4tY7uI9oP2aS5dF8gH1jK3l"].concat();
        let slack = ["xox", "b-", "7391826450-QwErTyUiOp"].concat();
        let cloud = ["AK", "IA", "Q3EGRIXXD9JMZ7PL"].concat();
        let bearer = "vN4cX8zL2kJ6hG0fD5sA9q";
        let long = "9f8e7d6c5b4a39281706f5e4d3c2b1a0";
        [
            (word, format!("The password: {word}.")),
            (word, format!("Set DB_PASSWORD={word} now.")),
            (word, format!("The token is `{word}`.")),
            (word, format!("Run:\n```\nexport TOKEN={word}\n```")),
            (word, format!("| name | value |\n| --- | --- |\n| password | {word} |")),
            (word, format!("Passwords:\n\n- {word}\n- {word}")),
            (&openai, format!("Use {openai} for it.")),
            (&openai[7..], format!("Use sk-Zq8v\u{200b}{} for it.", &openai[7..])),
            (&github, format!("I used {github} here.")),
            (&slack, format!("I used {slack} here.")),
            (&cloud, format!("I used {cloud} here.")),
            (bearer, format!("Send Authorization: Bearer {bearer} with it.")),
            (long, format!("It is {long} here.")),
            (long, format!("```\n{long}\n```")),
            (long, format!("| {long} | b |\n| --- | --- |")),
            (word, format!("The password\u{b}is {word}.")),
            (word, format!("The password\ris {word}.")),
            (word, format!("Pass\u{200d}word: {word}")),
            (word, format!("Pass\u{200c}word: {word}")),
        ].into_iter().map(|(secret, around)| (secret.to_string(), format!("Look.\n\n{around}"))).collect()
    }

    #[test]
    fn a_secret_that_lies_across_the_cut_is_hidden_first() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        p.join(1, "claude", t);
        open(&mut p, 1, "a", "x", t);
        let key = ["sk", "-", "Zq8vK3mN7pR2tY6w"].concat();
        answer(&mut p, 1, "a", &format!("{}Use {key} now and then some more words.", "word ".repeat(78)), t);
        let shown = said(&p).unwrap().1;
        assert!(shown.ends_with(REST) && !shown.contains("sk-") && !shown.contains("Zq8"), "{shown}");
    }

    #[test]
    fn every_approval_has_a_number_of_its_own() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        p.join(1, "claude", t);
        p.join(2, "pi", t);
        open(&mut p, 1, "a", "x", t);
        assert_eq!(p.asking(), None);
        state(&mut p, 1, "a", "wait", t);
        let first = p.asking().unwrap();
        state(&mut p, 1, "a", "wait", t);
        state(&mut p, 2, "b", "wait", t);
        assert_eq!(p.asking(), Some(first), "the same approval, and not that of a session she does not follow");
        assert!(p.choose("pi", t));
        let other = p.asking().unwrap();
        assert!(p.choose("claude", t));
        assert_eq!((p.asking(), other != first), (Some(first), true), "asked again, it is still the same one");
        state(&mut p, 1, "a", "run", t);
        assert_eq!(p.asking(), None);
        answer(&mut p, 1, "a", "Between.", t);
        let between = p.answer().unwrap().0;
        state(&mut p, 1, "a", "wait", t);
        let second = p.asking().unwrap();
        assert!(![first, other, between].contains(&second));
    }

    #[test]
    fn a_session_that_closes_lets_her_finish_what_she_is_saying() {
        let t = Instant::now();
        for by_link in [false, true] {
            let mut p = Pet::new(t);
            p.join(1, "claude", t);
            open(&mut p, 1, "a", "x", t);
            let go = |p: &mut Pet| if by_link { p.leave(1, t) } else { p.hear(1, Said::Close { s: "a".into() }, t) };
            answer(&mut p, 1, "a", "Not spoken.", t);
            go(&mut p);
            assert_eq!(said(&p), None, "a bubble that is only read goes with its session");
            p.join(1, "claude", t);
            answer(&mut p, 1, "a", "Spoken.", t);
            assert_eq!(said(&p), None, "no session, no title");
            open(&mut p, 1, "a", "x", t);
            answer(&mut p, 1, "a", "Spoken.", t);
            let seq = p.answer().unwrap().0;
            p.keep(seq);
            go(&mut p);
            assert_eq!(p.answer(), Some((seq, "Spoken.")));
            p.done(seq, t);
            p.expire(t + S(60));
            assert_eq!(said(&p), None);
        }
    }

    #[test]
    fn typing_elsewhere_takes_what_she_is_saying() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        p.join(1, "claude", t);
        open(&mut p, 1, "a", "x", t);
        answer(&mut p, 1, "a", "Spoken.", t);
        p.keep(p.answer().unwrap().0);
        typed(&mut p, 1, "b", t);
        assert_eq!(p.answer(), None);
    }

    #[test]
    fn no_more_than_so_much_is_kept() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        p.join(1, "claude", t);
        for n in 0..100 { open(&mut p, 1, &n.to_string(), "x", t); }
        assert_eq!(p.links[0].sessions.len(), SESSIONS);
        open(&mut p, 1, &"i".repeat(ID + 1), "too long an id", t);
        open(&mut p, 1, "long", &"名".repeat(1000), t);
        state(&mut p, 1, "long", "wait", t);
        assert_eq!(p.bubble().unwrap().title.chars().count(), NAME);
        assert_eq!(p.links[0].sessions.len(), SESSIONS);
    }

    #[test]
    fn she_knows_how_long_she_is_alone() {
        let t = Instant::now();
        let mut p = Pet::new(t);
        assert_eq!(p.alone(t + S(7)), Some(S(7)));
        p.join(1, "claude", t + S(8));
        assert_eq!(p.alone(t + S(9)), None);
        p.leave(1, t + S(10));
        assert_eq!(p.alone(t + S(13)), Some(S(3)));
    }
}
