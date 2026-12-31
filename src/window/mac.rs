use super::*;
use petrunner::freebuff;
use block2::RcBlock;
use dispatch2::DispatchQueue;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, MainThreadMarker, MainThreadOnly, define_class, msg_send};
use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSApplicationDelegate, NSBackingStoreType, NSColor, NSEvent, NSEventMask, NSEventModifierFlags, NSEventType, NSFloatingWindowLevel, NSPanel, NSPasteboard, NSPasteboardTypeString, NSScreen, NSTrackingArea, NSTrackingAreaOptions, NSView, NSWindowAnimationBehavior, NSWindowCollectionBehavior, NSWindowStyleMask};
use objc2_core_foundation::CFData;
use objc2_core_graphics::{CGBitmapInfo, CGColorRenderingIntent, CGColorSpace, CGDataProvider, CGImage, CGImageAlphaInfo, CGImageByteOrderInfo};
use objc2_foundation::{NSDate, NSDefaultRunLoopMode, NSPoint, NSRect, NSSize, NSString};
use objc2_quartz_core::{CALayer, CATransaction};
use std::cell::RefCell;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, channel, sync_channel};

const TITLES: [&str; 3] = ["Petrunner", "Petrunner sign", "Petrunner card"];
const HER: usize = 0;
const SIGN_AT: usize = 1;
const CARD: usize = 2;
pub const PLAIN: u32 = 1;
const POLL: Duration = Duration::from_millis(500);

pub struct Tx<T>(std::sync::mpsc::Sender<T>);
impl<T> Clone for Tx<T> { fn clone(&self) -> Tx<T> { Tx(self.0.clone()) } }
impl<T> Tx<T> {
    pub fn send(&self, what: T) -> Result<(), ()> {
        self.0.send(what).map_err(drop)?;
        wake();
        Ok(())
    }
}
fn tx<T>() -> (Tx<T>, Receiver<T>) { let (to, from) = channel(); (Tx(to), from) }

fn wake() {
    DispatchQueue::main().exec_async(|| {
        let Some(mtm) = MainThreadMarker::new() else { return };
        let event = NSEvent::otherEventWithType_location_modifierFlags_timestamp_windowNumber_context_subtype_data1_data2(NSEventType::ApplicationDefined, NSPoint::new(0., 0.), NSEventModifierFlags::empty(), 0., 0, None, 0, 0, 0);
        if let Some(event) = event { NSApplication::sharedApplication(mtm).postEvent_atStart(&event, false); }
    });
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Mon { pub name: String, pub at: Rect, pub full: Rect, pub scale: u32, pub up: bool }

struct Surface { window: Retained<NSPanel>, layer: Retained<CALayer>, shown: bool }

pub struct Sys { mtm: MainThreadMarker, wins: [Surface; 3], mons: Vec<Mon>, polled: Instant }

enum Ev { Press(Button, (i32, i32)), Move((i32, i32)), Release, Enter, Leave, Reopen }
thread_local! { static TOLD: RefCell<Vec<Ev>> = const { RefCell::new(Vec::new()) }; }
fn tell(what: Ev) { TOLD.with_borrow_mut(|all| all.push(what)); }

struct Shape { window: Retained<NSPanel>, at: Vec<Rect>, takes: bool }
thread_local! { static SHAPE: RefCell<Option<Shape>> = const { RefCell::new(None) }; }
fn aim(mtm: MainThreadMarker) {
    if NSEvent::pressedMouseButtons() != 0 { return; }
    let at = pointer(mtm);
    let crossed = SHAPE.with_borrow_mut(|shape| {
        let shape = shape.as_mut()?;
        let takes = shape.at.iter().any(|r| r.holds(at));
        if takes == shape.takes { return None; }
        shape.takes = takes;
        shape.window.setIgnoresMouseEvents(!takes);
        Some(takes)
    });
    if let Some(on) = crossed { tell(if on { Ev::Enter } else { Ev::Leave }); wake(); }
}
static ASKED_TO_GO: AtomicBool = AtomicBool::new(false);

fn top(mtm: MainThreadMarker) -> f64 { NSScreen::screens(mtm).firstObject().map_or(0., |main| main.frame().size.height) }
fn rect(of: NSRect, top: f64) -> Rect { Rect { x: of.origin.x.round() as i32, y: (top - of.origin.y - of.size.height).round() as i32, w: of.size.width.round() as i32, h: of.size.height.round() as i32 } }
fn frame(of: Rect, top: f64) -> NSRect { NSRect::new(NSPoint::new(of.x as f64, top - (of.y + of.h) as f64), NSSize::new(of.w as f64, of.h as f64)) }
fn pointer(mtm: MainThreadMarker) -> (i32, i32) { let at = NSEvent::mouseLocation(); (at.x.floor() as i32, (top(mtm) - at.y).floor() as i32) }

fn monitors(mtm: MainThreadMarker) -> Vec<Mon> {
    let top = top(mtm);
    NSScreen::screens(mtm).iter().map(|screen| Mon {
        name: screen.localizedName().to_string(),
        at: rect(screen.visibleFrame(), top),
        full: rect(screen.frame(), top),
        scale: (screen.backingScaleFactor().round() as u32).clamp(1, 3),
        up: true,
    }).collect()
}

define_class!(
    #[unsafe(super(NSView))]
    #[thread_kind = MainThreadOnly]
    #[name = "PetrunnerView"]
    struct View;
    impl View {
        #[unsafe(method(acceptsFirstMouse:))]
        fn accepts_first_mouse(&self, _: Option<&NSEvent>) -> bool { true }
        #[unsafe(method(mouseDown:))]
        fn mouse_down(&self, event: &NSEvent) {
            let button = if event.modifierFlags().contains(NSEventModifierFlags::Control) { Button::Right } else { Button::Left };
            tell(Ev::Press(button, pointer(self.mtm())));
        }
        #[unsafe(method(rightMouseDown:))]
        fn right_down(&self, _: &NSEvent) { tell(Ev::Press(Button::Right, pointer(self.mtm()))); }
        #[unsafe(method(otherMouseDown:))]
        fn other_down(&self, _: &NSEvent) { tell(Ev::Press(Button::Other, pointer(self.mtm()))); }
        #[unsafe(method(mouseUp:))]
        fn mouse_up(&self, _: &NSEvent) { tell(Ev::Release); }
        #[unsafe(method(mouseDragged:))]
        fn dragged(&self, _: &NSEvent) { tell(Ev::Move(pointer(self.mtm()))); }
        #[unsafe(method(mouseMoved:))]
        fn moved(&self, _: &NSEvent) { tell(Ev::Move(pointer(self.mtm()))); }
        #[unsafe(method(mouseEntered:))]
        fn entered(&self, _: &NSEvent) { tell(Ev::Enter); }
        #[unsafe(method(mouseExited:))]
        fn exited(&self, _: &NSEvent) { if NSEvent::pressedMouseButtons() == 0 { tell(Ev::Leave); } }
    }
);

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "PetrunnerApp"]
    struct Delegate;
    unsafe impl NSObjectProtocol for Delegate {}
    unsafe impl NSApplicationDelegate for Delegate {
        #[unsafe(method(applicationShouldHandleReopen:hasVisibleWindows:))]
        fn reopen(&self, _: &NSApplication, _: bool) -> bool { tell(Ev::Reopen); wake(); false }
    }
);

