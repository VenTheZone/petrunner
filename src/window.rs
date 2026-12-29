mod clip;
mod listen;

use crate::art::Art;
use crate::door::{Door, Event};
use crate::draw::{self, Action, Card, Letters, Row};
use crate::pet::{self, Bubble, Kind, Pet};
use crate::voice::{self, Heard, Voice};
use crate::words::{self, Change, Now, Reply, Said, State};
use crate::{Figure, SIZES, SEE_THROUGH, Settings};
use petrunner::{freebuff, link, pose::Pose};
use smithay_client_toolkit::{
    compositor::{CompositorHandler, CompositorState, FrameCallbackData, Region},
    delegate_dispatch2, delegate_registry,
    dispatch2::Dispatch2,
    output::{OutputHandler, OutputState},
    reexports::{
        calloop::{EventLoop, Interest, Mode, PostAction, channel, generic::Generic},
        calloop_wayland_source::WaylandSource,
        client::{Connection, Proxy, QueueHandle, globals::registry_queue_init, protocol::{wl_output, wl_pointer, wl_seat, wl_shm, wl_subsurface::WlSubsurface, wl_surface}},
        protocols::wp::viewporter::client::{wp_viewport::WpViewport, wp_viewporter::WpViewporter},
    },
    registry::{ProvidesRegistryState, RegistryState},
    registry_handlers,
    seat::{Capability, SeatHandler, SeatState, pointer::{BTN_LEFT, BTN_RIGHT, PointerEvent, PointerEventKind, PointerHandler}},
    shell::{WaylandSurface, wlr_layer::{Anchor, KeyboardInteractivity, Layer, LayerShell, LayerShellHandler, LayerSurface, LayerSurfaceConfigure, SurfaceKind}},
    shm::{Shm, ShmHandler, slot::{Buffer, SlotPool}},
    subcompositor::SubcompositorState,
};
use std::collections::{HashMap, HashSet};
use std::os::{fd::IntoRawFd, unix::net::UnixStream};
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
use std::path::PathBuf;
use std::sync::mpsc::SyncSender;
use std::time::{Duration, Instant};

const LEAVE: Duration = Duration::from_secs(600);
const AWAKE: Duration = Duration::from_secs(30);
const CELL: i32 = 4;
const SEEN: u8 = 32;
const OPEN: Duration = Duration::from_secs(30);
const LEFT: Duration = Duration::from_secs(3);
const NOTE_SHOWN: Duration = Duration::from_secs(15);
const GAVE: &str = "My voice does not work. Its files come with get-voices.sh in my folder.";
const SHUT_AFTER: u64 = 60_000;
const ASK_AGAIN: Duration = Duration::from_secs(5);
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Rect { pub x: i32, pub y: i32, pub w: i32, pub h: i32 }
impl Rect {
    fn meet(self, o: Rect) -> Option<Rect> {
        let (x, y) = (self.x.max(o.x), self.y.max(o.y));
        let (w, h) = (self.x.saturating_add(self.w).min(o.x.saturating_add(o.w)).saturating_sub(x), self.y.saturating_add(self.h).min(o.y.saturating_add(o.h)).saturating_sub(y));
        (w > 0 && h > 0).then_some(Rect { x, y, w, h })
    }
    fn holds(self, (x, y): (i32, i32)) -> bool { x >= self.x && y >= self.y && x - self.x < self.w && y - self.y < self.h }
}

pub fn outline(pixels: &[u8], width: usize, scale: usize) -> Vec<Rect> {
    if width == 0 || scale == 0 { return vec![]; }
    let (step, height) = (CELL as usize * scale, pixels.len() / 4 / width);
    let across = width.div_ceil(step);
    let mut cells = vec![false; across * height.div_ceil(step)];
    for (i, p) in pixels.chunks_exact(4).enumerate() {
        if p[3] >= SEEN { cells[i / width / step * across + i % width / step] = true; }
    }
    let (wide, high) = ((width / scale) as i32, (height / scale) as i32);
    let mut rects: Vec<Rect> = vec![];
    for (row, line) in cells.chunks(across).enumerate() {
        let mut x = 0;
        while x < across {
            if !line[x] { x += 1; continue; }
            let from = x;
            while x < across && line[x] { x += 1; }
            let (left, top) = (from as i32 * CELL, row as i32 * CELL);
            let r = Rect { x: left, y: top, w: (x as i32 * CELL).min(wide) - left, h: (top + CELL).min(high) - top };
            match rects.iter_mut().rev().find(|a| a.x == r.x && a.w == r.w && a.y + a.h == r.y) {
                Some(above) => above.h += r.h,
                None => rects.push(r),
            }
        }
    }
    rects
}

fn nearest(point: (i32, i32), monitors: &[Rect]) -> Option<(Rect, (i32, i32))> {
    monitors.iter().map(|m| (*m, (point.0.clamp(m.x, m.x + m.w - 1), point.1.clamp(m.y, m.y + m.h - 1))))
        .min_by_key(|(_, p)| (p.0 as i64 - point.0 as i64).pow(2).saturating_add((p.1 as i64 - point.1 as i64).pow(2)))
}

fn settle(place: (i32, i32), size: (i32, i32), monitors: &[Rect]) -> (i32, i32) {
    let middle = (place.0.saturating_add(size.0 / 2), place.1.saturating_add(size.1 / 2));
    match nearest(middle, monitors) {
        Some((_, near)) if near != middle => (near.0 - size.0 / 2, near.1 - size.1 / 2),
        _ => place,
    }
}

fn stand(point: (i32, i32), size: (i32, i32), monitors: &[Rect]) -> (i32, i32) {
    match nearest(point, monitors) {
        Some((m, near)) => (near.0 - size.0 / 2, m.y + m.h - size.1),
        None => (point.0.saturating_sub(size.0 / 2), point.1.saturating_sub(size.1)),
    }
}

fn above(hers: Rect, (w, h): (i32, i32), on: Rect) -> (i32, i32) {
    let across = |x: i32| x.min(on.x + on.w - w - 4).max(on.x + 4);
    let down = |y: i32| y.min(on.y + on.h - h - 4).max(on.y + 4);
    let over = (across(hers.x + hers.w / 2 - w / 2), hers.y - h - 2);
    if over.1 >= on.y + 4 { return over; }
    match beside(hers, w, on) { Some(x) => (x, down(hers.y)), None => (over.0, down(over.1)) }
}

fn beside(hers: Rect, w: i32, on: Rect) -> Option<i32> {
    [hers.x + hers.w + 2, hers.x - w - 2].into_iter().find(|&x| x >= on.x + 4 && x + w <= on.x + on.w - 4)
}

fn next_to(hers: Rect, (w, h): (i32, i32), y: i32, on: Rect) -> (i32, i32) {
    let x = beside(hers, w, on).unwrap_or_else(|| (hers.x + hers.w / 2 - w / 2).min(on.x + on.w - w).max(on.x));
    (x, (y - 24).min(on.y + on.h - h - 4).max(on.y + 4))
}

