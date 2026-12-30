use crate::client::{self, Event};
use crate::look::*;
use crate::install::{Job, CLAUDE};
use crate::model::{Go, Mark, Model, STEPS, go};
use crate::stage::{self, Stage};
use crate::ui::{self, Kind, button, card, choices, note, row, words};
use gpui::{prelude::*, *};
use gpui_base::input::{Input, InputEvent, InputState};
use gpui_base::slider::{SliderEvent, SliderState};
use gpui_base::{Scrollbar, ScrollbarMode};
use petrunner::{Figure, SEE_THROUGH, SIZES, Speaker, art, config_folder, door, link, setup::{self, Check}, pose::{ARMS, HANDLES, Pose, Poses}, words::{self, Change, Now, Reply, Said}};
use std::io::Write;
use std::path::PathBuf;
use std::sync::Arc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Page { Setup, Look, Poses, Voice, Connections, About }
const PAGES: [(Page, &str, &str); 6] = [
    (Page::Setup, "Setup", "Four short steps. Nothing is changed or downloaded until you ask."),
    (Page::Look, "Look", "How she stands on your desktop. Each change reaches her at once."),
    (Page::Poses, "Poses", "Pose the puppet, keep a pose under a name, show it on your desktop."),
    (Page::Voice, "Voice", "Her voice, and your microphone."),
    (Page::Connections, "Connections", "Which coding agent she listens to."),
    (Page::About, "About and licences", "Who drew her, and what may be done with the drawings."),
];
const HARNESSES: [(&str, &str); 6] = [("claude", "Claude Code"), ("netrunner", "Netrunner"), ("opencode", "OpenCode"), ("pi", "Pi"), ("dsh", "DeepSeek Harness"), ("freebuff", "Freebuff")];
fn without_it(harness: &str) -> Option<String> {
    Some(match harness {
        "claude" => "In Claude Code: /plugin install petrunner --marketplace VenTheZone/petrunner".into(),
        "opencode" | "pi" => format!("Install its plugin: github.com/VenTheZone/petrunner, folder plugins/{harness}"),
        "freebuff" => "Set it up: github.com/VenTheZone/petrunner, folder plugins/freebuff".into(),
        "netrunner" | "dsh" => "Its plugin for Petrunner is not there yet.".into(),
        _ => return None,
    })
}
const GROUPS: [(&str, std::ops::Range<usize>); 3] = [("Head and eyes", 0..7), ("Brows and mouth", 7..12), ("Body", 12..15)];
const COMING: Duration = Duration::from_secs(10);

type Columns = [Vec<Div>; 2];

fn found() -> Vec<Check> { std::env::current_exe().map(|exe| setup::checks(&exe, &setup::data().join("speech"), &setup::search())).unwrap_or_default() }
fn remembered() -> Option<bool> { config_folder().and_then(|folder| setup::kept(&folder)) }
fn guide_card(title: &str, lines: [&str; 2]) -> Div { card(title.to_string()).child(words(lines[0].to_string())).child(note(lines[1].to_string())) }
fn not_there(why: &str) -> Div { card("Her voice is not there").child(words(why.to_string()).id("voice-missing").role(Role::Status).text_color(ink(PINK))) }

fn called(harness: &str) -> String { HARNESSES.iter().find(|h| h.0 == harness).map_or_else(|| harness.to_string(), |h| h.1.into()) }

pub struct View {
    model: Model,
    out: Option<door::Stream>,
    refused: Option<SharedString>,
    page: Page,
    step: usize,
    busy: Option<Job>,
    result: Option<(Job, Result<String, String>)>,
    checks: Vec<Check>,
    before: Option<bool>,
    unkept: Option<SharedString>,
    stage: Entity<Stage>,
    size: Entity<SliderState>,
    see: Entity<SliderState>,
    volume: Entity<SliderState>,
    pose: Pose,
    numbers: Vec<Entity<SliderState>>,
    poses: Poses,
    said: Option<SharedString>,
    name: Entity<InputState>,
    new_name: Entity<InputState>,
    renaming: Option<String>,
    deleting: Option<String>,
    started: Option<Instant>,
    testing: bool,
    level: u32,
    refused_test: Option<SharedString>,
    start_said: Option<SharedString>,
    scroll: ScrollHandle,
    face: Option<Arc<RenderImage>>,
    _typed: Vec<Subscription>,
}

fn slider<T: 'static>(min: i32, max: i32, value: i32, cx: &mut Context<T>) -> Entity<SliderState> {
    cx.new(|_| SliderState::new().min(min as f32).max(max as f32).step(1.).default_value(value as f32))
}

impl View {
    pub fn new(folder: PathBuf, calm: bool, setup: bool, window: &mut Window, cx: &mut Context<Self>) -> View {
        cx.observe_window_activation(window, |view, window, cx| if !window.is_window_active() { view.test(false, cx) }).detach();
        let (tell, events) = async_channel::bounded(16);
        client::watch(folder, tell);
        cx.spawn_in(window, async move |view, cx| while let Ok(event) = events.recv().await { if view.update_in(cx, |view, window, cx| view.event(event, window, cx)).is_err() { break; } }).detach();
        cx.spawn_in(window, async move |view, cx| loop {
            cx.background_executor().timer(Duration::from_secs(1)).await;
            if view.update(cx, |view, cx| view.tick(cx)).is_err() { break; }
        }).detach();

        let size = slider(*SIZES.start() as i32, *SIZES.end() as i32, 320, cx);
        let see = slider(*SEE_THROUGH.start() as i32, *SEE_THROUGH.end() as i32, 100, cx);
        let volume = slider(0, 100, 80, cx);
        let numbers: Vec<_> = HANDLES.iter().map(|h| slider(h.min, h.max, h.rest, cx)).collect();
        let name = cx.new(|cx| InputState::new(window, cx).placeholder("Name for this pose"));
        let new_name = cx.new(|cx| InputState::new(window, cx));
        let mut typed = vec![
            cx.subscribe(&size, |view, _, event, cx| if let SliderEvent::Change(value) = event { view.change(Change { size: Some(value.end().round() as u32), ..Change::default() }, cx); }),
            cx.subscribe(&see, |view, _, event, cx| if let SliderEvent::Change(value) = event { view.change(Change { see_through: Some(value.end().round() as u32), ..Change::default() }, cx); }),
            cx.subscribe(&volume, |view, _, event, cx| if let SliderEvent::Change(value) = event { view.change(Change { volume: Some(value.end().round() as u32), ..Change::default() }, cx); }),
            cx.subscribe_in(&name, window, |view, _, event, window, cx| if matches!(event, InputEvent::PressEnter { .. }) { view.save(window, cx); }),
            cx.subscribe_in(&new_name, window, |view, _, event, window, cx| if matches!(event, InputEvent::PressEnter { .. }) { view.rename(window, cx); }),
        ];
        for (n, state) in numbers.iter().enumerate() {
            typed.push(cx.subscribe(state, move |view, _, event, cx| if let SliderEvent::Change(value) = event {
                *view.pose.numbers()[n] = value.end().round() as i32;
                view.posed(cx);
            }));
        }
        let (poses, warning) = Poses::load(config_folder().map(|folder| folder.join("poses.json")));
        let face = art::sticker("whale/chibi/whale-3.webp").ok().and_then(|(pixels, from)| stage::picture(art::shrink(&pixels, from, (197, 240)), 197, 240));
        View {
            model: Model::default(), out: None, refused: None, page: if setup { Page::Setup } else { Page::Look }, step: 0, busy: None, result: None, checks: found(), before: remembered(), unkept: None, stage: cx.new(|cx| Stage::new(calm, window, cx)), size, see, volume, pose: Pose::default(), numbers,
            poses, said: warning.map(Into::into), name, new_name, renaming: None, deleting: None, testing: false, level: 0, refused_test: None, started: None, start_said: None, scroll: ScrollHandle::new(), face, _typed: typed,
        }
    }

