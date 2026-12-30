#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
mod draw;
#[cfg(target_os = "linux")]
mod launcher;
mod mic;
mod pet;
#[cfg_attr(not(target_os = "linux"), path = "press_none.rs")]
mod press;
mod voice;
mod window;

use petrunner::art;
use petrunner::{ABOUT, Figure, SEE_THROUGH, SIZES, Settings, Speaker, config_folder, door, freebuff, link, setup, words};
use std::process::ExitCode;
use std::time::Duration;
use words::{Change, Said};

#[derive(Default, PartialEq, Debug)]
struct Asked { change: Change, connect: Option<String>, quit: bool, quiet: bool, talk: Option<bool>, copy: bool, linked: bool }

fn asked(words: &[String]) -> Result<Asked, String> {
    let mut asked = Asked::default();
    let mut words = words.iter().peekable();
    while let Some(word) = words.next() {
        let mut value = || words.next().map(String::as_str).ok_or_else(|| format!("{word} needs a value"));
        let mut number = |range: std::ops::RangeInclusive<u32>| value()?.parse().ok().filter(|n| range.contains(n)).ok_or_else(|| format!("{word}: a number from {} to {}", range.start(), range.end()));
        match word.as_str() {
            "size" => asked.change.size = Some(number(SIZES)?),
            "see-through" => asked.change.see_through = Some(number(SEE_THROUGH)?),
            "figure" => asked.change.figure = Some(match value()? { "puppet" => Figure::Puppet, "chibi" => Figure::Chibi, _ => return Err("figure: puppet or chibi".into()) }),
            "monitor" => asked.change.monitor = Some(value()?.into()),
            "hide" => asked.change.hidden = Some(true),
            "show" => asked.change.hidden = Some(false),
            "voice" => match value()? {
                "on" => asked.change.voice = Some(true),
                "off" => asked.change.voice = Some(false),
                "voice4" => asked.change.speaker = Some(Speaker::Voice4),
                "light" => asked.change.speaker = Some(Speaker::Light),
                _ => return Err("voice: on, off, voice4 or light".into()),
            },
            "volume" => asked.change.volume = Some(number(0..=100)?),
            "quiet" => asked.quiet = true,
            "talk" => asked.talk = Some(words.next_if(|w| *w == "end").is_some()),
            "copy" => asked.copy = true,
            "listen" => asked.change.listen = Some(match value()? { "on" => true, "off" => false, _ => return Err("listen: on or off".into()) }),
            "connect" => asked.connect = Some(value()?.into()),
            "quit" => asked.quit = true,
            "--linked" => asked.linked = true,
            _ => return Err(format!("unknown word: {word}")),
        }
    }
    Ok(asked)
}