fn home(size: (i32, i32), monitors: &[Rect]) -> Option<(i32, i32)> {
    let m = monitors.iter().min_by_key(|m| (m.x, m.y))?;
    Some((m.x + m.w - size.0 - 24, m.y + m.h - size.1))
}

struct Screen {
    output: wl_output::WlOutput, whole: LayerSurface, port: WpViewport, her: wl_surface::WlSurface, sub: WlSubsurface,
    size: Option<(u32, u32)>, clear: Option<Buffer>,
    region: Vec<Rect>, there: bool,
    card: wl_surface::WlSurface, card_sub: WlSubsurface, card_there: bool,
    sign: wl_surface::WlSurface, sign_sub: WlSubsurface, sign_there: bool, high: bool,
}
impl Drop for Screen { fn drop(&mut self) { self.port.destroy(); self.card_sub.destroy(); self.card.destroy(); self.sign_sub.destroy(); self.sign.destroy(); self.sub.destroy(); self.her.destroy(); } }

#[derive(Clone, PartialEq, Eq)]
enum Content { Bubble(Vec<(String, bool)>), Menu(Vec<Row>, Option<usize>), Note(String), Said(Vec<(String, bool)>), Kept(Vec<(String, bool)>) }
type Drawn = (Content, (i32, i32), u32, bool);
struct Menu { y: i32, lit: Option<usize>, until: Instant }

struct Quiet;
impl Dispatch2<WpViewporter, Win> for Quiet { fn event(&self, _: &mut Win, _: &WpViewporter, _: <WpViewporter as smithay_client_toolkit::reexports::client::Proxy>::Event, _: &Connection, _: &QueueHandle<Win>) {} }
impl Dispatch2<WpViewport, Win> for Quiet { fn event(&self, _: &mut Win, _: &WpViewport, _: <WpViewport as smithay_client_toolkit::reexports::client::Proxy>::Event, _: &Connection, _: &QueueHandle<Win>) {} }

struct Peer { own: bool, reply: SyncSender<String>, wants: Option<(bool, bool)>, told: Option<Now> }

struct Win {
    registry: RegistryState, outputs: OutputState, seats: SeatState, compositor: CompositorState, subcompositor: SubcompositorState, layers: LayerShell, viewporter: WpViewporter, shm: Shm, pool: SlotPool,
    qh: QueueHandle<Win>, screens: Vec<Screen>, pointer: Option<wl_pointer::WlPointer>,
    settings: Settings, path: Option<PathBuf>, art: Art,
    pet: Pet, peers: HashMap<u64, Peer>, freebuff: SyncSender<Said>,
    voice: Voice, files: voice::Files, missing: Option<&'static str>, gave: bool, speaking: Option<u64>, approvals: HashSet<u64>, mouths: u64,
    showing: State, posed: Option<(u64, Box<Pose>)>,
    wish: Option<String>,
    linked: bool, quit: bool,
    card: Option<(Drawn, Card)>, letters: Option<Letters>, menu: Option<Menu>,
    sign: Option<(((bool, String), (i32, i32), u32, bool), Card)>, listen: listen::Listen, clip: clip::Clip,
    dark: bool, calm: bool, asked: Option<Instant>, looks: channel::Sender<(bool, bool)>,
    picture: Vec<u8>, scale: u32, outline: Vec<Rect>,
    drag: Option<((i32, i32), Option<(i32, i32)>)>,
    stirred: Instant, drawn: Instant,
    waiting: bool, dirty: bool, failed: Option<String>,
}