    fn send(&mut self, said: Option<Said>) {
        if let (Some(said), Some(out)) = (said, &mut self.out) { let _ = out.write_all(words::write(&said).as_bytes()); }
    }
    fn event(&mut self, event: Event, window: &mut Window, cx: &mut Context<Self>) {
        let now = Instant::now();
        match event {
            Event::There(reply, out) => {
                (self.out, self.refused, self.started, self.start_said) = (Some(out), None, None, None);
                let next = self.model.hear(reply, now);
                self.send(next);
            }
            Event::Heard(Reply::Level { level }) => self.level = level.min(100),
            Event::Heard(Reply::No { why }) if self.testing => (self.testing, self.refused_test) = (false, Some(why.into())),
            Event::Heard(reply) => { let next = self.model.hear(reply, now); self.send(next); }
            Event::Gone => { self.model.gone(); (self.out, self.testing) = (None, false); }
            Event::Refused(why) => { self.model.gone(); (self.out, self.refused) = (None, Some(why.into())); }
        }
        if let Some(how) = self.model.shown() {
            for (state, value) in [(&self.size, how.size), (&self.see, how.see_through), (&self.volume, how.volume)] {
                if state.read(cx).value().end().round() as u32 != value { state.update(cx, |s, cx| s.set_value(value as f32, window, cx)); }
            }
        }
        cx.notify();
    }
    fn tick(&mut self, cx: &mut Context<Self>) {
        let next = self.model.late(Instant::now());
        if next.is_some() { self.send(next); cx.notify(); }
        if self.started.is_some_and(|at| at.elapsed() > COMING) {
            (self.started, self.start_said) = (None, Some("She did not come up. Run petrunner in a terminal to see why.".into()));
            cx.notify();
        }
    }
    fn change(&mut self, change: Change, cx: &mut Context<Self>) {
        let next = self.model.set(change, Instant::now());
        self.send(next);
        cx.notify();
    }
    fn on_desktop(&mut self, show: bool, cx: &mut Context<Self>) {
        let next = self.model.pose(show.then(|| self.pose.clone()), Instant::now());
        self.send(next);
        cx.notify();
    }
    fn posed(&mut self, cx: &mut Context<Self>) {
        if self.model.shown().is_some_and(|how| how.posed) { self.on_desktop(true, cx); }
        cx.notify();
    }
    fn set_pose(&mut self, pose: Pose, window: &mut Window, cx: &mut Context<Self>) {
        self.pose = pose;
        for (n, state) in self.numbers.iter().enumerate() {
            let value = self.pose.number(n) as f32;
            state.update(cx, |s, cx| s.set_value(value, window, cx));
        }
        self.posed(cx);
    }
    fn told(&mut self, done: Result<Option<String>, String>, well: String) -> bool {
        let good = done.is_ok();
        self.said = Some(match done { Ok(more) => more.map_or(well.clone(), |more| format!("{well} {more}")), Err(why) => why }.into());
        good
    }
    fn save(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let name = self.name.read(cx).value().trim().to_string();
        let done = self.poses.save(&name, &self.pose);
        if self.told(done, format!("Saved “{name}”.")) { self.name.update(cx, |f, cx| f.set_value("", window, cx)); }
        cx.notify();
    }
    fn rename(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(from) = self.renaming.clone() else { return };
        let to = self.new_name.read(cx).value().trim().to_string();
        let done = self.poses.rename(&from, &to);
        if self.told(done, format!("Renamed to “{to}”.")) { self.close(window, cx); }
        cx.notify();
    }
    fn close(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.renaming.take().is_some() { self.name.update(cx, |f, cx| f.focus(window, cx)); }
        self.deleting = None;
        cx.notify();
    }
    fn test(&mut self, on: bool, cx: &mut Context<Self>) {
        if on == self.testing { return; }
        (self.testing, self.level, self.refused_test) = (on, 0, None);
        self.send(Some(Said::Test { end: !on }));
        cx.notify();
    }
    fn turn_to(&mut self, page: Page, cx: &mut Context<Self>) {
        self.test(false, cx);
        (self.page, self.renaming, self.deleting) = (page, None, None);
        if page == Page::Setup { (self.checks, self.before, self.unkept) = (found(), remembered(), None); }
        self.scroll.set_offset(Point::default());
        cx.notify();
    }
    fn walk(&mut self, to: Go, cx: &mut Context<Self>) {
        self.test(false, cx);
        match go(self.step, to) {
            Ok(step) => {
                self.step = step;
                self.scroll.set_offset(Point::default());
            }
            Err(finished) => match config_folder().ok_or_else(|| "HOME is not set".to_string()).and_then(|folder| setup::keep(&folder, finished).map_err(|e| e.kind().to_string())) {
                Ok(()) => { self.step = 0; self.turn_to(Page::Look, cx); }
                Err(why) => self.unkept = Some(format!("Setup could not be remembered: {why}").into()),
            },
        }
        cx.notify();
    }
    fn start_her(&mut self, cx: &mut Context<Self>) {
        let exe = std::env::current_exe().map(|exe| exe.with_file_name("petrunner"));
        match exe.and_then(|exe| link::start_her(&exe, &[])) {
            Ok(mut child) => {
                let _ = std::thread::Builder::new().name("her start".into()).spawn(move || child.wait());
                (self.started, self.start_said) = (Some(Instant::now()), Some("Starting her…".into()));
            }
            Err(e) => self.start_said = Some(format!("She cannot be started: {}. Her program, petrunner, has to lie beside this window's.", e.kind()).into()),
        }
        cx.notify();
    }

