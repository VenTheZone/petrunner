#![cfg(target_os = "linux")]
mod a11y;

use std::fs;
use std::io::{BufRead, BufReader, Read, Write};
use std::os::unix::{fs::MetadataExt, fs::PermissionsExt, net::UnixStream};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::thread::sleep;
use std::time::{Duration, Instant};
use wayland_client::{Connection, Dispatch, EventQueue, QueueHandle, delegate_noop, globals::{GlobalListContents, registry_queue_init}, protocol::{wl_pointer::ButtonState, wl_registry}};
use wayland_protocols_wlr::virtual_pointer::v1::client::{zwlr_virtual_pointer_manager_v1::ZwlrVirtualPointerManagerV1, zwlr_virtual_pointer_v1::ZwlrVirtualPointerV1};

const ALL: (u32, u32) = (2304, 768);
const FIRST: i32 = 1280;

struct Pointer;
impl Dispatch<wl_registry::WlRegistry, GlobalListContents> for Pointer {
    fn event(_: &mut Self, _: &wl_registry::WlRegistry, _: wl_registry::Event, _: &GlobalListContents, _: &Connection, _: &QueueHandle<Self>) {}
}
delegate_noop!(Pointer: ignore ZwlrVirtualPointerManagerV1);
delegate_noop!(Pointer: ignore ZwlrVirtualPointerV1);

struct Shot { width: usize, rgb: Vec<u8> }
impl Shot {
    fn differs(&self, other: &Shot, x: i32, y: i32) -> bool {
        let at = (y as usize * self.width + x as usize) * 3;
        self.rgb[at..at + 3].iter().zip(&other.rgb[at..at + 3]).any(|(a, b)| a.abs_diff(*b) > 6)
    }
    fn hers(&self, without: &Shot) -> Vec<(i32, i32)> {
        (0..ALL.1 as i32).flat_map(|y| (0..ALL.0 as i32).map(move |x| (x, y))).filter(|&(x, y)| self.differs(without, x, y)).collect()
    }
}

struct Desk { folder: PathBuf, socket: PathBuf, program: PathBuf, sound: Option<Child>, sway: Child, below: Vec<Child>, her: Option<Child>, pointer: Option<(EventQueue<Pointer>, ZwlrVirtualPointerV1, Connection)>, time: u32 }
impl Drop for Desk {
    fn drop(&mut self) {
        self.stop();
        for pid in self.all_of_her() { kill(pid); }
        if let Some(sound) = &mut self.sound { let _ = sound.kill(); let _ = sound.wait(); }
        for child in &mut self.below { let _ = child.kill(); let _ = child.wait(); }
        let _ = self.swaymsg(&["exit"]);
        let begin = Instant::now();
        while matches!(self.sway.try_wait(), Ok(None)) && begin.elapsed() < Duration::from_secs(5) { sleep(Duration::from_millis(50)); }
        let _ = self.sway.kill();
        let _ = self.sway.wait();
        if std::thread::panicking() {
            for name in ["her.log", "below1.log", "below2.log", "sway.log"] {
                let all = fs::read_to_string(self.folder.join(name)).unwrap_or_default();
                eprintln!("--- {name}\n{}", &all[all.floor_char_boundary(all.len().saturating_sub(1500))..]);
            }
        }
        let _ = fs::remove_dir_all(&self.folder);
    }
}

fn shut_in(folder: &Path, program: &str) -> Command {
    let mut c = Command::new(program);
    let mut path = folder.join("bin").into_os_string();
    path.push(":");
    path.push(std::env::var_os("PATH").unwrap());
    c.env_clear().env("PATH", path).env("HOME", folder.join("home")).env("XDG_RUNTIME_DIR", folder.join("rt")).env("XDG_CONFIG_HOME", folder.join("config")).env("ALSA_CONFIG_PATH", folder.join("asound.conf")).env("PULSE_SERVER", format!("unix:{}", folder.join("pulse.sock").display()));
    c
}
fn log(folder: &Path, name: &str) -> Stdio { fs::OpenOptions::new().create(true).append(true).open(folder.join(name)).unwrap().into() }

#[track_caller]
fn until<T>(what: &str, mut look: impl FnMut() -> Option<T>) -> T {
    let begin = Instant::now();
    loop {
        if let Some(found) = look() { return found; }
        assert!(begin.elapsed() < Duration::from_secs(20), "waited for {what}");
        sleep(Duration::from_millis(50));
    }
}