impl Win {
    fn monitor(&self, s: &Screen) -> Option<Rect> {
        let info = self.outputs.info(&s.output)?;
        let (w, h) = info.logical_size.or(s.size.map(|(w, h)| (w as i32, h as i32)))?;
        let (x, y) = info.logical_position.unwrap_or(info.location);
        (w > 0 && h > 0).then_some(Rect { x, y, w, h })
    }
    fn size(&self) -> (i32, i32) { Art::size(self.settings.figure, self.settings.size) }
    fn monitors(&self) -> Vec<(String, Rect)> {
        let mut all: Vec<_> = self.screens.iter().filter(|s| s.size.is_some()).filter_map(|s| Some((self.outputs.info(&s.output)?.name.unwrap_or_default(), self.monitor(s)?))).collect();
        all.sort_by_key(|m| (m.1.x, m.1.y));
        all
    }
    fn place(&self) -> Option<(i32, i32)> {
        let monitors: Vec<Rect> = self.screens.iter().filter(|s| s.size.is_some()).filter_map(|s| self.monitor(s)).collect();
        let size = self.size();
        let kept = self.settings.place.map(|feet| (feet.0.saturating_sub(size.0 / 2), feet.1.saturating_sub(size.1)));
        let place = kept.or_else(|| home(size, &monitors))?;
        if !self.settings.figure.half() { return Some(settle(place, size, &monitors)); }
        Some(stand((place.0.saturating_add(size.0 / 2), place.1.saturating_add(size.1 - 1)), size, &monitors))
    }
    fn hers(&self, place: (i32, i32)) -> Rect { let (w, h) = self.size(); Rect { x: place.0, y: place.1, w, h } }
    fn finest(&self, place: (i32, i32)) -> u32 {
        let hers = self.hers(place);
        self.screens.iter().filter(|s| self.monitor(s).is_some_and(|m| hers.meet(m).is_some()))
            .filter_map(|s| self.outputs.info(&s.output)).map(|i| i.scale_factor.clamp(1, 3) as u32).max().unwrap_or(1)
    }
    fn due(&self) -> Option<Duration> {
        let now = Instant::now();
        let draw = self.place().filter(|_| !self.waiting).and_then(|place| {
            if self.settings.hidden { return self.dirty.then_some(Duration::ZERO); }
            if self.dirty || self.scale != self.finest(place) { return Some(Duration::ZERO); }
            self.art.due(self.drawn.elapsed(), self.stirred.elapsed() < AWAKE)
        });
        let pet = self.pet.next(now).map(|at| at.saturating_duration_since(now));
        let leave = self.pet.alone(now).filter(|_| self.stays_for_nobody()).map(|alone| LEAVE.saturating_sub(alone));
        let menu = self.menu.as_ref().map(|m| m.until.saturating_duration_since(now));
        [draw, pet, leave, menu, self.listen_due(now)].into_iter().flatten().min()
    }
    fn stays_for_nobody(&self) -> bool { self.linked && !self.listen.keeps() && !self.peers.values().any(|p| p.own) }
    fn tick(&mut self) {
        let now = Instant::now();
        self.pet.expire(now);
        if self.stays_for_nobody() && self.pet.alone(now).is_some_and(|alone| alone >= LEAVE) { self.quit = true; }
        if let Some(name) = self.wish.clone() && self.monitors().iter().any(|m| m.0 == name) {
            self.wish = None;
            let _ = self.change(Change { monitor: Some(name), ..Change::default() });
        }
        self.menu.take_if(|m| now >= m.until);
        self.listen_tick(now);
        self.follow();
        self.write_card();
        self.write_sign();
        let Some(place) = self.place().filter(|_| !self.waiting) else { return };
        if self.settings.hidden {
            if std::mem::take(&mut self.dirty) && let Err(why) = self.present(place) { self.failed = Some(why); }
            return;
        }
        let (scale, awake) = (self.finest(place), self.stirred.elapsed() < AWAKE);
        if scale != self.scale || self.art.due(self.drawn.elapsed(), awake) == Some(Duration::ZERO) {
            let ((w, h), since) = (self.size(), self.drawn.elapsed());
            self.drawn = Instant::now();
            match self.art.draw((w as u32 * scale, h as u32 * scale), scale, since, awake) {
                Ok(picture) => (self.picture, self.scale, self.dirty) = (picture, scale, true),
                Err(why) => { self.failed = Some(why); return; }
            }
            self.outline = outline(&self.picture, (w as u32 * scale) as usize, scale as usize);
        }
        if std::mem::take(&mut self.dirty) && let Err(why) = self.present(place) { self.failed = Some(why); }
    }
    fn follow(&mut self) {
        self.listening();
        let state = self.pet.state(Instant::now());
        if state != self.showing {
            (self.showing, self.stirred, self.dirty) = (state, Instant::now(), true);
            self.ask_desktop();
            if self.posed.is_none() { self.art.show(state); }
            self.scale = 0;
        }
        if let Some(seq) = self.speaking && (self.pet.answer().map(|a| a.0).or(self.pet.asking()) != Some(seq) || !self.settings.voice || self.settings.hidden) { self.hush(); }
        let hears = self.settings.voice && self.missing.is_none() && !self.settings.hidden;
        if hears && !self.listen.busy() && let Some(seq) = self.pet.asking() && self.approvals.insert(seq) {
            self.voice.say(seq, self.settings.speaker, pet::APPROVAL);
            self.speaks(seq);
        }
        let wants: Vec<(u64, (bool, bool))> = self.peers.iter().filter(|p| !p.1.own).map(|p| (*p.0, self.pet.follows(*p.0))).map(|(id, follows)| (id, (follows, follows && hears))).filter(|(id, w)| self.peers[id].wants != Some(*w)).collect();
        for (id, (state, text)) in wants {
            self.send(id, &Reply::Want { state, text });
            if let Some(peer) = self.peers.get_mut(&id) { peer.wants = Some((state, text)); }
        }
        if self.drag.is_none() && self.peers.values().any(|p| p.own) {
            let now = self.now();
            let old: Vec<u64> = self.peers.iter().filter(|p| p.1.own && p.1.told.as_ref() != Some(&now)).map(|p| *p.0).collect();
            for id in old { self.tell(id, now.clone()); }
        }
    }
    fn speak_new(&mut self, before: Option<u64>) {
        let Some((seq, said)) = self.pet.answer().filter(|a| Some(a.0) != before) else { return };
        if !self.settings.voice || self.missing.is_some() || self.settings.hidden || self.listen.busy() { return; }
        self.voice.say(seq, self.settings.speaker, said);
        self.pet.keep(seq);
        self.speaks(seq);
    }
    fn speaks(&mut self, seq: u64) {
        self.speaking = Some(seq);
        self.mouth(0, "");
    }
    fn mouth(&mut self, ms: u64, track: &str) {
        self.mouths += 1;
        self.art.speak(Some((self.mouths, ms + SHUT_AFTER, track)));
    }
    fn hush(&mut self) {
        self.voice.stop();
        if let Some(seq) = self.speaking.take() { self.ended(seq); }
    }
    fn ended(&mut self, seq: u64) {
        self.pet.done(seq, Instant::now());
        self.art.speak(None);
        self.dirty = true;
    }
    fn heard(&mut self, heard: Heard) {
        match heard {
            Heard::Mouth { seq, ms, track } if self.speaking == Some(seq) => {
                self.gave = false;
                self.mouth(ms, &track);
                (self.stirred, self.dirty) = (Instant::now(), true);
            }
            Heard::Done { seq } if self.speaking == Some(seq) => { self.speaking = None; self.ended(seq); }
            Heard::Mute => self.noted(listen::MUTE),
            Heard::Gave => {
                if !self.gave && self.settings.voice && self.pet.asking().is_none() { self.note(GAVE); }
                self.gave = true;
            }
            _ => {}
        }
        self.follow();
    }
    fn switch_voice_on(&mut self, prepare: bool) {
        (self.missing, self.gave) = (self.files.missing(), false);
        match self.missing {
            Some(why) => self.note(why),
            None => if prepare { self.voice.prepare(self.settings.speaker); },
        }
    }
    fn note(&mut self, text: &str) {
        self.pet.say(Bubble { kind: Kind::Note, title: String::new(), text: text.into(), until: Some(Instant::now() + NOTE_SHOWN) });
    }
    fn tell(&mut self, id: u64, how: Now) {
        self.send(id, &Reply::Settings(how.clone()));
        if let Some(peer) = self.peers.get_mut(&id) { peer.told = Some(how); }
    }
    fn ask_desktop(&mut self) {
        if self.asked.is_some_and(|at| at.elapsed() < ASK_AGAIN) { return; }
        self.asked = Some(Instant::now());
        let answer = self.looks.clone();
        let _ = std::thread::Builder::new().name("desktop".into()).spawn(move || { let _ = answer.send(petrunner::desktop::look()); });
    }
    fn look(&mut self, (dark, calm): (bool, bool)) {
        self.dark = dark;
        if calm == self.calm { return; }
        match Art::new(self.settings.figure, calm) {
            Ok(mut art) => {
                art.show(self.showing);
                if let Some((_, pose)) = &self.posed { art.hold(pose); }
                (self.art, self.calm, self.scale, self.dirty) = (art, calm, 0, true);
            }
            Err(why) => eprintln!("petrunner: {why}"),
        }
    }
    fn list_mics(&self) {
        let told = self.listen.teller();
        let _ = std::thread::Builder::new().name("mics".into()).spawn(move || { let _ = told.send(listen::Told::Mics(crate::mic::devices())); });
    }
    fn hers_monitor(&self) -> Option<Rect> {
        let (size, place) = (self.size(), self.place()?);
        let all: Vec<Rect> = self.monitors().into_iter().map(|m| m.1).collect();
        nearest((place.0 + size.0 / 2, place.1 + size.1 - 1), &all).map(|m| m.0)
    }
    fn content(&self) -> Option<Content> {
        if self.settings.hidden { return None; }
        if let Some(menu) = &self.menu { return Some(Content::Menu(self.rows(), menu.lit)); }
        if let Some(heard) = self.heard_card() { return Some(heard); }
        let bubble = self.pet.bubble()?;
        let title = (!bubble.title.is_empty()).then(|| (bubble.title.clone(), true));
        Some(Content::Bubble(title.into_iter().chain(bubble.text.lines().map(|line| (line.to_string(), false))).collect()))
    }
    fn rows(&self) -> Vec<Row> {
        let head = |label: &str| Row { label: label.into(), chosen: None, action: None };
        let row = |label: &str, chosen, action| Row { label: label.into(), chosen, action: Some(action) };
        let figure = |label, figure| row(label, Some(self.settings.figure == figure), Action::Figure(figure));
        let mut rows: Vec<Row> = self.speaking.map(|_| row("Quiet", None, Action::Quiet)).into_iter().collect();
        rows.extend([head("Figure"), figure("Puppet", Figure::Puppet), figure("Chibi", Figure::Chibi)]);
        rows.extend([row("Hide", None, Action::Hide), row("Settings", None, Action::Settings), row("Quit", None, Action::Quit)]);
        rows
    }
    fn write_card(&mut self) {
        let wanted = self.content().zip(self.hers_monitor()).map(|(content, on)| {
            let scale = self.screens.iter().find(|s| self.monitor(s) == Some(on)).and_then(|s| self.outputs.info(&s.output)).map_or(1, |i| i.scale_factor.clamp(1, 3) as u32);
            (content, (on.w - 8, on.h - 8), scale, self.dark)
        });
        if self.card.as_ref().map(|c| &c.0) == wanted.as_ref() { return; }
        if self.card.is_none() { self.ask_desktop(); }
        self.card = wanted.map(|drawn| {
            let letters = self.letters.get_or_insert_with(Letters::new);
            let (content, max, scale, dark) = &drawn;
            let card = match content {
                Content::Bubble(parts) | Content::Said(parts) => letters.bubble(&borrowed(parts), *max, *scale, *dark, None),
                Content::Kept(parts) => letters.bubble(&borrowed(parts), *max, *scale, *dark, Some(("Copy", Action::Copy))),
                Content::Note(note) => letters.bubble(&[(note, false)], *max, *scale, *dark, None),
                Content::Menu(rows, lit) => letters.menu(rows, *lit, *max, *scale, *dark),
            };
            (drawn, card)
        });
        self.dirty = true;
    }
    fn write_sign(&mut self) {
        let wanted = self.sign_says().zip(self.hers_monitor()).map(|(says, on)| {
            let scale = self.screens.iter().find(|s| self.monitor(s) == Some(on)).and_then(|s| self.outputs.info(&s.output)).map_or(1, |i| i.scale_factor.clamp(1, 3) as u32);
            (says, (on.w - 8, on.h - 8), scale, self.dark)
        });
        if self.sign.as_ref().map(|c| &c.0) == wanted.as_ref() { return; }
        self.sign = wanted.map(|drawn| {
            let letters = self.letters.get_or_insert_with(Letters::new);
            let ((listening, name), max, scale, dark) = &drawn;
            let card = letters.sign(*listening, name, *max, *scale, *dark);
            (drawn, card)
        });
        self.dirty = true;
    }
    fn sign_area(&self) -> Option<(Rect, Rect)> {
        let (_, sign) = self.sign.as_ref()?;
        let (hers, on) = (self.hers(self.place()?), self.hers_monitor()?);
        let x = (hers.x + hers.w - sign.w - 4).min(on.x + on.w - sign.w - 4).max(on.x + 4);
        let y = (hers.y + hers.h - sign.h - 4).min(on.y + on.h - sign.h - 4).max(on.y + 4);
        Some((Rect { x, y, w: sign.w, h: sign.h }, on))
    }
    fn card_area(&self) -> Option<(Rect, Rect)> {
        let (_, card) = self.card.as_ref()?;
        let (hers, on, size) = (self.hers(self.place()?), self.hers_monitor()?, (card.w, card.h));
        let at = match &self.menu { Some(menu) => next_to(hers, size, menu.y, on), None => above(hers, size, on) };
        Some((Rect { x: at.0, y: at.1, w: card.w, h: card.h }, on))
    }
    fn row_at(&self, at: (i32, i32)) -> Option<(usize, Action)> {
        let ((card, _), (_, drawn)) = (self.card_area()?, self.card.as_ref()?);
        drawn.rows.iter().find(|r| card.holds(at) && (r.1..r.2).contains(&(at.1 - card.y))).map(|r| (r.0, r.3.clone()))
    }
    fn choose(&mut self, action: Action) {
        let now = Instant::now();
        self.menu = None;
        match action {
            Action::Figure(figure) => { let _ = self.change(Change { figure: Some(figure), ..Change::default() }); }
            Action::Quiet => self.hush(),
            Action::Copy => self.copy(),
            Action::Hide => { let _ = self.change(Change { hidden: Some(true), ..Change::default() }); }
            Action::Settings => if let Err(why) = open_settings() { self.pet.say(Bubble { kind: Kind::Note, title: String::new(), text: why, until: Some(now + NOTE_SHOWN) }) },
            Action::Quit => self.quit = true,
        }
    }