    fn sidebar(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let how = self.model.shown();
        let (dot, colour, state) = match &how {
            None => ("○", MUTED, "Not running".to_string()),
            Some(how) if how.hidden => ("◐", YELLOW, "Hidden".to_string()),
            Some(how) => ("●", GREEN, how.monitor.as_ref().map_or("On the desktop".into(), |m| format!("On the desktop · {m}"))),
        };
        let listens = how.and_then(|how| how.chosen).map_or_else(|| "No harness connected".to_string(), |h| format!("Listens to {}", called(&h)));
        let nav = PAGES.iter().map(|&(page, title, _)| {
            let kind = if self.page == page { Kind::Chosen } else { Kind::Plain };
            button(format!("page-{title}"), title, kind, None, window, cx).w_full().justify_start().on_click(cx.listener(move |view, _, _, cx| view.turn_to(page, cx)))
        }).collect::<Vec<_>>();
        div().flex().flex_col().flex_none().w(px(236.)).h_full().p(px(16.)).gap(px(8.)).bg(ink(DEEP)).border_r_1().border_color(ink(LINE))
            .child(div().flex().flex_col().items_center().gap(px(4.))
                .children(self.face.clone().map(|face| img(face).w(px(98.)).h(px(120.))))
                .child(div().text_size(px(TITLE)).font_weight(FontWeight::BOLD).text_color(ink(YELLOW)).child("PETRUNNER"))
                .child(div().px(px(10.)).border_1().border_color(ink(PINK)).rounded(px(10.)).text_size(px(SMALL)).text_color(ink(PINK)).child("Fan-made")))
            .child(div().id("pages").flex().flex_col().gap(px(4.)).mt(px(8.)).role(Role::Navigation).aria_label("Pages").children(nav))
            .child(div().flex_1())
            .child(div().flex().flex_col().pt(px(8.)).border_t_1().border_color(ink(LINE))
                .child(div().flex().gap(px(6.)).text_size(px(SMALL)).text_color(ink(colour)).child(dot).child(div().min_w_0().child(state)))
                .child(div().text_size(px(SMALL)).text_color(ink(MUTED)).child(listens)))
    }

    fn header(&self) -> Div {
        let (_, title, line) = PAGES.iter().find(|p| p.0 == self.page).expect("a page");
        let mark = match &self.model.mark {
            Mark::None => None,
            Mark::Saving => Some((MUTED, SharedString::from("Saving…"))),
            Mark::Saved => Some((GREEN, "✓ Saved".into())),
            Mark::Failed(why) => Some((PINK, format!("Not saved: {why}").into())),
        };
        div().flex_none().flex().items_start().gap(px(16.))
            .child(div().flex_1().min_w_0().child(div().text_size(px(TITLE)).font_weight(FontWeight::BOLD).child(*title)).child(note(*line)))
            .children(mark.map(|(colour, text)| div().id("saved").role(Role::Status).aria_label(text.clone()).max_w(px(320.)).pt(px(8.)).text_size(px(BODY)).font_weight(FontWeight::BOLD).text_color(ink(colour)).child(text)))
    }

    fn preview(&self, high: f32, cx: &mut Context<Self>) -> Div {
        let how = self.model.shown();
        let posing = self.page == Page::Poses;
        let figure = if posing { Figure::Puppet } else { how.as_ref().map_or(Figure::Puppet, |how| how.figure) };
        self.stage.update(cx, |stage, _| stage.show(figure, posing.then_some(&self.pose)));
        let room = high - 34.;
        let look = how.as_ref().filter(|_| self.page == Page::Look);
        let tall = look.map_or(room, |how| (how.size as f32).min(room));
        let (w, h) = art::Art::size(figure, tall as u32);
        let solid = look.map_or(1., |how| if how.hidden { 0.25 } else { how.see_through as f32 / 100. });
        let under = match look {
            Some(how) if how.hidden => "Hidden on the desktop.".to_string(),
            Some(how) if how.size as f32 > room => format!("Shown smaller. On the desktop she is {} pixels high.", how.size),
            Some(_) => "Shown in her size on the desktop.".into(),
            None if posing => "The pose in the editor.".into(),
            None => String::new(),
        };
        div().flex_none().h(px(high)).flex().flex_col().items_center().justify_end().bg(linear_gradient(180., linear_color_stop(ink(SKY), 0.), linear_color_stop(ink(SHORE), 1.))).border_1().border_color(ink(LINE)).rounded(px(10.)).overflow_hidden()
            .child(div().w(px(w as f32)).h(px(h as f32)).opacity(solid).child(self.stage.clone()))
            .children((!under.is_empty()).then(|| div().w_full().h(px(28.)).bg(ink(DEEP)).flex().items_center().justify_center().border_t_1().border_color(ink(LINE)).child(note(under))))
    }

    fn missing(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        if self.model.now().is_some() { return None; }
        let start = button("start", "Start her", Kind::Chosen, Some(&self.scroll), window, cx).on_click(cx.listener(|view, _, _, cx| view.start_her(cx)));
        Some(card("Petrunner is not running").child(words("She is not on your desktop, so nothing can be changed there."))
            .children(self.refused.clone().map(|why| words(why).text_color(ink(PINK))))
            .child(row().child(start).children(self.start_said.clone().map(note))))
    }