fn surface(mtm: MainThreadMarker, title: &str, level: isize) -> Surface {
    let nothing = NSRect::new(NSPoint::new(0., 0.), NSSize::new(1., 1.));
    let window = NSPanel::initWithContentRect_styleMask_backing_defer(NSPanel::alloc(mtm), nothing, NSWindowStyleMask::Borderless | NSWindowStyleMask::NonactivatingPanel, NSBackingStoreType::Buffered, false);
    unsafe { window.setReleasedWhenClosed(false) };
    window.setTitle(&NSString::from_str(title));
    window.setOpaque(false);
    window.setBackgroundColor(Some(&NSColor::clearColor()));
    window.setHasShadow(false);
    window.setHidesOnDeactivate(false);
    window.setLevel(level);
    window.setCollectionBehavior(NSWindowCollectionBehavior::CanJoinAllSpaces | NSWindowCollectionBehavior::Stationary | NSWindowCollectionBehavior::IgnoresCycle);
    window.setAnimationBehavior(NSWindowAnimationBehavior::None);
    let view = View::alloc(mtm).set_ivars(());
    let view: Retained<View> = unsafe { msg_send![super(view), initWithFrame: nothing] };
    let layer = CALayer::new();
    view.setLayer(Some(&layer));
    view.setWantsLayer(true);
    let options = NSTrackingAreaOptions::MouseEnteredAndExited | NSTrackingAreaOptions::MouseMoved | NSTrackingAreaOptions::ActiveAlways | NSTrackingAreaOptions::InVisibleRect;
    let area = unsafe { NSTrackingArea::initWithRect_options_owner_userInfo(NSTrackingArea::alloc(), nothing, options, Some(&view), None) };
    view.addTrackingArea(&area);
    window.setContentView(Some(&view));
    Surface { window, layer, shown: false }
}