impl Desk {
    fn open(name: &str, fine: bool) -> Desk {
        let folder = std::env::temp_dir().join(format!("pr-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        for sub in ["home", "rt", "config"] { fs::create_dir_all(folder.join(sub)).unwrap(); }
        fs::set_permissions(folder.join("rt"), fs::Permissions::from_mode(0o700)).unwrap();
        fs::create_dir_all(folder.join("config/petrunner")).unwrap();
        fs::write(folder.join("config/petrunner/setup"), "skipped").unwrap();
        let second = if fine { "2048x1536 position 1280 0 scale 2" } else { "1024x768 position 1280 0" };
        fs::write(folder.join("sway.conf"), format!("output HEADLESS-1 resolution 1280x720 position 0 0\noutput HEADLESS-2 resolution {second}\ndefault_border none\nfocus_follows_mouse no\n")).unwrap();
        let sway = shut_in(&folder, "sway").arg("-c").arg(folder.join("sway.conf"))
            .envs([("WLR_BACKENDS", "headless"), ("WLR_HEADLESS_OUTPUTS", "2"), ("WLR_LIBINPUT_NO_DEVICES", "1"), ("WLR_RENDERER", "pixman")]).env("SWAYSOCK", folder.join("rt/sway.sock"))
            .env("DBUS_SESSION_BUS_ADDRESS", "disabled:")
            .stdout(log(&folder, "sway.log")).stderr(log(&folder, "sway.log")).spawn().expect("sway in PATH");
        let rt = folder.join("rt");
        let mut desk = Desk { socket: PathBuf::new(), program: env!("CARGO_BIN_EXE_petrunner").into(), sound: None, folder, sway, below: vec![], her: None, pointer: None, time: 0 };
        desk.socket = until("the desktop", || fs::read_dir(&rt).unwrap().map(|f| f.unwrap().path()).find(|p| {
            let n = p.file_name().unwrap().to_string_lossy().into_owned();
            n.starts_with("wayland-") && !n.ends_with(".lock") && UnixStream::connect(p).is_ok() && rt.join("sway.sock").exists()
        }));
        let connection = Connection::from_socket(UnixStream::connect(&desk.socket).unwrap()).unwrap();
        let (globals, queue) = registry_queue_init::<Pointer>(&connection).unwrap();
        let manager: ZwlrVirtualPointerManagerV1 = globals.bind(&queue.handle(), 1..=2, ()).unwrap();
        let pointer = manager.create_virtual_pointer(None, &queue.handle(), ());
        desk.pointer = Some((queue, pointer, connection));
        for n in 1..=2 {
            desk.swaymsg(&["focus", "output", &format!("HEADLESS-{n}")]);
            let child = desk.command("stdbuf").args(["-oL", "wev", "-f", "wl_pointer:button"]).stdout(log(&desk.folder, &format!("below{n}.log"))).stderr(Stdio::null()).spawn().expect("wev in PATH");
            desk.below.push(child);
            until("the window below", || (desk.swaymsg(&["-t", "get_tree"]).matches("\"app_id\": \"wev\"").count() == n).then_some(()));
        }
        sleep(Duration::from_millis(700));
        desk
    }
    fn command(&self, program: &str) -> Command {
        let mut c = shut_in(&self.folder, program);
        c.env("WAYLAND_DISPLAY", &self.socket);
        c
    }
    fn swaymsg(&self, words: &[&str]) -> String {
        let out = self.command("swaymsg").env("SWAYSOCK", self.folder.join("rt/sway.sock")).args(words).output().expect("swaymsg in PATH");
        String::from_utf8_lossy(&out.stdout).into_owned()
    }
    fn settings(&self) -> PathBuf { self.folder.join("config/petrunner/settings.json") }
    fn kept(&self) -> serde_json::Value { serde_json::from_slice(&fs::read(self.settings()).unwrap()).unwrap() }
    fn start(&mut self, words: &[&str]) {
        self.stop();
        let mut c = self.petrunner_command();
        self.her = Some(c.args(words).stdout(log(&self.folder, "her.log")).stderr(log(&self.folder, "her.log")).spawn().unwrap());
    }
    fn stop(&mut self) { if let Some(mut her) = self.her.take() { let _ = her.kill(); let _ = her.wait(); } }
    fn rt(&self) -> PathBuf { self.folder.join("rt") }
    fn all_of_her(&self) -> Vec<u32> {
        let mine = format!("XDG_RUNTIME_DIR={}", self.rt().display());
        fs::read_dir("/proc").unwrap().filter_map(|p| p.ok()?.file_name().to_str()?.parse::<u32>().ok()).filter(|pid| {
            let read = |file: &str| fs::read(format!("/proc/{pid}/{file}")).unwrap_or_default();
            fs::read_link(format!("/proc/{pid}/exe")).is_ok_and(|exe| exe == self.program)
                && read("environ").split(|b| *b == 0).any(|v| v == mine.as_bytes())
                && !read("cmdline").split(|b| *b == 0).any(|w| w == b"link")
        }).collect()
    }
    fn holder(&self) -> u32 { fs::read_to_string(self.rt().join("petrunner/lock")).unwrap().parse().unwrap() }
    fn petrunner_command(&self) -> Command {
        let mut c = self.command(self.program.to_str().unwrap());
        if let Some(libraries) = std::env::var_os("LD_LIBRARY_PATH") { c.env("LD_LIBRARY_PATH", libraries); }
        c
    }
    fn say(&self, words: &str) -> (bool, String) {
        let mut child = self.petrunner_command().args(words.split_whitespace()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
        until(&format!("`petrunner {words}` to end"), || child.try_wait().unwrap());
        let out = child.wait_with_output().unwrap();
        (out.status.success(), format!("{}{}", String::from_utf8_lossy(&out.stdout), String::from_utf8_lossy(&out.stderr)))
    }
    #[track_caller]
    fn card(&self, without: &Shot, (x0, y0, w, h): (i32, i32, i32, i32)) -> (i32, i32, i32, i32) {
        let find = || {
            self.shot().hers(without).into_iter().filter(|p| !(p.0 >= x0 - 1 && p.0 <= x0 + w && p.1 >= y0 - 1 && p.1 <= y0 + h))
                .fold(None, |all: Option<(i32, i32, i32, i32)>, (x, y)| Some(all.map_or((x, y, x + 1, y + 1), |a| (a.0.min(x), a.1.min(y), a.2.max(x + 1), a.3.max(y + 1)))))
        };
        let mut before = None;
        until(&format!("a card outside {x0},{y0}"), || {
            let now = find();
            let same = now.is_some() && now == before;
            before = now;
            if same { now.filter(|c| c.2 - c.0 > 60 && c.3 - c.1 > 30) } else { None }
        })
    }
    #[track_caller]
    fn no_card(&self, without: &Shot, (x0, y0, w, h): (i32, i32, i32, i32)) {
        until("the card to close", || self.shot().hers(without).iter().all(|p| p.0 >= x0 - 1 && p.0 <= x0 + w && p.1 >= y0 - 1 && p.1 <= y0 + h).then_some(()));
    }
    fn link(&self, harness: &str) -> Link {
        let mut child = self.petrunner_command().args(["link", harness]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(log(&self.folder, "link.log")).spawn().unwrap();
        Link { into: child.stdin.take(), out: Some(BufReader::new(child.stdout.take().unwrap())), child }
    }
    fn shot(&self) -> Shot {
        let out = self.command("grim").args(["-g", "0,0 2304x768", "-s", "1", "-t", "ppm", "-"]).output().expect("grim in PATH");
        assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
        let head = format!("P6\n{} {}\n255\n", ALL.0, ALL.1);
        assert!(out.stdout.starts_with(head.as_bytes()), "{:?}", String::from_utf8_lossy(&out.stdout[..20]));
        Shot { width: ALL.0 as usize, rgb: out.stdout[head.len()..].to_vec() }
    }
    fn keep(&self, shot: &Shot, name: &str) {
        let Some(out) = std::env::var_os("PETRUNNER_OUT") else { return };
        let mut file = format!("P6\n{} {}\n255\n", ALL.0, ALL.1).into_bytes();
        file.extend_from_slice(&shot.rgb);
        fs::write(Path::new(&out).join(format!("{name}.ppm")), file).unwrap();
    }
    fn button(&mut self, button: u32, state: ButtonState) {
        self.time += 20;
        let (queue, pointer, _) = self.pointer.as_mut().unwrap();
        pointer.button(self.time, button, state);
        pointer.frame();
        queue.roundtrip(&mut Pointer).unwrap();
        sleep(Duration::from_millis(30));
    }
    fn point(&mut self, x: i32, y: i32, button: Option<ButtonState>) {
        self.time += 20;
        let (queue, pointer, _) = self.pointer.as_mut().unwrap();
        match button {
            None => pointer.motion_absolute(self.time, x as u32, y as u32, ALL.0, ALL.1),
            Some(state) => pointer.button(self.time, 0x110, state),
        }
        pointer.frame();
        queue.roundtrip(&mut Pointer).unwrap();
        sleep(Duration::from_millis(30));
    }
    fn heard(&self, monitor: usize) -> usize { fs::read_to_string(self.folder.join(format!("below{monitor}.log"))).unwrap_or_default().matches("state:").count() }
    fn click(&mut self, x: i32, y: i32) -> usize {
        let monitor = if x < FIRST { 1 } else { 2 };
        self.point(x, y, None);
        sleep(Duration::from_millis(200));
        let before = self.heard(monitor);
        self.point(x, y, Some(ButtonState::Pressed));
        self.point(x, y, Some(ButtonState::Released));
        sleep(Duration::from_millis(300));
        self.heard(monitor) - before
    }
    fn drag(&mut self, from: (i32, i32), to: (i32, i32)) -> Shot {
        self.point(from.0, from.1, None);
        sleep(Duration::from_millis(200));
        self.point(from.0, from.1, Some(ButtonState::Pressed));
        let step = |n: i32| (from.0 + (to.0 - from.0) * n / 20, from.1 + (to.1 - from.1) * n / 20);
        for n in 1..=10 { let p = step(n); self.point(p.0, p.1, None); }
        sleep(Duration::from_millis(400));
        let middle = self.shot();
        for n in 11..=20 { let p = step(n); self.point(p.0, p.1, None); }
        self.point(to.0, to.1, Some(ButtonState::Released));
        sleep(Duration::from_millis(500));
        middle
    }
    #[track_caller]
    fn seen_at_all(&self, without: &Shot, (x0, y0, w, h): (i32, i32, i32, i32)) -> (Shot, Vec<(i32, i32)>) {
        until("her to be seen", || {
            let shot = self.shot();
            let hers = shot.hers(without);
            (hers.len() > 1000 && hers.iter().all(|&(x, y)| x >= x0 - 1 && x <= x0 + w && y >= y0 - 1 && y <= y0 + h)).then_some((shot, hers))
        })
    }
    #[track_caller]
    fn seen(&self, without: &Shot, inside: (i32, i32, i32, i32)) -> (Shot, Vec<(i32, i32)>) {
        let (x0, y0, w, h) = inside;
        let found = until(&format!("her inside {inside:?}"), || {
            let shot = self.shot();
            let hers = shot.hers(without);
            let inside = hers.iter().all(|&(x, y)| x >= x0 - 1 && x <= x0 + w && y >= y0 - 1 && y <= y0 + h);
            (hers.len() > (w * h / 8) as usize && inside).then_some((shot, hers))
        });
        found
    }
}

fn kill(pid: u32) { let _ = Command::new("kill").arg(pid.to_string()).status(); }

fn script(path: &Path, text: &str) {
    let mut writer = Command::new("sh").args(["-c", "cat > \"$0\" && chmod 755 \"$0\""]).arg(path).stdin(Stdio::piped()).spawn().unwrap();
    writer.stdin.take().unwrap().write_all(text.as_bytes()).unwrap();
    assert!(writer.wait().unwrap().success());
}
fn put_her(at: &Path) {
    let built = env!("CARGO_BIN_EXE_petrunner");
    if fs::hard_link(built, at).is_err() { assert!(Command::new("cp").arg(built).arg(at).status().unwrap().success()); }
}

struct Link { child: Child, into: Option<ChildStdin>, out: Option<BufReader<ChildStdout>> }
impl Drop for Link { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
impl Link {
    fn send(&mut self, line: &str) { let _ = writeln!(self.into.as_mut().unwrap(), "{line}"); }
    fn hear(&mut self) -> String {
        let mut line = String::new();
        let _ = self.out.as_mut().unwrap().read_line(&mut line);
        line.trim_end().into()
    }
    fn end(&mut self) -> Option<i32> { until("the link to end", || self.child.try_wait().unwrap()).code() }
}

struct Own { lines: BufReader<UnixStream>, out: UnixStream }
impl Own {
    fn open(desk: &Desk) -> (Own, serde_json::Value) {
        let door = desk.rt().join("petrunner");
        let key: String = fs::read(door.join("key")).unwrap().iter().map(|b| format!("{b:02x}")).collect();
        let mut out = UnixStream::connect(door.join("door")).unwrap();
        out.set_read_timeout(Some(Duration::from_secs(20))).unwrap();
        writeln!(out, r#"{{"t":"hello","v":1,"from":"petrunner","key":"{key}"}}"#).unwrap();
        let mut own = Own { lines: BufReader::new(out.try_clone().unwrap()), out };
        let now = own.hear();
        (own, now)
    }
    fn hear(&mut self) -> serde_json::Value { let mut line = String::new(); self.lines.read_line(&mut line).unwrap(); serde_json::from_str(&line).unwrap_or_default() }
    fn ask(&mut self, line: &str) -> serde_json::Value { writeln!(self.out, "{line}").unwrap(); self.hear() }
}

fn holding(folder: &Path, word: &str) -> Vec<PathBuf> {
    fs::read_dir(folder).into_iter().flatten().flatten().flat_map(|f| {
        let path = f.path();
        let kind = f.file_type().unwrap();
        if kind.is_dir() { holding(&path, word) } else if kind.is_file() && fs::read(&path).is_ok_and(|all| all.windows(word.len()).any(|w| w == word.as_bytes())) { vec![path] } else { vec![] }
    }).collect()
}

fn on_and_beside(shot: &Shot, without: &Shot, (x0, y0, w, h): (i32, i32, i32, i32)) -> ((i32, i32), (i32, i32)) {
    let all = |x: i32, y: i32, hers: bool| (-10..=10).all(|dy| (-10..=10).all(|dx| {
        let (x, y) = (x + dx, y + dy);
        x >= 0 && y >= 0 && x < ALL.0 as i32 && y < ALL.1 as i32 && shot.differs(without, x, y) == hers
    }));
    let places = || (y0 + 12..y0 + h - 12).step_by(4).flat_map(move |y| (x0 + 12..x0 + w - 12).step_by(4).map(move |x| (x, y)));
    let on = places().filter(|p| all(p.0, p.1, true)).min_by_key(|p| (p.0 - x0 - w / 2).pow(2) + (p.1 - y0 - h * 2 / 3).pow(2)).expect("a place on her");
    let beside = places().find(|p| all(p.0, p.1, false)).expect("a place beside her");
    (on, beside)
}

#[test]
#[ignore = "needs sway, grim and wev: see the top of tests/screen.rs"]
fn on_two_monitors() { life(Desk::open("two", false)); }

#[test]
#[ignore = "needs sway, grim and wev: see the top of tests/screen.rs"]
fn on_two_monitors_of_which_one_is_fine() { life(Desk::open("fine", true)); }

fn life(mut desk: Desk) {
    let without = desk.shot();
    assert_eq!(desk.click(600, 300), 2, "the window below hears a click when she is not there");

    fs::create_dir_all(desk.settings().parent().unwrap()).unwrap();
    fs::write(desk.settings(), r#"{"size":320,"figure":"puppet","place":[260,520]}"#).unwrap();
    desk.start(&[]);
    let at = (100, 400, 321, 320);
    let (shot, hers) = desk.seen(&without, at);
    desk.keep(&shot, "1-puppet");
    assert!(hers.iter().any(|p| p.1 == 719), "down to the edge");

    let (on, beside) = on_and_beside(&shot, &without, at);
    assert_eq!(desk.click(beside.0, beside.1), 2, "a click at {beside:?}, beside her, goes through");
    assert_eq!(desk.click(on.0, on.1), 0, "a click at {on:?}, on her, is hers");
    assert_eq!(desk.click(900, 100), 2, "far from her");
    assert_eq!(desk.kept()["place"], serde_json::json!([260, 520]), "a click moves nothing");

    let middle = desk.drag(on, (on.0 + 300, on.1 - 200));
    assert!(middle.hers(&without).iter().all(|&(x, y)| x >= 249 && x <= 250 + 321 && y >= 399), "half the way, still on the edge");
    let at = (400, 400, 321, 320);
    let (shot, _) = desk.seen(&without, at);
    assert_eq!(desk.kept()["place"], serde_json::json!([560, 720]));
    let (on, beside) = on_and_beside(&shot, &without, at);
    assert_eq!(desk.click(beside.0, beside.1), 2, "the outline goes with her");
    assert_eq!(desk.click(on.0, on.1), 0);

    let straddle = (FIRST - 150, 448, 321, 320);
    desk.drag(on, (on.0 + straddle.0 - at.0, on.1));
    let (shot, hers) = desk.seen(&without, straddle);
    desk.keep(&shot, "2-between");
    assert!(hers.iter().filter(|p| p.0 < FIRST).count() > 3000 && hers.iter().filter(|p| p.0 >= FIRST).count() > 3000, "she is on both");

    let from = (FIRST - 150 + on.0 - at.0, on.1 + 40);
    let second = (1600, 448, 321, 320);
    desk.drag(from, (from.0 + second.0 - straddle.0, from.1));
    let (shot, hers) = desk.seen(&without, second);
    desk.keep(&shot, "3-second-monitor");
    assert!(hers.iter().any(|p| p.1 == 767), "on the edge of the second");
    assert_eq!(desk.kept()["place"], serde_json::json!([1760, 768]));
    let (on, beside) = on_and_beside(&shot, &without, second);
    assert_eq!(desk.click(beside.0, beside.1), 2, "beside her on the second monitor");
    assert_eq!(desk.click(on.0, on.1), 0, "on her on the second monitor");
    assert_eq!(desk.click(beside.0 - FIRST, beside.1), 2, "where she would be on the first");
    assert_eq!(desk.click(on.0 - FIRST, on.1.min(719)), 2);

    desk.stop();
    until("her to be gone", || desk.shot().hers(&without).is_empty().then_some(()));
    desk.start(&[]);
    desk.seen(&without, second);

    desk.start(&["figure", "chibi", "size", "260"]);
    let small = (1760 - 106, 768 - 260, 213, 260);
    let (shot, _) = desk.seen(&without, small);
    desk.keep(&shot, "4-chibi");
    assert_eq!(desk.kept(), serde_json::json!({"size":260,"figure":"chibi","place":[1760,768],"see_through":100,"hidden":false,"voice":false,"speaker":"voice4","volume":80,"listen":false,"mic":""}));
    let (on, beside) = on_and_beside(&shot, &without, small);
    assert_eq!(desk.click(beside.0, beside.1), 2);
    assert_eq!(desk.click(on.0, on.1), 0);

    desk.drag(on, (on.0, on.1 - 300));
    desk.seen(&without, (small.0, small.1 - 300, small.2, small.3));
    assert_eq!(desk.kept()["place"], serde_json::json!([1760, 468]));
    desk.start(&["figure", "puppet", "size", "320"]);
    desk.seen(&without, second);
    assert_eq!(desk.kept()["place"], serde_json::json!([1760, 468]), "the half figure comes down to the edge; what is kept stays");

    desk.stop();
    fs::write(desk.settings(), "{\"size\":").unwrap();
    desk.start(&[]);
    let (shot, _) = desk.seen(&without, (1280 - 321 - 24, 720 - 320, 321, 320));
    desk.keep(&shot, "5-defaults");

    desk.stop();
    fs::write(desk.settings(), r#"{"size":320,"figure":"puppet","place":[1760,620]}"#).unwrap();
    desk.start(&[]);
    desk.seen(&without, second);
    desk.swaymsg(&["output", "HEADLESS-2", "disable"]);
    until("her on the monitor that is left", || {
        let changed: Vec<_> = desk.shot().hers(&without).into_iter().filter(|p| p.0 < FIRST).collect();
        (changed.len() > 5000 && changed.iter().all(|p| p.0 >= 1118 && p.1 >= 399)).then_some(())
    });
    desk.swaymsg(&["output", "HEADLESS-2", "enable"]);
    until("her back where she was put", || {
        let shot = desk.shot();
        let lit: Vec<_> = (0..ALL.1 as i32).flat_map(|y| (FIRST..ALL.0 as i32).map(move |x| (x, y))).filter(|&(x, y)| shot.rgb[(y as usize * shot.width + x as usize) * 3..][..3] != [0; 3]).collect();
        (lit.len() > 5000 && lit.iter().all(|p| p.0 >= 1599 && p.0 <= 1921 && p.1 >= 447) && shot.hers(&without).iter().all(|p| p.0 >= FIRST)).then_some(())
    });
    assert_eq!(desk.kept()["place"], serde_json::json!([1760, 620]), "a lost monitor does not change where she was put");

    let said = fs::read_to_string(desk.folder.join("her.log")).unwrap_or_default();
    assert!(!said.contains("panicked") && !said.contains("petrunner:"), "{said}");
}

#[test]
#[ignore = "needs sway, grim and wev: see the top of tests/screen.rs"]
fn through_the_door() {
    let mut desk = Desk::open("door", false);
    let without = desk.shot();
    let door = desk.rt().join("petrunner");
    const SECRET: &str = "marmoset-7411";

    let mut links: Vec<Link> = (0..20).map(|_| desk.link("pretend")).collect();
    for link in &mut links { assert_eq!(link.hear(), r#"{"t":"want","state":true,"text":false}"#); }
    sleep(Duration::from_secs(1));
    assert_eq!(desk.all_of_her(), [desk.holder()], "exactly one of her");
    let (her, key) = (desk.holder(), fs::read(door.join("key")).unwrap());
    assert_eq!((fs::metadata(&door).unwrap().mode() & 0o777, fs::metadata(door.join("key")).unwrap().mode() & 0o777), (0o700, 0o600));
    let environment = String::from_utf8_lossy(&fs::read(format!("/proc/{her}/environ")).unwrap()).replace('\0', "\n");
    assert!(environment.contains("WAYLAND_DISPLAY=") && !environment.contains("CARGO"), "{environment}");
    drop(links);
    let at = (1280 - 321 - 24, 720 - 320, 321, 320);
    let (idle, _) = desk.seen(&without, at);

    let mut link = desk.link("pretend");
    assert_eq!(link.hear(), r#"{"t":"want","state":true,"text":false}"#);
    link.send(&format!(r#"{{"t":"open","s":"a1","name":"{SECRET}"}}"#));
    link.send(r#"{"t":"typed","s":"a1"}"#);
    link.send(r#"{"t":"state","s":"a1","e":"wait"}"#);
    link.send(&format!(r#"{{"t":"text","s":"a1","text":"{SECRET} is the word."}}"#));
    link.send(&format!(r#"{{"t":"of a later day","s":"{SECRET}"}}"#));
    until("her to show that she waits", || (desk.shot().rgb != idle.rgb).then_some(()));
    link.send(r#"{"t":"state","s":"a1","e":"idle"}"#);

    let mut stranger = UnixStream::connect(door.join("door")).unwrap();
    stranger.set_read_timeout(Some(Duration::from_secs(10))).unwrap();
    writeln!(stranger, r#"{{"t":"hello","v":1,"from":"pretend","key":"{}"}}
{{"t":"quit"}}"#, "0".repeat(64)).unwrap();
    let mut back = vec![];
    let _ = stranger.read_to_end(&mut back);
    assert!(back.is_empty());

    link.send(r#"{"t":"set","size":80}"#);
    link.send(r#"{"t":"quit"}"#);
    let (mut own, now) = Own::open(&desk);
    assert_eq!((now["size"].as_u64(), now["monitor"].as_str(), now["chosen"].as_str(), now["hidden"].as_bool()), (Some(320), Some("HEADLESS-1"), Some("pretend"), Some(false)), "{now}");
    assert_eq!(now["monitors"], serde_json::json!(["HEADLESS-1", "HEADLESS-2"]));

    let mut long = desk.link("pretend");
    long.hear();
    long.send(&format!("{SECRET}{}", "x".repeat(40_000)));
    assert_eq!(long.end(), Some(1));
    let mut broken = desk.link("pretend");
    broken.hear();
    broken.send(&format!(r#"{{"t":"state","s":"{SECRET}""#));
    assert_eq!(broken.hear(), "", "she closes it");
    broken.send("{}");
    broken.into = None;
    broken.end();
    let mut half = desk.link("other");
    half.hear();
    assert_eq!(own.hear()["harnesses"], serde_json::json!(["pretend", "other"]));
    write!(half.into.as_mut().unwrap(), r#"{{"t":"state","s":"a1","e":"{SECRET}"#).unwrap();
    half.child.kill().unwrap();
    assert_eq!(own.hear()["harnesses"], serde_json::json!(["pretend"]));
    assert_eq!(desk.all_of_her(), [her]);

    assert_eq!(desk.say("size 260"), (true, String::new()));
    let now = own.hear();
    assert_eq!((now["size"].as_u64(), desk.kept()["size"].as_u64()), (Some(260), Some(260)));
    let small = (1280 - 261 - 24, 720 - 260, 261, 260);
    let (solid, hers) = desk.seen(&without, small);
    assert_eq!(own.ask(r#"{"t":"set","see_through":25}"#)["see_through"].as_u64(), Some(25));
    assert_eq!(desk.kept()["see_through"].as_u64(), Some(25));
    let (faint, _) = desk.seen_at_all(&without, small);
    let off = |shot: &Shot| hers.iter().map(|&(x, y)| { let at = (y as usize * shot.width + x as usize) * 3; (0..3).map(|c| shot.rgb[at + c].abs_diff(without.rgb[at + c]) as u64).sum::<u64>() }).sum::<u64>();
    assert!(off(&faint) * 2 < off(&solid) && off(&faint) > 0, "{} of {}", off(&faint), off(&solid));
    assert_eq!(own.ask(r#"{"t":"set","see_through":10}"#)["t"].as_str(), Some("no"));
    assert_eq!(own.ask(r#"{"t":"set","size":300,"monitor":"nowhere"}"#)["t"].as_str(), Some("no"), "all or nothing");
    assert_eq!(desk.kept()["size"].as_u64(), Some(260));
    assert_eq!(own.ask(r#"{"t":"set","see_through":100}"#)["see_through"].as_u64(), Some(100));

    let (standing, _) = desk.seen(&without, small);
    link.send(r#"{"t":"pose","pose":{"arms":"cheer"}}"#);
    for wrong in [r#"{"t":"pose","pose":{"turn":101}}"#, r#"{"t":"pose","pose":{"arms":"dance"}}"#] { assert_eq!(own.ask(wrong)["t"].as_str(), Some("no"), "{wrong}"); }
    assert_eq!(own.ask(r#"{"t":"get"}"#)["posed"].as_bool(), Some(false));
    let (mut poser, _) = Own::open(&desk);
    assert_eq!(poser.ask(r#"{"t":"pose","pose":{"arms":"cheer","eye_l":0,"eye_r":0}}"#)["posed"].as_bool(), Some(true));
    assert_eq!(own.hear()["posed"].as_bool(), Some(true));
    sleep(Duration::from_secs(2));
    desk.keep(&standing, "10-standing");
    desk.keep(&desk.shot(), "10-posed");
    desk.keep(&desk.shot(), "10-posed");
    drop(poser);
    assert_eq!(own.hear()["posed"].as_bool(), Some(false), "she lets go when the one that asked leaves");
    sleep(Duration::from_secs(2));
    desk.keep(&desk.shot(), "10-released");
    assert_eq!(own.ask(r#"{"t":"pose","pose":{"arms":"cheer"}}"#)["posed"].as_bool(), Some(true));
    assert_eq!(own.ask(r#"{"t":"pose"}"#)["posed"].as_bool(), Some(false));
    assert_eq!(own.ask(r#"{"t":"set","figure":"chibi"}"#)["figure"].as_str(), Some("chibi"));
    assert!(own.ask(r#"{"t":"pose","pose":{}}"#)["why"].as_str().is_some_and(|why| why.contains("puppet")));
    assert_eq!(own.ask(r#"{"t":"set","figure":"puppet"}"#)["posed"].as_bool(), Some(false));

    let (on, _) = on_and_beside(&desk.seen(&without, small).0, &without, small);
    assert_eq!(desk.say("hide"), (true, String::new()));
    assert_eq!(own.hear()["hidden"].as_bool(), Some(true));
    until("her to be gone", || desk.shot().hers(&without).is_empty().then_some(()));
    assert_eq!(desk.click(on.0, on.1), 2, "a click where she was goes through");
    assert_eq!(desk.say("show"), (true, String::new()));
    assert_eq!(own.hear()["hidden"].as_bool(), Some(false));
    desk.seen(&without, small);
    assert_eq!(desk.click(on.0, on.1), 0);

    desk.drag(on, (on.0 + 700, on.1));
    assert_eq!(own.hear()["monitor"].as_str(), Some("HEADLESS-2"));
    assert_eq!(desk.say("monitor HEADLESS-1"), (true, String::new()));
    assert_eq!(own.hear()["monitor"].as_str(), Some("HEADLESS-1"));
    let (went, said) = desk.say("monitor HDMI-9");
    assert!(!went && said.contains("there is no such monitor"), "{said}");
    let (went, said) = desk.say("connect claude");
    assert!(!went && said.contains("not connected"), "{said}");
    assert_eq!(desk.say("connect pretend"), (true, String::new()));
    assert_eq!(desk.say("figure chibi"), (true, String::new()));
    assert_eq!(own.hear()["figure"].as_str(), Some("chibi"));
    let (went, said) = desk.say("about");
    assert!(went && said.contains("ZipZipPipe") && said.contains("CC BY-NC-SA") && said.contains("上善无形"), "{said}");

    kill(her);
    assert_eq!(link.end(), Some(0), "the plugin sees its child end, and nothing else");
    until("her to be gone", || desk.all_of_her().is_empty().then_some(()));
    let mut link = desk.link("pretend");
    assert_eq!(link.hear(), r#"{"t":"want","state":true,"text":false}"#);
    assert_eq!(desk.all_of_her(), [desk.holder()]);
    assert_ne!((desk.holder(), fs::read(door.join("key")).unwrap()), (her, key));

    assert_eq!(desk.say("quit"), (true, String::new()));
    until("her to have left", || desk.all_of_her().is_empty().then_some(()));
    assert!(!door.join("door").exists() && !door.join("key").exists());
    assert_eq!(link.end(), Some(0));
    let (went, said) = desk.say("quit");
    assert!(went && said.contains("not running"), "{said}");

    assert_eq!(holding(&desk.folder, SECRET), Vec::<PathBuf>::new());
    let said = fs::read_to_string(desk.folder.join("link.log")).unwrap_or_default();
    assert!(said.contains("a line was too long") && !said.contains("panicked"), "{said}");
    desk.start(&[]);
    desk.seen_at_all(&without, (0, 0, 2304, 768));
}

fn of_colour(shot: &Shot, (l, t, r, b): (i32, i32, i32, i32), colour: [u8; 3]) -> usize {
    (t..b).flat_map(|y| (l..r).map(move |x| (y as usize * shot.width + x as usize) * 3)).filter(|&at| shot.rgb[at..at + 3].iter().zip(colour).all(|(a, b)| a.abs_diff(b) <= 8)).count()
}

#[test]
#[ignore = "needs sway, grim and wev: see the top of tests/screen.rs"]
fn bubble_and_menu() { cards(Desk::open("cards", false), (0, FIRST), 720); }

#[test]
#[ignore = "needs sway, grim and wev: see the top of tests/screen.rs"]
fn bubble_and_menu_on_the_fine_monitor() { cards(Desk::open("cards-fine", true), (FIRST, FIRST + 1024), 768); }

fn cards(mut desk: Desk, edges: (i32, i32), floor: i32) {
    fs::create_dir_all(desk.folder.join("bin")).unwrap();
    let stand_in = desk.folder.join("bin/dbus-send");
    script(&stand_in, "#!/bin/sh\ncase \"$*\" in *color-scheme*) f=dark;; *reduced-motion*) f=calm;; *) exit 1;; esac\nn=0; [ -e \"$HOME/$f\" ] && n=1\necho \"   variant       variant          uint32 $n\"\n");
    let without = desk.shot();
    fs::create_dir_all(desk.settings().parent().unwrap()).unwrap();
    let middle_of_her = (edges.0 + edges.1) / 2;
    her_voice(&mut desk, 0.2);
    fs::write(desk.settings(), format!(r#"{{"size":320,"figure":"puppet","place":[{middle_of_her},{floor}],"voice":true}}"#)).unwrap();
    let hers = (middle_of_her - 160, floor - 320, 321, 320);
    let (white, navy) = ([255, 255, 255], [32, 24, 76]);

    let mut link = desk.link("pretend");
    link.hear();
    desk.seen(&without, hers);
    link.send(r#"{"t":"open","s":"a1","name":"my-project"}"#);
    link.send(r#"{"t":"state","s":"a1","e":"wait"}"#);
    let card = desk.card(&without, hers);
    let shot = desk.shot();
    desk.keep(&shot, "6-waiting");
    assert!(card.3 <= hers.1 && card.2 - card.0 <= 340 && card.0 >= edges.0 && card.2 <= edges.1, "above her, on her monitor, no wider than a bubble: {card:?}");
    assert!(of_colour(&shot, card, white) > 3000 && of_colour(&shot, card, navy) > 300, "white, edged with her outline");
    let middle = ((card.0 + card.2) / 2, (card.1 + card.3) / 2);
    assert_eq!(desk.click(card.0 - 30, middle.1), 2, "beside her bubble a click goes through");
    assert_eq!(desk.click(middle.0, card.1 - 20), 2, "and above it");
    assert_eq!(desk.click(middle.0, middle.1), 0, "on it, it is hers");
    desk.no_card(&without, hers);

    link.send(r#"{"t":"state","s":"a1","e":"done"}"#);
    let done = desk.card(&without, hers);
    assert!(done.2 - done.0 < card.2 - card.0, "fewer words, a smaller bubble");
    let begin = Instant::now();
    desk.no_card(&without, hers);
    assert!(begin.elapsed() > Duration::from_secs(3), "{:?}", begin.elapsed());

    fs::write(desk.folder.join("home/dark"), "").unwrap();
    sleep(Duration::from_secs(5));
    link.send(r#"{"t":"state","s":"a1","e":"think"}"#);
    link.send(&format!(r#"{{"t":"text","s":"a1","text":"{}"}}"#, "鲸鱼女孩说任务完成了请查看屏幕".repeat(60)));
    let long = desk.card(&without, hers);
    let shot = until("a dark bubble", || { let shot = desk.shot(); (of_colour(&shot, long, [37, 40, 62]) > 5000).then_some(shot) });
    desk.keep(&shot, "7-long-dark");
    assert!(long.0 >= edges.0 && long.1 >= 0 && long.2 <= edges.1 && long.3 <= hers.1 && long.2 - long.0 <= 340 && long.3 - long.1 <= 263, "{long:?}");
    desk.click((long.0 + long.2) / 2, (long.1 + long.3) / 2);
    desk.no_card(&without, hers);
    fs::remove_file(desk.folder.join("home/dark")).unwrap();

    let (shot, _) = desk.seen(&without, hers);
    let (on, _) = on_and_beside(&shot, &without, hers);
    let right_click = |desk: &mut Desk, at: (i32, i32)| {
        desk.point(at.0, at.1, None);
        sleep(Duration::from_millis(200));
        for state in [ButtonState::Pressed, ButtonState::Released] { desk.button(0x111, state); }
    };
    right_click(&mut desk, on);
    let menu = desk.card(&without, hers);
    desk.keep(&desk.shot(), "8-menu");
    assert!(menu.0 >= hers.0 + hers.2 || menu.2 <= hers.0, "off her: {menu:?}");
    assert!((menu.3 - menu.1).abs_diff(2 * 16 + 6 * 30) <= 2, "heading, two figures, hide, settings, quit: {menu:?}");
    let row = |menu: (i32, i32, i32, i32), n: i32| ((menu.0 + menu.2) / 2, menu.1 + 16 + n * 30 + 15);
    assert_eq!(desk.click(menu.2 + 30, menu.1 + 40), 2);
    assert_eq!(desk.click(row(menu, 0).0, row(menu, 0).1), 0, "a heading does nothing");
    assert_eq!(desk.card(&without, hers), menu, "still open");

    desk.point(edges.0 + 40, 40, None);
    let begin = Instant::now();
    desk.no_card(&without, hers);
    assert!(begin.elapsed() > Duration::from_secs(2), "{:?}", begin.elapsed());

    right_click(&mut desk, on);
    let menu = desk.card(&without, hers);
    desk.click(row(menu, 2).0, row(menu, 2).1);
    let chibi = (middle_of_her - 131, floor - 320, 262, 320);
    let (shot, _) = desk.seen(&without, chibi);
    assert_eq!(desk.kept()["figure"].as_str(), Some("chibi"));

    let moves = |desk: &mut Desk, on: (i32, i32)| {
        desk.point(on.0, on.1, None);
        sleep(Duration::from_millis(500));
        let first = desk.shot();
        (0..12).any(|_| { sleep(Duration::from_millis(450)); desk.shot().rgb != first.rgb })
    };
    let (on, _) = on_and_beside(&shot, &without, chibi);
    link.send(r#"{"t":"state","s":"a1","e":"idle"}"#);
    assert!(moves(&mut desk, on), "she blinks");
    fs::write(desk.folder.join("home/calm"), "").unwrap();
    sleep(Duration::from_secs(5));
    link.send(r#"{"t":"state","s":"a1","e":"think"}"#);
    sleep(Duration::from_secs(1));
    link.send(r#"{"t":"state","s":"a1","e":"idle"}"#);
    sleep(Duration::from_secs(1));
    assert!(!moves(&mut desk, on), "still");

    right_click(&mut desk, on);
    let menu = desk.card(&without, chibi);
    desk.click(row(menu, 3).0, row(menu, 3).1);
    until("her to be hidden", || desk.shot().hers(&without).is_empty().then_some(()));
    assert_eq!(desk.kept()["hidden"].as_bool(), Some(true));
    assert_eq!(desk.say("show"), (true, String::new()));
    desk.seen(&without, chibi);
    right_click(&mut desk, on);
    let menu = desk.card(&without, chibi);
    desk.click(row(menu, 5).0, row(menu, 5).1);
    until("her to have left", || desk.all_of_her().is_empty().then_some(()));
    assert_eq!(link.end(), Some(0));
}

#[test]
#[ignore = "needs sway, grim and wev: see the top of tests/screen.rs"]
fn the_settings_window_is_started() {
    let mut desk = Desk::open("settings", false);
    let without = desk.shot();
    let program = desk.folder.join("program");
    fs::create_dir_all(&program).unwrap();
    put_her(&program.join("petrunner"));
    fs::create_dir_all(desk.settings().parent().unwrap()).unwrap();
    fs::write(desk.settings(), r#"{"size":320,"figure":"puppet","place":[640,720]}"#).unwrap();
    let hers = (480, 400, 321, 320);
    let mut command = desk.command(program.join("petrunner").to_str().unwrap());
    if let Some(libraries) = std::env::var_os("LD_LIBRARY_PATH") { command.env("LD_LIBRARY_PATH", libraries); }
    desk.her = Some(command.stdout(log(&desk.folder, "her.log")).stderr(log(&desk.folder, "her.log")).spawn().unwrap());
    let (shot, _) = desk.seen(&without, hers);
    let (on, _) = on_and_beside(&shot, &without, hers);
    let settings = |desk: &mut Desk| {
        desk.point(on.0, on.1, None);
        sleep(Duration::from_millis(200));
        for state in [ButtonState::Pressed, ButtonState::Released] { desk.button(0x111, state); }
        let menu = desk.card(&without, hers);
        desk.click((menu.0 + menu.2) / 2, menu.1 + 16 + 4 * 30 + 15);
    };
    settings(&mut desk);
    let note = desk.card(&without, hers);
    assert!(note.3 <= hers.1, "a bubble above her: {note:?}");
    desk.click((note.0 + note.2) / 2, (note.1 + note.3) / 2);
    desk.no_card(&without, hers);
    let started = desk.folder.join("home/window-started");
    script(&program.join("petrunner-window"), "#!/bin/sh\necho started >> \"$HOME/window-started\"\n");
    settings(&mut desk);
    until("the window to be started by the menu", || fs::read_to_string(&started).ok().filter(|s| s.lines().count() == 1));
    let mut words = desk.command(program.join("petrunner").to_str().unwrap());
    if let Some(libraries) = std::env::var_os("LD_LIBRARY_PATH") { words.env("LD_LIBRARY_PATH", libraries); }
    assert!(words.arg("settings").status().unwrap().success());
    assert_eq!(fs::read_to_string(&started).unwrap().lines().count(), 2);
    fs::remove_file(program.join("petrunner-window")).unwrap();
    let mut words = desk.command(program.join("petrunner").to_str().unwrap());
    if let Some(libraries) = std::env::var_os("LD_LIBRARY_PATH") { words.env("LD_LIBRARY_PATH", libraries); }
    let out = words.arg("settings").output().unwrap();
    assert!(!out.status.success() && String::from_utf8_lossy(&out.stderr).contains("petrunner-window has to lie beside petrunner"));
}

const STAND_IN: &str = r#"#!/bin/sh
d=${0%/*}
echo "$*" >> "$d/args"
echo $$ >> "$d/runs"
n=0
while read -r line; do
  n=$((n+1))
  [ -f "$d/die" ] && exit 1
  [ -f "$d/log" ] && printf '%s\n' "$line" >> "$d/asked"
  [ -f "$d/mute" ] && continue
  case $line in *'"op":"hear"'*) id=${line#*\"id\":}; echo ${#line} >> "$d/sound"; read -r words < "$d/words"; printf '{"id":%s,"text":"%s"}\n' "${id%%,*}" "$words"; continue;; esac
  [ -f "$d/slow" ] && [ "$n" -gt 1 ] && sleep 8
  id=${line#*\"id\":}
  printf '{"id":%s,"rate":24000,"pcm":"' "${id%%,*}"; cat "$d/wave"; printf '"}\n'
done
"#;

struct Ear { child: Child, last: Arc<Mutex<Option<Instant>>> }
impl Drop for Ear { fn drop(&mut self) { let _ = self.child.kill(); let _ = self.child.wait(); } }
impl Ear {
    fn last(&self) -> Option<Instant> { *self.last.lock().unwrap() }
    fn hears(&self) -> bool { self.last().is_some_and(|at| at.elapsed() < Duration::from_millis(100)) }
    #[track_caller]
    fn sound(&self) { until("her voice", || self.hears().then_some(())); }
    #[track_caller]
    fn silence(&self) { until("her to be silent", || self.last().is_none_or(|at| at.elapsed() > Duration::from_millis(600)).then_some(())); }
}

fn her_voice(desk: &mut Desk, seconds: f32) -> PathBuf {
    let program = desk.folder.join("program");
    fs::create_dir_all(&program).unwrap();
    desk.program = program.join("petrunner");
    put_her(&desk.program);
    script(&program.join("nr-voice"), STAND_IN);
    let wave: Vec<u8> = std::iter::repeat_n(0.25f32.to_le_bytes(), (seconds * 24_000.) as usize).flatten().collect();
    fs::write(program.join("wave"), data_encoding::BASE64.encode(&wave)).unwrap();
    for model in ["sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8", "sherpa-onnx-supertonic-3-tts-int8-2026-05-11"] { fs::create_dir_all(desk.folder.join("home/.local/share/netrunner/speech").join(model)).unwrap(); }
    program
}

fn voiced(name: &str, seconds: f32, voice: bool) -> (Desk, Ear, PathBuf) { voiced_as(name, seconds, &format!(r#"{{"size":320,"place":[640,720],"voice":{voice}}}"#)) }

fn voiced_as(name: &str, seconds: f32, settings: &str) -> (Desk, Ear, PathBuf) {
    let mut desk = Desk::open(name, false);
    let program = her_voice(&mut desk, seconds);
    fs::create_dir_all(desk.settings().parent().unwrap()).unwrap();
    fs::write(desk.settings(), settings).unwrap();
    fs::create_dir_all(desk.folder.join("home/.config/pulse")).unwrap();
    fs::write(desk.folder.join("home/.config/pulse/cookie"), [0; 256]).unwrap();
    assert!(Command::new("mkfifo").arg(program.join("words")).status().unwrap().success());

    let socket = desk.folder.join("pulse.sock");
    fs::write(desk.folder.join("pulse.pa"), format!("load-module module-null-sink sink_name=test\nload-module module-null-source source_name=mic\nset-default-sink test\nset-default-source mic\nload-module module-native-protocol-unix socket={} auth-anonymous=1\n", socket.display())).unwrap();
    let pulse = shut_in(&desk.folder, "pulseaudio").args(["-n", "--daemonize=no", "--exit-idle-time=-1", "--use-pid-file=no", "--disable-shm=true", "-F"]).arg(desk.folder.join("pulse.pa"))
        .env("DBUS_SESSION_BUS_ADDRESS", "disabled:").stdout(log(&desk.folder, "pulse.log")).stderr(log(&desk.folder, "pulse.log")).spawn().expect("pulseaudio in PATH");
    desk.sound = Some(pulse);
    until("the sound server", || UnixStream::connect(&socket).ok());
    let plugin = std::env::var("ALSA_PULSE").expect("ALSA_PULSE names libasound_module_pcm_pulse.so");
    fs::write(desk.folder.join("asound.conf"), format!("pcm_type.pulse {{ lib \"{plugin}\" }}\npcm.!default {{ type pulse server \"unix:{}\" }}\n", socket.display())).unwrap();
    let mut child = shut_in(&desk.folder, "parec").arg(format!("--server=unix:{}", socket.display())).args(["--device=test.monitor", "--format=float32le", "--rate=48000", "--channels=1", "--latency-msec=10", "--raw"])
        .stdout(Stdio::piped()).stderr(log(&desk.folder, "parec.log")).spawn().expect("parec in PATH");
    let (mut out, last) = (child.stdout.take().unwrap(), Arc::new(Mutex::new(None)));
    let heard = last.clone();
    std::thread::spawn(move || {
        let mut part = [0u8; 1920];
        while out.read_exact(&mut part).is_ok() {
            if part.as_chunks::<4>().0.iter().any(|b| f32::from_le_bytes(*b).abs() > 0.02) { *heard.lock().unwrap() = Some(Instant::now()); }
        }
    });
    (desk, Ear { child, last }, program)
}

fn lines(path: &Path) -> Vec<String> { fs::read_to_string(path).unwrap_or_default().lines().map(String::from).collect() }
fn alive(pid: &str) -> bool { fs::read_to_string(format!("/proc/{pid}/stat")).is_ok_and(|s| !s.contains(") Z ")) }

fn harness(desk: &Desk, name: &str) -> Link {
    let mut link = desk.link(name);
    link.hear();
    link.send(r#"{"t":"open","s":"a1","name":"my-project"}"#);
    link
}
fn answer(link: &mut Link, text: &str) { link.send(&serde_json::json!({"t":"text","s":"a1","text":text}).to_string()); }
fn want(link: &mut Link) -> (bool, bool) {
    let said: serde_json::Value = serde_json::from_str(&link.hear()).unwrap();
    assert_eq!(said["t"], "want");
    (said["state"] == true, said["text"] == true)
}

fn menu_top(shot: &Shot, without: &Shot, (x0, y0, w, h): (i32, i32, i32, i32)) -> (i32, i32) {
    let beside: Vec<(i32, i32)> = shot.hers(without).into_iter().filter(|p| p.0 > x0 + w + 1 && p.1 >= y0 && p.1 < y0 + h).collect();
    let (left, right, top) = (beside.iter().map(|p| p.0).min().unwrap(), beside.iter().map(|p| p.0).max().unwrap(), beside.iter().map(|p| p.1).min().unwrap());
    ((left + right) / 2, top)
}

const MOUTH: [u8; 3] = [185, 86, 94];
const HERS: (i32, i32, i32, i32) = (480, 400, 321, 320);

fn state(link: &mut Link, e: &str) { link.send(&serde_json::json!({"t":"state","s":"a1","e":e}).to_string()); }
fn worked(pid: u32) -> u64 {
    let stat = fs::read_to_string(format!("/proc/{pid}/stat")).unwrap();
    stat[stat.rfind(')').unwrap() + 2..].split(' ').skip(11).take(2).map(|t| t.parse::<u64>().unwrap()).sum()
}

const TWO_PIECES: &str = "This first sentence is long enough to be a piece of its own, because it goes on and on about nothing much at all, as sentences do when they are written for a test. And this second one is another piece.";

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn her_voice_is_made_ready_when_a_prompt_is_sent() {
    let (mut desk, ear, program) = voiced("ready", 0.2, true);
    fs::write(program.join("log"), "").unwrap();
    desk.start(&[]);
    until("her door", || desk.rt().join("petrunner/key").exists().then_some(()));
    let mut claude = harness(&desk, "claude");
    let mut other = harness(&desk, "pi");
    other.send(r#"{"t":"typed","s":"a1"}"#);
    sleep(Duration::from_millis(500));
    assert!(lines(&program.join("runs")).is_empty(), "not before a prompt in the harness she listens to");
    claude.send(r#"{"t":"typed","s":"a1"}"#);
    until("the voice to be made ready", || (lines(&program.join("asked")).len() == 1).then_some(()));
    assert!(lines(&program.join("asked"))[0].contains("\"Ready.\""));
    claude.send(r#"{"t":"typed","s":"a1"}"#);
    sleep(Duration::from_millis(500));
    assert_eq!((lines(&program.join("asked")).len(), ear.last()), (1, None), "once, and quietly");
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn text_is_asked_for_only_while_she_would_say_it() {
    let (mut desk, ear, program) = voiced("asked", 0.2, false);
    fs::write(program.join("log"), "").unwrap();
    let without = desk.shot();
    let no_bubble = |desk: &Desk| {
        until("her to be seen", || (desk.shot().hers(&without).len() > 1000).then_some(()));
        sleep(Duration::from_millis(800));
        assert!(desk.shot().hers(&without).iter().all(|p| p.1 >= HERS.1 - 1), "no bubble above her");
    };
    desk.start(&[]);
    until("her door", || desk.rt().join("petrunner/key").exists().then_some(()));
    let mut claude = desk.link("claude");
    assert_eq!(want(&mut claude), (true, false), "voice off: no text");
    claude.send(r#"{"t":"open","s":"a1","name":"my-project"}"#);
    answer(&mut claude, "Not asked for.");
    sleep(Duration::from_millis(500));
    assert!(lines(&program.join("runs")).is_empty(), "no voice for text that nobody asked for");
    no_bubble(&desk);

    let (mut own, _) = Own::open(&desk);
    own.ask(r#"{"t":"set","voice":true}"#);
    assert_eq!(want(&mut claude), (true, true));
    until("the voice to be prepared", || (lines(&program.join("asked")).len() == 1).then_some(()));
    assert!(lines(&program.join("asked"))[0].contains("\"Ready.\""));
    sleep(Duration::from_millis(500));
    assert_eq!(ear.last(), None, "preparing is quiet");

    own.ask(r#"{"t":"set","hidden":true}"#);
    assert_eq!(want(&mut claude), (true, false), "hidden: no text");
    answer(&mut claude, "While hidden.");
    sleep(Duration::from_millis(500));
    own.ask(r#"{"t":"set","hidden":false}"#);
    assert_eq!(want(&mut claude), (true, true));
    no_bubble(&desk);
    assert_eq!(own.ask(r#"{"t":"set","volume":101}"#)["why"], "volume: out of range");
    let mut pi = desk.link("pi");
    assert_eq!(want(&mut pi), (false, false), "a harness she does not follow");
    pi.send(r#"{"t":"open","s":"a1","name":"other"}"#);
    answer(&mut pi, "Not followed.");
    sleep(Duration::from_millis(500));
    assert_eq!(lines(&program.join("asked")).len(), 1, "none of these was said");
    assert_eq!(ear.last(), None);

    answer(&mut claude, "Now it is said.");
    ear.sound();
    ear.silence();
    assert!(desk.say("voice light volume 0").0);
    until("Light to be prepared", || lines(&program.join("asked")).iter().any(|l| l.contains("Ready.") && l.contains("\"voice\":\"light\"")).then_some(()));
    let loud = ear.last();
    answer(&mut claude, "Light, and nobody hears it.");
    until("Light to be asked", || lines(&program.join("asked")).iter().any(|l| l.contains("nobody hears") && l.contains("\"voice\":\"light\"")).then_some(()));
    sleep(Duration::from_millis(600));
    assert_eq!(ear.last(), loud, "volume 0");
    let voice = lines(&program.join("runs")).pop().unwrap();
    assert!(alive(&voice));
    assert!(desk.say("voice off").0);
    assert_eq!(want(&mut claude), (true, false));
    assert_eq!(desk.kept()["voice"], false);
    until("the voice to be ended", || (!alive(&voice)).then_some(()));
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn what_she_said_is_masked_and_leaves_no_trace() {
    let (mut desk, ear, program) = voiced("trace", 0.2, true);
    fs::write(program.join("log"), "").unwrap();
    desk.start(&[]);
    until("her door", || desk.rt().join("petrunner/key").exists().then_some(()));
    let mut claude = harness(&desk, "claude");
    let key = ["sk", "-", "Zq8vK3mN7pR2tY6w"].concat();
    let long = "9f8e7d6c5b4a39281706f5e4d3c2b1a0";
    let answers = [
        "Look. The password: hunter2horse.".to_string(),
        format!("Look. Use {key} for it."),
        format!("Look. It is {long} here."),
        "Look.\n\n```\nexport TOKEN=hunter2horse\n```".to_string(),
        "Look.\n\n| name | value |\n| --- | --- |\n| password | hunter2horse |".to_string(),
    ];
    for (n, text) in answers.iter().enumerate() {
        answer(&mut claude, text);
        until("the answer to be asked for", || (lines(&program.join("asked")).iter().filter(|l| l.contains("Look.")).count() > n).then_some(()));
        ear.sound();
        ear.silence();
    }
    for pid in [lines(&program.join("runs")).pop().unwrap(), desk.holder().to_string()] {
        let limits = fs::read_to_string(format!("/proc/{pid}/limits")).unwrap();
        assert!(limits.lines().any(|l| l.split_whitespace().take(6).eq(["Max", "core", "file", "size", "0", "0"])), "a crash would write the text to disk: {limits}");
    }
    let asked = fs::read_to_string(program.join("asked")).unwrap() + &fs::read_to_string(program.join("args")).unwrap();
    for part in ["hunter2", "horse", "sk-", "Zq8vK", "R2tY6w", "9f8e7d", "c2b1a0", "export"] { assert!(!asked.contains(part), "{part} reached the voice: {asked}"); }
    assert!(asked.contains("a hidden value") && asked.contains("A code block.") && asked.contains("A table."), "{asked}");

    fs::remove_file(program.join("log")).unwrap();
    fs::remove_file(program.join("asked")).unwrap();
    answer(&mut claude, "The quokkaword is in the marmaladeword folder.");
    ear.sound();
    ear.silence();
    for word in ["quokkaword", "marmaladeword"] {
        assert_eq!(holding(&desk.folder, word), Vec::<PathBuf>::new(), "{word} is in a file");
        let voice = lines(&program.join("runs")).pop().unwrap();
        for pid in [voice, desk.holder().to_string()] {
            for file in ["cmdline", "environ"] { assert!(!String::from_utf8_lossy(&fs::read(format!("/proc/{pid}/{file}")).unwrap()).contains(word), "{word} in {file}"); }
        }
    }
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn typing_quiet_and_hiding_cut_her_off_at_once() {
    let (mut desk, ear, program) = voiced("cut", 10., true);
    let without = desk.shot();
    desk.start(&[]);
    let hers = (480, 400, 321, 320);
    let (on, _) = on_and_beside(&desk.seen(&without, hers).0, &without, hers);
    let mut claude = harness(&desk, "claude");
    let (mut own, _) = Own::open(&desk);
    let cut = |ear: &Ear, what: &str, does: &mut dyn FnMut()| {
        ear.sound();
        sleep(Duration::from_millis(700));
        assert!(ear.hears(), "{what}: she is speaking");
        let at = Instant::now();
        does();
        sleep(Duration::from_millis(1500));
        let after = ear.last().unwrap().saturating_duration_since(at);
        eprintln!("{what}: the last sound {after:?} after");
        assert!(after < Duration::from_millis(200), "{what}: {after:?}");
    };
    fs::write(program.join("slow"), "").unwrap();
    answer(&mut claude, TWO_PIECES);
    cut(&ear, "typing while the next piece is being made", &mut || claude.send(r#"{"t":"typed","s":"a1"}"#));
    sleep(Duration::from_secs(8));
    assert!(!ear.hears(), "the piece that came late is not played");
    fs::remove_file(program.join("slow")).unwrap();
    answer(&mut claude, TWO_PIECES);
    cut(&ear, "typing", &mut || claude.send(r#"{"t":"typed","s":"a1"}"#));
    answer(&mut claude, "Again.");
    ear.sound();
    desk.point(on.0, on.1, None);
    for state in [ButtonState::Pressed, ButtonState::Released] { desk.button(0x111, state); }
    sleep(Duration::from_millis(800));
    let (x, y) = menu_top(&desk.shot(), &without, hers);
    desk.point(x, y + 16 + 15, None);
    sleep(Duration::from_millis(200));
    cut(&ear, "quiet from the menu", &mut || for state in [ButtonState::Pressed, ButtonState::Released] { desk.button(0x110, state); });
    answer(&mut claude, "Again.");
    cut(&ear, "petrunner quiet", &mut || assert!(desk.say("quiet").0));
    answer(&mut claude, "Again.");
    cut(&ear, "hiding", &mut || { own.ask(r#"{"t":"set","hidden":true}"#); });
    own.ask(r#"{"t":"set","hidden":false}"#);
    answer(&mut claude, "Again.");
    ear.sound();
    answer(&mut claude, "Another in its place.");
    cut(&ear, "typing after a newer answer took the place", &mut || claude.send(r#"{"t":"typed","s":"a1"}"#));
    answer(&mut claude, "Again.");
    cut(&ear, "voice off", &mut || { own.ask(r#"{"t":"set","voice":false}"#); });
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn without_her_voice_she_goes_on() {
    let (mut desk, ear, program) = voiced("gone", 0.2, true);
    desk.start(&[]);
    until("her door", || desk.rt().join("petrunner/key").exists().then_some(()));
    let mut claude = harness(&desk, "claude");
    let (mut own, _) = Own::open(&desk);
    let runs = || lines(&program.join("runs"));
    let mut quick = |what: &str| {
        for _ in 0..5 {
            let at = Instant::now();
            assert_eq!(own.ask(r#"{"t":"get"}"#)["t"], "settings", "{what}");
            assert!(at.elapsed() < Duration::from_millis(500), "{what}: her window waited {:?}", at.elapsed());
            sleep(Duration::from_millis(100));
        }
    };

    let config = desk.folder.join("asound.conf");
    fs::rename(&config, desk.folder.join("away")).unwrap();
    answer(&mut claude, "No sound device.");
    until("the voice to be asked", || (runs().len() == 1).then_some(()));
    quick("no sound device");
    assert_eq!(ear.last(), None);
    fs::rename(desk.folder.join("away"), &config).unwrap();

    answer(&mut claude, "First.");
    ear.sound();
    ear.silence();
    kill(runs()[0].parse().unwrap());
    answer(&mut claude, "Started again.");
    ear.sound();
    ear.silence();
    assert_eq!(runs().len(), 2);

    fs::write(program.join("mute"), "").unwrap();
    kill(runs()[1].parse().unwrap());
    answer(&mut claude, "Never answered.");
    until("the third voice", || (runs().len() == 3).then_some(()));
    quick("a voice that does not answer");
    claude.send(r#"{"t":"typed","s":"a1"}"#);
    fs::remove_file(program.join("mute")).unwrap();
    kill(runs()[2].parse().unwrap());

    fs::write(program.join("die"), "").unwrap();
    answer(&mut claude, "It dies.");
    until("one more try", || (runs().len() == 5).then_some(()));
    sleep(Duration::from_millis(500));
    answer(&mut claude, "Silent now.");
    sleep(Duration::from_millis(500));
    assert_eq!(runs().len(), 5, "one retry, then silent");
    quick("a voice that dies");

    fs::remove_file(program.join("nr-voice")).unwrap();
    own.ask(r#"{"t":"set","voice":false}"#);
    own.ask(r#"{"t":"set","voice":true}"#);
    assert_eq!(want(&mut claude), (true, false), "off: no text, and missing: still none");
    claude.send(r#"{"t":"state","s":"a1","e":"run"}"#);
    answer(&mut claude, "Nobody to say it.");
    assert_eq!(own.ask(r#"{"t":"get"}"#)["t"], "settings");
    assert!(desk.her.as_mut().unwrap().try_wait().unwrap().is_none(), "she runs");
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn her_mouth_is_shut_while_nothing_is_heard() {
    let (mut desk, ear, program) = voiced("mouth", 1., true);
    fs::write(program.join("slow"), "").unwrap();
    desk.start(&[]);
    let mut claude = harness(&desk, "claude");
    let (mut own, _) = Own::open(&desk);
    let look = |name: &str| {
        sleep(Duration::from_millis(1500));
        let shot = desk.shot();
        desk.keep(&shot, name);
        of_colour(&shot, (HERS.0, HERS.1, HERS.0 + HERS.2, HERS.1 + HERS.3), MOUTH)
    };
    state(&mut claude, "done");
    answer(&mut claude, TWO_PIECES);
    ear.sound();
    ear.silence();
    let between = look("mouth-between");
    claude.send(r#"{"t":"typed","s":"a1"}"#);
    state(&mut claude, "wait");
    let before = look("mouth-before");
    assert!(ear.last().unwrap().elapsed() > Duration::from_millis(1500), "it was to be looked at before the sound");
    own.ask(r#"{"t":"set","voice":false}"#);
    let asking = look("mouth-asking");
    state(&mut claude, "run");
    state(&mut claude, "done");
    let cheering = look("mouth-cheering");
    println!("between {between} cheering {cheering} before {before} asking {asking}");
    assert!(between * 2 < cheering, "between two pieces: {between} of {cheering}");
    assert!(before * 2 < asking, "before the sound: {before} of {asking}");
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn an_approval_is_said_once_and_cuts_what_she_says() {
    let (mut desk, ear, program) = voiced("approval", 2., true);
    fs::write(program.join("log"), "").unwrap();
    let without = desk.shot();
    desk.start(&[]);
    let mut claude = harness(&desk, "claude");
    let (mut own, _) = Own::open(&desk);
    let lines_with = |what: &str| lines(&program.join("asked")).iter().filter(|l| l.contains(what)).count();
    let asked = || lines_with("I need your approval.");
    answer(&mut claude, TWO_PIECES);
    ear.sound();
    let at = Instant::now();
    state(&mut claude, "wait");
    until("the approval to be said", || (asked() == 1).then_some(()));
    ear.silence();
    let lasted = ear.last().unwrap().saturating_duration_since(at);
    assert!(lasted < Duration::from_millis(3000), "what was being said is given up for the two seconds of the question: {lasted:?}");
    desk.card(&without, HERS);
    let mut pi = harness(&desk, "pi");
    state(&mut pi, "wait");
    state(&mut claude, "wait");
    own.ask(r#"{"t":"connect","to":"pi"}"#);
    until("the approval of the other to be said", || (asked() == 2).then_some(()));
    own.ask(r#"{"t":"connect","to":"claude"}"#);
    sleep(Duration::from_millis(1000));
    assert_eq!(asked(), 2, "once for each approval");
    ear.silence();
    state(&mut claude, "run");
    state(&mut claude, "wait");
    until("the next approval to be said", || (asked() == 3).then_some(()));
    ear.sound();
    let at = Instant::now();
    state(&mut claude, "run");
    sleep(Duration::from_millis(800));
    assert!(ear.last().unwrap().saturating_duration_since(at) < Duration::from_millis(200), "answered, she stops asking");
    own.ask(r#"{"t":"set","hidden":true}"#);
    state(&mut claude, "wait");
    sleep(Duration::from_millis(800));
    assert_eq!(asked(), 3, "not while hidden");
    own.ask(r#"{"t":"set","hidden":false}"#);
    until("the approval to be said once she is seen", || (asked() == 4).then_some(()));
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn a_session_that_closes_lets_her_finish() {
    let (mut desk, ear, _) = voiced("close", 4., true);
    let without = desk.shot();
    desk.start(&[]);
    let mut claude = harness(&desk, "claude");
    let (mut own, _) = Own::open(&desk);
    let goes_on = |ear: &Ear, what: &str| {
        sleep(Duration::from_millis(1200));
        assert!(ear.hears(), "{what}: she goes on");
    };
    answer(&mut claude, "Said to its end.");
    ear.sound();
    claude.send(r#"{"t":"close","s":"a1"}"#);
    goes_on(&ear, "the session closed");
    desk.card(&without, HERS);
    ear.silence();
    claude.send(r#"{"t":"open","s":"a1","name":"my-project"}"#);
    answer(&mut claude, "Said to its end too.");
    ear.sound();
    drop(claude);
    goes_on(&ear, "the harness left");
    let at = Instant::now();
    own.ask(r#"{"t":"set","hidden":true}"#);
    sleep(Duration::from_millis(800));
    assert!(ear.last().unwrap().saturating_duration_since(at) < Duration::from_millis(200), "hidden, she stops");
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn the_sound_server_gone_costs_nothing_and_her_bubble_closes() {
    let (mut desk, ear, _) = voiced("lost", 30., true);
    let without = desk.shot();
    desk.start(&[]);
    let mut claude = harness(&desk, "claude");
    answer(&mut claude, "Look.");
    ear.sound();
    desk.card(&without, HERS);
    let mut server = desk.sound.take().unwrap();
    server.kill().unwrap();
    server.wait().unwrap();
    sleep(Duration::from_millis(500));
    let before = worked(desk.holder());
    sleep(Duration::from_secs(3));
    let took = worked(desk.holder()) - before;
    assert!(took < 100, "{took} hundredths of a second in three seconds");
    desk.no_card(&without, HERS);
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn a_voice_that_does_not_work_is_told_in_a_bubble() {
    let (mut desk, _ear, program) = voiced("gave", 0.2, false);
    fs::write(program.join("die"), "").unwrap();
    let without = desk.shot();
    desk.start(&[]);
    desk.seen(&without, HERS);
    let (mut own, _) = Own::open(&desk);
    own.ask(r#"{"t":"set","voice":true}"#);
    let note = desk.card(&without, HERS);
    assert_eq!(lines(&program.join("runs")).len(), 2);
    desk.click((note.0 + note.2) / 2, (note.1 + note.3) / 2);
    desk.no_card(&without, HERS);
    own.ask(r#"{"t":"set","voice":false}"#);
    fs::remove_dir_all(desk.folder.join("home/.local/share/netrunner/speech")).unwrap();
    own.ask(r#"{"t":"set","voice":true}"#);
    desk.card(&without, HERS);
    assert_eq!(lines(&program.join("runs")).len(), 2, "no voice without its files");
}

const LISTENING: &str = r#"{"size":320,"place":[640,720],"listen":true}"#;

fn pactl(desk: &Desk, words: &str) -> String {
    let out = desk.command("pactl").args(words.split_whitespace()).output().expect("pactl in PATH");
    assert!(out.status.success(), "{}", String::from_utf8_lossy(&out.stderr));
    String::from_utf8_lossy(&out.stdout).into_owned()
}
fn mics(desk: &Desk) -> usize {
    let sources = pactl(desk, "list short sources");
    let ours = sources.lines().find(|l| l.split('\t').nth(1) == Some("test.monitor")).and_then(|l| l.split('\t').next()).expect("the sink's monitor").to_string();
    pactl(desk, "list short source-outputs").lines().filter(|l| l.contains("protocol-native.c") && l.split('\t').nth(1) != Some(&ours)).count()
}
#[track_caller]
fn until_mics(desk: &Desk, n: usize) { until(&format!("{n} open microphones"), || (mics(desk) == n).then_some(())); }
#[track_caller]
fn never_opens(desk: &Desk, for_so_long: Duration) {
    let begin = Instant::now();
    while begin.elapsed() < for_so_long { assert_eq!(mics(desk), 0, "the microphone is open"); }
}
fn hears_next(program: &Path, words: &str) {
    let (pipe, words) = (program.join("words"), format!("{words}\n"));
    std::thread::spawn(move || fs::write(pipe, words).unwrap());
}
fn pasted(desk: &Desk) -> String { String::from_utf8_lossy(&desk.command("wl-paste").arg("-n").output().expect("wl-paste in PATH").stdout).into_owned() }
fn copied(desk: &Desk) -> String {
    until("words to copy", || { desk.say("copy"); Some(pasted(desk)).filter(|p| !p.is_empty()) })
}
const SIGN: (i32, i32) = (480 + 321 - 24, 720 - 24);
fn redness(shot: &Shot) -> usize { of_colour(shot, (HERS.0, HERS.1 + HERS.3 - 70, HERS.0 + HERS.2, HERS.1 + HERS.3), [200, 30, 54]) }

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn the_microphone_is_closed_but_while_you_hold() {
    let (mut desk, _ear, program) = voiced_as("closed", 0.2, LISTENING);
    let without = desk.shot();
    desk.start(&[]);
    desk.seen_at_all(&without, HERS);
    let (mut own, now) = Own::open(&desk);
    assert_eq!(now["listen"], true);
    let named = until("the microphones to be named", || Some(own.ask(r#"{"t":"get"}"#)).filter(|n| n["mics"].as_array().is_some_and(|m| !m.is_empty())));
    assert!(named["mics"].as_array().unwrap().iter().all(|m| !m[0].as_str().unwrap().ends_with(".monitor")) && named["mics"].to_string().contains("\"mic\""), "{named}");
    never_opens(&desk, Duration::from_secs(1));
    let _claude = harness(&desk, "claude");
    never_opens(&desk, Duration::from_millis(500));
    assert_eq!(redness(&desk.shot()), 0);
    desk.keep(&desk.shot(), "listen-1-sign");

    assert_eq!(desk.say("talk"), (true, String::new()));
    until_mics(&desk, 1);
    sleep(Duration::from_millis(400));
    assert!(redness(&desk.shot()) > 100, "her sign says so");
    desk.keep(&desk.shot(), "listen-2-listening");
    sleep(Duration::from_millis(800));
    assert_eq!(desk.say("talk"), (true, String::new()), "a second one changes nothing");
    assert_eq!(mics(&desk), 1);
    hears_next(&program, "Fix the login page.");
    assert_eq!(desk.say("talk end"), (true, String::new()));
    until_mics(&desk, 0);
    assert_eq!(desk.say("talk end"), (true, String::new()), "without a talk it does nothing");
    never_opens(&desk, Duration::from_millis(500));
    assert_eq!(redness(&desk.shot()), 0);
    assert_eq!(copied(&desk), "Fix the login page.");
    let samples: usize = lines(&program.join("sound"))[0].parse().unwrap();
    assert!(samples > 16_000 * 4 * 3 / 4, "all of it since the first, three quarters of a second at least: {samples}");

    desk.point(SIGN.0, SIGN.1, None);
    sleep(Duration::from_millis(300));
    desk.point(SIGN.0, SIGN.1, Some(ButtonState::Pressed));
    until_mics(&desk, 1);
    desk.point(SIGN.0 - 300, SIGN.1 - 300, None);
    sleep(Duration::from_millis(600));
    assert_eq!(mics(&desk), 1, "held, wherever the pointer goes");
    hears_next(&program, "By the mouse.");
    desk.point(SIGN.0 - 300, SIGN.1 - 300, Some(ButtonState::Released));
    until_mics(&desk, 0);

    writeln!(own.out, r#"{{"t":"test"}}"#).unwrap();
    until_mics(&desk, 1);
    until("a level", || (own.hear()["t"] == "level").then_some(()));
    writeln!(own.out, r#"{{"t":"test","end":true}}"#).unwrap();
    until_mics(&desk, 0);
    let (mut held, _) = Own::open(&desk);
    writeln!(held.out, r#"{{"t":"test"}}"#).unwrap();
    until_mics(&desk, 1);
    drop(held);
    until_mics(&desk, 0);

    assert_eq!(desk.say("talk"), (true, String::new()));
    until_mics(&desk, 1);
    sleep(Duration::from_millis(400));
    let ears = lines(&program.join("runs"));
    hears_next(&program, "Kept all the same.");
    let at = Instant::now();
    for pid in &ears { kill(pid.parse().unwrap()); }
    until_mics(&desk, 0);
    assert!(at.elapsed() < Duration::from_secs(2), "{:?}", at.elapsed());

    assert_eq!(desk.say("listen off"), (true, String::new()));
    let (went, said) = desk.say("talk");
    assert!(!went && said.contains("microphone is off"), "{said}");
    never_opens(&desk, Duration::from_secs(1));
    let log = fs::read_to_string(desk.folder.join("her.log")).unwrap_or_default();
    assert!(!log.contains("panicked"), "{log}");
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn without_her_sign_there_is_no_microphone() {
    let (mut desk, _ear, program) = voiced_as("unseen", 0.2, LISTENING);
    let without = desk.shot();
    desk.start(&[]);
    desk.seen_at_all(&without, HERS);
    let _claude = harness(&desk, "claude");

    assert_eq!(desk.say("hide"), (true, String::new()));
    let (went, said) = desk.say("talk");
    assert!(!went && said.contains("hidden"), "{said}");
    never_opens(&desk, Duration::from_secs(1));
    assert_eq!(desk.say("show"), (true, String::new()));

    assert_eq!(desk.say("talk"), (true, String::new()));
    until_mics(&desk, 1);
    let at = Instant::now();
    assert_eq!(desk.say("hide"), (true, String::new()));
    until_mics(&desk, 0);
    assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
    assert_eq!(desk.say("show"), (true, String::new()));
    assert_eq!(desk.say("talk end"), (true, String::new()));
    assert!(!program.join("sound").exists(), "nothing was handed on to be heard");

    let under = |desk: &Desk, on: &str| { desk.swaymsg(&["focus", "output", "HEADLESS-1"]); desk.swaymsg(&["[app_id=\"wev\" workspace=__focused__]", "fullscreen", on]); };
    under(&desk, "enable");
    sleep(Duration::from_millis(500));
    let full = desk.shot();
    assert_eq!(desk.say("talk"), (true, String::new()));
    until_mics(&desk, 1);
    assert!(desk.shot().hers(&full).len() > 1000, "seen above the window");
    hears_next(&program, "Above it all.");
    assert_eq!(desk.say("talk end"), (true, String::new()));
    until_mics(&desk, 0);
    until("her to be covered again", || (desk.shot().hers(&full).len() < 100).then_some(()));
    under(&desk, "disable");

    let power = |desk: &Desk, on: &str| { desk.swaymsg(&["output", "HEADLESS-1", "power", on]); };
    power(&desk, "off");
    sleep(Duration::from_millis(500));
    assert_eq!(desk.say("talk"), (true, String::new()));
    never_opens(&desk, Duration::from_millis(1500));
    power(&desk, "on");
    never_opens(&desk, Duration::from_millis(800));
    assert_eq!(desk.say("talk"), (true, String::new()));
    until_mics(&desk, 1);
    hears_next(&program, "Gone dark.");
    let at = Instant::now();
    power(&desk, "off");
    until_mics(&desk, 0);
    assert!(at.elapsed() < Duration::from_millis(2600), "{:?}", at.elapsed());
    power(&desk, "on");
    until("the words to be asked for", || (lines(&program.join("sound")).len() == 2).then_some(()));
    sleep(Duration::from_millis(300));

    assert_eq!(desk.say("talk"), (true, String::new()));
    until_mics(&desk, 1);
    hears_next(&program, "No monitor left.");
    for output in ["HEADLESS-1", "HEADLESS-2"] { desk.swaymsg(&["output", output, "disable"]); }
    until_mics(&desk, 0);
    let _ = desk.say("talk");
    never_opens(&desk, Duration::from_secs(1));
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE, and takes a minute: see the top of tests/screen.rs"]
fn after_sixty_seconds_the_microphone_closes_by_itself() {
    let (mut desk, _ear, program) = voiced_as("minute", 0.2, LISTENING);
    let without = desk.shot();
    desk.start(&[]);
    desk.seen_at_all(&without, HERS);
    let _claude = harness(&desk, "claude");
    hears_next(&program, "A very long wish.");
    assert_eq!(desk.say("talk"), (true, String::new()));
    until_mics(&desk, 1);
    let at = Instant::now();
    sleep(Duration::from_secs(58));
    assert_eq!(mics(&desk), 1, "still open just before");
    until_mics(&desk, 0);
    assert!((Duration::from_secs(59)..Duration::from_secs(62)).contains(&at.elapsed()), "{:?}", at.elapsed());
    never_opens(&desk, Duration::from_secs(1));
    assert_eq!(copied(&desk), "A very long wish.", "kept, as you did not let go");
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn talking_stops_her_and_the_words_stay_until_copied() {
    let (mut desk, ear, program) = voiced_as("heard", 3., r#"{"size":320,"place":[640,720],"listen":true,"voice":true}"#);
    fs::write(program.join("log"), "").unwrap();
    let without = desk.shot();
    desk.start(&[]);
    desk.seen_at_all(&without, HERS);
    let mut claude = harness(&desk, "claude");
    let told = her_lines(&mut claude);
    answer(&mut claude, TWO_PIECES);
    ear.sound();
    let at = Instant::now();
    assert_eq!(desk.say("talk"), (true, String::new()));
    until_mics(&desk, 1);
    sleep(Duration::from_millis(700));
    let last = ear.last().unwrap().saturating_duration_since(at);
    assert!(last < Duration::from_millis(200), "she stops as you begin: {last:?}");
    answer(&mut claude, "Another answer.");
    state(&mut claude, "wait");
    sleep(Duration::from_millis(800));
    assert!(!ear.hears());
    assert!(!lines(&program.join("asked")).iter().any(|l| l.contains("Another answer") || l.contains("I need your approval")));
    state(&mut claude, "run");
    const SECRET: &str = "marmoset-7411";
    hears_next(&program, &format!("Call it {SECRET} and nothing else."));
    assert_eq!(desk.say("talk end"), (true, String::new()));
    until_mics(&desk, 0);
    let id = prompted(&told).1;
    took(&mut claude, id, "no");
    sleep(Duration::from_millis(500));
    let card = desk.card(&without, HERS);
    let shot = desk.shot();
    desk.keep(&shot, "listen-3-heard");
    assert!(card.3 <= HERS.1, "her bubble, above her: {card:?}");
    sleep(Duration::from_secs(9));
    assert_eq!(desk.card(&without, HERS), card, "it stays until you take it");

    assert_eq!(pasted(&desk), "");
    desk.click((card.0 + card.2) / 2, card.3 - 16 - 15);
    until("the words on the clipboard", || pasted(&desk).contains(SECRET).then_some(()));
    assert_eq!(pasted(&desk), format!("Call it {SECRET} and nothing else."));

    assert_eq!(holding(&desk.folder, SECRET), Vec::<PathBuf>::new());
    let rt = desk.rt().display().to_string();
    for process in fs::read_dir("/proc").unwrap().filter_map(|p| p.ok()?.file_name().to_str()?.parse::<u32>().ok()) {
        let read = |file: &str| String::from_utf8_lossy(&fs::read(format!("/proc/{process}/{file}")).unwrap_or_default()).into_owned();
        if read("environ").contains(&rt) { assert!(!read("cmdline").contains(SECRET) && !read("environ").contains(SECRET), "{process}"); }
    }
}

fn her_lines(link: &mut Link) -> std::sync::mpsc::Receiver<serde_json::Value> {
    let (tell, told) = std::sync::mpsc::channel();
    let out = link.out.take().unwrap();
    std::thread::spawn(move || { for line in out.lines().map_while(Result::ok) { if let Ok(value) = serde_json::from_str(&line) && tell.send(value).is_err() { break; } } });
    told
}
fn prompt_within(told: &std::sync::mpsc::Receiver<serde_json::Value>, long: Duration) -> Option<(String, u64, String)> {
    let end = Instant::now() + long;
    loop {
        let line = told.recv_timeout(end.saturating_duration_since(Instant::now())).ok()?;
        if line["t"] != "prompt" { continue; }
        let text = line["text"].as_str().unwrap();
        let words = text.strip_suffix("\n\n(Spoken: this is speech-to-text and may hold mistakes.)").unwrap_or_else(|| panic!("no note: {text}"));
        return Some((line["s"].as_str().unwrap().into(), line["id"].as_u64().unwrap(), words.into()));
    }
}
#[track_caller]
fn prompted(told: &std::sync::mpsc::Receiver<serde_json::Value>) -> (String, u64, String) { prompt_within(told, Duration::from_secs(10)).expect("a prompt") }
#[track_caller]
fn no_prompt(told: &std::sync::mpsc::Receiver<serde_json::Value>) { assert_eq!(prompt_within(told, Duration::from_millis(1200)), None); }
#[track_caller]
fn spoken(desk: &Desk, program: &Path, words: &str, during: impl FnOnce()) {
    hears_next(program, words);
    assert_eq!(desk.say("talk"), (true, String::new()));
    until_mics(desk, 1);
    during();
    sleep(Duration::from_millis(700));
    assert_eq!(desk.say("talk end"), (true, String::new()));
    until_mics(desk, 0);
}
fn still_kept(desk: &Desk) -> String {
    sleep(Duration::from_millis(400));
    assert!(desk.command("wl-copy").arg("--clear").status().expect("wl-copy in PATH").success());
    desk.say("copy");
    sleep(Duration::from_millis(400));
    pasted(desk)
}
fn took(link: &mut Link, id: u64, how: &str) { link.send(&serde_json::json!({"t":"took","id":id,"how":how}).to_string()); }

fn listening_to(name: &str) -> (Desk, Ear, PathBuf) {
    let (mut desk, ear, program) = voiced_as(name, 0.2, LISTENING);
    let without = desk.shot();
    desk.start(&[]);
    desk.seen_at_all(&without, HERS);
    (desk, ear, program)
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn words_go_only_to_the_session_she_follows() {
    let (desk, _ear, program) = listening_to("follows");
    let mut claude = harness(&desk, "claude");
    claude.send(r#"{"t":"open","s":"b2","name":"other-project"}"#);
    claude.send(r#"{"t":"typed","s":"a1"}"#);
    let to_claude = her_lines(&mut claude);
    let mut pi = harness(&desk, "pi");
    let to_pi = her_lines(&mut pi);
    let (mut own, _) = Own::open(&desk);
    const SECRET: &str = "marmoset-7411";

    spoken(&desk, &program, &format!("Name it {SECRET}."), || {});
    let (s, id, words) = prompted(&to_claude);
    assert_eq!((s.as_str(), words), ("a1", format!("Name it {SECRET}.")));
    no_prompt(&to_pi);
    took(&mut claude, id, "sent");

    spoken(&desk, &program, "Typed elsewhere meanwhile.", || claude.send(r#"{"t":"typed","s":"b2"}"#));
    let (s, id, _) = prompted(&to_claude);
    assert_eq!(s, "a1", "the one her sign named");
    took(&mut claude, id, "steered");

    spoken(&desk, &program, "Another harness meanwhile.", || { own.ask(r#"{"t":"connect","to":"pi"}"#); });
    let (s, id, words) = prompted(&to_claude);
    assert_eq!((s.as_str(), words.as_str()), ("b2", "Another harness meanwhile."));
    no_prompt(&to_pi);
    took(&mut claude, id, "sent");
    own.ask(r#"{"t":"connect","to":"claude"}"#);

    spoken(&desk, &program, "A newer session opens meanwhile.", || claude.send(r#"{"t":"open","s":"c3","name":"third"}"#));
    let (s, id, _) = prompted(&to_claude);
    assert_eq!(s, "b2", "the one you began to talk to");
    took(&mut claude, id, "sent");
    assert_eq!(still_kept(&desk), "");

    spoken(&desk, &program, "It asks meanwhile.", || { claude.send(r#"{"t":"state","s":"b2","e":"wait"}"#); claude.send(r#"{"t":"typed","s":"a1"}"#); });
    no_prompt(&to_claude);
    assert_eq!(still_kept(&desk), "It asks meanwhile.");
    claude.send(r#"{"t":"state","s":"b2","e":"run"}"#);
    claude.send(r#"{"t":"typed","s":"b2"}"#);

    spoken(&desk, &program, "Its session closes meanwhile.", || claude.send(r#"{"t":"close","s":"b2"}"#));
    no_prompt(&to_claude);
    no_prompt(&to_pi);
    assert_eq!(still_kept(&desk), "Its session closes meanwhile.");

    assert_eq!(holding(&desk.folder, SECRET), Vec::<PathBuf>::new());
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn what_a_harness_says_it_took() {
    let (desk, _ear, program) = listening_to("took");
    let mut claude = harness(&desk, "claude");
    let told = her_lines(&mut claude);
    let mut pi = harness(&desk, "pi");
    let say = |words: &str| { spoken(&desk, &program, words, || {}); prompted(&told).1 };

    for how in ["sent", "steered", "box"] { let id = say(how); took(&mut claude, id, how); }
    sleep(Duration::from_secs(6));
    assert_eq!(still_kept(&desk), "", "taken, or in the box: nothing to copy");

    for how in ["no", "perhaps"] {
        let id = say(how);
        took(&mut claude, id, how);
        assert_eq!(still_kept(&desk), how);
    }

    let id = say("nobody answers");
    took(&mut claude, id + 100, "sent");
    took(&mut pi, id, "sent");
    let at = Instant::now();
    assert_eq!(still_kept(&desk), "", "not before five seconds");
    sleep(Duration::from_millis(5500).saturating_sub(at.elapsed()));
    assert_eq!(still_kept(&desk), "nobody answers");

    say("the link ends");
    drop(claude);
    assert_eq!(still_kept(&desk), "the link ends");
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn no_spoken_word_answers_an_approval() {
    let (desk, _ear, program) = listening_to("approve");
    let mut claude = harness(&desk, "claude");
    let told = her_lines(&mut claude);
    state(&mut claude, "wait");
    for words in ["Yes.", "No.", "Yeah, go ahead.", "Stop."] {
        spoken(&desk, &program, words, || {});
        no_prompt(&told);
        assert_eq!(still_kept(&desk), "", "{words} is dropped");
    }
    spoken(&desk, &program, "Yes.", || state(&mut claude, "run"));
    no_prompt(&told);
    assert_eq!(still_kept(&desk), "");
    spoken(&desk, &program, "Stop.", || {});
    no_prompt(&told);
    state(&mut claude, "wait");
    spoken(&desk, &program, "Fix the login too.", || {});
    no_prompt(&told);
    assert_eq!(still_kept(&desk), "Fix the login too.", "other words are not sent either, and not lost");
    state(&mut claude, "run");
    spoken(&desk, &program, "Now this.", || {});
    assert_eq!(prompted(&told).2, "Now this.");
}

#[test]
#[ignore = "needs sway, pulseaudio, ALSA_PULSE and dbus-daemon: see the top of tests/screen.rs"]
fn she_stops_freebuff_on_her_way_out() {
    let bus = a11y::Bus::open("leave", true);
    let freebuff = bus.start("freebuff", 1, false);
    let (mut desk, _ear, _program) = voiced_as("leaving", 0.2, LISTENING);
    let pressed = |n: u32| until(&format!("{n} presses"), || (freebuff.pressed() == [n]).then_some(()));
    for (n, by_signal) in [(1, false), (3, true)] {
        let without = desk.shot();
        let mut her = desk.petrunner_command();
        desk.her = Some(her.env("DBUS_SESSION_BUS_ADDRESS", &bus.address).stdout(log(&desk.folder, "her.log")).stderr(log(&desk.folder, "her.log")).spawn().unwrap());
        desk.seen_at_all(&without, HERS);
        let _link = harness(&desk, "freebuff");
        assert_eq!(desk.say("talk"), (true, String::new()));
        pressed(n);
        if by_signal { kill(desk.her.as_ref().unwrap().id()); } else { assert!(desk.say("quit").0); }
        let her = desk.her.as_mut().unwrap();
        assert!(until("her to end", || her.try_wait().unwrap()).success());
        assert_eq!(freebuff.pressed(), [n + 1]);
        desk.her = None;
    }
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn losing_her_monitor_ends_listening() {
    for by_hand in [false, true] {
        let (mut desk, _ear, program) = listening_to(if by_hand { "pulled-held" } else { "pulled" });
        let _claude = harness(&desk, "claude");
        hears_next(&program, "Half said.");
        if by_hand {
            desk.point(SIGN.0, SIGN.1, None);
            sleep(Duration::from_millis(200));
            desk.point(SIGN.0, SIGN.1, Some(ButtonState::Pressed));
        } else {
            assert_eq!(desk.say("talk"), (true, String::new()));
        }
        until_mics(&desk, 1);
        let at = Instant::now();
        desk.swaymsg(&["output", "HEADLESS-1", "disable"]);
        until_mics(&desk, 0);
        assert!(at.elapsed() < Duration::from_secs(1), "{:?}", at.elapsed());
        never_opens(&desk, Duration::from_millis(500));
    }
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn without_sound_she_says_so_once() {
    let (mut desk, ear, _program) = voiced_as("mute", 3., r#"{"size":320,"place":[640,720],"voice":true}"#);
    let without = desk.shot();
    desk.start(&[]);
    desk.seen_at_all(&without, HERS);
    let mut claude = harness(&desk, "claude");
    let tall = |card: (i32, i32, i32, i32)| card.3 - card.1;
    answer(&mut claude, TWO_PIECES);
    ear.sound();
    let answered = tall(desk.card(&without, HERS));
    let server = desk.sound.as_mut().unwrap();
    server.kill().unwrap();
    server.wait().unwrap();
    until("her to say that she has no sound", || Some(()).filter(|_| tall(desk.card(&without, HERS)) < answered / 2));
    sleep(Duration::from_secs(9));
    answer(&mut claude, TWO_PIECES);
    sleep(Duration::from_secs(2));
    assert!(tall(desk.card(&without, HERS)) > answered / 2, "told once, then her answer again");
}

#[test]
#[ignore = "needs sway, pulseaudio and ALSA_PULSE: see the top of tests/screen.rs"]
fn kept_words_do_not_cover_an_approval() {
    let (mut desk, _ear, program) = voiced_as("cover", 0.2, LISTENING);
    let without = desk.shot();
    desk.start(&[]);
    desk.seen_at_all(&without, HERS);
    let mut claude = harness(&desk, "claude");
    state(&mut claude, "wait");
    let approval = desk.card(&without, HERS);
    spoken(&desk, &program, "Then fix the login and the tests and everything that goes with them.", || {});
    sleep(Duration::from_millis(500));
    assert_eq!(desk.card(&without, HERS), approval);
    state(&mut claude, "run");
    sleep(Duration::from_millis(500));
    assert_ne!(desk.card(&without, HERS), approval, "her kept words come back");
    assert_eq!(still_kept(&desk), "Then fix the login and the tests and everything that goes with them.");
}

#[test]
#[ignore = "needs sway, pulseaudio, ALSA_PULSE and dbus-daemon: see the top of tests/screen.rs"]
fn for_freebuff_its_own_button_is_pressed() {
    let bus = a11y::Bus::open("talk", true);
    let freebuff = bus.start("freebuff", 1, false);
    let (mut desk, _ear, program) = voiced_as("freebuff", 0.2, LISTENING);
    let without = desk.shot();
    let mut her = desk.petrunner_command();
    desk.her = Some(her.env("DBUS_SESSION_BUS_ADDRESS", &bus.address).stdout(log(&desk.folder, "her.log")).stderr(log(&desk.folder, "her.log")).spawn().unwrap());
    desk.seen_at_all(&without, HERS);
    let mut link = harness(&desk, "freebuff");
    let told = her_lines(&mut link);
    let pressed = |n: u32| until(&format!("{n} presses"), || (freebuff.pressed() == [n]).then_some(()));

    assert_eq!(desk.say("talk"), (true, String::new()));
    pressed(1);
    never_opens(&desk, Duration::from_secs(1));
    let listens = desk.card(&without, HERS);
    state(&mut link, "wait");
    sleep(Duration::from_millis(500));
    assert_ne!(desk.card(&without, HERS), listens, "the approval shows while Freebuff listens");
    state(&mut link, "run");
    assert_eq!(desk.say("talk end"), (true, String::new()));
    pressed(2);
    never_opens(&desk, Duration::from_millis(500));
    assert_eq!(desk.say("talk"), (true, String::new()));
    assert_eq!(desk.say("talk end"), (true, String::new()));
    pressed(4);
    never_opens(&desk, Duration::from_millis(500));
    assert_eq!(desk.say("talk"), (true, String::new()));
    pressed(5);
    assert_eq!(desk.say("hide"), (true, String::new()));
    pressed(6);
    assert_eq!(desk.say("show"), (true, String::new()));
    assert!(!program.join("sound").exists());

    let reads = |name: &str| freebuff.change(a11y::TOGGLE, 0, |button| (button.real, button.told) = (name.into(), name.into()));
    for (n, meanwhile) in [(7, "Cancel microphone request"), (9, "Start dictation")] {
        assert_eq!(desk.say("talk"), (true, String::new()));
        pressed(n);
        reads(meanwhile);
        assert_eq!(desk.say("talk end"), (true, String::new()));
        sleep(Duration::from_millis(1200));
        assert_eq!(freebuff.pressed(), [n], "{meanwhile}: nothing that could start it");
        reads("Stop dictation");
        pressed(n + 1);
        sleep(Duration::from_millis(500));
    }

    bus.gone();
    spoken(&desk, &program, "Typed by me then.", || {});
    no_prompt(&told);
    assert_eq!(still_kept(&desk), "Typed by me then.");
    assert_eq!(freebuff.pressed(), [10]);
}