    fn look_page(&self, how: Now, window: &mut Window, cx: &mut Context<Self>) -> Columns {
        let figures: [SharedString; 2] = ["Puppet".into(), "Chibi".into()];
        let figure = choices("figure", "Figure", &figures, Some((how.figure == Figure::Chibi) as usize), &self.scroll,
            cx.listener(|view, &i: &usize, _, cx| view.change(Change { figure: Some(if i == 0 { Figure::Puppet } else { Figure::Chibi }), ..Change::default() }, cx)), window, cx);
        let size = ui::slider(&self.size, "Size".into(), &self.scroll, window, cx);
        let see = ui::slider(&self.see, "See-through".into(), &self.scroll, window, cx);
        let names: Vec<SharedString> = how.monitors.iter().map(|m| m.clone().into()).collect();
        let on = how.monitor.as_ref().and_then(|m| how.monitors.iter().position(|n| n == m));
        let all = how.monitors.clone();
        let monitors = choices("monitor", "Monitor", &names, on, &self.scroll, cx.listener(move |view, &i: &usize, _, cx| view.change(Change { monitor: all.get(i).cloned(), ..Change::default() }, cx)), window, cx);
        let hidden = how.hidden;
        let hide = button("hide", if hidden { "Show her" } else { "Hide her" }, Kind::Plain, Some(&self.scroll), window, cx)
            .on_click(cx.listener(move |view, _, _, cx| view.change(Change { hidden: Some(!hidden), ..Change::default() }, cx)));
        let value = |text: String| div().font_family(MONO).text_size(px(BODY)).text_color(ink(YELLOW)).child(text);
        [
            vec![
                card("Figure").child(figure).child(note("The puppet moves and stands on the lower edge of a monitor. The chibi is her small self and stands anywhere.")),
                card("Size").child(value(format!("{} pixels high", how.size))).child(size).child(note("80 to 1000. Arrow keys move one pixel, Page Up and Page Down ten.")),
            ],
            vec![
                card("See-through").child(value(format!("{} % of her is there", how.see_through))).child(see).child(note("100 % is solid, 25 % is faint.")),
                card("Monitor and visibility").child(monitors).child(row().child(hide).child(words(if hidden { "She is hidden." } else { "She is there to be seen." }))),
            ],
        ]
    }

    fn voice_page(&self, how: Now, with_microphone: bool, window: &mut Window, cx: &mut Context<Self>) -> Columns {
        let mut columns: Columns = Default::default();
        let works = how.missing.is_none();
        if works || how.voice {
            let on = choices("voice", "Voice", &["Off".into(), "On".into()], Some(how.voice as usize), &self.scroll,
                cx.listener(|view, &i: &usize, _, cx| view.change(Change { voice: Some(i == 1), ..Change::default() }, cx)), window, cx);
            columns[0].push(card("Voice").child(on).child(note("On, she reads the first sentences of each final answer aloud. Typing makes her quiet, and so do Quiet in her menu and petrunner quiet. Secrets are hidden, but masking is never complete.")));
        }
        let microphone = (with_microphone && (works || how.listen)).then(|| self.microphone(&how, window, cx));
        if let Some(why) = &how.missing {
            columns[0].push(not_there(why));
            columns[1].extend(microphone);
            return columns;
        }
        if how.gave { columns[0].push(card("The voice stopped").child(words("It failed. Switch the voice off and on to try again.").id("voice-gave").role(Role::Status).text_color(ink(PINK)))); }
        let which = card("Which voice");
        columns[1].push(if how.voice4 {
            let names: [SharedString; 2] = ["Voice 4".into(), "Light".into()];
            let which_one = choices("speaker", "Which voice", &names, Some((how.speaker == Speaker::Light) as usize), &self.scroll,
                cx.listener(|view, &i: &usize, _, cx| view.change(Change { speaker: Some(if i == 0 { Speaker::Voice4 } else { Speaker::Light }), ..Change::default() }, cx)), window, cx);
            which.child(which_one).child(note("Voice 4 needs a graphics card with Vulkan. Light speaks when it cannot."))
        } else {
            which.child(words("Light")).child(note(if cfg!(windows) { "Voice 4 is not there on Windows yet." } else if cfg!(target_os = "macos") { "Voice 4 is not there on the Mac yet." } else { "Voice 4 is offered once its files are there: get-voices.sh voice4, in her folder, loads them." }))
        });
        let volume = ui::slider(&self.volume, "Volume".into(), &self.scroll, window, cx);
        columns[1].push(card("Volume").child(div().font_family(MONO).text_size(px(BODY)).text_color(ink(YELLOW)).child(format!("{} %", how.volume))).child(volume));
        columns[0].extend(microphone);
        columns
    }

