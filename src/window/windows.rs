use super::*;
use petrunner::freebuff;
use std::cell::RefCell;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, channel, sync_channel};
use windows_sys::Win32::Foundation::{GlobalFree, HANDLE, HWND, LPARAM, LRESULT, POINT, RECT, SIZE, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{AC_SRC_ALPHA, AC_SRC_OVER, BI_RGB, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, EnumDisplayMonitors, GetDC, GetMonitorInfoW, HDC, HMONITOR, MONITOR_DEFAULTTONEAREST, MONITORINFO, MONITORINFOEXW, MonitorFromWindow, ReleaseDC, SelectObject};
use windows_sys::Win32::System::Console::SetConsoleCtrlHandler;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Threading::{CreateEventW, GetCurrentProcessId, SetEvent};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::BOOL;

pub const CLASS: &str = "Petrunner";
const TITLES: [&str; 3] = ["Petrunner", "Petrunner sign", "Petrunner card"];
const HER: usize = 0;
const SIGN_AT: usize = 1;
const CARD: usize = 2;
pub const PLAIN: u32 = 96;
const POLL: Duration = Duration::from_millis(500);
const WM_MOUSELEAVE: u32 = 0x02A3;
const CF_UNICODETEXT: u32 = 13;

pub struct Tx<T> { to: std::sync::mpsc::Sender<T>, wake: usize }
impl<T> Clone for Tx<T> { fn clone(&self) -> Tx<T> { Tx { to: self.to.clone(), wake: self.wake } } }
impl<T> Tx<T> {
    pub fn send(&self, what: T) -> Result<(), ()> {
        self.to.send(what).map_err(drop)?;
        wake(self.wake);
        Ok(())
    }
}
fn tx<T>(wake: usize) -> (Tx<T>, Receiver<T>) { let (to, from) = channel(); (Tx { to, wake }, from) }
fn wake(event: usize) { unsafe { SetEvent(event as HANDLE) }; }

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Mon { pub name: String, pub at: Rect, pub full: Rect, pub scale: u32, pub up: bool }

#[derive(Clone, Copy)]
struct Surface { hwnd: HWND, shown: bool }

pub struct Sys { wins: [Surface; 3], mons: Vec<Mon>, covered: Option<Rect>, polled: Option<Instant> }

enum Ev { Press(Button, (i32, i32)), Move(HWND, (i32, i32)), Release, Leave, Lost, Changed, Looks, End }
thread_local! { static TOLD: RefCell<Vec<Ev>> = const { RefCell::new(Vec::new()) }; }
static WAKE: AtomicUsize = AtomicUsize::new(0);
static ASKED_TO_GO: AtomicUsize = AtomicUsize::new(0);

fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain([0]).collect() }
fn rect(r: RECT) -> Rect { Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top } }
fn scaled(v: i32, dpi: u32) -> i32 { ((v as i64 * dpi as i64 + PLAIN as i64 / 2).div_euclid(PLAIN as i64)) as i32 }