fn picture(to: &Surface, pixels: &[u8], wide: usize, (from, width): (usize, usize), at: NSRect, scale: u32) -> Result<(), String> {
    if wide == 0 || width == 0 || from + width > wide { return Ok(()); }
    let high = pixels.len() / 4 / wide;
    let part: Vec<u8> = pixels.chunks_exact(wide * 4).flat_map(|row| &row[from * 4..(from + width) * 4]).copied().collect();
    let provider = CGDataProvider::with_cf_data(Some(&CFData::from_bytes(&part)));
    let order = CGBitmapInfo(CGImageAlphaInfo::PremultipliedFirst.0 | CGImageByteOrderInfo::Order32Little.0);
    let image = unsafe { CGImage::new(width, high, 8, 32, width * 4, CGColorSpace::new_device_rgb().as_deref(), order, provider.as_deref(), std::ptr::null(), false, CGColorRenderingIntent::RenderingIntentDefault) };
    let image = image.ok_or("no memory for her picture")?;
    CATransaction::begin();
    CATransaction::setDisableActions(true);
    to.window.setFrame_display(at, false);
    to.layer.setContentsScale(scale as f64);
    let image: &CGImage = &image;
    unsafe { to.layer.setContents(Some(&*(image as *const CGImage).cast::<AnyObject>())) };
    CATransaction::commit();
    Ok(())
}

fn set_clipboard(text: &str) -> bool {
    let board = NSPasteboard::generalPasteboard();
    board.clearContents();
    board.setString_forType(&NSString::from_str(text), unsafe { NSPasteboardTypeString })
}

pub(super) fn fitted(max: (i32, i32), scale: u32, draw: impl FnOnce((i32, i32), u32) -> Card) -> Card { draw(max, scale) }
pub(super) fn art(figure: Figure, calm: bool) -> Result<Art, String> { Art::new(figure, calm) }

impl Win {
    pub(super) fn screens(&self) -> Vec<Mon> { self.sys.mons.clone() }
    pub(super) fn tall(&self) -> u32 { self.settings.size }
    pub(super) fn finest(&self, place: (i32, i32)) -> u32 {
        let hers = self.hers(place);
        self.sys.mons.iter().filter(|m| hers.meet(m.full).is_some()).map(|m| m.scale).max().unwrap_or(PLAIN)
    }
    pub(super) fn sharpness(&self, scale: u32) -> u32 { scale }
    pub(super) fn covered(&self) -> bool { false }
    pub(super) fn sign_can_be_seen(&self) -> bool {
        let sign = &self.sys.wins[SIGN_AT];
        !self.sys.mons.is_empty() && (!sign.shown || sign.window.isOnActiveSpace())
    }
    pub(super) fn clipboard(&mut self, text: String) -> bool { set_clipboard(&text) }

    pub(super) fn present(&mut self, place: (i32, i32)) -> Result<(), String> {
        let (hers, top, mut shown) = (self.hers(place), top(self.sys.mtm), [false; 3]);
        if !self.settings.hidden {
            let scale = self.scale.max(1);
            let (mut left, mut right) = (hers.x, hers.x + hers.w);
            if self.settings.figure.half() && let Some(own) = self.hers_monitor() {
                for other in self.sys.mons.iter().map(|m| m.at).filter(|&m| m != own && m.y + m.h > hers.y + hers.h) {
                    if other.x >= own.x + own.w { right = right.min(other.x); } else if other.x + other.w <= own.x { left = left.max(other.x + other.w); }
                }
            }
            if !self.picture.is_empty() && right > left {
                let at = frame(Rect { x: left, y: hers.y + self.dip(), w: right - left, h: hers.h }, top);
                let columns = ((left - hers.x) as usize * scale as usize, (right - left) as usize * scale as usize);
                picture(&self.sys.wins[HER], &self.picture, hers.w as usize * scale as usize, columns, at, scale)?;
                self.sys.wins[HER].window.setAlphaValue(self.settings.see_through as f64 / 100.);
                shown[HER] = true;
            }
            if let (Some((area, _)), Some((drawn, card))) = (self.card_area(), &self.card) {
                let wide = card.w as usize * drawn.2 as usize;
                picture(&self.sys.wins[CARD], &card.pixels, wide, (0, wide), frame(area, top), drawn.2)?;
                shown[CARD] = true;
            }
            if let (Some((area, _)), Some((drawn, sign))) = (self.sign_area(), &self.sign) {
                let wide = sign.w as usize * drawn.2 as usize;
                picture(&self.sys.wins[SIGN_AT], &sign.pixels, wide, (0, wide), frame(area, top), drawn.2)?;
                shown[SIGN_AT] = true;
            }
        }
        for (surface, shown) in self.sys.wins.iter_mut().zip(shown) {
            if shown != surface.shown {
                if shown { surface.window.orderFrontRegardless(); } else { surface.window.orderOut(None); }
            }
            surface.shown = shown;
        }
        let at = if shown[HER] { self.outline.iter().map(|r| Rect { x: r.x + hers.x, y: r.y + hers.y, ..*r }).collect() } else { vec![] };
        SHAPE.with_borrow_mut(|shape| if let Some(shape) = shape { shape.at = at; });
        if shown[SIGN_AT] && self.sys.wins[SIGN_AT].window.isOnActiveSpace() && std::mem::take(&mut self.listen.ask) { self.sign_seen(); }
        Ok(())
    }

