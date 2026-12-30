#[cfg(not(target_os = "macos"))]
fn main() {}

#[cfg(target_os = "macos")]
fn main() { mac::run() }

#[cfg(target_os = "macos")]
mod mac {
    use objc2::rc::{Retained, autoreleasepool};
    use objc2::runtime::AnyObject;
    use objc2::{MainThreadMarker, MainThreadOnly};
    use objc2_app_kit::{NSApplication, NSApplicationActivationPolicy, NSBackingStoreType, NSColor, NSEventMask, NSEventType, NSRunningApplication, NSScreen, NSWindow, NSWindowStyleMask, NSWorkspace};
    use objc2_core_graphics::{CGEvent, CGEventTapLocation, CGEventType, CGMouseButton, CGWindowListCopyWindowInfo, CGWindowListOption};
    use objc2_foundation::{NSArray, NSDate, NSDefaultRunLoopMode, NSDictionary, NSNumber, NSPoint, NSString};
    use std::fs;
    use std::io::{BufRead, BufReader, Write};
    use std::path::{Path, PathBuf};
    use std::process::{Child, Command, Stdio};
    use std::sync::mpsc;
    use std::time::{Duration, Instant};

    #[derive(Clone, Copy, PartialEq, Debug)]
    struct Seen { x: f64, y: f64, w: f64, h: f64, pid: i32 }

    struct Shot { w: usize, h: usize, scale: f64, pixels: Vec<u8> }
    impl Shot {
        fn differs(&self, o: &Shot, x: f64, y: f64) -> bool {
            let (x, y) = ((x * self.scale) as usize, (y * self.scale) as usize);
            if x >= self.w || y >= self.h { return false; }
            let i = (y * self.w + x) * 4;
            (0..3).any(|c| self.pixels[i + c].abs_diff(o.pixels[i + c]) > 24)
        }
    }

    struct Desk { mtm: MainThreadMarker, app: Retained<NSApplication>, ground: Retained<NSWindow>, clicks: usize, home: PathBuf, out: PathBuf, her: PathBuf, width: f64, failed: Vec<String> }

    fn number(of: &NSDictionary<NSString, AnyObject>, key: &str) -> Option<f64> {
        of.objectForKey(&NSString::from_str(key))?.downcast::<NSNumber>().ok().map(|n| n.doubleValue())
    }

    fn windows(title: &str) -> Vec<Seen> {
        autoreleasepool(|_| {
            let Some(all) = CGWindowListCopyWindowInfo(CGWindowListOption::OptionOnScreenOnly, 0) else { return vec![] };
            let all: &NSArray<NSDictionary<NSString, AnyObject>> = unsafe { &*(&*all as *const _ as *const NSArray<NSDictionary<NSString, AnyObject>>) };
            all.iter().filter_map(|w| {
                let name = w.objectForKey(&NSString::from_str("kCGWindowName"))?.downcast::<NSString>().ok()?.to_string();
                let pid = number(&w, "kCGWindowOwnerPID")? as i32;
                if name != title || pid == std::process::id() as i32 { return None; }
                let bounds = w.objectForKey(&NSString::from_str("kCGWindowBounds"))?.downcast::<NSDictionary>().ok()?;
                let bounds: &NSDictionary<NSString, AnyObject> = unsafe { &*(&*bounds as *const NSDictionary as *const NSDictionary<NSString, AnyObject>) };
                Some(Seen { x: number(bounds, "X")?, y: number(bounds, "Y")?, w: number(bounds, "Width")?, h: number(bounds, "Height")?, pid })
            }).collect()
        })
    }