    fn send(&mut self, id: u64, reply: &Reply) {
        if self.peers.get(&id).is_some_and(|p| p.reply.try_send(words::write(reply)).is_err()) { self.peers.remove(&id); }
    }
    fn now(&self) -> Now {
        let (size, monitors) = (self.size(), self.monitors());
        let feet = self.place().map(|p| (p.0 + size.0 / 2, p.1 + size.1 - 1));
        Now {
            size: self.settings.size, figure: self.settings.figure, see_through: self.settings.see_through, hidden: self.settings.hidden,
            monitor: feet.and_then(|f| nearest(f, &monitors.iter().map(|m| m.1).collect::<Vec<_>>())).and_then(|(on, _)| monitors.iter().find(|m| m.1 == on).map(|m| m.0.clone())),
            monitors: monitors.into_iter().map(|m| m.0).collect(),
            harnesses: self.pet.harnesses(), chosen: self.pet.chosen().map(String::from),
            version: env!("CARGO_PKG_VERSION").into(), posed: self.posed.is_some(),
            voice: self.settings.voice, speaker: self.settings.speaker, volume: self.settings.volume,
            voice4: self.files.voice4(), missing: self.missing.map(String::from), gave: self.gave,
            listen: self.settings.listen, mic: self.settings.mic.clone(), mics: self.listen.mics.clone(),
        }
    }
    fn change(&mut self, change: Change) -> Result<(), &'static str> {
        if change.size.is_some_and(|n| !SIZES.contains(&n)) { return Err("size: out of range"); }
        if change.see_through.is_some_and(|n| !SEE_THROUGH.contains(&n)) { return Err("see-through: out of range"); }
        if change.volume.is_some_and(|n| n > 100) { return Err("volume: out of range"); }
        if change.mic.as_ref().is_some_and(|mic| mic.len() > 256) { return Err("mic: out of range"); }
        let (size, monitors) = (self.size(), self.monitors());
        let feet = self.place().map(|p| (p.0 + size.0 / 2, p.1 + size.1));
        let to = match &change.monitor { Some(name) => Some(monitors.iter().find(|m| &m.0 == name).ok_or("there is no such monitor")?.1), None => None };
        let before = self.settings.clone();
        if let (Some(to), Some(feet)) = (to, feet) && let Some((from, _)) = nearest((feet.0, feet.1 - 1), &monitors.iter().map(|m| m.1).collect::<Vec<_>>()) {
            let along = |at: i32, start: i32, long: i32, new_start: i32, new_long: i32| new_start + ((at - start) as i64 * new_long as i64 / long as i64) as i32;
            self.settings.place = Some((along(feet.0, from.x, from.w, to.x, to.w), along(feet.1, from.y, from.h, to.y, to.h)));
        }
        if let Some(figure) = change.figure && figure != self.settings.figure {
            let mut art = Art::new(figure, self.calm).map_err(|why| { eprintln!("petrunner: {why}"); "that figure cannot be drawn here" })?;
            art.show(self.showing);
            (self.art, self.settings.figure, self.posed) = (art, figure, None);
        }
        self.settings.apply(&change);
        if self.settings.listen && !before.listen { self.list_mics(); }
        self.voice.volume(self.settings.volume);
        if self.settings.voice != before.voice {
            if self.settings.voice { self.switch_voice_on(true); } else { self.voice.off(); }
        } else if self.settings.voice && self.settings.speaker != before.speaker && self.missing.is_none() {
            self.voice.prepare(self.settings.speaker);
        }
        if self.settings != before {
            (self.scale, self.dirty, self.stirred) = (0, true, Instant::now());
            if self.settings.hidden { self.drag = None; }
            if !self.keep() { return Err("changed, but her settings file could not be written"); }
        }
        Ok(())
    }
    fn keep(&self) -> bool {
        let Some(path) = &self.path else { return true };
        self.settings.save(path).map_err(|e| eprintln!("petrunner: her settings are not saved: {}", e.kind())).is_ok()
    }
    fn pose(&mut self, id: u64, pose: Option<Box<Pose>>) -> Result<(), String> {
        match pose {
            Some(pose) => {
                pose.check()?;
                if self.settings.figure != Figure::Puppet { return Err("only the puppet can be posed".into()); }
                self.art.hold(&pose);
                self.posed = Some((id, pose));
            }
            None => if self.posed.take().is_some() { self.art.show(self.showing); },
        }
        (self.scale, self.dirty, self.stirred) = (0, true, Instant::now());
        Ok(())
    }
    fn door(&mut self, event: Event) {
        let now = Instant::now();
        match event {
            Event::Joined { id, from, reply } => {
                let own = from == words::OWN;
                self.peers.insert(id, Peer { own, reply, wants: None, told: None });
                if own {
                    self.missing = self.files.missing();
                    self.tell(id, self.now());
                    if self.settings.listen { self.list_mics(); }
                } else {
                    self.pet.join(id, &from, now);
                }
            }
            Event::Said { id, said } => match self.peers.get(&id).map(|p| p.own) {
                Some(false) => {
                    if let Said::Took { id: words, how } = &said { self.took(id, *words, how); }
                    if matches!(said, Said::Text { .. }) && self.peers[&id].wants != Some((true, true)) { return; }
                    let (before, typed) = (self.pet.answer().map(|a| a.0), matches!(said, Said::Typed { .. }));
                    self.pet.hear(id, said, now);
                    self.speak_new(before);
                    if typed && self.pet.follows(id) && self.settings.voice && self.missing.is_none() && !self.settings.hidden { self.voice.wake(self.settings.speaker); }
                }
                Some(true) => {
                    let done = match said {
                        Said::Get => { self.list_mics(); Ok(()) }
                        Said::Talk { end: false } => self.talk(None, false).map_err(String::from),
                        Said::Talk { end: true } => { self.talk_end(); Ok(()) }
                        Said::Test { end: false } => self.talk(Some(id), false).map_err(String::from),
                        Said::Test { end: true } => { self.test_end(id); Ok(()) }
                        Said::Copy => { self.copy(); Ok(()) }
                        Said::Set(change) => self.change(change).map_err(String::from),
                        Said::Connect { to } => if self.pet.choose(&to, now) { Ok(()) } else { Err("that harness is not connected".into()) },
                        Said::Pose { pose } => self.pose(id, pose),
                        Said::Quit => { self.quit = true; return; }
                        Said::Quiet => { self.hush(); Ok(()) }
                        said @ Said::Hook { .. } => { let _ = self.freebuff.try_send(said); return; }
                        _ => return,
                    };
                    match done {
                        Ok(()) => self.tell(id, self.now()),
                        Err(why) => self.send(id, &Reply::No { why }),
                    }
                }
                None => {}
            },
            Event::Left { id } => {
                if self.posed.as_ref().is_some_and(|p| p.0 == id) { let _ = self.pose(id, None); }
                self.test_end(id);
                self.link_gone(id);
                if self.peers.remove(&id).is_none_or(|p| !p.own) { self.pet.leave(id, now); }
            }
        }
        self.follow();
    }
    fn present(&mut self, place: (i32, i32)) -> Result<(), String> {
        let (hers, scale) = (self.hers(place), self.scale.max(1) as i32);
        let (w, h) = (hers.w * scale, hers.h * scale);
        let ((card, sign), dip) = ((self.card_area(), self.sign_area()), self.dip());
        let high = self.sign_says().is_some_and(|sign| sign.0);
        for i in 0..self.screens.len() {
            let Some(monitor) = self.monitor(&self.screens[i]).filter(|_| self.screens[i].size.is_some()) else { continue };
            let s = &mut self.screens[i];
            let local = (place.0 - monitor.x, place.1 - monitor.y);
            let part = hers.meet(monitor).filter(|_| !self.settings.hidden && (!self.settings.figure.half() || monitor.y + monitor.h <= hers.y + hers.h));
            let card = card.filter(|c| c.1 == monitor).zip(self.card.as_ref()).map(|((area, _), (drawn, card))| (area, card, drawn.2 as i32));
            let sign = sign.filter(|c| c.1 == monitor).zip(self.sign.as_ref()).map(|((area, _), (drawn, card))| (area, card, drawn.2 as i32));
            if high == s.high && part.is_none() && !s.there && card.is_none() && !s.card_there && sign.is_none() && !s.sign_there { continue; }
            if let Some(part) = part {
                let (buffer, canvas) = self.pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888).map_err(|e| format!("no memory for her picture: {e}"))?;
                canvas.fill(0);
                let (left, wide) = (((part.x - hers.x) * scale) as usize * 4, (part.w * scale) as usize * 4);
                let solid = self.settings.see_through;
                for row in (part.y - hers.y) * scale..(part.y - hers.y + part.h) * scale {
                    let from = (row * w) as usize * 4 + left;
                    canvas[from..from + wide].copy_from_slice(&self.picture[from..from + wide]);
                    if solid < 100 { for byte in &mut canvas[from..from + wide] { *byte = (*byte as u32 * solid / 100) as u8; } }
                }
                s.sub.set_position(local.0, local.1 + dip);
                s.her.set_buffer_scale(scale);
                buffer.attach_to(&s.her).map_err(|e| format!("her picture: {e}"))?;
                s.her.damage_buffer(0, 0, w, h);
                s.her.frame(&self.qh, FrameCallbackData(s.her.clone()));
                s.her.commit();
                self.waiting = true;
            } else if s.there {
                s.her.attach(None, 0, 0);
                s.her.commit();
            }
            s.there = part.is_some();
            let screen = Rect { x: 0, y: 0, w: monitor.w, h: monitor.h };
            let mut region: Vec<Rect> = self.outline.iter().filter(|_| s.there).filter_map(|r| Rect { x: r.x + local.0, y: r.y + local.1, ..*r }.meet(screen)).collect();
            let at = |area: Rect| (area.x - monitor.x, area.y - monitor.y);
            if let Some((area, card, scale)) = card {
                put(&mut self.pool, &s.card, &s.card_sub, at(area), card, scale)?;
                s.card.commit();
                let (round, at) = (draw::RADIUS, at(area));
                region.extend([Rect { x: at.0 + round, y: at.1, w: area.w - 2 * round, h: area.h }, Rect { x: at.0, y: at.1 + round, w: area.w, h: area.h - 2 * round }].iter().filter_map(|r| r.meet(screen)));
                s.card_there = true;
            } else if std::mem::take(&mut s.card_there) {
                s.card.attach(None, 0, 0);
                s.card.commit();
            }
            if let Some((area, card, scale)) = sign {
                put(&mut self.pool, &s.sign, &s.sign_sub, at(area), card, scale)?;
                if std::mem::take(&mut self.listen.ask) { s.sign.frame(&self.qh, FrameCallbackData(s.sign.clone())); }
                s.sign.commit();
                let at = at(area);
                region.extend(Rect { x: at.0, y: at.1, w: area.w, h: area.h }.meet(screen));
                s.sign_there = true;
            } else if std::mem::take(&mut s.sign_there) {
                s.sign.attach(None, 0, 0);
                s.sign.commit();
            }
            if region != s.region {
                let takes = Region::new(&self.compositor).map_err(|e| e.to_string())?;
                for r in &region { takes.add(r.x, r.y, r.w, r.h); }
                s.whole.set_input_region(Some(takes.wl_region()));
                s.region = region;
            }
            if high != s.high && let SurfaceKind::Wlr(layer) = s.whole.kind() && layer.version() >= 2 {
                s.whole.set_layer(if high { Layer::Overlay } else { Layer::Top });
                s.high = high;
            }
            s.whole.commit();
        }
        Ok(())
    }
    fn add(&mut self, output: wl_output::WlOutput) -> Result<(), String> {
        let nothing = Region::new(&self.compositor).map_err(|e| e.to_string())?;
        let surface = self.compositor.create_surface(&self.qh);
        let whole = self.layers.create_layer_surface(&self.qh, surface, Layer::Top, Some("petrunner"), Some(&output));
        whole.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        whole.set_exclusive_zone(-1);
        whole.set_keyboard_interactivity(KeyboardInteractivity::None);
        whole.set_input_region(Some(nothing.wl_region()));
        let port = self.viewporter.get_viewport(whole.wl_surface(), &self.qh, Quiet);
        let (sub, her) = self.subcompositor.create_subsurface(whole.wl_surface().clone(), &self.qh);
        her.set_input_region(Some(nothing.wl_region()));
        let (sign_sub, sign) = self.subcompositor.create_subsurface(whole.wl_surface().clone(), &self.qh);
        sign.set_input_region(Some(nothing.wl_region()));
        let (card_sub, card) = self.subcompositor.create_subsurface(whole.wl_surface().clone(), &self.qh);
        card.set_input_region(Some(nothing.wl_region()));
        whole.commit();
        self.screens.push(Screen { output, whole, port, her, sub, size: None, clear: None, region: vec![], there: false, card, card_sub, card_there: false, sign, sign_sub, sign_there: false, high: false });
        Ok(())
    }
    fn gone(&mut self, which: impl Fn(&Screen) -> bool) {
        if self.screens.iter().any(|s| which(s) && s.sign_there) { self.stopped(); }
        self.screens.retain(|s| !which(s));
        self.drop_her();
        (self.card, self.sign) = (None, None);
        (self.waiting, self.dirty) = (false, true);
    }
    fn drop_her(&mut self) {
        let Some((_, before)) = self.drag.take() else { return };
        if self.settings.place != before { self.keep(); }
    }
}