unsafe extern "system" fn told(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let tell = |what| TOLD.with_borrow_mut(|all| all.push(what));
    unsafe {
        let at = || { let p = GetMessagePos(); ((p & 0xffff) as u16 as i16 as i32, (p >> 16) as u16 as i16 as i32) };
        match message {
            WM_MOUSEACTIVATE => return MA_NOACTIVATE as LRESULT,
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => { SetCapture(hwnd); tell(Ev::Press(Button::Left, at())); }
            WM_RBUTTONDOWN => tell(Ev::Press(Button::Right, at())),
            WM_MBUTTONDOWN => tell(Ev::Press(Button::Other, at())),
            WM_MOUSEMOVE => tell(Ev::Move(hwnd, at())),
            WM_LBUTTONUP => { tell(Ev::Release); ReleaseCapture(); }
            WM_CAPTURECHANGED => tell(Ev::Lost),
            WM_MOUSELEAVE => if GetCapture().is_null() { tell(Ev::Leave) },
            WM_DISPLAYCHANGE | WM_DPICHANGED => tell(Ev::Changed),
            WM_SETTINGCHANGE => { tell(Ev::Changed); tell(Ev::Looks); }
            WM_QUERYENDSESSION => return 1,
            WM_ENDSESSION => if wparam != 0 { tell(Ev::End) },
            WM_CLOSE => tell(Ev::End),
            _ => return DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
    0
}

unsafe extern "system" fn asked_to_go(kind: u32) -> BOOL {
    ASKED_TO_GO.store(1, SeqCst);
    wake(WAKE.load(SeqCst));
    if kind >= 2 { std::thread::sleep(Duration::from_secs(3)); }
    1
}

unsafe extern "system" fn one_monitor(monitor: HMONITOR, _: HDC, _: *mut RECT, all: LPARAM) -> BOOL {
    unsafe {
        let all = &mut *(all as *mut Vec<Mon>);
        let mut info: MONITORINFOEXW = std::mem::zeroed();
        info.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(monitor, (&raw mut info).cast()) == 0 { return 1; }
        let (mut x, mut y) = (PLAIN, PLAIN);
        if GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y) != 0 { x = PLAIN; }
        let name = String::from_utf16_lossy(&info.szDevice[..info.szDevice.iter().position(|&c| c == 0).unwrap_or(info.szDevice.len())]);
        all.push(Mon { name: name.trim_start_matches(r"\\.\").into(), at: rect(info.monitorInfo.rcWork), full: rect(info.monitorInfo.rcMonitor), scale: x.clamp(PLAIN, PLAIN * 5), up: true });
    }
    1
}
fn monitors() -> Vec<Mon> {
    let mut all: Vec<Mon> = vec![];
    unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(one_monitor), (&raw mut all) as LPARAM) };
    all
}

fn fills(window: Rect, monitor: Rect, style: u32) -> bool { style & WS_CAPTION != WS_CAPTION && window.meet(monitor) == Some(monitor) }

fn fullscreen() -> Option<Rect> {
    unsafe {
        let front = GetForegroundWindow();
        if front.is_null() || front == GetShellWindow() || front == GetDesktopWindow() || IsWindowVisible(front) == 0 || IsIconic(front) != 0 { return None; }
        let mut process = 0;
        GetWindowThreadProcessId(front, &mut process);
        let mut class = [0u16; 32];
        let length = GetClassNameW(front, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
        if process == GetCurrentProcessId() || ["Progman", "WorkerW"].contains(&&*String::from_utf16_lossy(&class[..length])) { return None; }
        let mut at: RECT = std::mem::zeroed();
        let mut info: MONITORINFO = std::mem::zeroed();
        info.cbSize = size_of::<MONITORINFO>() as u32;
        if GetWindowRect(front, &mut at) == 0 || GetMonitorInfoW(MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST), &mut info) == 0 { return None; }
        fills(rect(at), rect(info.rcMonitor), GetWindowLongW(front, GWL_STYLE) as u32).then(|| rect(info.rcMonitor))
    }
}

pub fn set_clipboard(owner: HWND, text: &str) -> bool {
    let text = wide(text);
    unsafe {
        if !(0..10).any(|n| { if n > 0 { std::thread::sleep(Duration::from_millis(20)); } OpenClipboard(owner) != 0 }) { return false; }
        let memory = GlobalAlloc(GMEM_MOVEABLE, text.len() * 2);
        let mut taken = false;
        if !memory.is_null() {
            let into = GlobalLock(memory).cast::<u16>();
            if !into.is_null() {
                std::ptr::copy_nonoverlapping(text.as_ptr(), into, text.len());
                GlobalUnlock(memory);
                taken = EmptyClipboard() != 0 && !SetClipboardData(CF_UNICODETEXT, memory).is_null();
            }
            if !taken { GlobalFree(memory); }
        }
        CloseClipboard();
        taken
    }
}

fn picture(hwnd: HWND, pixels: &[u8], (wide, high): (i32, i32), (from, width): (i32, i32), at: (i32, i32), solid: u8) -> Result<(), String> {
    if wide <= 0 || high <= 0 || width <= 0 || pixels.len() != wide as usize * high as usize * 4 { return Ok(()); }
    let failed = |what: &str| Err(format!("{what}: {}", std::io::Error::last_os_error()));
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let memory = CreateCompatibleDC(screen);
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: wide, biHeight: -high, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bits = std::ptr::null_mut();
        let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        let shown = if bitmap.is_null() || bits.is_null() { failed("no memory for her picture") } else {
            std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), pixels.len());
            let before = SelectObject(memory, bitmap);
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: solid, AlphaFormat: AC_SRC_ALPHA as u8 };
            let shown = if UpdateLayeredWindow(hwnd, std::ptr::null_mut(), &POINT { x: at.0, y: at.1 }, &SIZE { cx: width, cy: high }, memory, &POINT { x: from, y: 0 }, 0, &blend, ULW_ALPHA) == 0 { failed("her picture") } else { Ok(()) };
            SelectObject(memory, before);
            shown
        };
        if !bitmap.is_null() { DeleteObject(bitmap); }
        DeleteDC(memory);
        ReleaseDC(std::ptr::null_mut(), screen);
        shown
    }
}