const USAGE: &str = "usage: petrunner [size N] [figure puppet|chibi] [see-through N] [monitor NAME] [hide|show]
       petrunner [voice on|off|voice4|light] [volume N] [quiet]
       petrunner talk | talk end | copy | listen on|off
       petrunner connect HARNESS | settings | about | quit
       petrunner link HARNESS      (what a harness's plugin starts)
       petrunner freebuff on|off|status|add-hooks|remove-hooks
       petrunner mic freebuff      (press Freebuff's own microphone button once)
       petrunner launcher          (Linux: put her into the app launcher)
size: her height, 80 to 1000. see-through: how much of her is there, 25 to 100. volume: 0 to 100.";

fn she(asked: Asked) -> Result<(), String> {
    let mut said: Vec<Said> = vec![];
    if asked.change != Change::default() { said.push(Said::Set(asked.change.clone())); }
    if let Some(to) = &asked.connect { said.push(Said::Connect { to: to.clone() }); }
    if asked.quiet { said.push(Said::Quiet); }
    if let Some(end) = asked.talk { said.push(Said::Talk { end }); }
    if asked.copy { said.push(Said::Copy); }
    if asked.quit { said.push(Said::Quit); }
    if said.is_empty() { said.push(Said::Set(Change { hidden: Some(false), ..Change::default() })); }
    // Only a start with no words is a person opening her: not a link, not a command.
    let plain = asked == Asked::default();
    let offer = || if plain && let Some(config) = config_folder() && let Err(why) = setup::offer(&config, || window::open_settings(&["setup"])) { eprintln!("petrunner: setup is not opened: {why}"); };
    let folder = door::folder();
    #[cfg(target_os = "macos")]
    let mut apart = (std::os::unix::process::parent_id() != 1).then(|| std::env::current_exe().ok().filter(|exe| link::bundle(exe).is_some())).flatten();
    #[cfg(target_os = "macos")]
    let opening = apart.is_some();
    for attempt in 0.. {
        if !asked.linked && link::tell(&said)? { offer(); return Ok(()); }
        let only_hide = asked.change == Change { hidden: Some(true), ..Change::default() };
        let only_for_her = (asked.quiet || asked.talk.is_some() || asked.copy) && asked.change == Change::default();
        if asked.quit || only_hide || only_for_her { println!("petrunner: she is not running"); return Ok(()); }
        if asked.connect.is_some() { return Err("she is not running".into()); }
        #[cfg(target_os = "macos")]
        if let Some(exe) = apart.take() {
            let words: Vec<String> = std::env::args().skip(1).collect();
            link::start_her(&exe, &words.iter().map(String::as_str).collect::<Vec<_>>()).map_err(|e| format!("she could not be opened: {}", e.kind()))?;
        }
        #[cfg(target_os = "macos")]
        if opening {
            if attempt == 200 { break; }
            std::thread::sleep(Duration::from_millis(50));
            continue;
        }
        if let Some(door) = door::Door::open(&folder)? {
            let path = config_folder().map(|folder| folder.join("settings.json"));
            let mut settings = path.as_deref().map(Settings::load).unwrap_or_default();
            let before = settings.clone();
            settings.apply(&asked.change);
            let switched = settings.voice && !before.voice;
            if !asked.linked && asked.change.hidden.is_none() { settings.hidden = false; }
            if settings != before && let Some(path) = &path && let Err(e) = settings.save(path) { eprintln!("petrunner: not saved: {}", e.kind()); }
            #[cfg(all(windows, not(feature = "stand-in-mic")))]
            for (name, _) in std::env::vars_os().filter(|v| !link::env().any(|kept| kept.0 == v.0)) {
                unsafe { std::env::remove_var(name) };
            }
            offer();
            return window::run(settings, path, door, asked.linked, asked.change.monitor, switched);
        }
        if asked.linked { return Ok(()); }
        if attempt == 200 { break; }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err(if cfg!(target_os = "macos") { "she does not answer" } else { "another of her holds the door and does not answer" }.into())
}

#[cfg(unix)]
fn settings() -> ExitCode {
    use std::os::unix::process::CommandExt;
    let why = link::settings_window().map(|window| std::process::Command::new(window).exec()).unwrap_or_else(|e| e);
    eprintln!("petrunner: {}", if why.kind() == std::io::ErrorKind::NotFound { link::NO_WINDOW.to_string() } else { format!("the settings window: {}", why.kind()) });
    ExitCode::FAILURE
}
#[cfg(windows)]
fn settings() -> ExitCode {
    match link::settings_window().and_then(|window| link::start_her(&window, &[])) {
        Ok(_) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("petrunner: {}", if why.kind() == std::io::ErrorKind::NotFound { link::NO_WINDOW.to_string() } else { format!("the settings window: {}", why.kind()) });
            ExitCode::FAILURE
        }
    }
}

fn main() -> ExitCode {
    #[cfg(unix)]
    unsafe { libc::setrlimit(libc::RLIMIT_CORE, &libc::rlimit { rlim_cur: 0, rlim_max: 0 }) };
    #[cfg(windows)]
    unsafe {
        use windows_sys::Win32::System::Diagnostics::Debug::{SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode};
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
    }
    let words: Vec<String> = std::env::args_os().skip(1).map(|w| w.to_string_lossy().into_owned()).collect();
    #[cfg(windows)]
    let clicked = !words.iter().any(|w| w == "--linked") && {
        use windows_sys::Win32::System::Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_ERROR_HANDLE};
        let terminal = unsafe { AttachConsole(ATTACH_PARENT_PROCESS) } != 0;
        words.is_empty() && !terminal && unsafe { GetStdHandle(STD_ERROR_HANDLE) }.is_null()
    };
    #[cfg(windows)]
    if clicked { std::panic::set_hook(Box::new(|_| tell_in_a_box("She stopped with a fault."))); }
    match words.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["help" | "--help" | "-h", ..] => { println!("{USAGE}"); return ExitCode::SUCCESS; }
        ["about"] => { println!("{ABOUT}"); return ExitCode::SUCCESS; }
        ["link", harness] => return link::run(harness),
        ["hook", "freebuff"] => { freebuff::hook(); return ExitCode::SUCCESS; }
        ["hook", ..] => return ExitCode::SUCCESS,
        ["freebuff", word] => return match freebuff::command(word) {
            Ok(said) => { println!("{said}"); ExitCode::SUCCESS }
            Err(why) => { eprintln!("petrunner: {why}"); ExitCode::FAILURE }
        },
        ["mic", "freebuff"] => return match press::mic(None) {
            Ok(button) => { println!("petrunner: pressed \"{button}\" in Freebuff"); ExitCode::SUCCESS }
            Err(why) => { eprintln!("petrunner: {why}"); ExitCode::FAILURE }
        },
        ["settings"] => return settings(),
        #[cfg(target_os = "linux")]
        ["launcher"] => return match launcher::add() {
            Ok(said) => { println!("{said}"); ExitCode::SUCCESS }
            Err(why) => { eprintln!("petrunner: {why}"); ExitCode::FAILURE }
        },
        _ => {}
    }
    let asked = match asked(&words) {
        Ok(asked) => asked,
        Err(why) => { eprintln!("petrunner: {why}\n{USAGE}"); return ExitCode::from(2); }
    };
    match she(asked) {
        Ok(()) => ExitCode::SUCCESS,
        Err(why) => {
            eprintln!("petrunner: {why}");
            #[cfg(windows)]
            if clicked { tell_in_a_box(&format!("She could not start: {why}")); }
            ExitCode::FAILURE
        }
    }
}