    fn microphone(&self, how: &Now, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let on = choices("listen", "Microphone", &["Off".into(), "On".into()], Some(how.listen as usize), &self.scroll,
            cx.listener(|view, &i: &usize, _, cx| { view.test(false, cx); view.change(Change { listen: Some(i == 1), ..Change::default() }, cx) }), window, cx);
        let card = card("Microphone").child(on).child(note("On, hold the sign by her, or a key bound to petrunner talk, and speak. The microphone is open only while you hold, 60 seconds at most. The words go to the session the sign names. She never answers an approval by voice."));
        if !how.listen { return card; }
        let (ids, names): (Vec<String>, Vec<SharedString>) = std::iter::once((String::new(), "Desktop's default".into())).chain(how.mics.iter().map(|(id, name)| (id.clone(), name.clone().into()))).unzip();
        let chosen = ids.iter().position(|id| *id == how.mic);
        let which = choices("mic", "Which microphone", &names, chosen, &self.scroll,
            cx.listener(move |view, &i: &usize, _, cx| view.change(Change { mic: ids.get(i).cloned(), ..Change::default() }, cx)), window, cx);
        let hold = button("test-mic", if self.testing { "Listening…" } else { "Hold to test" }, if self.testing { Kind::Chosen } else { Kind::Plain }, Some(&self.scroll), window, cx)
            .on_mouse_down(MouseButton::Left, cx.listener(|view, _, _, cx| view.test(true, cx)))
            .on_mouse_up(MouseButton::Left, cx.listener(|view, _, _, cx| view.test(false, cx)))
            .on_mouse_up_out(MouseButton::Left, cx.listener(|view, _, _, cx| view.test(false, cx)))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, _, cx| if matches!(event.keystroke.key.as_str(), "space" | "enter") && !event.is_held { view.test(true, cx) }));
        let loud = (self.level as f32 / 100.).sqrt();
        let meter = div().id("level").role(Role::Meter).aria_label("Microphone level").aria_numeric_value(self.level as f64)
            .flex_1().min_w(px(120.)).h(px(10.)).rounded(px(5.)).bg(ink(EDGE)).overflow_hidden().child(div().h_full().w(relative(loud)).bg(ink(CYAN)));
        card.child(which)
            .child(row().child(hold).children(self.testing.then(|| div().text_color(ink(PINK)).child("●"))).children(self.testing.then_some(meter)))
            .children(self.refused_test.clone().map(|why| words(why).id("test-refused").role(Role::Status).text_color(ink(PINK))))
    }

    fn number(&self, n: usize, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let handle = &HANDLES[n];
        let value = self.pose.number(n);
        let kind = if value == handle.rest { Kind::Off } else { Kind::Plain };
        let reset = button(format!("reset-{}", handle.key), "Reset", kind, Some(&self.scroll), window, cx).min_h(px(28.)).text_size(px(SMALL)).aria_label(SharedString::from(format!("Reset {}", handle.label)))
            .when(kind != Kind::Off, |d| d.on_click(cx.listener(move |view, _, window, cx| { let mut pose = view.pose.clone(); *pose.numbers()[n] = HANDLES[n].rest; view.set_pose(pose, window, cx); })));
        let slider = ui::slider(&self.numbers[n], handle.label.into(), &self.scroll, window, cx);
        div().flex().flex_col()
            .child(div().flex().items_center().gap(px(8.)).child(div().flex_1().min_w_0().text_size(px(BODY)).font_weight(FontWeight::BOLD).child(handle.label))
                .child(div().font_family(MONO).text_size(px(SMALL)).text_color(ink(YELLOW)).child(value.to_string())).child(reset))
            .child(div().flex().items_center().gap(px(4.)).child(note(handle.ends.0).flex_none().w(px(56.))).child(slider.flex_1().min_w_0()).child(note(handle.ends.1).flex_none().w(px(56.)).text_right()))
    }

    fn poses_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Columns {
        let how = self.model.shown();
        let shows = how.as_ref().is_some_and(|how| how.posed);
        let why_not = match &how {
            None => Some("She is not running."),
            Some(how) if how.figure != Figure::Puppet => Some("Her small self has no poses. Switch to the puppet on the Look page."),
            Some(how) if how.hidden => Some("She is hidden. Show her on the Look page."),
            Some(_) => None,
        };
        let kind = if shows { Kind::Chosen } else if why_not.is_some() { Kind::Off } else { Kind::Plain };
        let show = button("show-pose", if shows { "Stop showing on desktop" } else { "Show on desktop" }, kind, Some(&self.scroll), window, cx)
            .when(kind != Kind::Off, |d| d.on_click(cx.listener(move |view, _, _, cx| view.on_desktop(!shows, cx))));
        let rest = self.pose == Pose::default();
        let reset = button("reset-all", "Reset all", if rest { Kind::Off } else { Kind::Plain }, Some(&self.scroll), window, cx)
            .when(!rest, |d| d.on_click(cx.listener(|view, _, window, cx| view.set_pose(Pose::default(), window, cx))));
        let desktop = card("On the desktop").child(row().child(show).child(reset))
            .child(note(why_not.unwrap_or(if shows { "She holds this pose while this window is open. Changes reach her at once." } else { "The preview above changes with every slider. Your desktop does not, until you show it there." })));
        let saved = self.saved(window, cx);
        let head = card(GROUPS[0].0).children(GROUPS[0].1.clone().map(|n| self.number(n, window, cx)).collect::<Vec<_>>());
        let arms: Vec<SharedString> = ARMS.iter().map(|a| a.1.into()).collect();
        let chosen = ARMS.iter().position(|a| a.0 == self.pose.arms);
        let arms = choices("arms", "Arms", &arms, chosen, &self.scroll, cx.listener(|view, &i: &usize, _, cx| { view.pose.arms = ARMS[i].0.into(); view.posed(cx); }), window, cx);
        let arms = card("Arms").child(arms);
        let face = card(GROUPS[1].0).children(GROUPS[1].1.clone().map(|n| self.number(n, window, cx)).collect::<Vec<_>>());
        let cat = self.pose.cat;
        let toggle = button("cat", if cat { "Cat mouth: on" } else { "Cat mouth: off" }, Kind::Plain, Some(&self.scroll), window, cx).role(Role::Switch).aria_toggled(if cat { Toggled::True } else { Toggled::False })
            .on_click(cx.listener(move |view, _, _, cx| { view.pose.cat = !cat; view.posed(cx); }));
        let body = card(GROUPS[2].0).children(GROUPS[2].1.clone().map(|n| self.number(n, window, cx)).collect::<Vec<_>>());
        [vec![desktop, saved, head, arms], vec![face.child(row().child(toggle)), body]]
    }

    fn field(&self, input: &Entity<InputState>, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let handle = input.focus_handle(cx);
        let focused = handle.is_focused(window);
        let state = window.use_keyed_state(SharedString::from(format!("field-{}", input.entity_id())), cx, |_, _| (std::rc::Rc::new(std::cell::Cell::new(false)), std::rc::Rc::new(std::cell::Cell::new(false))));
        let (was, due) = state.read(cx).clone();
        div().relative().flex_1().min_w(px(180.)).px(px(10.)).py(px(6.)).bg(ink(DEEP)).border_2().rounded(px(6.)).border_color(ink(if focused { CYAN } else { EDGE }))
            .text_size(px(BODY)).child(Input::new(input)).child(ui::sight(&handle, &self.scroll, &was, &due, window))
    }

    fn saved(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let field = self.field(&self.name, window, cx);
        let save = button("save", "Save", Kind::Plain, Some(&self.scroll), window, cx).on_click(cx.listener(|view, _, window, cx| view.save(window, cx)));
        let mut rows = vec![];
        for (i, saved) in self.poses.list().iter().enumerate() {
            let name = saved.name.clone();
            let label = |what: &str| SharedString::from(format!("{what} {name}"));
            let key = |what: &str| format!("{what}-{name}");
            let line = row().p(px(6.)).border_1().border_color(ink(LINE)).rounded(px(6.));
            rows.push(if self.renaming.as_ref() == Some(&name) {
                let field = self.field(&self.new_name, window, cx);
                let done = button(key("rename"), "Rename", Kind::Chosen, Some(&self.scroll), window, cx).on_click(cx.listener(|view, _, window, cx| view.rename(window, cx)));
                let cancel = button(key("cancel"), "Cancel", Kind::Plain, Some(&self.scroll), window, cx).on_click(cx.listener(|view, _, window, cx| view.close(window, cx)));
                line.child(field).child(done).child(cancel)
            } else if self.deleting.as_ref() == Some(&name) {
                let keep = button(key("delete"), "Keep it", Kind::Plain, Some(&self.scroll), window, cx).on_click(cx.listener(|view, _, window, cx| view.close(window, cx)));
                let gone = name.clone();
                let yes = button(key("yes"), "Yes, delete", Kind::Chosen, Some(&self.scroll), window, cx).aria_label(label("Yes, delete")).on_click(cx.listener(move |view, _, window, cx| {
                    let done = view.poses.delete(&gone);
                    if view.told(done, format!("Deleted “{gone}”.")) { view.close(window, cx); view.name.update(cx, |f, cx| f.focus(window, cx)); }
                    cx.notify();
                }));
                line.child(div().flex_1().min_w_0().text_size(px(BODY)).text_color(ink(PINK)).child(format!("Delete “{name}”?"))).child(yes).child(keep)
            } else {
                let load = button(key("load"), "Load", Kind::Plain, Some(&self.scroll), window, cx).aria_label(label("Load"))
                    .on_click(cx.listener(move |view, _, window, cx| if let Some(saved) = view.poses.list().get(i).cloned() { view.said = Some(format!("Loaded “{}”.", saved.name).into()); view.set_pose(saved.pose, window, cx); }));
                let old = name.clone();
                let rename = button(key("rename"), "Rename", Kind::Plain, Some(&self.scroll), window, cx).aria_label(label("Rename")).on_click(cx.listener(move |view, _, window, cx| {
                    (view.renaming, view.deleting) = (Some(old.clone()), None);
                    view.new_name.update(cx, |f, cx| { f.set_value(old.clone(), window, cx); f.focus(window, cx); });
                    cx.notify();
                }));
                let ask = name.clone();
                let delete = button(key("delete"), "Delete", Kind::Plain, Some(&self.scroll), window, cx).aria_label(label("Delete"))
                    .on_click(cx.listener(move |view, _, _, cx| { (view.deleting, view.renaming) = (Some(ask.clone()), None); cx.notify(); }));
                line.child(div().flex_1().min_w(px(120.)).truncate().text_size(px(BODY)).font_weight(FontWeight::BOLD).child(name.clone())).child(load).child(rename).child(delete)
            });
        }
        card("Saved poses").child(row().child(field).child(save))
            .children(self.said.clone().map(|said| words(said).id("poses-said").role(Role::Status).text_color(ink(YELLOW))))
            .children(self.poses.list().is_empty().then(|| note("No pose is saved yet.")))
            .children(rows)
    }

    fn install(&mut self, job: Job, cx: &mut Context<Self>) {
        if self.busy.is_some() { return; }
        self.busy = Some(job);
        self.result = None;
        cx.notify();
        let (send, done) = async_channel::bounded(1);
        if let Err(e) = std::thread::Builder::new().name("setup".into()).spawn(move || { let _ = send.send_blocking(job.start()); }) {
            self.busy = None;
            self.result = Some((job, Err(e.kind().to_string())));
            return;
        }
        cx.spawn(async move |view, cx| {
            let result = done.recv().await.unwrap_or_else(|_| Err("Setup stopped. Try again.".into()));
            let _ = view.update(cx, |view, cx| {
                view.busy = None;
                view.result = Some((job, result));
                view.checks = found();
                if matches!(job, Job::Speech | Job::Voice4) { view.send(Some(Said::Get)); }
                cx.notify();
            });
        }).detach();
    }

    fn action(&self, job: Job, key: &'static str, label: &'static str, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let busy = self.busy == Some(job);
        // The one that works stays a button, so that the keyboard keeps its place for a second try.
        let kind = if self.busy.is_some() && !busy { Kind::Off } else { Kind::Plain };
        let start = button(key, if busy { "Working…" } else { label }, kind, Some(&self.scroll), window, cx)
            .when(kind != Kind::Off, |b| b.on_click(cx.listener(move |view, _, _, cx| view.install(job, cx))));
        let result = self.result.as_ref().filter(|(j, _)| *j == job).map(|(_, result)| {
            let (text, color) = match result { Ok(text) => (text, GREEN), Err(text) => (text, PINK) };
            words(text.clone()).text_color(ink(color)).id(format!("{key}-result")).role(Role::Status)
        });
        let copy = (job == Job::Claude).then(|| button("copy-claude", "Copy command", Kind::Plain, Some(&self.scroll), window, cx)
            .on_click(|_, _, cx| cx.write_to_clipboard(ClipboardItem::new_string(CLAUDE.into()))));
        div().flex().flex_col().gap(px(6.)).child(row().child(start).children(copy)).children(result)
    }

    fn agent(&self, id: &str, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let (job, key, label, help) = match id {
            "claude" => (Job::Claude, "install-claude", "Download and install", "Claude Code 2.1.336+ fetches the plugin from GitHub. Or paste this at its prompt:"),
            "opencode" => (Job::OpenCode, "install-opencode", "Install for OpenCode", "OpenCode 2 only. Adds ~/.config/opencode/plugins/petrunner.ts."),
            "pi" => (Job::Pi, "install-pi", "Install for Pi", "Interactive Pi only. Adds ~/.pi/agent/extensions/petrunner/index.ts."),
            "freebuff" if cfg!(target_os = "linux") => (Job::Freebuff, "install-hooks", "Add Desktop hooks", "Adds two command hooks to ~/.agents/hooks.json. Enable both in Settings > Hooks. No chat access."),
            _ => return None,
        };
        Some(div().flex().flex_col().gap(px(6.)).child(note(help)).children((job == Job::Claude).then(|| note(CLAUDE)))
            .child(self.action(job, key, label, window, cx)))
    }

    fn connections_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Columns {
        let how = self.model.shown();
        let connected: &[String] = how.as_ref().map_or(&[], |how| &how.harnesses);
        let chosen = how.as_ref().and_then(|how| how.chosen.clone());
        let others = connected.iter().filter(|c| !HARNESSES.iter().any(|h| h.0 == c.as_str())).map(|c| (c.clone(), c.clone()));
        let all: Vec<(String, String)> = HARNESSES.iter().map(|h| (h.0.to_string(), h.1.to_string())).chain(others).collect();
        let cards: Vec<Div> = all.into_iter().map(|(id, name)| {
            let (is, listens) = (connected.contains(&id), chosen.as_ref() == Some(&id));
            let status = div().flex().gap(px(6.)).text_size(px(BODY)).font_weight(FontWeight::BOLD).text_color(ink(if is { GREEN } else { MUTED }))
                .child(if is { "●" } else { "○" }).child(if !is { "Not connected" } else if listens { "Connected · she listens to this one" } else { "Connected" });
            let choose = (is && !listens).then(|| {
                let to = id.clone();
                button(format!("listen-{id}"), "Listen to this one", Kind::Plain, Some(&self.scroll), window, cx).aria_label(SharedString::from(format!("Listen to {name}")))
                    .on_click(cx.listener(move |view, _, _, cx| { let next = view.model.connect(to.clone(), Instant::now()); view.send(next); cx.notify(); }))
            });
            let linux_only = !cfg!(target_os = "linux") && id == "freebuff";
            let action = if !is && self.page == Page::Setup { self.agent(&id, window, cx) } else { None };
            let honest = without_it(&id).filter(|_| !is && !linux_only && action.is_none());
            card(name.clone()).child(status).children(honest.map(note)).children(action)
                .children((id == "freebuff" && (linux_only || self.page != Page::Setup)).then(|| note(if linux_only && cfg!(windows) { "Not on Windows yet: she works with Freebuff on Linux only." } else if linux_only { "Not on the Mac yet: she works with Freebuff on Linux only." } else { "Only from outside: the commands that run in its Desktop app and, if you turn it on, its chat in a terminal. Nothing is changed in Freebuff." })))
                .children(choose.map(|b| row().child(b)))
        }).collect();
        let mut columns: Columns = Default::default();
        let half = cards.len().div_ceil(2);
        for (n, card) in cards.into_iter().enumerate() { columns[n / half].push(card); }
        columns
    }

    fn here(&self, window: &mut Window, cx: &mut Context<Self>) -> Columns {
        let line = |ok: bool, text: String| div().text_size(px(BODY)).font_weight(FontWeight::BOLD).text_color(ink(if ok { GREEN } else { PINK })).child(format!("{} {text}", if ok { "●" } else { "○" }));
        let running = self.model.now().map(|how| how.version.clone());
        let mut here = card("On this computer").child(line(running.is_some(), running.map_or_else(|| "Petrunner: not running".into(), |version| format!("Petrunner {version}: running"))));
        for check in &self.checks {
            here = here.child(div().flex().flex_col().gap(px(2.)).child(line(check.ok, format!("{}: {}", check.name, if check.ok { "found" } else { "missing" }))).children((!check.ok).then(|| note(check.help.clone()))));
        }
        let again = button("check-again", "Check again", Kind::Plain, Some(&self.scroll), window, cx).on_click(cx.listener(|view, _, _, cx| { view.checks = found(); cx.notify(); }));
        let guide = guide_card("What she does", ["She stands on your desktop and shows what your coding agent is doing.", "Drag her to move her. Right-click her for her menu. Voice and microphone are optional, and both start off."])
            .child(note(match self.before { Some(true) => "You finished setup before.", Some(false) => "You skipped setup before.", None => "Skip at any time. Setup stays in the sidebar." }));
        [vec![here.child(row().child(again))], vec![guide]]
    }

    fn is_here(&self, name: &str) -> bool { self.checks.iter().any(|check| check.name == name && check.ok) }

    fn voice_files(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let there = self.is_here("Voice files");
        let voice4 = cfg!(target_os = "linux") && self.model.now().is_none_or(|how| !how.voice4);
        let done = |job| words("The files are there. Switch the voice or the microphone on when you want it.").id(if job == Job::Speech { "voices-done" } else { "voice4-done" }).role(Role::Status).text_color(ink(GREEN));
        let well = |job| self.result.as_ref().is_some_and(|(j, result)| *j == job && result.is_ok());
        let mut files = card("Voice files").child(note(format!("Into {}. Each download is checked. Keep this window open while it loads.", setup::data().display())));
        if there && self.busy != Some(Job::Speech) {
            files = files.child(if well(Job::Speech) { done(Job::Speech) } else { words("Voice and microphone files: found").id("voices-found") });
        } else {
            files = files.child(note("Parakeet v2 hears you (NVIDIA, CC BY 4.0). Light speaks (Supertone, OpenRAIL-M: its rules of use hold for you too, huggingface.co/Supertone/supertonic-3). 612 MB to download, 808 MB on disk."));
            files = files.child(self.action(Job::Speech, "load-voices", "Download, 612 MB", window, cx));
        }
        if well(Job::Voice4) && !voice4 {
            files = files.child(done(Job::Voice4));
        } else if voice4 {
            files = files.child(note("Voice 4 needs a graphics card with Vulkan. 921 MB more to download, 993 MB on disk. Model Apache-2.0, engine MIT, voice samples CC BY-NC-SA 4.0: never for money. Do not use her voice to deceive anyone."));
            files = files.child(self.action(Job::Voice4, "load-voice4", if there { "Download Voice 4, 921 MB" } else { "Download all with Voice 4, 1533 MB" }, window, cx));
        }
        files
    }

    fn setup_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Columns {
        let how = self.model.shown();
        let (guide, mut columns) = match self.step {
            0 => return self.here(window, cx),
            1 => (guide_card("Connect your agent", ["Install only the plugin you need. Start a new session and send a prompt. Look for Connected.", "You can skip this step. If you only unpacked the app, follow INSTALL.md first so plugins can find her."]),
                self.connections_page(window, cx)),
            2 => (guide_card("Her voice is optional", ["She can read the start of each final answer aloud. Nothing is downloaded until you press a button here.", "Once the files are there, switch Voice on."]),
                // Missing files have their own card here, with the button that loads them.
                how.filter(|how| how.missing.is_none() || how.voice || !self.is_here("Voice program")).map_or_else(Default::default, |how| self.voice_page(how, false, window, cx))),
            _ => {
                let mut columns: Columns = Default::default();
                if let Some(how) = how {
                    if let Some(why) = how.missing.as_ref().filter(|_| !self.is_here("Voice program")) { columns[1].push(not_there(why)); }
                    if how.missing.is_none() || how.listen { columns[1].push(self.microphone(&how, window, cx)); }
                }
                (guide_card("The microphone is optional", ["It stays off until you switch it On here. To test it, hold the button and speak: the bar shows how loud you are.", "Finish keeps what you have chosen."]), columns)
            }
        };
        if self.step == 2 || (self.step == 3 && !self.is_here("Voice files")) { columns[0].insert(0, self.voice_files(window, cx)); }
        columns[0].insert(0, guide);
        columns
    }

    fn steps(&self, window: &mut Window, cx: &mut Context<Self>) -> Div {
        let (first, last) = (self.step == 0, self.step + 1 == STEPS.len());
        let skip = button("setup-skip", "Skip setup", Kind::Plain, None, window, cx).on_click(cx.listener(|view, _, _, cx| view.walk(Go::Skip, cx)));
        let back = button("setup-back", "Back", if first { Kind::Off } else { Kind::Plain }, None, window, cx)
            .when(!first, |d| d.on_click(cx.listener(|view, _, _, cx| view.walk(Go::Back, cx))));
        let next = button("setup-next", if last { "Finish" } else { "Next" }, Kind::Chosen, None, window, cx).on_click(cx.listener(|view, _, _, cx| view.walk(Go::Next, cx)));
        row().flex_none()
            .child(div().id("step").role(Role::Status).flex_1().min_w_0().font_weight(FontWeight::BOLD).child(format!("Step {} of {}: {}", self.step + 1, STEPS.len(), STEPS[self.step])))
            .children(self.unkept.clone().map(|why| words(why).id("setup-unkept").role(Role::Status).text_color(ink(PINK))))
            .child(skip).child(back).child(next)
    }

    fn about_page(&self, window: &mut Window, cx: &mut Context<Self>) -> Columns {
        let link = |key: &str, label: &str, url: &'static str, window: &mut Window, cx: &mut Context<Self>| {
            let open = button(key.to_string(), label.to_string(), Kind::Plain, Some(&self.scroll), window, cx).role(Role::Link).on_click(move |_, _, cx| cx.open_url(url));
            div().flex().flex_col().gap(px(4.)).child(row().child(open)).child(div().font_family(MONO).text_size(px(SMALL)).text_color(ink(MUTED)).child(url))
        };
        let her = self.model.now().map_or_else(|| "not running".to_string(), |how| how.version.clone());
        let art = card("Character art")
                .child(words("Whale-girl design by 上善无形."))
                .child(link("artist", "上善无形 on Bilibili", "https://www.bilibili.com/opus/1231977657712771073", window, cx))
                .child(words("Maid version by ZipZipPipe."))
                .child(link("maid", "ZipZipPipe on Bilibili", "https://t.bilibili.com/1231980045693616162", window, cx))
                .child(note("Both redrawn with changes."));
        let licences = card("Licences")
                .child(words("Art: CC BY-NC-SA 4.0. Never for money: no paid version, ads or merchandise."))
                .child(link("cc", "Read the art licence", "https://creativecommons.org/licenses/by-nc-sa/4.0/", window, cx))
                .child(words("Code: MIT."))
                .child(note("Fonts: Rajdhani and Share Tech Mono, SIL Open Font License 1.1."));
        let fan = card("Fan-made")
                .child(words("Fan-made, not from DeepSeek."))
                .child(note("The artists named here have not reviewed or endorsed this project. It is not affiliated with or endorsed by DeepSeek."));
        let versions = card("Versions")
                .child(words(format!("Petrunner: {her}")))
                .child(words(format!("Settings window: {}", env!("CARGO_PKG_VERSION"))));
        [vec![art, fan], vec![licences, versions]]
    }
}