pub(super) fn fitted((w, h): (i32, i32), dpi: u32, draw: impl FnOnce((i32, i32), u32) -> Card) -> Card {
    let whole = dpi.div_ceil(PLAIN).max(1);
    let mut card = draw((w * PLAIN as i32 / dpi as i32, h * PLAIN as i32 / dpi as i32), whole);
    let (to_w, to_h) = (scaled(card.w, dpi), scaled(card.h, dpi));
    card.pixels = petrunner::art::shrink(&card.pixels, ((card.w as u32 * whole) as usize, (card.h as u32 * whole) as usize), (to_w as usize, to_h as usize));
    (card.w, card.h) = (to_w, to_h);
    for row in &mut card.rows { (row.1, row.2) = (scaled(row.1, dpi), scaled(row.2, dpi)); }
    card
}

pub(super) fn art(figure: Figure, calm: bool) -> Result<Art, String> {
    if figure != Figure::Puppet { return Art::new(figure, calm); }
    let tried = || {
        let mut art = Art::new(figure, calm)?;
        let picture = art.draw((64, 64), 1, Duration::ZERO, true)?;
        if picture.chunks_exact(4).all(|p| p[3] == 0) { return Err("the graphics device draws nothing of her".into()); }
        Ok(art)
    };
    if std::env::var_os("WGPU_BACKEND").is_some() { return tried(); }
    unsafe { std::env::set_var("WGPU_BACKEND", "dx12") };
    tried().or_else(|_| {
        unsafe { std::env::set_var("WGPU_BACKEND", "vulkan") };
        tried()
    })
}

impl Win {
    pub(super) fn screens(&self) -> Vec<Mon> { self.sys.mons.clone() }
    fn dpi(&self) -> u32 {
        let feet = self.settings.place.or_else(|| self.sys.mons.iter().map(|m| m.at).min_by_key(|m| (m.x, m.y)).map(|m| (m.x + m.w - 1, m.y + m.h - 1)));
        let areas: Vec<Rect> = self.sys.mons.iter().map(|m| m.full).collect();
        let on = feet.and_then(|(x, y)| nearest((x, y.saturating_sub(1)), &areas));
        on.and_then(|(on, _)| self.sys.mons.iter().find(|m| m.full == on)).map_or(PLAIN, |m| m.scale)
    }
    pub(super) fn tall(&self) -> u32 { scaled(self.settings.size as i32, self.dpi()) as u32 }
    pub(super) fn finest(&self, _place: (i32, i32)) -> u32 { 1 }
    pub(super) fn sharpness(&self, _scale: u32) -> u32 { (self.dpi() + PLAIN / 2) / PLAIN }
    pub(super) fn covered(&self) -> bool {
        let Some(covered) = self.sys.covered else { return false };
        self.hers_monitor().is_some_and(|hers| self.sys.mons.iter().any(|m| m.at == hers && m.full == covered))
    }
    pub(super) fn sign_can_be_seen(&self) -> bool { !self.sys.mons.is_empty() && !self.covered() }
    pub(super) fn clipboard(&mut self, text: String) -> bool { set_clipboard(self.sys.wins[HER].hwnd, &text) }