    impl Desk {
        fn wait(&mut self, time: Duration) {
            let end = Instant::now() + time;
            loop {
                autoreleasepool(|_| {
                    let until = NSDate::dateWithTimeIntervalSinceNow(0.05);
                    let mode = unsafe { NSDefaultRunLoopMode };
                    if let Some(event) = self.app.nextEventMatchingMask_untilDate_inMode_dequeue(NSEventMask::Any, Some(&until), mode, true) {
                        let press = [NSEventType::LeftMouseDown, NSEventType::RightMouseDown].contains(&event.r#type());
                        if press && event.windowNumber() == self.ground.windowNumber() { self.clicks += 1; }
                        self.app.sendEvent(&event);
                    }
                });
                if Instant::now() >= end { return; }
            }
        }
        #[track_caller]
        fn until<T>(&mut self, what: &str, mut look: impl FnMut() -> Option<T>) -> T {
            let end = Instant::now() + Duration::from_secs(40);
            loop {
                if let Some(found) = look() { return found; }
                if Instant::now() >= end {
                    self.keep("failed");
                    panic!("waited for {what}");
                }
                self.wait(Duration::from_millis(200));
            }
        }
        #[track_caller]
        fn shown(&mut self, title: &str) -> Seen {
            let mut before = None;
            self.until(&format!("{title} to be shown"), || {
                let now = windows(title).first().copied().filter(|w| w.w > 1.);
                let same = now.is_some() && now == before;
                before = now;
                now.filter(|_| same)
            })
        }
        #[track_caller]
        fn gone(&mut self, title: &str) { self.until(&format!("{title} to go"), || windows(title).is_empty().then_some(())) }

        fn keep(&mut self, name: &str) {
            self.wait(Duration::from_millis(800));
            let done = Command::new("screencapture").args(["-x", "-C"]).arg(self.out.join(format!("{name}.png"))).status();
            if !done.is_ok_and(|s| s.success()) { eprintln!("no picture: {name}"); }
        }
        fn picture(&mut self) -> Shot {
            self.wait(Duration::from_millis(1500));
            let file = self.home.join("shot.bmp");
            assert!(Command::new("screencapture").args(["-x", "-t", "bmp"]).arg(&file).status().unwrap().success(), "no picture of the screen");
            let all = fs::read(&file).unwrap();
            let number = |at: usize| i32::from_le_bytes(all[at..at + 4].try_into().unwrap());
            let (from, w, h, bits) = (number(10) as usize, number(18) as usize, number(22), u16::from_le_bytes([all[28], all[29]]) as usize);
            assert!(bits == 32 || bits == 24, "{bits} bits");
            let (step, high) = (bits / 8, h.unsigned_abs() as usize);
            let line = (w * step).div_ceil(4) * 4;
            let mut pixels = vec![255; w * high * 4];
            for y in 0..high {
                let row = from + line * if h < 0 { y } else { high - 1 - y };
                for x in 0..w { pixels[(y * w + x) * 4..][..3].copy_from_slice(&all[row + x * step..][..3]); }
            }
            Shot { w, h: high, scale: w as f64 / self.width, pixels }
        }

        fn mouse(&mut self, kind: CGEventType, (x, y): (f64, f64), button: CGMouseButton) {
            let event = CGEvent::new_mouse_event(None, kind, NSPoint::new(x, y), button).expect("an event");
            CGEvent::post(CGEventTapLocation::HIDEventTap, Some(&event));
            self.wait(Duration::from_millis(60));
        }
        fn point(&mut self, at: (f64, f64)) { self.mouse(CGEventType::MouseMoved, at, CGMouseButton::Left); }
        fn click(&mut self, at: (f64, f64), right: bool) -> usize {
            self.point(at);
            self.wait(Duration::from_millis(400));
            let before = self.clicks;
            let (down, up, button) = if right { (CGEventType::RightMouseDown, CGEventType::RightMouseUp, CGMouseButton::Right) } else { (CGEventType::LeftMouseDown, CGEventType::LeftMouseUp, CGMouseButton::Left) };
            self.mouse(down, at, button);
            self.mouse(up, at, button);
            self.wait(Duration::from_millis(700));
            self.clicks - before
        }
        fn drag(&mut self, from: (f64, f64), to: (f64, f64)) {
            self.point(from);
            self.wait(Duration::from_millis(400));
            self.mouse(CGEventType::LeftMouseDown, from, CGMouseButton::Left);
            for n in 1..=20 {
                let n = n as f64 / 20.;
                self.mouse(CGEventType::LeftMouseDragged, (from.0 + (to.0 - from.0) * n, from.1 + (to.1 - from.1) * n), CGMouseButton::Left);
            }
            self.mouse(CGEventType::LeftMouseUp, to, CGMouseButton::Left);
            self.wait(Duration::from_millis(700));
        }
        fn ground(&mut self, grey: (f64, f64, f64)) {
            self.ground.setBackgroundColor(Some(&NSColor::colorWithSRGBRed_green_blue_alpha(grey.0, grey.1, grey.2, 1.)));
            self.ground.display();
            self.wait(Duration::from_millis(500));
        }

        fn check(&mut self, holds: bool, what: String) {
            if !holds {
                eprintln!("FAIL: {what}");
                self.keep(&format!("fail-{}", self.failed.len()));
                self.failed.push(what);
            }
        }

        fn command(&self, program: &Path, words: &str) -> Command {
            let mut command = Command::new(program);
            command.args(words.split_whitespace()).env_clear().env("HOME", &self.home).env("PATH", "/usr/bin:/bin:/usr/sbin:/sbin").stdin(Stdio::null());
            command
        }
        #[track_caller]
        fn say(&mut self, words: &str) -> String {
            let out = self.command(&self.her.clone(), words).output().unwrap();
            assert!(out.status.success(), "petrunner {words}: {}", String::from_utf8_lossy(&out.stderr));
            self.wait(Duration::from_millis(500));
            String::from_utf8_lossy(&out.stdout).into_owned()
        }
        #[track_caller]
        fn ended(&mut self, pid: i32) {
            self.until("her to end", || (!Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().unwrap().success()).then_some(()));
        }
    }

