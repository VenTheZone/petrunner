use super::*;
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
use std::os::{fd::IntoRawFd, unix::net::UnixStream};
use std::sync::atomic::{AtomicI32, Ordering::SeqCst};
use crate::draw;
use petrunner::freebuff;
#[path = "clip.rs"]
mod clip;

pub type Tx<T> = channel::Sender<T>;
pub const PLAIN: u32 = 1;

pub struct Mon { pub name: String, pub at: Rect, pub full: Rect, pub scale: u32, pub up: bool }

pub struct Sys {
    registry: RegistryState, outputs: OutputState, seats: SeatState, compositor: CompositorState, subcompositor: SubcompositorState, layers: LayerShell, viewporter: WpViewporter, shm: Shm, pool: SlotPool,
    qh: QueueHandle<Win>, screens: Vec<Screen>, pointer: Option<wl_pointer::WlPointer>, clip: clip::Clip,
}

pub(super) fn fitted(max: (i32, i32), scale: u32, draw: impl FnOnce((i32, i32), u32) -> Card) -> Card { draw(max, scale) }
pub(super) fn art(figure: Figure, calm: bool) -> Result<Art, String> { Art::new(figure, calm) }

struct Screen {
    output: wl_output::WlOutput, whole: LayerSurface, port: WpViewport, her: wl_surface::WlSurface, sub: WlSubsurface,
    size: Option<(u32, u32)>, clear: Option<Buffer>,
    region: Vec<Rect>, there: bool,
    card: wl_surface::WlSurface, card_sub: WlSubsurface, card_there: bool,
    sign: wl_surface::WlSurface, sign_sub: WlSubsurface, sign_there: bool, high: bool,
}
impl Drop for Screen { fn drop(&mut self) { self.port.destroy(); self.card_sub.destroy(); self.card.destroy(); self.sign_sub.destroy(); self.sign.destroy(); self.sub.destroy(); self.her.destroy(); } }

struct Quiet;
impl Dispatch2<WpViewporter, Win> for Quiet { fn event(&self, _: &mut Win, _: &WpViewporter, _: <WpViewporter as smithay_client_toolkit::reexports::client::Proxy>::Event, _: &Connection, _: &QueueHandle<Win>) {} }
impl Dispatch2<WpViewport, Win> for Quiet { fn event(&self, _: &mut Win, _: &WpViewport, _: <WpViewport as smithay_client_toolkit::reexports::client::Proxy>::Event, _: &Connection, _: &QueueHandle<Win>) {} }