impl PointerHandler for Win {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for event in events {
            let Some(monitor) = self.screens.iter().find(|s| s.whole.wl_surface() == &event.surface).and_then(|s| self.monitor(s)) else { continue };
            let at = (monitor.x + event.position.0.round() as i32, monitor.y + event.position.1.round() as i32);
            self.stirred = Instant::now();
            let now = self.stirred;
            let on_card = self.card_area().is_some_and(|(card, _)| card.holds(at));
            let on_sign = self.sign_area().is_some_and(|(sign, _)| sign.holds(at));
            match event.kind {
                PointerEventKind::Press { button, .. } => if on_card {
                    if button == BTN_LEFT && let Some((_, action)) = self.row_at(at) { self.choose(action); }
                    else if self.menu.is_none() { self.close_card(); }
                } else if on_sign {
                    if button == BTN_LEFT { let _ = self.talk(None, true); }
                } else if button == BTN_LEFT {
                    self.menu = None;
                    self.drag = self.place().map(|p| ((at.0 - p.0, at.1 - p.1), self.settings.place));
                } else if button == BTN_RIGHT {
                    self.menu = self.menu.is_none().then_some(Menu { y: at.1, lit: None, until: now + OPEN });
                },
                PointerEventKind::Enter { .. } => if let Some(menu) = &mut self.menu { menu.until = now + OPEN; },
                PointerEventKind::Motion { .. } => if let (Some((hold, _)), Some(was)) = (self.drag, self.place()) {
                    let monitors: Vec<Rect> = self.screens.iter().filter_map(|s| self.monitor(s)).collect();
                    let size = self.size();
                    let corner = (at.0 - hold.0, at.1 - hold.1);
                    let to = if self.settings.figure.half() { stand((corner.0 + size.0 / 2, at.1), size, &monitors) } else { settle(corner, size, &monitors) };
                    if to != was { (self.settings.place, self.dirty) = (Some((to.0 + size.0 / 2, to.1 + size.1)), true); }
                } else if self.menu.is_some() {
                    let lit = self.row_at(at).map(|r| r.0);
                    if let Some(menu) = &mut self.menu { (menu.lit, menu.until) = (lit, now + OPEN); }
                },
                PointerEventKind::Release { button: BTN_LEFT, .. } => { self.sign_up(true); self.drop_her(); }
                PointerEventKind::Leave { .. } => {
                    self.sign_up(false);
                    self.drop_her();
                    if let Some(menu) = &mut self.menu { (menu.lit, menu.until) = (None, now + LEFT); }
                }
                _ => {}
            }
        }
    }
}
impl CompositorHandler for Win {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, _: u32) {
        if self.screens.iter().any(|s| &s.sign == surface) { self.sign_seen(); } else { self.waiting = false; }
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}
impl OutputHandler for Win {
    fn output_state(&mut self) -> &mut OutputState { &mut self.outputs }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) { if let Err(e) = self.add(output) { self.failed = Some(e); } }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) { (self.waiting, self.dirty) = (false, true); }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) { self.gone(|s| s.output == output); }
}
impl LayerShellHandler for Win {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) { self.gone(|s| &s.whole == layer); }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, configure: LayerSurfaceConfigure, _: u32) {
        let Some(s) = self.screens.iter_mut().find(|s| &s.whole == layer) else { return };
        let (w, h) = configure.new_size;
        if w == 0 || h == 0 { return; }
        s.size = Some((w, h));
        s.port.set_destination(w as i32, h as i32);
        if s.clear.is_none() {
            match self.pool.create_buffer(1, 1, 4, wl_shm::Format::Argb8888) {
                Ok((buffer, pixel)) => {
                    pixel.fill(0);
                    if buffer.attach_to(s.whole.wl_surface()).is_ok() { s.whole.wl_surface().damage_buffer(0, 0, 1, 1); s.clear = Some(buffer); }
                }
                Err(e) => self.failed = Some(format!("no memory for her window: {e}")),
            }
        }
        s.whole.commit();
        (self.waiting, self.dirty) = (false, true);
    }
}
impl SeatHandler for Win {
    fn seat_state(&mut self) -> &mut SeatState { &mut self.seats }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer && self.pointer.is_none() { self.pointer = self.seats.get_pointer(qh, &seat).ok(); }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer && let Some(pointer) = self.pointer.take() { pointer.release(); self.sign_up(false); self.drop_her(); }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}