impl Render for View {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let tall = window.viewport_size().height.as_f32();
        let high = (tall * 0.44).clamp(220., 460.);
        let high = if matches!(self.page, Page::Look | Page::Poses) { high } else { (high * 0.7).max(200.) };
        let sidebar = self.sidebar(window, cx);
        let header = self.header();
        let setup = self.page == Page::Setup;
        let preview = (!setup).then(|| self.preview(high, cx));
        let steps = setup.then(|| self.steps(window, cx));
        let missing = self.missing(window, cx);
        let cards = match self.page {
            Page::Look => self.model.shown().map_or_else(Default::default, |how| self.look_page(how, window, cx)),
            Page::Poses => self.poses_page(window, cx),
            Page::Voice => self.model.shown().map_or_else(Default::default, |how| self.voice_page(how, true, window, cx)),
            Page::Setup => self.setup_page(window, cx),
            Page::Connections => self.connections_page(window, cx),
            Page::About => self.about_page(window, cx),
        };
        div().id("window").size_full().flex().bg(ink(BG)).text_color(ink(TEXT)).font_family(UI).font_weight(FontWeight::MEDIUM).text_size(px(BODY)).line_height(relative(1.35))
            .on_key_down(cx.listener(|view, event: &KeyDownEvent, window, cx| if event.keystroke.key == "escape" { view.close(window, cx); }))
            .on_key_up(cx.listener(|view, event: &KeyUpEvent, _, cx| if matches!(event.keystroke.key.as_str(), "space" | "enter") { view.test(false, cx) }))
            .on_mouse_move(cx.listener(|view, _, _, cx| view.stage.read(cx).wake()))
            .child(sidebar)
            .child(div().flex_1().min_w_0().h_full().flex().flex_col().p(px(16.)).gap(px(12.))
                .child(header)
                .children(steps)
                .children(preview)
                .child(div().flex_1().min_h_0().relative()
                    .child(div().id("body").size_full().overflow_y_scroll().track_scroll(&self.scroll).child(
                        div().flex().flex_col().gap(px(12.)).pb(px(8.)).pr(px(12.))
                            .children(missing)
                            .child(div().flex().flex_wrap().items_start().gap(px(12.)).children(cards.map(|column| div().flex().flex_col().flex_1().min_w(px(380.)).gap(px(12.)).children(column))))))
                    .child(div().absolute().inset_0().child(Scrollbar::vertical(&self.scroll).viewport_from_layout().mode(ScrollbarMode::Always)
                        .styles(|s| s.thumb(|t| t.bg(ink(EDGE)).width(px(8.))).thumb_hover(|t| t.bg(ink(CYAN)).width(px(8.))).thumb_active(|t| t.bg(ink(CYAN)).width(px(8.))))))))
    }
}

#[cfg(test)]
mod tests {
    use super::{HARNESSES, without_it};

    #[test]
    fn only_a_harness_without_a_plugin_is_said_to_have_none() {
        for (id, _) in HARNESSES {
            let note = without_it(id).unwrap();
            let readme = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join(format!("../plugins/{id}/README.md"));
            assert_eq!((note.contains(&format!("plugins/{id}")) || note.starts_with("In Claude Code: /plugin"), note.contains("not there yet")), (readme.exists(), !readme.exists()), "{id}: {note}");
        }
        assert_eq!(without_it("other"), None);
    }
}