impl Win {
    fn monitor(&self, s: &Screen) -> Option<Rect> {
        let info = self.sys.outputs.info(&s.output)?;
        let (w, h) = info.logical_size.or(s.size.map(|(w, h)| (w as i32, h as i32)))?;
        let (x, y) = info.logical_position.unwrap_or(info.location);
        (w > 0 && h > 0).then_some(Rect { x, y, w, h })
    }
    pub(super) fn screens(&self) -> Vec<Mon> {
        self.sys.screens.iter().filter_map(|s| {
            let (info, at) = (self.sys.outputs.info(&s.output)?, self.monitor(s)?);
            Some(Mon { name: info.name.unwrap_or_default(), at, full: at, scale: info.scale_factor.clamp(1, 3) as u32, up: s.size.is_some() })
        }).collect()
    }
    pub(super) fn tall(&self) -> u32 { self.settings.size }
    pub(super) fn sharpness(&self, scale: u32) -> u32 { scale }
    pub(super) fn covered(&self) -> bool { false }
    pub(super) fn sign_can_be_seen(&self) -> bool { !self.sys.screens.is_empty() }
    pub(super) fn clipboard(&mut self, text: String) -> bool { self.sys.clip.set(&self.sys.qh, &self.sys.seats, text) }
    pub(super) fn finest(&self, place: (i32, i32)) -> u32 {
        let hers = self.hers(place);
        self.sys.screens.iter().filter(|s| self.monitor(s).is_some_and(|m| hers.meet(m).is_some()))
            .filter_map(|s| self.sys.outputs.info(&s.output)).map(|i| i.scale_factor.clamp(1, 3) as u32).max().unwrap_or(1)
    }
    pub(super) fn present(&mut self, place: (i32, i32)) -> Result<(), String> {
        let (hers, scale) = (self.hers(place), self.scale.max(1) as i32);
        let (w, h) = (hers.w * scale, hers.h * scale);
        let ((card, sign), dip) = ((self.card_area(), self.sign_area()), self.dip());
        let high = self.sign_says().is_some_and(|sign| sign.0);
        for i in 0..self.sys.screens.len() {
            let Some(monitor) = self.monitor(&self.sys.screens[i]).filter(|_| self.sys.screens[i].size.is_some()) else { continue };
            let s = &mut self.sys.screens[i];
            let local = (place.0 - monitor.x, place.1 - monitor.y);
            let part = hers.meet(monitor).filter(|_| !self.settings.hidden && (!self.settings.figure.half() || monitor.y + monitor.h <= hers.y + hers.h));
            let card = card.filter(|c| c.1 == monitor).zip(self.card.as_ref()).map(|((area, _), (drawn, card))| (area, card, drawn.2 as i32));
            let sign = sign.filter(|c| c.1 == monitor).zip(self.sign.as_ref()).map(|((area, _), (drawn, card))| (area, card, drawn.2 as i32));
            if high == s.high && part.is_none() && !s.there && card.is_none() && !s.card_there && sign.is_none() && !s.sign_there { continue; }
            if let Some(part) = part {
                let (buffer, canvas) = self.sys.pool.create_buffer(w, h, w * 4, wl_shm::Format::Argb8888).map_err(|e| format!("no memory for her picture: {e}"))?;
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
                s.her.frame(&self.sys.qh, FrameCallbackData(s.her.clone()));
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
                put(&mut self.sys.pool, &s.card, &s.card_sub, at(area), card, scale)?;
                s.card.commit();
                let (round, at) = (draw::RADIUS, at(area));
                region.extend([Rect { x: at.0 + round, y: at.1, w: area.w - 2 * round, h: area.h }, Rect { x: at.0, y: at.1 + round, w: area.w, h: area.h - 2 * round }].iter().filter_map(|r| r.meet(screen)));
                s.card_there = true;
            } else if std::mem::take(&mut s.card_there) {
                s.card.attach(None, 0, 0);
                s.card.commit();
            }
            if let Some((area, card, scale)) = sign {
                put(&mut self.sys.pool, &s.sign, &s.sign_sub, at(area), card, scale)?;
                if std::mem::take(&mut self.listen.ask) { s.sign.frame(&self.sys.qh, FrameCallbackData(s.sign.clone())); }
                s.sign.commit();
                let at = at(area);
                region.extend(Rect { x: at.0, y: at.1, w: area.w, h: area.h }.meet(screen));
                s.sign_there = true;
            } else if std::mem::take(&mut s.sign_there) {
                s.sign.attach(None, 0, 0);
                s.sign.commit();
            }
            if region != s.region {
                let takes = Region::new(&self.sys.compositor).map_err(|e| e.to_string())?;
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
        let nothing = Region::new(&self.sys.compositor).map_err(|e| e.to_string())?;
        let surface = self.sys.compositor.create_surface(&self.sys.qh);
        let whole = self.sys.layers.create_layer_surface(&self.sys.qh, surface, Layer::Top, Some("petrunner"), Some(&output));
        whole.set_anchor(Anchor::TOP | Anchor::BOTTOM | Anchor::LEFT | Anchor::RIGHT);
        whole.set_exclusive_zone(-1);
        whole.set_keyboard_interactivity(KeyboardInteractivity::None);
        whole.set_input_region(Some(nothing.wl_region()));
        let port = self.sys.viewporter.get_viewport(whole.wl_surface(), &self.sys.qh, Quiet);
        let (sub, her) = self.sys.subcompositor.create_subsurface(whole.wl_surface().clone(), &self.sys.qh);
        her.set_input_region(Some(nothing.wl_region()));
        let (sign_sub, sign) = self.sys.subcompositor.create_subsurface(whole.wl_surface().clone(), &self.sys.qh);
        sign.set_input_region(Some(nothing.wl_region()));
        let (card_sub, card) = self.sys.subcompositor.create_subsurface(whole.wl_surface().clone(), &self.sys.qh);
        card.set_input_region(Some(nothing.wl_region()));
        whole.commit();
        self.sys.screens.push(Screen { output, whole, port, her, sub, size: None, clear: None, region: vec![], there: false, card, card_sub, card_there: false, sign, sign_sub, sign_there: false, high: false });
        Ok(())
    }
    fn gone(&mut self, which: impl Fn(&Screen) -> bool) {
        if self.sys.screens.iter().any(|s| which(s) && s.sign_there) { self.stopped(); }
        self.sys.screens.retain(|s| !which(s));
        self.drop_her();
        (self.card, self.sign) = (None, None);
        (self.waiting, self.dirty) = (false, true);
    }
}
impl PointerHandler for Win {
    fn pointer_frame(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_pointer::WlPointer, events: &[PointerEvent]) {
        for event in events {
            let Some(monitor) = self.sys.screens.iter().find(|s| s.whole.wl_surface() == &event.surface).and_then(|s| self.monitor(s)) else { continue };
            let at = (monitor.x + event.position.0.round() as i32, monitor.y + event.position.1.round() as i32);
            self.stirred = Instant::now();
            match event.kind {
                PointerEventKind::Press { button, .. } => self.button_down(match button { BTN_LEFT => Button::Left, BTN_RIGHT => Button::Right, _ => Button::Other }, at),
                PointerEventKind::Enter { .. } => self.entered(),
                PointerEventKind::Motion { .. } => self.moved(at),
                PointerEventKind::Release { button: BTN_LEFT, .. } => self.released(),
                PointerEventKind::Leave { .. } => self.left(),
                _ => {}
            }
        }
    }
}
impl CompositorHandler for Win {
    fn scale_factor_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: i32) {}
    fn transform_changed(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: wl_output::Transform) {}
    fn frame(&mut self, _: &Connection, _: &QueueHandle<Self>, surface: &wl_surface::WlSurface, _: u32) {
        if self.sys.screens.iter().any(|s| &s.sign == surface) { self.sign_seen(); } else { self.waiting = false; }
    }
    fn surface_enter(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
    fn surface_leave(&mut self, _: &Connection, _: &QueueHandle<Self>, _: &wl_surface::WlSurface, _: &wl_output::WlOutput) {}
}
impl OutputHandler for Win {
    fn output_state(&mut self) -> &mut OutputState { &mut self.sys.outputs }
    fn new_output(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) { if let Err(e) = self.add(output) { self.failed = Some(e); } }
    fn update_output(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_output::WlOutput) { (self.waiting, self.dirty) = (false, true); }
    fn output_destroyed(&mut self, _: &Connection, _: &QueueHandle<Self>, output: wl_output::WlOutput) { self.gone(|s| s.output == output); }
}
impl LayerShellHandler for Win {
    fn closed(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface) { self.gone(|s| &s.whole == layer); }
    fn configure(&mut self, _: &Connection, _: &QueueHandle<Self>, layer: &LayerSurface, configure: LayerSurfaceConfigure, _: u32) {
        let Some(s) = self.sys.screens.iter_mut().find(|s| &s.whole == layer) else { return };
        let (w, h) = configure.new_size;
        if w == 0 || h == 0 { return; }
        s.size = Some((w, h));
        s.port.set_destination(w as i32, h as i32);
        if s.clear.is_none() {
            match self.sys.pool.create_buffer(1, 1, 4, wl_shm::Format::Argb8888) {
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
    fn seat_state(&mut self) -> &mut SeatState { &mut self.sys.seats }
    fn new_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
    fn new_capability(&mut self, _: &Connection, qh: &QueueHandle<Self>, seat: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer && self.sys.pointer.is_none() { self.sys.pointer = self.sys.seats.get_pointer(qh, &seat).ok(); }
    }
    fn remove_capability(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat, capability: Capability) {
        if capability == Capability::Pointer && let Some(pointer) = self.sys.pointer.take() { pointer.release(); self.sign_up(false); self.drop_her(); }
    }
    fn remove_seat(&mut self, _: &Connection, _: &QueueHandle<Self>, _: wl_seat::WlSeat) {}
}
impl ShmHandler for Win { fn shm_state(&mut self) -> &mut Shm { &mut self.sys.shm } }
impl ProvidesRegistryState for Win {
    fn registry(&mut self) -> &mut RegistryState { &mut self.sys.registry }
    registry_handlers![OutputState, SeatState];
}
delegate_registry!(Win);
delegate_dispatch2!(Win);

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
    let sys = Sys {
        registry: RegistryState::new(&globals), outputs: OutputState::new(&globals, &qh), seats: SeatState::new(&globals, &qh),
        compositor, subcompositor, layers, viewporter, shm, pool, qh: qh.clone(), screens: vec![], pointer: None, clip,
    };
    let mut win = Win::new(sys, settings, path, art, freebuff, voice, files, listen, looks, linked, wish);
    let mut events: EventLoop<Win> = EventLoop::try_new().map_err(|e| words("events")(&e))?;
    WaylandSource::new(connection, queue).insert(events.handle()).map_err(|e| words("events")(&e))?;
    on_term(&events)?;
    events.handle().insert_source(hears, |event, _, win: &mut Win| if let channel::Event::Msg(event) = event { win.door(event) }).map_err(|e| words("events")(&e.error))?;
    door.serve(move |event| heard.send(event).is_ok())?;
    events.handle().insert_source(looked, |answer, _, win: &mut Win| if let channel::Event::Msg(answer) = answer { win.look(answer) }).map_err(|e| words("events")(&e.error))?;
    events.handle().insert_source(tells, |heard, _, win: &mut Win| if let channel::Event::Msg(heard) = heard { win.heard(heard) }).map_err(|e| words("events")(&e.error))?;
    events.handle().insert_source(mic_tells, |told, _, win: &mut Win| if let channel::Event::Msg(told) = told { win.mic_told(told) }).map_err(|e| words("events")(&e.error))?;
    win.begin(switched);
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