#[cfg(windows)]
fn tell_in_a_box(what: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_SETFOREGROUND, MessageBoxW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(what).as_ptr(), wide("Petrunner").as_ptr(), MB_ICONERROR | MB_SETFOREGROUND) };
}

#[cfg(test)]
mod tests {
    use super::*;

    fn file(name: &str) -> std::path::PathBuf {
        let folder = std::env::temp_dir().join(format!("petrunner-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        folder.join("petrunner/settings.json")
    }
    fn words(line: &str) -> Vec<String> { line.split_whitespace().map(String::from).collect() }

    #[test]
    fn what_is_saved_comes_back() {
        let path = file("back");
        assert_eq!(Settings::load(&path), Settings::default(), "no file yet");
        let kept = Settings { size: 260, figure: Figure::Chibi, place: Some((-40, 900)), see_through: 40, hidden: true, voice: true, speaker: petrunner::Speaker::Light, volume: 30, listen: true, mic: "a-mic".into() };
        kept.save(&path).unwrap();
        assert_eq!(Settings::load(&path), kept);
        assert_eq!(std::fs::read_dir(path.parent().unwrap()).unwrap().count(), 1, "nothing is left beside it");
        std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn a_damaged_file_means_the_defaults() {
        let path = file("damaged");
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        for damaged in ["", "{", "{\"size\":260,\"figure\":\"dragon\"}", "{\"size\":-1}", "{\"place\":[1]}", "\u{0}\u{1}\u{2}", "[1,2]x"] {
            std::fs::write(&path, damaged).unwrap();
            assert_eq!(Settings::load(&path), Settings::default(), "{damaged:?}");
        }
        std::fs::write(&path, "{\"size\":4000000000}").unwrap();
        assert_eq!(Settings::load(&path).size, *SIZES.end(), "no size that no picture can have");
        std::fs::write(&path, "{\"size\":1}").unwrap();
        assert_eq!(Settings::load(&path).size, *SIZES.start());
        std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn start_words() {
        assert_eq!(asked(&[]), Ok(Asked::default()));
        let both = asked(&words("size 260 figure chibi")).unwrap().change;
        assert_eq!((both.size, both.figure), (Some(260), Some(Figure::Chibi)));
        assert_eq!(asked(&words("monitor DP-1")).unwrap().change.monitor.as_deref(), Some("DP-1"));
        assert_eq!(asked(&words("connect claude")).unwrap().connect.as_deref(), Some("claude"));
        assert!(asked(&words("quit")).unwrap().quit);
        assert!(asked(&words("quiet")).unwrap().quiet);
        assert_eq!((asked(&words("talk")).unwrap().talk, asked(&words("talk end")).unwrap().talk), (Some(false), Some(true)));
        assert!(asked(&words("copy")).unwrap().copy);
        assert_eq!((asked(&words("listen on")).unwrap().change.listen, asked(&words("listen off")).unwrap().change.listen), (Some(true), Some(false)));
        let voice = asked(&words("voice on voice light volume 0")).unwrap().change;
        assert_eq!((voice.voice, voice.speaker, voice.volume), (Some(true), Some(Speaker::Light), Some(0)));
        assert_eq!(asked(&words("voice off voice voice4")).unwrap().change, Change { voice: Some(false), speaker: Some(Speaker::Voice4), ..Change::default() });
        for wrong in ["size", "size big", "size 1", "size 100000", "figure anime", "dance", "size 200 figure", "connect", "monitor", "voice", "voice loud", "volume", "volume 101", "volume -1", "listen", "listen maybe", "end"] { assert!(asked(&words(wrong)).is_err(), "{wrong}"); }
    }

    #[test]
    fn see_through_from_a_quarter_to_all_of_her() {
        let mut s = Settings::default();
        assert_eq!(s.see_through, 100);
        s.apply(&asked(&words("see-through 25")).unwrap().change);
        assert_eq!((s.see_through, s.size), (25, 320), "nothing else changes");
        for wrong in ["see-through", "see-through 24", "see-through 101", "see-through half"] { assert!(asked(&words(wrong)).is_err(), "{wrong}"); }
        let path = file("see");
        for (kept, read) in [(0, 25), (25, 25), (100, 100), (5000, 100)] {
            std::fs::create_dir_all(path.parent().unwrap()).unwrap();
            std::fs::write(&path, format!("{{\"see_through\":{kept}}}")).unwrap();
            assert_eq!(Settings::load(&path).see_through, read, "{kept}");
        }
        std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn hide_and_show() {
        let mut s = Settings::default();
        s.apply(&asked(&words("hide")).unwrap().change);
        assert!(s.hidden);
        let path = file("hide");
        s.save(&path).unwrap();
        assert!(Settings::load(&path).hidden);
        s.apply(&asked(&words("show")).unwrap().change);
        assert!(!s.hidden);
        std::fs::remove_dir_all(path.parent().unwrap().parent().unwrap()).unwrap();
    }
}