    fn poll(&mut self) {
        self.sys.polled = Instant::now();
        let mons = monitors(self.sys.mtm);
        if mons != self.sys.mons {
            self.sys.mons = mons;
            (self.scale, self.card, self.sign, self.dirty) = (0, None, None, true);
            self.drop_her();
        }
    }

    fn took_place(&mut self, event: Ev) {
        match event {
            Ev::Press(button, at) => self.button_down(button, at),
            Ev::Move(at) => self.moved(at),
            Ev::Release => self.released(),
            Ev::Enter => self.entered(),
            Ev::Leave => self.left(),
            Ev::Reopen => { let _ = self.change(Change { hidden: Some(false), ..Change::default() }); }
        }
    }
}

fn on_term() {
    extern "C" fn told(_: libc::c_int) { ASKED_TO_GO.store(true, SeqCst); }
    for signal in [libc::SIGTERM, libc::SIGINT, libc::SIGHUP] {
        unsafe { libc::signal(signal, told as extern "C" fn(libc::c_int) as libc::sighandler_t) };
    }
}

fn pump(app: &NSApplication, wait: Duration) {
    let mut until = NSDate::dateWithTimeIntervalSinceNow(wait.as_secs_f64());
    loop {
        let mode = unsafe { NSDefaultRunLoopMode };
        let Some(event) = app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true) else { return };
        app.sendEvent(&event);
        until = NSDate::distantPast();
    }
}

pub fn run(settings: Settings, path: Option<PathBuf>, door: Door, linked: bool, wish: Option<String>, switched: bool) -> Result<(), String> {
    let mtm = MainThreadMarker::new().ok_or("her window has to be made on the main thread")?;
    let app = NSApplication::sharedApplication(mtm);
    app.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
    let delegate = Delegate::alloc(mtm).set_ivars(());
    let delegate: Retained<Delegate> = unsafe { msg_send![super(delegate), init] };
    app.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    app.finishLaunching();
    on_term();
    let art = art(settings.figure, false)?;
    let wins: [Surface; 3] = std::array::from_fn(|i| surface(mtm, TITLES[i], NSFloatingWindowLevel + i as isize));
    wins[HER].window.setIgnoresMouseEvents(true);
    SHAPE.set(Some(Shape { window: wins[HER].window.clone(), at: vec![], takes: false }));
    let _watch = NSEvent::addGlobalMonitorForEventsMatchingMask_handler(NSEventMask::MouseMoved | NSEventMask::LeftMouseUp | NSEventMask::RightMouseUp, &RcBlock::new(move |_| aim(mtm)));
    let (looks, looked) = tx();
    let (told, tells) = tx();
    let (mics, mic_tells) = tx();
    let (heard, hears) = sync_channel(256);
    let into = heard.clone();
    let freebuff = freebuff::start(crate::config_folder().map(|folder| freebuff::marker(&folder)), move |said| { let sent = into.send(said).is_ok(); wake(); sent });
    let files = voice::Files::find();
    let listen = listen::Listen::new(files.clone(), mics);
    let voice = Voice::start(files.clone(), voice::WAIT, voice::IDLE, settings.volume, move |heard| { let _ = told.send(heard); });
    let sys = Sys { mtm, wins, mons: monitors(mtm), polled: Instant::now() };
    let mut win = Win::new(sys, settings, path, art, freebuff, voice, files, listen, looks, linked, wish);
    door.serve(move |said| { let sent = heard.send(said).is_ok(); wake(); sent })?;
    win.begin(switched);
    let mut ran = Ok(());
    while !win.quit && ran.is_ok() {
        objc2::rc::autoreleasepool(|_| {
            let next = POLL.saturating_sub(win.sys.polled.elapsed());
            pump(&app, win.due().map_or(next, |due| due.min(next)));
            aim(mtm);
            for event in TOLD.take() { win.took_place(event); }
            for said in hears.try_iter() { win.door(said); }
            for answer in looked.try_iter() { win.look(answer); }
            for heard in tells.try_iter() { win.heard(heard); }
            for told in mic_tells.try_iter() { win.mic_told(told); }
            if ASKED_TO_GO.load(SeqCst) { win.quit = true; }
            if win.sys.polled.elapsed() >= POLL { win.poll(); }
            win.tick();
            ran = win.failed.take().map_or(Ok(()), Err);
        });
    }
    win.farewell();
    ran
}