impl ShmHandler for Win { fn shm_state(&mut self) -> &mut Shm { &mut self.shm } }
impl ProvidesRegistryState for Win {
    fn registry(&mut self) -> &mut RegistryState { &mut self.registry }
    registry_handlers![OutputState, SeatState];
}
delegate_registry!(Win);
delegate_dispatch2!(Win);

fn borrowed(parts: &[(String, bool)]) -> Vec<(&str, bool)> { parts.iter().map(|p| (p.0.as_str(), p.1)).collect() }

fn put(pool: &mut SlotPool, surface: &wl_surface::WlSurface, sub: &WlSubsurface, at: (i32, i32), card: &Card, scale: i32) -> Result<(), String> {
    let (w, h) = (card.w * scale, card.h * scale);
    let (buffer, canvas) = pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888).map_err(|e| format!("no memory for her card: {e}"))?;
    canvas[..card.pixels.len()].copy_from_slice(&card.pixels);
    sub.set_position(at.0, at.1);
    surface.set_buffer_scale(scale);
    buffer.attach_to(surface).map_err(|e| format!("her card: {e}"))?;
    surface.damage_buffer(0, 0, w, h);
    Ok(())
}

fn open_settings() -> Result<(), String> {
    let mut child = link::settings_window().and_then(|exe| std::process::Command::new(exe).stdin(std::process::Stdio::null()).spawn()).map_err(|_| link::NO_WINDOW.to_string())?;
    let _ = std::thread::Builder::new().name("settings".into()).spawn(move || child.wait());
    Ok(())
}