    fn output(program: &str, words: &[&str]) -> String {
        Command::new(program).args(words).output().map(|o| String::from_utf8_lossy(&o.stdout).trim().to_string()).unwrap_or_default()
    }

    #[track_caller]
    fn her_own(pid: i32, how: &str) {
        assert_eq!(output("ps", &["-o", "ppid=", "-p", &pid.to_string()]).trim(), "1", "{how}: her parent");
        let all = output("sudo", &["-n", "launchctl", "procinfo", &pid.to_string()]);
        match all.lines().find(|line| line.trim_start().starts_with("responsible path")) {
            Some(line) => {
                assert!(line.trim_end().ends_with("/Petrunner.app/Contents/MacOS/petrunner"), "{how}: {line}");
                println!("{how}: {}", line.trim());
            }
            None => println!("NOT TRIED: who is responsible for her ({how}), launchctl does not say"),
        }
    }

    fn busy(pid: i32) -> f64 {
        output("ps", &["-o", "time=", "-p", &pid.to_string()]).split(':').fold(0., |all, part| all * 60. + part.trim().parse::<f64>().unwrap_or(0.))
    }
    fn front() -> String {
        autoreleasepool(|_| NSWorkspace::sharedWorkspace().frontmostApplication().and_then(|app| app.localizedName()).map(|n| n.to_string()).unwrap_or_default())
    }

    #[track_caller]
    fn on_and_beside(shot: &Shot, without: &Shot, w: Seen) -> ((f64, f64), (f64, f64)) {
        let around = |x: f64, y: f64, hers: bool| [-9., -6., -3., 0., 3., 6., 9.].iter().all(|dy| [-9., -6., -3., 0., 3., 6., 9.].iter().all(|dx| shot.differs(without, x + dx, y + dy) == hers));
        let mut places: Vec<(f64, f64)> = (0..(w.h as usize) / 5).flat_map(|j| (0..(w.w as usize) / 5).map(move |i| (w.x + (i * 5) as f64, w.y + (j * 5) as f64))).collect();
        let far = |p: &(f64, f64)| (p.0 - w.x - w.w / 2.).powi(2) + (p.1 - w.y - w.h / 2.).powi(2);
        places.sort_by(|a, b| far(a).total_cmp(&far(b)));
        let find = |hers: bool| places.iter().copied().find(|&(x, y)| x > 10. && y > 40. && x + 10. < shot.w as f64 / shot.scale && y + 10. < shot.h as f64 / shot.scale && around(x, y, hers)).unwrap_or_else(|| panic!("no place {} her in {w:?}", if hers { "on" } else { "beside" }));
        (find(true), find(false))
    }

    const WHITE: (f64, f64, f64) = (1., 1., 1.);
    const BLACK: (f64, f64, f64) = (0., 0., 0.);
    const GREEN: (f64, f64, f64) = (0.38, 0.56, 0.5);

