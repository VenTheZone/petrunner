use petrunner::door::{Door, Event};
use petrunner::words::{self, Now, Reply, Said};
use std::fs;
use std::io::Write;
#[cfg(unix)]
use std::os::unix::net::UnixListener;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

fn place(name: &str) -> PathBuf {
    let folder = if cfg!(target_os = "macos") { "/tmp".into() } else { std::env::temp_dir() }.join(format!("pr-fbh-{}-{name}", std::process::id()));
    let _ = fs::remove_dir_all(&folder);
    for sub in ["home", "rt", ""] { fs::create_dir_all(folder.join(sub)).unwrap(); }
    folder
}

fn alone<'a>(command: &'a mut Command, folder: &Path) -> &'a mut Command {
    command.env_clear().env("HOME", folder.join("home")).env("USERPROFILE", folder.join("home"))
        .env("XDG_RUNTIME_DIR", folder.join("rt")).env("LOCALAPPDATA", folder.join("rt")).env("APPDATA", folder.join("home/.config"))
        .envs(["LD_LIBRARY_PATH", "SystemRoot", "PATH"].into_iter().filter_map(|name| Some((name, std::env::var_os(name)?))))
}
fn door(folder: &Path) -> PathBuf { folder.join(if cfg!(windows) { "rt/petrunner/door" } else { "rt/petrunner" }) }

fn run(folder: &Path, words: &[&str], input: &[u8]) -> (Output, Duration) {
    let begin = Instant::now();
    let mut child = alone(Command::new(env!("CARGO_BIN_EXE_petrunner")).args(words), folder)
        .stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let _ = child.stdin.take().unwrap().write_all(input);
    (child.wait_with_output().unwrap(), begin.elapsed())
}

#[track_caller]
fn quiet_and_quick(folder: &Path, input: &[u8]) -> Duration {
    let (out, took) = run(folder, &["hook", "freebuff"], input);
    assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
    assert!(took < Duration::from_millis(500), "{took:?}");
    eprintln!("hook took {took:?}");
    took
}

const PRE: &[u8] = br#"{"hook_event_name":"PreToolUse","tool_name":"Bash","tool_input":{"command":"XSECRETX"},"cwd":"/home/XSECRETX/my-project"}"#;

