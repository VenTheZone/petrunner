#![cfg(windows)]

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::os::windows::process::CommandExt;
use std::path::PathBuf;
use std::process::{Child, Command, Stdio};
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::mpsc;
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, FILETIME, HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, GetClipboardData, OpenClipboard};
use windows_sys::Win32::System::Memory::{GlobalLock, GlobalUnlock};
use windows_sys::Win32::System::Console::{AllocConsole, CTRL_BREAK_EVENT, GenerateConsoleCtrlEvent};
use windows_sys::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use windows_sys::Win32::System::Threading::{CREATE_NEW_PROCESS_GROUP, GetProcessTimes, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use windows_sys::core::BOOL;

static BELOW: AtomicUsize = AtomicUsize::new(0);
static COLOUR: AtomicUsize = AtomicUsize::new(0);
const GROUND: u32 = 0x0080_9060;

fn wide(text: &str) -> Vec<u16> { text.encode_utf16().chain([0]).collect() }

unsafe extern "system" fn below(hwnd: HWND, message: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        match message {
            WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONDOWN => { BELOW.fetch_add(1, SeqCst); 0 }
            WM_ERASEBKGND => {
                let mut all: RECT = std::mem::zeroed();
                GetClientRect(hwnd, &mut all);
                let brush = CreateSolidBrush(COLOUR.load(SeqCst) as u32);
                FillRect(wparam as HDC, &all, brush);
                DeleteObject(brush);
                1
            }
            _ => DefWindowProcW(hwnd, message, wparam, lparam),
        }
    }
}

fn window(class: &'static str, style: u32, at: RECT) -> HWND {
    let (told, made) = mpsc::channel::<usize>();
    std::thread::spawn(move || {
        unsafe {
            let name = wide(class);
            let program = GetModuleHandleW(std::ptr::null());
            let kind = WNDCLASSW { lpfnWndProc: Some(below), hInstance: program, lpszClassName: name.as_ptr(), hCursor: LoadCursorW(std::ptr::null_mut(), IDC_ARROW), ..std::mem::zeroed() };
            RegisterClassW(&kind);
            let hwnd = CreateWindowExW(0, name.as_ptr(), name.as_ptr(), style | WS_VISIBLE, at.left, at.top, at.right - at.left, at.bottom - at.top, std::ptr::null_mut(), std::ptr::null_mut(), program, std::ptr::null());
            told.send(hwnd as usize).unwrap();
            let mut message: MSG = std::mem::zeroed();
            while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 { DispatchMessageW(&message); }
        }
    });
    let hwnd = made.recv().unwrap() as HWND;
    assert!(!hwnd.is_null(), "a window of the test");
    hwnd
}

fn metric(which: SYSTEM_METRICS_INDEX) -> i32 {
    unsafe { GetSystemMetrics(which) }
}
fn work() -> RECT {
    let mut at = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    assert!(unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut at).cast(), 0) } != 0);
    at
}