pub fn run(settings: Settings, path: Option<PathBuf>, door: Door, linked: bool, wish: Option<String>, switched: bool) -> Result<(), String> {
    fn words(what: &str) -> impl Fn(&dyn std::fmt::Display) -> String + '_ { move |e| format!("{what}: {e}") }
    let connection = Connection::connect_to_env().map_err(|e| words("no Wayland desktop")(&e))?;
    let (globals, queue) = registry_queue_init::<Win>(&connection).map_err(|e| words("Wayland")(&e))?;
    let qh = queue.handle();
    let compositor = CompositorState::bind(&globals, &qh).map_err(|e| words("wl_compositor")(&e))?;
    let layers = LayerShell::bind(&globals, &qh).map_err(|e| words("this desktop has no layer shell (GNOME and X11 are not supported yet)")(&e))?;
    let subcompositor = SubcompositorState::bind(compositor.wl_compositor().clone(), &globals, &qh).map_err(|e| words("wl_subcompositor")(&e))?;
    let viewporter: WpViewporter = globals.bind(&qh, 1..=1, Quiet).map_err(|e| words("wp_viewporter")(&e))?;
    let shm = Shm::bind(&globals, &qh).map_err(|e| words("wl_shm")(&e))?;
    let pool = SlotPool::new(4096, &shm).map_err(|e| words("shared memory")(&e))?;
    let art = Art::new(settings.figure, false)?;
    let (looks, looked) = channel::channel();
    let (heard, hears) = channel::sync_channel(256);
    let into = heard.clone();
    let freebuff = freebuff::start(crate::config_folder().map(|folder| freebuff::marker(&folder)), move |event| into.send(event).is_ok());
    let (told, tells) = channel::channel();
    let (mics, mic_tells) = channel::channel();
    let files = voice::Files::find();
    let (listen, clip) = (listen::Listen::new(files.clone(), mics), clip::Clip::new(&globals, &qh));
    let voice = Voice::start(files.clone(), voice::WAIT, voice::IDLE, settings.volume, move |heard| { let _ = told.send(heard); });
    let mut win = Win {
        registry: RegistryState::new(&globals), outputs: OutputState::new(&globals, &qh), seats: SeatState::new(&globals, &qh),
        compositor, subcompositor, layers, viewporter, shm, pool, qh: qh.clone(), screens: vec![], pointer: None, settings, path, art,
        pet: Pet::new(Instant::now()), peers: HashMap::new(), freebuff, voice, files, missing: None, gave: false, speaking: None, approvals: HashSet::new(), mouths: 0, showing: State::Idle, posed: None, wish, linked, quit: false,
        card: None, letters: None, menu: None, sign: None, listen, clip, dark: false, calm: false, asked: None, looks,
        picture: vec![], scale: 0, outline: vec![], drag: None, stirred: Instant::now(), drawn: Instant::now(), waiting: false, dirty: false, failed: None,
    };
    let mut events: EventLoop<Win> = EventLoop::try_new().map_err(|e| words("events")(&e))?;
    WaylandSource::new(connection, queue).insert(events.handle()).map_err(|e| words("events")(&e))?;
    on_term(&events)?;
    events.handle().insert_source(hears, |event, _, win: &mut Win| if let channel::Event::Msg(event) = event { win.door(event) }).map_err(|e| words("events")(&e.error))?;
    door.serve(move |event| heard.send(event).is_ok())?;
    events.handle().insert_source(looked, |answer, _, win: &mut Win| if let channel::Event::Msg(answer) = answer { win.look(answer) }).map_err(|e| words("events")(&e.error))?;
    events.handle().insert_source(tells, |heard, _, win: &mut Win| if let channel::Event::Msg(heard) = heard { win.heard(heard) }).map_err(|e| words("events")(&e.error))?;
    events.handle().insert_source(mic_tells, |told, _, win: &mut Win| if let channel::Event::Msg(told) = told { win.mic_told(told) }).map_err(|e| words("events")(&e.error))?;
    win.ask_desktop();
    win.missing = win.files.missing();
    if win.settings.voice { win.switch_voice_on(switched); }
    let mut ran = Ok(());
    while !win.quit && ran.is_ok() {
        ran = events.dispatch(win.due(), &mut win).map_err(|e| words("the desktop is gone")(&e));
        if ran.is_ok() {
            win.tick();
            ran = win.failed.take().map_or(Ok(()), Err);
        }
    }
    win.farewell();
    ran
}

