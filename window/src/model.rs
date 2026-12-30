use petrunner::pose::Pose;
use petrunner::words::{Change, Now, Reply, Said};
use std::time::{Duration, Instant};

pub const LATE: Duration = Duration::from_secs(5);

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub enum Mark { #[default] None, Saving, Saved, Failed(String) }

pub const STEPS: [&str; 4] = ["What is here", "Your agent", "Voice", "Microphone"];
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Go { Back, Next, Skip }

/// The step to show next, or whether setup was finished on leaving it.
pub fn go(at: usize, go: Go) -> Result<usize, bool> {
    match go {
        Go::Back => Ok(at.saturating_sub(1)),
        Go::Next if at + 1 < STEPS.len() => Ok(at + 1),
        Go::Next => Err(true),
        Go::Skip => Err(false),
    }
}

#[derive(Default)]
pub struct Model {
    now: Option<Now>,
    want: Change, connect: Option<String>, pose: Option<Option<Box<Pose>>>,
    flight: Option<(Said, Instant)>,
    pub mark: Mark,
}

impl Model {
    pub fn now(&self) -> Option<&Now> { self.now.as_ref() }
    pub fn shown(&self) -> Option<Now> {
        let mut now = self.now.clone()?;
        let sent = match &self.flight { Some((Said::Set(change), _)) => Some(change), _ => None };
        for change in sent.into_iter().chain([&self.want]) {
            if let Some(size) = change.size { now.size = size; }
            if let Some(figure) = change.figure { now.figure = figure; }
            if let Some(see_through) = change.see_through { now.see_through = see_through; }
            if let Some(monitor) = &change.monitor { now.monitor = Some(monitor.clone()); }
            if let Some(hidden) = change.hidden { now.hidden = hidden; }
            if let Some(voice) = change.voice { now.voice = voice; }
            if let Some(speaker) = change.speaker { now.speaker = speaker; }
            if let Some(volume) = change.volume { now.volume = volume; }
            if let Some(listen) = change.listen { now.listen = listen; }
            if let Some(mic) = &change.mic { now.mic = mic.clone(); }
        }
        if let Some(pose) = self.pose.as_ref().or(match &self.flight { Some((Said::Pose { pose }, _)) => Some(pose), _ => None }) { now.posed = pose.is_some(); }
        Some(now)
    }
    pub fn set(&mut self, change: Change, at: Instant) -> Option<Said> {
        self.now.as_ref()?;
        let want = &mut self.want;
        *want = Change { size: change.size.or(want.size), figure: change.figure.or(want.figure), see_through: change.see_through.or(want.see_through), monitor: change.monitor.or(want.monitor.take()), hidden: change.hidden.or(want.hidden), voice: change.voice.or(want.voice), speaker: change.speaker.or(want.speaker), volume: change.volume.or(want.volume), listen: change.listen.or(want.listen), mic: change.mic.or(want.mic.take()) };
        self.mark = Mark::Saving;
        self.next(at)
    }
    pub fn connect(&mut self, to: String, at: Instant) -> Option<Said> {
        self.now.as_ref()?;
        self.connect = Some(to);
        self.next(at)
    }
    pub fn pose(&mut self, pose: Option<Pose>, at: Instant) -> Option<Said> {
        self.now.as_ref()?;
        self.pose = Some(pose.map(Box::new));
        self.next(at)
    }
    fn next(&mut self, at: Instant) -> Option<Said> {
        if self.flight.is_some() { return None; }
        let said = if self.want != Change::default() { Said::Set(std::mem::take(&mut self.want)) }
            else if let Some(to) = self.connect.take() { Said::Connect { to } }
            else { Said::Pose { pose: self.pose.take()? } };
        self.flight = Some((said.clone(), at));
        Some(said)
    }
    pub fn hear(&mut self, reply: Reply, at: Instant) -> Option<Said> {
        match reply {
            Reply::Settings(now) => {
                if let Some((said, _)) = &self.flight && has(&now, said) {
                    if matches!(said, Said::Set(_)) && self.want == Change::default() { self.mark = Mark::Saved; }
                    self.flight = None;
                }
                if self.now.is_none() { self.mark = Mark::None; }
                self.now = Some(now);
            }
            Reply::No { why } => { self.flight = None; self.mark = Mark::Failed(why); }
            Reply::Want { .. } | Reply::Level { .. } | Reply::Prompt { .. } => return None,
        }
        self.next(at)
    }
    pub fn gone(&mut self) {
        let lost = self.flight.is_some() || self.want != Change::default();
        let mark = match &self.mark { _ if lost => Mark::Failed("She is gone. The last change may not be saved.".into()), Mark::Failed(why) => Mark::Failed(why.clone()), _ => Mark::None };
        *self = Model { mark, ..Model::default() };
    }
    pub fn late(&mut self, at: Instant) -> Option<Said> {
        if self.flight.as_ref().is_none_or(|(_, sent)| at.saturating_duration_since(*sent) < LATE) { return None; }
        self.flight = None;
        self.mark = Mark::Failed("She did not answer.".into());
        self.next(at)
    }
}

fn has(now: &Now, said: &Said) -> bool {
    fn is<T: PartialEq>(asked: &Option<T>, has: &T) -> bool { asked.as_ref().is_none_or(|a| a == has) }
    match said {
        Said::Set(c) => is(&c.size, &now.size) && is(&c.figure, &now.figure) && is(&c.see_through, &now.see_through) && is(&c.hidden, &now.hidden) && is(&c.voice, &now.voice) && is(&c.speaker, &now.speaker) && is(&c.volume, &now.volume) && is(&c.listen, &now.listen) && is(&c.mic, &now.mic) && c.monitor.as_ref().is_none_or(|m| now.monitor.as_ref() == Some(m)),
        Said::Connect { to } => now.chosen.as_ref() == Some(to),
        Said::Pose { pose } => now.posed == pose.is_some(),
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use petrunner::{Figure, Speaker};

    fn how() -> Now {
        Now { size: 320, figure: Figure::Puppet, see_through: 100, monitor: Some("A".into()), monitors: vec!["A".into(), "B".into()], hidden: false, harnesses: vec!["claude".into(), "pi".into()], chosen: Some("claude".into()), version: "0.1.0".into(), posed: false, voice: false, speaker: Speaker::Voice4, volume: 80, voice4: true, missing: None, gave: false, listen: false, mic: String::new(), mics: vec![] }
    }
    fn size(n: u32) -> Change { Change { size: Some(n), ..Change::default() } }
    fn there() -> (Model, Instant) {
        let (mut model, t) = (Model::default(), Instant::now());
        assert_eq!(model.hear(Reply::Settings(how()), t), None);
        (model, t)
    }
    fn answer(model: &mut Model, change: impl FnOnce(&mut Now), t: Instant) -> Option<Said> {
        let mut now = model.now().unwrap().clone();
        change(&mut now);
        model.hear(Reply::Settings(now), t)
    }

    #[test]
    fn a_change_is_sent_at_once_and_saved_after_her_answer() {
        let (mut m, t) = there();
        assert_eq!(m.set(size(400), t), Some(Said::Set(size(400))));
        assert_eq!((m.mark.clone(), m.shown().unwrap().size, m.now().unwrap().size), (Mark::Saving, 400, 320));
        assert_eq!(answer(&mut m, |n| n.size = 400, t), None);
        assert_eq!((m.mark.clone(), m.shown().unwrap().size), (Mark::Saved, 400));
    }

    #[test]
    fn a_dragged_slider_sends_the_latest_only() {
        let (mut m, t) = there();
        assert!(m.set(size(321), t).is_some());
        for n in 322..500 { assert_eq!(m.set(size(n), t), None, "one is on its way"); }
        assert_eq!(m.set(Change { see_through: Some(50), ..Change::default() }, t), None);
        let next = answer(&mut m, |n| n.size = 321, t);
        assert_eq!(next, Some(Said::Set(Change { size: Some(499), see_through: Some(50), ..Change::default() })));
        assert_eq!((m.mark.clone(), m.shown().unwrap().size), (Mark::Saving, 499), "not saved before the last is answered");
        assert_eq!(answer(&mut m, |n| (n.size, n.see_through) = (499, 50), t), None);
        assert_eq!(m.mark, Mark::Saved);
    }

    #[test]
    fn the_voice_is_shown_as_chosen_and_saved_when_she_has_it() {
        let (mut m, t) = there();
        let change = Change { voice: Some(true), speaker: Some(Speaker::Light), volume: Some(30), ..Change::default() };
        assert_eq!(m.set(change.clone(), t), Some(Said::Set(change)));
        let shown = m.shown().unwrap();
        assert_eq!((shown.voice, shown.speaker, shown.volume, m.mark.clone()), (true, Speaker::Light, 30, Mark::Saving));
        answer(&mut m, |n| n.voice = true, t);
        assert_eq!(m.mark, Mark::Saving, "not all of it yet");
        answer(&mut m, |n| (n.speaker, n.volume) = (Speaker::Light, 30), t);
        assert_eq!(m.mark, Mark::Saved);
    }

    #[test]
    fn the_microphone_is_saved_when_she_has_it() {
        let (mut m, t) = there();
        let listen = Change { listen: Some(true), ..Change::default() };
        assert_eq!(m.set(listen.clone(), t), Some(Said::Set(listen)));
        assert_eq!(m.hear(Reply::Level { level: 5 }, t), None);
        answer(&mut m, |_| {}, t);
        assert_eq!(m.mark, Mark::Saving, "she has not got it yet");
        answer(&mut m, |now| now.listen = true, t);
        assert_eq!(m.mark, Mark::Saved);
        let mic = Change { mic: Some("a.b".into()), ..Change::default() };
        assert_eq!(m.set(mic.clone(), t), Some(Said::Set(mic)));
        answer(&mut m, |now| (now.listen, now.mic) = (true, "a.b".into()), t);
        assert_eq!((&m.mark, m.now().map(|now| now.mic.as_str())), (&Mark::Saved, Some("a.b")));
    }

    #[test]
    fn what_changes_elsewhere_shows_here() {
        let (mut m, t) = there();
        assert_eq!(answer(&mut m, |n| (n.size, n.hidden, n.monitor) = (200, true, Some("B".into())), t), None);
        let shown = m.shown().unwrap();
        assert_eq!((shown.size, shown.hidden, shown.monitor.as_deref(), m.mark.clone()), (200, true, Some("B"), Mark::None));
        m.set(size(600), t);
        answer(&mut m, |n| n.see_through = 40, t);
        assert_eq!((m.mark.clone(), m.shown().unwrap().size, m.shown().unwrap().see_through), (Mark::Saving, 600, 40));
        answer(&mut m, |n| n.size = 600, t);
        assert_eq!(m.mark, Mark::Saved);
    }

    #[test]
    fn her_no_is_said_and_her_values_come_back() {
        let (mut m, t) = there();
        m.set(Change { monitor: Some("B".into()), ..Change::default() }, t);
        assert_eq!(m.hear(Reply::No { why: "there is no such monitor".into() }, t), None);
        assert_eq!((m.mark.clone(), m.shown().unwrap().monitor.as_deref()), (Mark::Failed("there is no such monitor".into()), Some("A")));
        assert_eq!(m.hear(Reply::Want { state: true, text: false }, t), None, "a line for a harness means nothing here");
    }

    #[test]
    fn harness_and_pose_take_their_turn() {
        let (mut m, t) = there();
        m.set(size(400), t);
        assert_eq!(m.connect("pi".into(), t), None);
        assert_eq!(m.pose(Some(Pose::default()), t), None);
        assert_eq!(m.pose(Some(Pose { turn: 5, ..Pose::default() }), t), None);
        assert!(m.shown().unwrap().posed && !m.now().unwrap().posed, "chosen, not yet answered");
        assert_eq!(answer(&mut m, |n| n.size = 400, t), Some(Said::Connect { to: "pi".into() }));
        assert_eq!(answer(&mut m, |n| n.chosen = Some("pi".into()), t), Some(Said::Pose { pose: Some(Box::new(Pose { turn: 5, ..Pose::default() })) }));
        assert_eq!(answer(&mut m, |n| n.posed = true, t), None);
        assert_eq!(m.mark, Mark::Saved, "a choice of harness or a pose is not a thing that is saved, and leaves the mark");
        assert_eq!(m.pose(None, t), Some(Said::Pose { pose: None }));
        assert_eq!(answer(&mut m, |n| n.posed = false, t), None);
    }

    #[test]
    fn setup_goes_forth_and_back_and_is_finished_or_skipped() {
        let last = STEPS.len() - 1;
        assert_eq!((go(0, Go::Next), go(2, Go::Back), go(0, Go::Back)), (Ok(1), Ok(1), Ok(0)));
        assert_eq!(go(last, Go::Next), Err(true), "finished");
        for at in 0..STEPS.len() { assert_eq!(go(at, Go::Skip), Err(false), "{at}"); }
    }

    #[test]
    fn gone_or_silent() {
        let (mut m, t) = there();
        m.set(size(400), t);
        m.set(size(500), t);
        assert_eq!(m.late(t + LATE - Duration::from_millis(1)), None);
        assert_eq!(m.late(t + LATE), Some(Said::Set(size(500))), "the next one is tried");
        assert!(matches!(m.mark, Mark::Failed(_)));
        m.gone();
        assert_eq!(m.late(t + LATE * 3), None);
        assert_eq!((m.now(), m.shown()), (None, None));
        assert!(matches!(m.mark, Mark::Failed(_)), "a change that was not answered is not called saved");
        assert_eq!(m.set(size(600), t), None, "with nobody there nothing is sent");
        assert_eq!(m.hear(Reply::Settings(how()), t), None, "and nothing waits for her");
        m.gone();
        assert_eq!(m.mark, Mark::None);
    }
}