struct Shot { w: i32, h: i32, pixels: Vec<u8> }
impl Shot {
    fn take() -> Shot {
        let (w, h) = (metric(SM_CXSCREEN), metric(SM_CYSCREEN));
        unsafe {
            let screen = GetDC(std::ptr::null_mut());
            let memory = CreateCompatibleDC(screen);
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let mut bits = std::ptr::null_mut();
            let bitmap = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
            assert!(!bitmap.is_null());
            let before = SelectObject(memory, bitmap);
            assert!(BitBlt(memory, 0, 0, w, h, screen, 0, 0, SRCCOPY | CAPTUREBLT) != 0, "the screen cannot be read");
            GdiFlush();
            let mut pixels = std::slice::from_raw_parts(bits.cast::<u8>(), (w * h * 4) as usize).to_vec();
            pixels.chunks_exact_mut(4).for_each(|p| p[3] = 255);
            SelectObject(memory, before);
            DeleteObject(bitmap);
            DeleteDC(memory);
            ReleaseDC(std::ptr::null_mut(), screen);
            Shot { w, h, pixels }
        }
    }
    fn at(&self, x: i32, y: i32) -> &[u8] { &self.pixels[((y * self.w + x) * 4) as usize..][..3] }
    fn differs(&self, other: &Shot, x: i32, y: i32) -> bool { x >= 0 && y >= 0 && x < self.w && y < self.h && self.at(x, y).iter().zip(other.at(x, y)).any(|(a, b)| a.abs_diff(*b) > 24) }
    fn keep(&self, name: &str) {
        let Some(out) = std::env::var_os("PETRUNNER_OUT") else { return };
        let mut file = b"BM".to_vec();
        for n in [54 + self.pixels.len() as u32, 0, 54, 40, self.w as u32, (-self.h) as u32, 1 | 32 << 16, 0, 0, 0, 0, 0, 0] { file.extend_from_slice(&n.to_le_bytes()); }
        file.extend_from_slice(&self.pixels);
        fs::write(PathBuf::from(out).join(format!("{name}.bmp")), file).unwrap();
    }
}