    pub fn run() {
        let Some(app) = std::env::var_os("PETRUNNER_APP").map(|p| PathBuf::from(p).canonicalize().expect("the app")) else { return };
        let out = PathBuf::from(std::env::var_os("PETRUNNER_OUT").unwrap_or_else(|| "pictures".into()));
        fs::create_dir_all(&out).unwrap();
        let out = out.canonicalize().unwrap();
        let home = std::env::var_os("RUNNER_TEMP").map_or_else(std::env::temp_dir, PathBuf::from).join(format!("pr{}", std::process::id()));
        fs::create_dir_all(home.join(".config/petrunner")).unwrap();
        fs::write(home.join(".config/petrunner/setup"), "skipped").unwrap();

        let mtm = MainThreadMarker::new().expect("the main thread");
        let nsapp = NSApplication::sharedApplication(mtm);
        nsapp.setActivationPolicy(NSApplicationActivationPolicy::Accessory);
        nsapp.finishLaunching();
        let screen = NSScreen::screens(mtm).firstObject().expect("a screen");
        let (full, free) = (screen.frame(), screen.visibleFrame());
        println!("screen {}x{} points, scale {}", full.size.width, full.size.height, screen.backingScaleFactor());
        let ground = unsafe { NSWindow::initWithContentRect_styleMask_backing_defer(NSWindow::alloc(mtm), free, NSWindowStyleMask::Borderless, NSBackingStoreType::Buffered, false) };
        unsafe { ground.setReleasedWhenClosed(false) };
        ground.setTitle(&NSString::from_str("Below"));
        ground.orderFrontRegardless();
        #[allow(deprecated)]
        nsapp.activateIgnoringOtherApps(true);

        let her = app.join("Contents/MacOS/petrunner");
        let mut desk = Desk { mtm, app: nsapp, ground, clicks: 0, home: home.clone(), out, her: her.clone(), width: full.size.width, failed: vec![] };
        desk.ground(GREEN);

        let about = desk.say("about");
        assert!(about.contains("Petrunner 0."), "{about}");
        println!("about: ok");
        let empty = desk.picture();
        let below = front();

        assert!(Command::new("open").arg("-n").arg("--env").arg(format!("HOME={}", home.display())).arg(&app).status().unwrap().success());
        let w = desk.shown("Petrunner");
        desk.wait(Duration::from_secs(3));
        her_own(w.pid, "opened");
        desk.keep("opened");
        let now = NSScreen::screens(mtm).firstObject().expect("a screen").visibleFrame();
        let (top, bottom) = (full.size.height - now.origin.y - now.size.height, full.size.height - now.origin.y);
        assert!((w.y + w.h - bottom).abs() <= 1., "on the lower edge of what is free: {w:?} {bottom}");
        assert!(w.y >= top, "{w:?}");
        let running = NSRunningApplication::runningApplicationWithProcessIdentifier(w.pid).expect("she is a program of the desktop");
        assert_ne!(running.activationPolicy(), NSApplicationActivationPolicy::Regular, "no icon in the Dock");
        assert_eq!(front(), below, "she does not come to the front");
        for (colour, name) in [(WHITE, "puppet-white"), (BLACK, "puppet-black"), (GREEN, "puppet")] {
            desk.ground(colour);
            desk.keep(name);
        }
        println!("double click: she is there");

        let with = desk.picture();
        let (on, beside) = on_and_beside(&with, &empty, w);
        let clear = desk.click((100., 200.), false);
        desk.check(clear == 1, format!("the window below counts a click far from her: {clear}"));
        let corner = desk.click((w.x + 2., w.y + 2.), false);
        desk.check(corner == 1, format!("a click in the clear corner of her window reaches what is below: {corner}"));
        let near = desk.click(beside, false);
        desk.check(near == 1, format!("a click beside her reaches what is below, at {beside:?}: {near}"));
        let at = desk.click(on, false);
        desk.check(at == 0, format!("a click on her does not, at {on:?}: {at}"));
        desk.check(front() == below, format!("a click on her takes no focus: {below} then {}", front()));
        println!("clicks: ok");

        desk.drag(on, (on.0 - 300., on.1 - 100.));
        let moved = desk.shown("Petrunner");
        desk.check((moved.x - (w.x - 300.)).abs() <= 2. && moved.y == w.y, format!("dragged: {w:?} {moved:?}"));
        let kept = home.join(".config/petrunner/settings.json");
        assert!(fs::read_to_string(&kept).unwrap().contains("\"place\":["), "{}", kept.display());
        println!("drag: ok");
        let on = (on.0 - 300., on.1);

        desk.click(on, true);
        let menu = desk.shown("Petrunner card");
        desk.keep("menu");
        desk.check(menu.x >= moved.x + moved.w || menu.x + menu.w <= moved.x, format!("the menu is beside her: {menu:?} {moved:?}"));
        desk.click(on, true);
        desk.gone("Petrunner card");
        println!("menu: ok");

        let (mut link, mut say, _lines) = linked(&desk);
        for line in [r#"{"t":"open","s":"a1","name":"my-project"}"#, r#"{"t":"typed","s":"a1"}"#, r#"{"t":"state","s":"a1","e":"run"}"#, r#"{"t":"state","s":"a1","e":"done"}"#] { writeln!(say, "{line}").unwrap(); }
        let bubble = desk.shown("Petrunner card");
        desk.keep("bubble");
        assert_eq!(desk.click((bubble.x + bubble.w / 2., bubble.y + bubble.h / 2.), false), 0);
        desk.gone("Petrunner card");
        drop(say);
        let _ = link.wait();
        println!("bubble: ok");

        desk.say("see-through 25");
        desk.keep("see-through");
        assert_eq!(desk.click(on, false), 0, "seen through, she is still clicked");
        desk.say("see-through 100");

        desk.say("figure chibi size 300");
        let small = desk.shown("Petrunner");
        let shot = desk.picture();
        let (on, beside) = on_and_beside(&shot, &empty, small);
        let near = desk.click(beside, false);
        desk.check(near == 1, format!("beside her small self, at {beside:?}: {near}"));
        let at = desk.click(on, false);
        desk.check(at == 0, format!("on her small self: {at}"));
        desk.drag(on, (full.size.width / 2., full.size.height / 2.));
        let high = desk.shown("Petrunner");
        assert!(high.y + high.h < bottom - 40., "{high:?}");
        for (colour, name) in [(WHITE, "chibi-white"), (BLACK, "chibi-black"), (GREEN, "chibi")] {
            desk.ground(colour);
            desk.keep(name);
        }

        desk.say("hide");
        desk.gone("Petrunner");
        let before = busy(high.pid);
        desk.wait(Duration::from_secs(5));
        let used = busy(high.pid) - before;
        assert!(used < 0.5, "hidden: {used} s in 5 s");
        assert!(Command::new("open").arg(&app).status().unwrap().success());
        assert_eq!(desk.shown("Petrunner"), high);
        desk.wait(Duration::from_secs(32));
        let before = busy(high.pid);
        desk.wait(Duration::from_secs(5));
        println!("standing still: {:.2} s of the processor in 5 s", busy(high.pid) - before);
        assert!(busy(high.pid) - before < 0.5);
        println!("hide, open again, idle: ok");

        desk.say("figure puppet");
        desk.shown("Petrunner");
        let mut window = desk.command(&her, "settings").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        desk.shown("Petrunner settings");
        desk.wait(Duration::from_secs(5));
        desk.keep("settings");
        let first = windows("Petrunner settings");
        desk.say("settings");
        desk.wait(Duration::from_secs(3));
        assert_eq!(windows("Petrunner settings").len(), 1, "one settings window");
        assert!(Command::new("kill").arg(first[0].pid.to_string()).status().unwrap().success());
        desk.gone("Petrunner settings");
        let _ = window.wait();
        println!("settings window: ok");

        desk.say("quit");
        desk.ended(high.pid);
        assert!(!home.join(".petrunner/door/door").exists(), "she left no door behind");

        desk.say("size 320");
        let w = desk.shown("Petrunner");
        her_own(w.pid, "started from a shell");
        desk.say("quit");
        desk.ended(w.pid);

        let dark = Command::new("defaults").args(["write", "-g", "AppleInterfaceStyle", "Dark"]).status().is_ok_and(|s| s.success());
        desk.say("");
        let w = desk.shown("Petrunner");
        let shot = desk.picture();
        let (on, _) = on_and_beside(&shot, &empty, w);
        desk.click(on, true);
        desk.shown("Petrunner card");
        if dark { desk.keep("menu-dark"); } else { println!("NOT TRIED: dark mode"); }
        desk.say("quit");
        desk.ended(w.pid);
        let _ = Command::new("defaults").args(["delete", "-g", "AppleInterfaceStyle"]).status();

        first_start(&mut desk, &app);
        match std::env::var_os("PETRUNNER_STAND_IN") {
            Some(app) => voice_and_microphone(&mut desk, &PathBuf::from(app).canonicalize().expect("the stand-in app")),
            None => println!("NOT TRIED: her voice and her microphone in the window, this needs PETRUNNER_STAND_IN"),
        }
        let _ = desk.mtm;
        println!("NOT TRIED: a real microphone or loudspeaker, the question for the microphone, several monitors, a Retina screen unless the scale above is 2, another Space or a full-screen program, reduced motion, Gatekeeper, a person using it");
        assert!(desk.failed.is_empty(), "{:#?}", desk.failed);
        println!("screen_mac: ok");
    }

    fn first_start(desk: &mut Desk, app: &Path) {
        let new = desk.home.with_extension("new");
        fs::create_dir_all(&new).unwrap();
        let old = std::mem::replace(&mut desk.home, new.clone());
        let open = || assert!(Command::new("open").arg("-n").arg("--env").arg(format!("HOME={}", new.display())).arg(app).status().unwrap().success());
        open();
        let w = desk.shown("Petrunner");
        let setup = desk.shown("Petrunner settings");
        desk.wait(Duration::from_secs(5));
        desk.keep("setup");
        assert!(app.join("Contents/Resources/get-voices.sh").is_file(), "Setup can load the voices");
        assert!(new.join(".config/petrunner/setup").is_file(), "the first start is remembered");
        assert!(Command::new("kill").arg(setup.pid.to_string()).status().unwrap().success());
        desk.gone("Petrunner settings");
        desk.say("quit");
        desk.ended(w.pid);
        open();
        let w = desk.shown("Petrunner");
        desk.wait(Duration::from_secs(5));
        assert!(windows("Petrunner settings").is_empty(), "Setup came back on the second start");
        desk.say("quit");
        desk.ended(w.pid);
        desk.home = old;
        println!("Setup: once, on the first start: ok");
    }

    fn linked(desk: &Desk) -> (Child, std::process::ChildStdin, mpsc::Receiver<String>) {
        let mut link = desk.command(&desk.her, "link pretend").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let out = BufReader::new(link.stdout.take().unwrap());
        let (told, lines) = mpsc::channel();
        std::thread::spawn(move || out.lines().map_while(Result::ok).for_each(|line| drop(told.send(line))));
        let want = lines.recv_timeout(Duration::from_secs(30)).expect("an answer at the door");
        assert!(want.starts_with(r#"{"t":"want""#), "{want}");
        let say = link.stdin.take().unwrap();
        (link, say, lines)
    }

    fn voice_and_microphone(desk: &mut Desk, app: &Path) {
        desk.her = app.join("Contents/MacOS/petrunner");
        for model in ["sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8", "sherpa-onnx-supertonic-3-tts-int8-2026-05-11"] { fs::create_dir_all(desk.home.join(".local/share/netrunner/speech").join(model)).unwrap(); }
        let asked = app.join("Contents/MacOS/asked");
        let asked = || fs::read_to_string(&asked).unwrap_or_default();
        desk.say("figure puppet size 360 voice on voice light listen on");
        let w = desk.shown("Petrunner");
        let (mut link, mut say, lines) = linked(desk);
        for line in [r#"{"t":"open","s":"b1","name":"my-project"}"#, r#"{"t":"typed","s":"b1"}"#] { writeln!(say, "{line}").unwrap(); }
        desk.shown("Petrunner sign");
        assert!(!asked().contains("hear"), "nothing is heard before you talk");
        for line in [r#"{"t":"state","s":"b1","e":"run"}"#, r#"{"t":"text","s":"b1","text":"The words are ready."}"#, r#"{"t":"state","s":"b1","e":"done"}"#] { writeln!(say, "{line}").unwrap(); }
        desk.until("the line to be said", || asked().contains("say The words are ready.").then_some(()));

        desk.say("talk");
        desk.keep("listening");
        desk.say("talk end");
        let prompt = desk.until("the words at the harness", || lines.try_recv().ok().filter(|line| line.starts_with(r#"{"t":"prompt""#)));
        assert!(prompt.contains("words of the stand-in") && prompt.contains("speech-to-text"), "{prompt}");
        let id = serde_json::from_str::<serde_json::Value>(&prompt).unwrap()["id"].as_u64().unwrap();
        writeln!(say, r#"{{"t":"took","id":{id},"how":"sent"}}"#).unwrap();

        assert!(Command::new("sh").args(["-c", "printf '' | pbcopy"]).status().unwrap().success());
        desk.gone("Petrunner card");
        desk.say("talk");
        let card = desk.shown("Petrunner card");
        desk.wait(Duration::from_secs(64));
        let card = windows("Petrunner card").first().copied().unwrap_or(card);
        desk.keep("kept");
        assert_eq!(output("pbpaste", &[]), "", "not before Copy");
        let dots = 20. * card.w.min(400.) / 400.;
        desk.click((card.x + card.w - 16. - dots.max(12.), card.y + card.h - 16. - 15.), false);
        desk.until("the words on the clipboard", || (output("pbpaste", &[]) == "words of the stand-in").then_some(()));
        println!("voice and microphone with stand-ins: ok");

        desk.say("listen off");
        desk.gone("Petrunner sign");
        desk.say("quit");
        desk.ended(w.pid);
        drop(say);
        let _ = link.wait();
    }
}