    pub(super) fn present(&mut self, place: (i32, i32)) -> Result<(), String> {
        let (hers, unseen) = (self.hers(place), self.settings.hidden || self.covered());
        let mut shown = [false; 3];
        if !unseen {
            let (w, h) = (hers.w, hers.h);
            let (mut left, mut right) = (hers.x, hers.x + w);
            if self.settings.figure.half() && let Some(own) = self.hers_monitor() {
                for other in self.sys.mons.iter().map(|m| m.at).filter(|&m| m != own && m.y + m.h > hers.y + hers.h) {
                    if other.x >= own.x + own.w { right = right.min(other.x); } else if other.x + other.w <= own.x { left = left.max(other.x + other.w); }
                }
            }
            let solid = (self.settings.see_through * 255 / 100).min(255) as u8;
            picture(self.sys.wins[HER].hwnd, &self.picture, (w, h), (left - hers.x, right - left), (left, hers.y + self.dip()), solid)?;
            shown[HER] = !self.picture.is_empty();
            if let (Some((area, _)), Some((_, card))) = (self.card_area(), &self.card) {
                picture(self.sys.wins[CARD].hwnd, &card.pixels, (card.w, card.h), (0, card.w), (area.x, area.y), 255)?;
                shown[CARD] = true;
            }
            if let (Some((area, _)), Some((_, sign))) = (self.sign_area(), &self.sign) {
                picture(self.sys.wins[SIGN_AT].hwnd, &sign.pixels, (sign.w, sign.h), (0, sign.w), (area.x, area.y), 255)?;
                shown[SIGN_AT] = true;
            }
        }
        let new = (0..3).any(|i| shown[i] && !self.sys.wins[i].shown);
        for (window, shown) in self.sys.wins.iter_mut().zip(shown) {
            if shown != window.shown { unsafe { ShowWindow(window.hwnd, if shown { SW_SHOWNOACTIVATE } else { SW_HIDE }) }; }
            window.shown = shown;
        }
        if new { for window in self.sys.wins.iter().filter(|w| w.shown) { unsafe { SetWindowPos(window.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) }; } }
        if std::mem::take(&mut self.listen.ask) && shown[SIGN_AT] { self.sign_seen(); }
        Ok(())
    }

    fn poll(&mut self) {
        self.sys.polled = Some(Instant::now());
        let (mons, covered) = (monitors(), fullscreen());
        if mons != self.sys.mons {
            self.sys.mons = mons;
            (self.scale, self.card, self.sign, self.dirty) = (0, None, None, true);
        }
        if covered != self.sys.covered {
            self.sys.covered = covered;
            (self.scale, self.dirty, self.stirred) = (0, true, Instant::now());
        }
    }

    fn took_place(&mut self, event: Ev) {
        match event {
            Ev::Press(button, at) => self.button_down(button, at),
            Ev::Move(hwnd, at) => {
                let mut leave = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                unsafe { TrackMouseEvent(&mut leave) };
                self.moved(at);
            }
            Ev::Release => self.released(),
            Ev::Leave => self.left(),
            Ev::Lost => self.drop_her(),
            Ev::Changed => self.sys.polled = None,
            Ev::Looks => { self.asked = None; self.ask_desktop(); }
            Ev::End => self.quit = true,
        }
    }
}