#[track_caller]
fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let begin = Instant::now();
    loop {
        if let Some(found) = look() { return found; }
        assert!(begin.elapsed() < Duration::from_secs(40), "waited for {what}");
        sleep(Duration::from_millis(50));
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
struct Seen { hwnd: usize, shown: bool, x: i32, y: i32, w: i32, h: i32, style: u32 }

struct Desk { folder: PathBuf, exe: PathBuf, her: Option<Child>, ground: HWND }
impl Drop for Desk {
    fn drop(&mut self) {
        if let Some(mut her) = self.her.take() { let _ = her.kill(); let _ = her.wait(); }
        if std::thread::panicking() {
            Shot::take().keep("failed");
            eprintln!("--- her: {}", fs::read_to_string(self.folder.join("her.log")).unwrap_or_default());
        }
        let _ = fs::remove_dir_all(&self.folder);
    }
}
impl Desk {
    fn command(&self, words: &str) -> Command {
        let mut c = Command::new(&self.exe);
        c.args(words.split_whitespace()).env_clear().env("LOCALAPPDATA", &self.folder).env("APPDATA", self.folder.join("config")).env("USERPROFILE", &self.folder).env("TEMP", &self.folder).env("TMP", &self.folder)
            .envs(std::env::vars_os().filter(|v| v.0.to_str().is_some_and(|n| n.eq_ignore_ascii_case("SystemRoot") || n.starts_with("VK_") || n.starts_with("WGPU_"))));
        c
    }
    fn start(&mut self, words: &str, flags: u32) {
        let log = || Stdio::from(fs::OpenOptions::new().create(true).append(true).open(self.folder.join("her.log")).unwrap());
        self.her = Some(self.command(words).stdin(Stdio::null()).stdout(log()).stderr(log()).creation_flags(flags).spawn().unwrap());
    }
    #[track_caller]
    fn say(&self, words: &str) {
        let out = self.command(words).output().unwrap();
        assert!(out.status.success(), "{words}: {}", String::from_utf8_lossy(&out.stderr));
    }
    #[track_caller]
    fn ended(&mut self) {
        let her = self.her.as_mut().unwrap();
        let end = until("her to end", || her.try_wait().unwrap());
        assert!(end.success(), "{end}");
        self.her = None;
        assert!(!self.folder.join(r"petrunner\door\door").exists(), "she left no door behind");
    }
    fn place(&self) -> serde_json::Value { serde_json::from_slice::<serde_json::Value>(&fs::read(self.folder.join(r"config\petrunner\settings.json")).unwrap_or_default()).unwrap_or_default()["place"].clone() }
    fn window(&self, title: &str) -> Option<Seen> {
        struct Find { process: u32, title: String, found: Option<Seen> }
        unsafe extern "system" fn one(hwnd: HWND, find: LPARAM) -> BOOL {
            unsafe {
                let find = &mut *(find as *mut Find);
                let (mut process, mut name) = (0, [0u16; 64]);
                GetWindowThreadProcessId(hwnd, &mut process);
                let length = GetWindowTextW(hwnd, name.as_mut_ptr(), name.len() as i32).max(0) as usize;
                if process != find.process || String::from_utf16_lossy(&name[..length]) != find.title { return 1; }
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(hwnd, &mut r);
                find.found = Some(Seen { hwnd: hwnd as usize, shown: IsWindowVisible(hwnd) != 0, x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top, style: GetWindowLongW(hwnd, GWL_EXSTYLE) as u32 });
                0
            }
        }
        let mut find = Find { process: self.her.as_ref()?.id(), title: title.into(), found: None };
        unsafe { EnumWindows(Some(one), (&raw mut find) as LPARAM) };
        find.found
    }
    #[track_caller]
    fn shown(&self, title: &str) -> Seen {
        let mut before = None;
        until(&format!("{title} to be shown"), || {
            let now = self.window(title).filter(|w| w.shown && w.w > 1);
            let same = now.is_some() && now == before;
            before = now;
            sleep(Duration::from_millis(300));
            now.filter(|_| same)
        })
    }
    #[track_caller]
    fn gone(&self, title: &str) { until(&format!("{title} to go"), || self.window(title).is_none_or(|w| !w.shown).then_some(())); }
    fn picture(&self) -> Shot { sleep(Duration::from_millis(1500)); Shot::take() }
    fn ground(&self, colour: u32) {
        COLOUR.store(colour as usize, SeqCst);
        unsafe { RedrawWindow(self.ground, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_UPDATENOW) };
    }
    fn point(&self, (x, y): (i32, i32)) {
        unsafe { SetCursorPos(x, y) };
        mouse(MOUSEEVENTF_MOVE);
        sleep(Duration::from_millis(120));
    }
    fn click(&self, at: (i32, i32), right: bool) -> usize {
        self.point(at);
        sleep(Duration::from_millis(300));
        let before = BELOW.load(SeqCst);
        mouse(if right { MOUSEEVENTF_RIGHTDOWN } else { MOUSEEVENTF_LEFTDOWN });
        sleep(Duration::from_millis(80));
        mouse(if right { MOUSEEVENTF_RIGHTUP } else { MOUSEEVENTF_LEFTUP });
        sleep(Duration::from_millis(600));
        BELOW.load(SeqCst) - before
    }
    fn drag(&self, from: (i32, i32), to: (i32, i32)) {
        self.point(from);
        sleep(Duration::from_millis(300));
        mouse(MOUSEEVENTF_LEFTDOWN);
        sleep(Duration::from_millis(100));
        for n in 1..=20 { self.point((from.0 + (to.0 - from.0) * n / 20, from.1 + (to.1 - from.1) * n / 20)); }
        mouse(MOUSEEVENTF_LEFTUP);
        sleep(Duration::from_millis(600));
    }
    fn busy(&self) -> Duration {
        unsafe {
            let process = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, self.her.as_ref().unwrap().id());
            let mut t: [FILETIME; 4] = std::mem::zeroed();
            let [a, b, c, d] = &mut t;
            assert!(GetProcessTimes(process, a, b, c, d) != 0);
            CloseHandle(process);
            let ticks = |f: FILETIME| (f.dwHighDateTime as u64) << 32 | f.dwLowDateTime as u64;
            Duration::from_nanos((ticks(t[2]) + ticks(t[3])) * 100)
        }
    }
    #[track_caller]
    fn idle(&self, what: &str) {
        let before = self.busy();
        sleep(Duration::from_secs(4));
        let used = self.busy() - before;
        assert!(used < Duration::from_millis(250), "{what}: {used:?} in 4 s");
    }
}
fn mouse(flags: MOUSE_EVENT_FLAGS) {
    let input = INPUT { r#type: INPUT_MOUSE, Anonymous: INPUT_0 { mi: MOUSEINPUT { dx: 0, dy: 0, mouseData: 0, dwFlags: flags, time: 0, dwExtraInfo: 0 } } };
    assert_eq!(unsafe { SendInput(1, &input, size_of::<INPUT>() as i32) }, 1);
}
fn front() -> HWND {
    unsafe { GetForegroundWindow() }
}

fn wine() -> bool {
    unsafe { GetProcAddress(GetModuleHandleW(wide("ntdll.dll").as_ptr()), c"wine_get_version".as_ptr().cast()).is_some() }
}

#[track_caller]
fn on_and_beside(shot: &Shot, without: &Shot, w: Seen) -> ((i32, i32), (i32, i32)) {
    let all = |x: i32, y: i32, hers: bool| (-9..=9).step_by(3).all(|dy| (-9..=9).step_by(3).all(|dx| x + dx >= 0 && y + dy >= 0 && x + dx < shot.w && y + dy < shot.h && shot.differs(without, x + dx, y + dy) == hers));
    let find = |hers: bool| {
        let mut places: Vec<(i32, i32)> = (w.y..w.y + w.h).step_by(5).flat_map(|y| (w.x..w.x + w.w).step_by(5).map(move |x| (x, y))).collect();
        places.sort_by_key(|p| (p.0 - w.x - w.w / 2).pow(2) + (p.1 - w.y - w.h / 2).pow(2));
        places.into_iter().find(|&(x, y)| all(x, y, hers)).unwrap_or_else(|| panic!("no place {} her in {w:?}", if hers { "on" } else { "beside" }))
    };
    (find(true), find(false))
}
fn hers(shot: &Shot, without: &Shot, w: Seen) -> usize {
    (w.y..w.y + w.h).flat_map(|y| (w.x..w.x + w.w).map(move |x| (x, y))).filter(|&(x, y)| shot.differs(without, x, y)).count()
}

fn clipboard() -> String {
    unsafe {
        until("the clipboard", || (OpenClipboard(std::ptr::null_mut()) != 0).then_some(()));
        let memory = GetClipboardData(13 );
        let mut text = String::new();
        if !memory.is_null() {
            let from = GlobalLock(memory).cast::<u16>();
            let length = (0..).take_while(|&i| *from.add(i) != 0).count();
            text = String::from_utf16_lossy(std::slice::from_raw_parts(from, length));
            GlobalUnlock(memory);
        }
        CloseClipboard();
        text
    }
}

fn voice_and_microphone(desk: &mut Desk, stand_in: &str, empty: &Shot) {
    let program = desk.folder.join("program");
    fs::create_dir_all(&program).unwrap();
    fs::copy(env!("CARGO_BIN_EXE_petrunner"), program.join("petrunner.exe")).unwrap();
    fs::copy(stand_in, program.join("nr-voice.exe")).unwrap();
    for model in ["sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8", "sherpa-onnx-supertonic-3-tts-int8-2026-05-11"] { fs::create_dir_all(desk.folder.join("netrunner").join("speech").join(model)).unwrap(); }
    desk.exe = program.join("petrunner.exe");
    let asked = || fs::read_to_string(program.join("asked")).unwrap_or_default();

    desk.start("figure puppet size 360 voice on voice light listen on", 0);
    desk.shown("Petrunner");
    let mut link = desk.command("link pretend").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let (told, lines) = mpsc::channel();
    let out = BufReader::new(link.stdout.take().unwrap());
    std::thread::spawn(move || out.lines().map_while(Result::ok).for_each(|line| drop(told.send(line))));
    let mut say = link.stdin.take().unwrap();
    for line in [r#"{"t":"open","s":"b1","name":"my-project"}"#, r#"{"t":"typed","s":"b1"}"#] { writeln!(say, "{line}").unwrap(); }
    desk.shown("Petrunner sign");
    assert!(!asked().contains("hear"), "nothing is heard before you talk");
    for line in [r#"{"t":"state","s":"b1","e":"run"}"#, r#"{"t":"text","s":"b1","text":"The words are ready."}"#, r#"{"t":"state","s":"b1","e":"done"}"#] { writeln!(say, "{line}").unwrap(); }
    until("the line to be said", || asked().contains("say The words are ready.").then_some(()));

    desk.say("talk");
    desk.picture().keep("listening");
    desk.say("talk end");
    let prompt = until("the words at the harness", || lines.try_recv().ok().filter(|line| line.starts_with(r#"{"t":"prompt""#)));
    assert!(prompt.contains("words of the stand-in") && prompt.contains("speech-to-text"), "{prompt}");
    let id = serde_json::from_str::<serde_json::Value>(&prompt).unwrap()["id"].as_u64().unwrap();
    writeln!(say, r#"{{"t":"took","id":{id},"how":"sent"}}"#).unwrap();

    unsafe { if OpenClipboard(std::ptr::null_mut()) != 0 { EmptyClipboard(); CloseClipboard(); } }
    desk.gone("Petrunner card");
    desk.say("talk");
    let card = desk.shown("Petrunner card");
    let with = desk.picture();
    with.keep("kept");
    assert!(hers(&with, empty, card) > (card.w * card.h / 2) as usize, "{card:?}");
    assert_eq!(clipboard(), "", "not before Copy");
    let dots = |n: i32| n * card.w.min(400) / 400;
    desk.click((card.x + card.w - 16 - dots(20).max(12), card.y + card.h - 16 - 15), false);
    until("the words on the clipboard", || (clipboard() == "words of the stand-in").then_some(()));

    desk.say("listen off");
    desk.gone("Petrunner sign");
    desk.say("quit");
    desk.ended();
    drop(say);
    let _ = link.wait();
    assert!(!desk.command("talk").output().unwrap().stdout.is_empty(), "a talk key starts nobody");
}

fn settings_window(desk: &mut Desk) {
    let beside = desk.exe.with_file_name("petrunner-window.exe");
    let built = PathBuf::from(env!("CARGO_BIN_EXE_petrunner")).with_file_name("petrunner-window.exe");
    if !built.is_file() { return eprintln!("NOT TRIED: the settings window, petrunner-window.exe is not built"); }
    if built != beside { fs::copy(&built, &beside).unwrap(); }
    desk.start("figure puppet", 0);
    desk.shown("Petrunner");
    desk.say("settings");
    if wine() {
        desk.say("quit");
        desk.ended();
        return eprintln!("NOT TRIED under wine: the settings window");
    }
    let find = || {
        let hwnd = unsafe { FindWindowW(std::ptr::null(), wide("Petrunner settings").as_ptr()) };
        (unsafe { IsWindowVisible(hwnd) } != 0).then_some(hwnd)
    };
    let window = until("the settings window", find);
    sleep(Duration::from_secs(5));
    desk.picture().keep("settings");
    let mut second = Command::new(&beside).env_clear().envs(desk.command("").get_envs().filter_map(|(k, v)| v.map(|v| (k, v)))).spawn().unwrap();
    until("the second to end", || second.try_wait().unwrap()).success().then_some(()).expect("the second ends well");
    assert_eq!(find(), Some(window), "the one window is still there");
    unsafe { PostMessageW(window, WM_CLOSE, 0, 0) };
    until("the settings window to close", || find().is_none().then_some(()));
    desk.say("quit");
    desk.ended();
}

#[test]
#[ignore = "takes the pointer of the desktop it runs on"]
fn on_a_desktop() {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };
    let folder = std::env::temp_dir().join(format!("pr-screen-{}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    fs::create_dir_all(folder.join(r"config\petrunner")).unwrap();
    fs::write(folder.join(r"config\petrunner\setup"), "skipped").unwrap();
    let area = work();
    COLOUR.store(GROUND as usize, SeqCst);
    let ground = window("PetrunnerBelow", WS_OVERLAPPEDWINDOW, RECT { bottom: area.bottom - 1, ..area });
    unsafe { SetForegroundWindow(ground) };
    let mut desk = Desk { folder, exe: env!("CARGO_BIN_EXE_petrunner").into(), her: None, ground };

    let about = desk.command("about").output().unwrap();
    assert!(about.status.success() && String::from_utf8_lossy(&about.stdout).contains("Petrunner"), "{about:?}");

    desk.point((area.left + 40, area.top + 40));
    sleep(Duration::from_secs(1));
    let empty = Shot::take();
    empty.keep("empty");
    assert_eq!(BELOW.load(SeqCst), 0);
    assert_eq!(desk.click((area.left + 40, area.top + 40), false), 1, "the window below hears a click: without this nothing here is tried");

    desk.start("size 360", 0);
    let first = desk.shown("Petrunner");
    let shot = desk.picture();
    shot.keep("puppet");
    for (colour, name) in [(0x00FF_FFFF, "puppet-white"), (0, "puppet-black")] {
        desk.ground(colour);
        desk.picture().keep(name);
    }
    desk.ground(GROUND);
    assert!(hers(&shot, &empty, first) > (first.w * first.h / 8) as usize, "she is there and not empty: {first:?}");
    assert_eq!(first.y + first.h, area.bottom, "she stands on the lower edge of the work area");
    let wanted = WS_EX_LAYERED | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
    assert_eq!(first.style & (wanted | WS_EX_APPWINDOW), wanted, "over the others, in no taskbar, never with the keyboard: {:x}", first.style);
    assert_eq!(front(), desk.ground, "she takes no focus at her start");
    let (on, beside) = on_and_beside(&shot, &empty, first);
    if wine() { eprintln!("NOT TRIED under wine: that a click beside her reaches the window below"); }
    else { assert_eq!(desk.click(beside, false), 1, "a click beside her reaches the window below, at {beside:?} in {first:?}"); }
    assert_eq!(desk.click(on, false), 0, "a click on her does not, at {on:?} in {first:?}");
    assert_eq!(front(), desk.ground, "nor does she take the focus when clicked");

    let to = (on.0 - 250, on.1 - 150);
    desk.drag(on, to);
    let moved = desk.shown("Petrunner");
    assert!((moved.x - (first.x - 250)).abs() <= 3 && moved.y == first.y, "{first:?} {moved:?}");
    let kept = desk.place();
    assert_eq!(kept[1].as_i64(), Some(area.bottom as i64), "{kept}");
    desk.say("quit");
    desk.ended();
    desk.start("", 0);
    let again = desk.shown("Petrunner");
    assert_eq!((again.x, again.y, again.w, again.h), (moved.x, moved.y, moved.w, moved.h), "the remembered place");
    let shot = desk.picture();
    let (on, _) = on_and_beside(&shot, &empty, again);

    assert_eq!(desk.click(on, true), 0);
    let menu = desk.shown("Petrunner card");
    desk.picture().keep("menu");
    assert!(menu.x >= again.x + again.w || menu.x + menu.w <= again.x, "beside her: {menu:?} {again:?}");
    assert_eq!(menu.style & wanted, wanted);
    desk.click(on, true);
    desk.gone("Petrunner card");
    assert_eq!(front(), desk.ground);

    let mut link = desk.command("link pretend").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut heard = BufReader::new(link.stdout.take().unwrap());
    let mut line = String::new();
    heard.read_line(&mut line).unwrap();
    assert!(line.starts_with(r#"{"t":"want""#), "{line}");
    let mut say = link.stdin.take().unwrap();
    for line in [r#"{"t":"open","s":"a1","name":"my-project"}"#, r#"{"t":"typed","s":"a1"}"#, r#"{"t":"state","s":"a1","e":"run"}"#, r#"{"t":"state","s":"a1","e":"done"}"#] { writeln!(say, "{line}").unwrap(); }
    let bubble = desk.shown("Petrunner card");
    let with = desk.picture();
    with.keep("bubble");
    assert!(hers(&with, &empty, bubble) > (bubble.w * bubble.h / 2) as usize, "{bubble:?}");
    assert!(bubble.y + bubble.h <= again.y || bubble.x >= again.x + again.w || bubble.x + bubble.w <= again.x, "off her: {bubble:?} {again:?}");
    assert_eq!(desk.click((bubble.x + bubble.w / 2, bubble.y + bubble.h / 2), false), 0);
    desk.gone("Petrunner card");
    drop(say);
    let _ = link.wait();

    desk.say("see-through 25");
    let faint = desk.picture();
    faint.keep("see-through");
    assert_eq!(desk.click(on, false), 0, "a click on her faint self does not reach the window below");
    desk.say("see-through 100");

    desk.say("figure chibi size 300");
    let small = desk.shown("Petrunner");
    let shot = desk.picture();
    let (on, beside) = on_and_beside(&shot, &empty, small);
    if !wine() { assert_eq!(desk.click(beside, false), 1); }
    assert_eq!(desk.click(on, false), 0);
    desk.drag(on, ((area.left + area.right) / 2, (area.top + area.bottom) / 2));
    let high = desk.shown("Petrunner");
    assert!(high.y + high.h < area.bottom - 40, "{high:?}");
    for (colour, name) in [(0x00FF_FFFF, "chibi-white"), (0, "chibi-black"), (GROUND, "chibi")] {
        desk.ground(colour);
        desk.picture().keep(name);
    }

    desk.say("hide");
    desk.gone("Petrunner");
    desk.idle("hidden");
    desk.say("show");
    assert_eq!(desk.shown("Petrunner"), high);
    sleep(Duration::from_secs(32));
    desk.idle("standing still");

    let screen = RECT { left: 0, top: 0, right: metric(SM_CXSCREEN), bottom: metric(SM_CYSCREEN) };
    let film = window("PetrunnerFilm", WS_POPUP, screen);
    unsafe { SetForegroundWindow(film) };
    desk.click((area.left + 40, area.top + 40), false);
    desk.gone("Petrunner");
    unsafe { PostMessageW(film, WM_CLOSE, 0, 0) };
    until("the film to close", || (unsafe { IsWindow(film) } == 0).then_some(()));
    unsafe { SetForegroundWindow(desk.ground) };
    desk.click((area.left + 40, area.top + 40), false);
    desk.shown("Petrunner");

    let shot = desk.picture();
    let (on, _) = on_and_beside(&shot, &empty, high);
    desk.click(on, true);
    let menu = desk.shown("Petrunner card");
    let row = (menu.h - 32 * menu.h / 212) / 6;
    desk.click((menu.x + menu.w / 2, menu.y + 16 * menu.h / 212 + 3 * row + row / 2), false);
    desk.gone("Petrunner");
    desk.say("quit");
    desk.ended();

    match option_env!("CARGO_BIN_EXE_stand-in-voice") {
        Some(stand_in) => voice_and_microphone(&mut desk, stand_in, &empty),
        None => eprintln!("NOT TRIED: her voice and her microphone, this needs --features stand-in-mic"),
    }
    settings_window(&mut desk);
    desk.exe = env!("CARGO_BIN_EXE_petrunner").into();

    desk.start("", 0);
    let w = desk.shown("Petrunner");
    unsafe {
        assert_eq!(SendMessageW(w.hwnd as HWND, WM_QUERYENDSESSION, 0, 0), 1);
        SendMessageW(w.hwnd as HWND, WM_ENDSESSION, 1, 0);
    }
    desk.ended();

    unsafe { AllocConsole() };
    desk.start("", CREATE_NEW_PROCESS_GROUP);
    desk.shown("Petrunner");
    let sent = unsafe { GenerateConsoleCtrlEvent(CTRL_BREAK_EVENT, desk.her.as_ref().unwrap().id()) };
    if sent == 0 && wine() { return eprintln!("NOT TRIED under wine: that Ctrl+Break ends her ({})", std::io::Error::last_os_error()); }
    assert!(sent != 0, "{}", std::io::Error::last_os_error());
    desk.ended();
}