#[cfg(unix)]
#[test]
fn the_hook_never_holds_freebuff_up_and_starts_nobody() {
    let folder = place("alone");
    let huge = vec![b'x'; 20 << 20];
    for input in [PRE, b"", b"{", &huge[..]] { quiet_and_quick(&folder, input); }
    assert!(!folder.join("rt/petrunner").exists(), "she was not started");

    let door = folder.join("rt/petrunner");
    fs::create_dir_all(&door).unwrap();
    fs::set_permissions(&door, std::os::unix::fs::PermissionsExt::from_mode(0o700)).unwrap();
    fs::write(door.join("key"), [0; 32]).unwrap();
    drop(UnixListener::bind(door.join("door")).unwrap());
    quiet_and_quick(&folder, PRE);
    fs::remove_file(door.join("door")).unwrap();
    let _deaf = UnixListener::bind(door.join("door")).unwrap();
    let took = (0..3).map(|_| quiet_and_quick(&folder, PRE)).min().unwrap();
    assert!(took < Duration::from_millis(200), "it gives up soon on a door that never answers: {took:?}");

    let (out, _) = run(&folder, &["hook", "nobody"], PRE);
    assert!(out.status.success() && out.stdout.is_empty());
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_hook_that_is_never_given_its_input_still_ends() {
    let folder = place("open");
    let mut child = alone(Command::new(env!("CARGO_BIN_EXE_petrunner")).args(["hook", "freebuff"]), &folder)
        .stdin(Stdio::piped()).spawn().unwrap();
    let held = child.stdin.take();
    let begin = Instant::now();
    let end = loop {
        if let Some(end) = child.try_wait().unwrap() { break end; }
        assert!(begin.elapsed() < Duration::from_millis(500), "still there");
        std::thread::sleep(Duration::from_millis(5));
    };
    assert!(end.success());
    drop(held);
    fs::remove_dir_all(folder).unwrap();
}

fn listening(folder: &Path) -> (Door, std::sync::mpsc::Receiver<Said>) {
    let held = Door::open(&door(folder)).unwrap().unwrap();
    let (heard, hears) = channel();
    held.serve(move |event| {
        match event {
            Event::Joined { from, reply, .. } => {
                assert_eq!(from, words::OWN);
                let now = Now { size: 320, figure: petrunner::Figure::Puppet, see_through: 100, monitor: None, monitors: vec![], hidden: false, harnesses: vec![], chosen: None, version: String::new(), posed: false, voice: false, speaker: petrunner::Speaker::Voice4, volume: 80, voice4: false, missing: None, gave: false, listen: false, mic: String::new(), mics: vec![] };
                reply.send(words::write(&Reply::Settings(now))).is_ok()
            }
            Event::Said { said, .. } => heard.send(said).is_ok(),
            Event::Left { .. } => true,
        }
    }).unwrap();
    (held, hears)
}

#[test]
fn her_door_gets_the_hook_as_a_word_of_ours_with_no_secret() {
    let folder = place("door");
    let (held, hears) = listening(&folder);
    quiet_and_quick(&folder, PRE);
    assert_eq!(hears.recv_timeout(Duration::from_secs(5)).unwrap(), Said::Hook { name: "my-project".into(), e: "run".into() });
    assert!(hears.try_recv().is_err());
    drop(held);
    fs::remove_dir_all(folder).unwrap();
}

#[test]
fn a_hook_of_the_file_reaches_her_from_a_download_of_this_system() {
    let folder = place("line");
    let (held, hears) = listening(&folder);
    let base = folder.join(if cfg!(windows) { "rt/petrunner" } else { "home/.local/share/petrunner" });
    let inside = if cfg!(windows) { "petrunner.exe" } else if cfg!(target_os = "macos") { "Petrunner.app/Contents/MacOS/petrunner" } else { "petrunner" };
    let own_build = if cfg!(windows) { "petrunner.exe" } else { "petrunner" };
    let put = |at: &str| {
        let program = base.join(at).join(if at == "local" { own_build } else { inside });
        fs::create_dir_all(program.parent().unwrap()).unwrap();
        fs::copy(env!("CARGO_BIN_EXE_petrunner"), &program).unwrap();
        program
    };
    let (out, _) = run(&folder, &["freebuff", "add-hooks"], b"");
    assert!(!out.status.success(), "no program is there yet");
    put("0.2.1");
    #[cfg(not(target_os = "linux"))]
    {
        let old = base.join("0.9.0").join(inside);
        fs::create_dir_all(old.parent().unwrap()).unwrap();
        fs::write(&old, "not a program").unwrap();
        fs::File::options().write(true).open(&old).unwrap().set_modified(std::time::SystemTime::now() - Duration::from_secs(86400)).unwrap();
    }
    let (out, _) = run(&folder, &["freebuff", "add-hooks"], b"");
    assert!(out.status.success(), "{out:?}");
    let written: serde_json::Value = serde_json::from_slice(&fs::read(folder.join("home/.agents/hooks.json")).unwrap()).unwrap();
    fs::write(folder.join("input.json"), PRE).unwrap();
    let bash = if cfg!(windows) { r"C:\Program Files\Git\bin\bash.exe" } else if cfg!(target_os = "macos") { "/bin/bash" } else { "bash" };
    let line = |event: &str| {
        let line = written["hooks"][event][0]["hooks"][0]["command"].as_str().unwrap();
        assert!(line.bytes().all(|b| (b' '..=b'~').contains(&b)) && !line.contains("         ") && line.len() < 4000, "Freebuff can show it: {line}");
        let out = alone(Command::new(bash).args(["--noprofile", "--norc", "-c", line]), &folder).stdin(fs::File::open(folder.join("input.json")).unwrap()).output().unwrap();
        assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
        hears.recv_timeout(Duration::from_secs(5)).unwrap_or_else(|_| panic!("{event} never came: {line}"))
    };
    assert_eq!(line("PreToolUse"), Said::Hook { name: "my-project".into(), e: "run".into() });
    let own = put("local");
    fs::remove_dir_all(base.join("0.2.1")).unwrap();
    assert_eq!(line("PostToolUse"), Said::Hook { name: "my-project".into(), e: "run".into() }, "your own build is found as well");
    fs::rename(&own, own.with_extension("away")).unwrap();
    let left = written["hooks"]["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap();
    let out = alone(Command::new(bash).args(["--noprofile", "--norc", "-c", left]), &folder).stdin(Stdio::null()).output().unwrap();
    assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(), "with the program gone: {out:?}");
    let (out, _) = run(&folder, &["freebuff", "status"], b"");
    assert!(String::from_utf8_lossy(&out.stdout).contains("Desktop hooks: added"), "{out:?}");
    assert!(run(&folder, &["freebuff", "remove-hooks"], b"").0.status.success());
    let left: serde_json::Value = serde_json::from_slice(&fs::read(folder.join("home/.agents/hooks.json")).unwrap()).unwrap();
    assert_eq!(left, serde_json::json!({ "hooks": {} }));
    drop(held);
    fs::remove_dir_all(folder).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn the_commands() {
    let folder = place("commands");
    let said = |words: &str| {
        let (out, _) = run(&folder, &words.split(' ').collect::<Vec<_>>(), b"");
        (out.status.success(), String::from_utf8_lossy(&[out.stdout, out.stderr].concat()).into_owned())
    };
    let status = said("freebuff status");
    assert!(status.0 && status.1.contains("Terminal chat: off") && status.1.contains("Desktop hooks: not added") && status.1.contains("She is not running"), "{status:?}");
    assert!(!said("freebuff on").0, "Freebuff was never there");
    let chats = folder.join("home/.config/manicode/projects/p/chats/c");
    fs::create_dir_all(&chats).unwrap();
    fs::write(chats.join("chat-messages.json"), "{\"v\":2,\"XSECRETX\":1}").unwrap();
    assert!(said("freebuff on").0);
    let status = said("freebuff status").1;
    assert_eq!(status.matches("format she does not know").count(), 1, "{status}");
    assert!(!status.contains("XSECRETX"));
    let mode = std::os::unix::fs::PermissionsExt::mode(&fs::metadata(folder.join("home/.config/petrunner/freebuff-chat")).unwrap().permissions());
    assert_eq!(mode & 0o777, 0o600);
    fs::write(chats.join("chat-messages.json"), "garbage").unwrap();
    assert!(said("freebuff status").1.contains("cannot be read just now"));
    assert!(said("freebuff off").0 && said("freebuff off").0);
    assert!(said("freebuff status").1.contains("Terminal chat: off"));

    let hooks = folder.join("home/.agents/hooks.json");
    let refused = said("freebuff add-hooks");
    assert!(!refused.0 && refused.1.contains(".local/share/petrunner/local/petrunner") && !hooks.exists(), "{refused:?}");
    let base = folder.join("home/.local/share/petrunner");
    let sh = |line: &str| Command::new("bash").args(["--noprofile", "--norc", "-c", line]).env_clear().env("HOME", folder.join("home")).env("PATH", std::env::var_os("PATH").unwrap()).stdin(Stdio::null()).output().unwrap();
    let put = |version: &str| assert!(sh(&format!("mkdir -p '{0}/{version}' && printf '#!/bin/sh\\necho {version} \"$@\" > \"$HOME/ran\"\\n' > '{0}/{version}/petrunner' && chmod +x '{0}/{version}/petrunner'", base.display())).status.success());
    put("0.9.0");
    assert!(said("freebuff add-hooks").0);
    assert!(said("freebuff status").1.contains("Desktop hooks: added"));
    let written = fs::read(&hooks).unwrap();
    let line = serde_json::from_slice::<serde_json::Value>(&written).unwrap()["hooks"]["PreToolUse"][0]["hooks"][0]["command"].as_str().unwrap().to_string();
    let ran = |wanted: &str| {
        let _ = fs::remove_file(folder.join("home/ran"));
        let out = sh(&line);
        assert!(out.status.success() && out.stdout.is_empty() && out.stderr.is_empty(), "{out:?}");
        assert_eq!(fs::read_to_string(folder.join("home/ran")).unwrap_or_default(), wanted);
    };
    ran("0.9.0 hook freebuff\n");
    put("0.10.0");
    ran("0.10.0 hook freebuff\n");
    put("local");
    ran("local hook freebuff\n");
    fs::remove_dir_all(base.join("local")).unwrap();
    ran("0.10.0 hook freebuff\n");
    assert!(said("freebuff add-hooks").1.contains("already"));
    assert_eq!(fs::read(&hooks).unwrap(), written, "an update changes no hook");
    fs::remove_dir_all(&base).unwrap();
    ran("");
    assert!(said("freebuff remove-hooks").0);
    assert!(said("freebuff status").1.contains("Desktop hooks: not added"));
    assert!(!said("freebuff dance").0);
    fs::remove_dir_all(folder).unwrap();
}