fn on_term(events: &EventLoop<Win>) -> Result<(), String> {
    static HEARD: AtomicI32 = AtomicI32::new(-1);
    extern "C" fn told(_: libc::c_int) {
        unsafe {
            libc::signal(libc::SIGTERM, libc::SIG_DFL);
            libc::write(HEARD.load(SeqCst), [1u8].as_ptr().cast(), 1);
        }
    }
    let (hears, tells) = UnixStream::pair().map_err(|e| format!("signals: {e}"))?;
    HEARD.store(tells.into_raw_fd(), SeqCst);
    events.handle().insert_source(Generic::new(hears, Interest::READ, Mode::Level), |_, _, win: &mut Win| { win.quit = true; Ok(PostAction::Remove) }).map_err(|e| format!("signals: {}", e.error))?;
    unsafe { libc::signal(libc::SIGTERM, told as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn picture(rows: &[&str], scale: usize) -> (Vec<u8>, usize) {
        let mut pixels = vec![];
        for row in rows {
            let line: Vec<u8> = row.bytes().flat_map(|c| [0, 0, 0, match c { b'#' => 255, b'-' => 10, _ => 0 }].repeat(scale)).collect();
            for _ in 0..scale { pixels.extend_from_slice(&line); }
        }
        (pixels, rows[0].len() * scale)
    }
    fn covered(rects: &[Rect], x: i32, y: i32) -> bool { rects.iter().any(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h) }

    #[test]
    fn the_outline_of_a_known_picture() {
        let rows = [
            "####....--------....",
            "####....--------....",
            "####................",
            "####................",
            "####....#...........",
            "####................",
            "####................",
            "####................",
            "############....####",
            "############....####",
            "############....####",
        ];
        for scale in [1, 2, 3] {
            let (pixels, width) = picture(&rows, scale);
            let rects = outline(&pixels, width, scale);
            let cells = ["#....", "#.#..", "###.#"];
            for y in 0..11 {
                for x in 0..20 {
                    let hers = cells[y / 4].as_bytes()[x / 4] == b'#';
                    assert_eq!(covered(&rects, x as i32, y as i32), hers, "scale {scale} at {x},{y}: {rects:?}");
                }
            }
            assert!(rects.iter().all(|r| r.x >= 0 && r.y >= 0 && r.x + r.w <= 20 && r.y + r.h <= 11), "nothing beside the picture: {rects:?}");
        }
    }

    #[test]
    fn an_empty_picture_cannot_be_clicked() {
        assert_eq!(outline(&[0; 64 * 4], 8, 1), []);
        assert_eq!(outline(&[], 0, 1), []);
    }

    #[test]
    fn her_middle_stays_on_a_monitor() {
        let two = [Rect { x: 0, y: 0, w: 1920, h: 1080 }, Rect { x: 1920, y: 0, w: 1280, h: 720 }];
        assert_eq!(settle((100, 200), (300, 400), &two), (100, 200));
        assert_eq!(settle((-150, -200), (300, 400), &two), (-150, -200), "half off the edge is allowed");
        assert_eq!(settle((1900, 100), (300, 400), &two), (1900, 100), "between both");
        assert_eq!(settle((-5000, 200), (300, 400), &two), (-150, 200));
        assert_eq!(settle((2500, 900), (300, 400), &two), (2500, 519), "below the small monitor");
        assert_eq!(settle((i32::MAX, i32::MIN), (300, 400), &two), (3049, -200), "from a file with nonsense");
        assert_eq!(settle((7, 7), (300, 400), &[]), (7, 7), "no monitor yet");
    }

    #[test]
    fn a_half_figure_stands_on_a_lower_edge() {
        let two = [Rect { x: 0, y: 0, w: 1280, h: 720 }, Rect { x: 1280, y: 0, w: 1024, h: 768 }];
        let size = (320, 320);
        assert_eq!(stand((500, 100), size, &two), (340, 400), "from anywhere down to the lower edge");
        assert_eq!(stand((1500, 100), size, &two), (1340, 448), "sideways onto the second monitor, on its edge");
        assert_eq!(stand((-5000, 9000), size, &two), (-160, 400), "her middle stays on a monitor");
        let stacked = [Rect { x: 0, y: -1080, w: 1920, h: 1080 }, Rect { x: 0, y: 0, w: 1920, h: 1080 }];
        assert_eq!(stand((900, -500), size, &stacked), (740, -320), "the edge of the monitor the pointer is on");
        assert_eq!(stand((i32::MAX, i32::MIN), size, &two), (2143, 448), "from a file with nonsense");
        assert_eq!(stand((7, 7), size, &[]), (-153, -313), "no monitor yet");
    }

    #[test]
    fn bubble_and_menu_stay_on_her_monitor_and_off_her() {
        let on = Rect { x: 1280, y: 0, w: 1024, h: 768 };
        let apart = |hers: Rect, at: (i32, i32), size: (i32, i32)| {
            let card = Rect { x: at.0, y: at.1, w: size.0, h: size.1 };
            assert!(card.meet(on) == Some(card), "{card:?} is on the monitor");
            assert_eq!(card.meet(hers), None, "{card:?} is off {hers:?}");
        };
        let size = (340, 200);
        let hers = Rect { x: 1600, y: 448, w: 321, h: 320 };
        assert_eq!(above(hers, size, on), (1590, 246));
        for x in [1280, 1983] { let hers = Rect { x, ..hers }; let at = above(hers, size, on); apart(hers, at, size); assert_eq!(at.1, 246); }
        for (x, to) in [(1400, 1723), (1983, 1641)] {
            let hers = Rect { x, y: 10, w: 321, h: 320 };
            assert_eq!(above(hers, size, on).0, to);
            apart(hers, above(hers, size, on), size);
        }
        for (x, y) in [(1280, 448), (1983, 448), (1600, 0)] {
            let hers = Rect { x, y, w: 321, h: 320 };
            for pointer in [0, 500, 767] { apart(hers, next_to(hers, (200, 240), pointer, on), (200, 240)); }
        }
    }

    #[test]
    fn at_first_she_is_on_the_leftmost_monitor_whatever_comes_first() {
        let (left, right) = (Rect { x: 0, y: 0, w: 1280, h: 720 }, Rect { x: 1280, y: 0, w: 1024, h: 768 });
        for order in [[left, right], [right, left]] { assert_eq!(home((321, 320), &order), Some((935, 400))); }
        assert_eq!(home((321, 320), &[]), None);
    }

    #[test]
    fn beside_her_small_self_is_not_her() {
        let (pixels, (w, h)) = crate::art::sticker("whale/chibi/whale-3.webp").unwrap();
        let size = crate::art::Art::size(Figure::Chibi, 320);
        let small = crate::art::shrink(&pixels, (w, h), (size.0 as usize, size.1 as usize));
        let rects = outline(&small, size.0 as usize, 1);
        let hers = |x: i32, y: i32| rects.iter().any(|r| x >= r.x && x < r.x + r.w && y >= r.y && y < r.y + r.h);
        assert!(hers(size.0 / 2, size.1 * 2 / 3));
        for (x, y) in [(1, 1), (size.0 - 2, 1), (1, size.1 - 2), (size.0 - 2, size.1 - 2)] { assert!(!hers(x, y), "{x},{y}"); }
        assert!(small.chunks_exact(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]), "premultiplied");
    }
}