pub fn run(settings: Settings, path: Option<PathBuf>, door: Door, linked: bool, wish: Option<String>, switched: bool) -> Result<(), String> {
    let failed = |what: &str| format!("{what}: {}", std::io::Error::last_os_error());
    let event = unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        CreateEventW(std::ptr::null(), 0, 0, std::ptr::null())
    } as usize;
    if event == 0 { return Err(failed("events")); }
    WAKE.store(event, SeqCst);
    let art = art(settings.figure, false)?;
    let class = wide(CLASS);
    let mut wins = [Surface { hwnd: std::ptr::null_mut(), shown: false }; 3];
    unsafe {
        let program = GetModuleHandleW(std::ptr::null());
        let kind = WNDCLASSW { lpfnWndProc: Some(told), hInstance: program, lpszClassName: class.as_ptr(), hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW), ..std::mem::zeroed() };
        if RegisterClassW(&kind) == 0 { return Err(failed("her window")); }
        for (window, title) in wins.iter_mut().zip(TITLES) {
            window.hwnd = CreateWindowExW(WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, class.as_ptr(), wide(title).as_ptr(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), program, std::ptr::null());
            if window.hwnd.is_null() { return Err(failed("her window")); }
        }
        SetConsoleCtrlHandler(Some(asked_to_go), 1);
    }
    let (looks, looked) = tx(event);
    let (told, tells) = tx(event);
    let (mics, mic_tells) = tx(event);
    let (heard, hears) = sync_channel(256);
    let into = heard.clone();
    let freebuff = freebuff::start(crate::config_folder().map(|folder| freebuff::marker(&folder)), move |said| { let sent = into.send(said).is_ok(); wake(event); sent });
    let files = voice::Files::find();
    let listen = listen::Listen::new(files.clone(), mics);
    let voice = Voice::start(files.clone(), voice::WAIT, voice::IDLE, settings.volume, move |heard| { let _ = told.send(heard); });
    let sys = Sys { wins, mons: monitors(), covered: fullscreen(), polled: Some(Instant::now()) };
    let mut win = Win::new(sys, settings, path, art, freebuff, voice, files, listen, looks, linked, wish);
    door.serve(move |said| { let sent = heard.send(said).is_ok(); wake(event); sent })?;
    win.begin(switched);
    let mut ran = Ok(());
    while !win.quit && ran.is_ok() {
        unsafe {
            let mut message: MSG = std::mem::zeroed();
            while PeekMessageW(&mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&message); }
        }
        for event in TOLD.take() { win.took_place(event); }
        for said in hears.try_iter() { win.door(said); }
        for answer in looked.try_iter() { win.look(answer); }
        for heard in tells.try_iter() { win.heard(heard); }
        for told in mic_tells.try_iter() { win.mic_told(told); }
        if ASKED_TO_GO.load(SeqCst) != 0 { win.quit = true; }
        if win.sys.polled.is_none_or(|at| at.elapsed() >= POLL) { win.poll(); }
        win.tick();
        ran = win.failed.take().map_or(Ok(()), Err);
        if win.quit || ran.is_err() { break; }
        let next = POLL.saturating_sub(win.sys.polled.map_or(POLL, |at| at.elapsed()));
        let wait = win.due().map_or(next, |due| due.min(next));
        unsafe { MsgWaitForMultipleObjectsEx(1, &(event as HANDLE), wait.as_micros().div_ceil(1000) as u32, QS_ALLINPUT, MWMO_INPUTAVAILABLE) };
    }
    win.farewell();
    ran
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::DataExchange::GetClipboardData;

    #[test]
    fn a_game_or_a_film_fills_its_monitor_a_large_window_does_not() {
        let monitor = Rect { x: 1920, y: 0, w: 1280, h: 720 };
        assert!(fills(monitor, monitor, WS_POPUP));
        assert!(fills(Rect { x: 1912, y: -8, w: 1296, h: 736 }, monitor, WS_POPUP | WS_THICKFRAME));
        assert!(!fills(Rect { x: 1912, y: -8, w: 1296, h: 736 }, monitor, WS_OVERLAPPEDWINDOW | WS_MAXIMIZE), "maximized, over a taskbar that hides");
        assert!(!fills(Rect { h: 680, ..monitor }, monitor, WS_POPUP), "the taskbar is left free");
    }

    #[test]
    fn a_card_at_one_and_a_half() {
        let mut letters = Letters::new();
        let row = |label: &str, action| Row { label: label.into(), chosen: None, action: Some(action) };
        let rows = [row("Hide", Action::Hide), row("Quit", Action::Quit)];
        let plain = letters.menu(&rows, None, (1000, 1000), 1, false);
        let card = fitted((1500, 1500), 144, |max, scale| {
            assert_eq!((max, scale), ((1000, 1000), 2));
            letters.menu(&rows, None, max, scale, false)
        });
        assert_eq!((card.w, card.h), (scaled(plain.w, 144), scaled(plain.h, 144)));
        assert_eq!(card.pixels.len(), (card.w * card.h * 4) as usize);
        assert_eq!((card.rows[1].1, card.rows[1].2), (scaled(plain.rows[1].1, 144), scaled(plain.rows[1].2, 144)));
        assert!(card.pixels.chunks_exact(4).all(|p| p[0] <= p[3] && p[1] <= p[3] && p[2] <= p[3]), "premultiplied");
    }

    #[test]
    fn what_is_copied_is_on_the_clipboard() {
        let text = "Grüße, 鲸鱼";
        unsafe {
            let owner = CreateWindowExW(0, wide("STATIC").as_ptr(), std::ptr::null(), WS_POPUP, 0, 0, 0, 0, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            assert!(set_clipboard(owner, text));
            assert!(OpenClipboard(owner) != 0);
            let memory = GetClipboardData(CF_UNICODETEXT);
            let there = GlobalLock(memory).cast::<u16>();
            let length = (0..).take_while(|&i| *there.add(i) != 0).count();
            assert_eq!(String::from_utf16_lossy(std::slice::from_raw_parts(there, length)), text);
            GlobalUnlock(memory);
            CloseClipboard();
            DestroyWindow(owner);
        }
    }
}
