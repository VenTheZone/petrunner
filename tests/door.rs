use std::fs;
#[cfg(unix)]
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

#[cfg(unix)]
fn run(runtime: &Path, words: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_petrunner")).args(words)
        .env_clear().env("HOME", runtime).env("XDG_RUNTIME_DIR", runtime).env("XDG_CONFIG_HOME", runtime.join("config"))
        .envs(std::env::var_os("LD_LIBRARY_PATH").map(|v| ("LD_LIBRARY_PATH", v)))
        .stdin(Stdio::null()).output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[cfg(unix)]
#[test]
fn a_folder_that_is_not_yours_alone_is_refused() {
    let runtime = std::env::temp_dir().join(format!("pr-refused-{}", std::process::id()));
    let _ = fs::remove_dir_all(&runtime);
    let door = runtime.join("petrunner");
    fs::create_dir_all(&door).unwrap();
    fs::set_permissions(&door, fs::Permissions::from_mode(0o755)).unwrap();
    for words in [&["link", "pretend"][..], &[], &["quit"]] {
        let (code, said) = run(&runtime, words);
        assert!(code == Some(1) && said.contains("refused"), "{words:?}: {code:?} {said}");
    }
    assert_eq!(fs::read_dir(&door).unwrap().count(), 0, "nothing is put into it");
    fs::remove_dir(&door).unwrap();
    std::os::unix::fs::symlink("/", &door).unwrap();
    let (code, said) = run(&runtime, &["link", "pretend"]);
    assert!(code == Some(1) && said.contains("refused"), "{said}");
    fs::remove_dir_all(&runtime).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn where_she_cannot_start_a_link_says_so() {
    let runtime = std::env::temp_dir().join(format!("pr-nodesk-{}", std::process::id()));
    let _ = fs::remove_dir_all(&runtime);
    fs::create_dir_all(&runtime).unwrap();
    let (code, said) = run(&runtime, &["link", "pretend"]);
    assert!(code == Some(1) && said.contains("she could not be started"), "{code:?} {said}");
    let (code, _) = run(&runtime, &["link", "../x"]);
    assert_eq!(code, Some(1));
    for word in ["quit", "hide"] {
        let (code, said) = run(&runtime, &[word]);
        assert_eq!(code, Some(0), "{word}: {said}");
    }
    assert!(!runtime.join("petrunner/door").exists(), "she left no door behind");
    fs::remove_dir_all(&runtime).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn only_a_first_plain_start_opens_setup() {
    use std::time::{Duration, Instant};
    let base = std::env::temp_dir().join(format!("pr-first-{}", std::process::id()));
    let program = Path::new(env!("CARGO_TARGET_TMPDIR")).join(format!("pr-first-{}", std::process::id()));
    for folder in [&base, &program] {
        let _ = fs::remove_dir_all(folder);
        fs::create_dir_all(folder).unwrap();
    }
    fs::hard_link(env!("CARGO_BIN_EXE_petrunner"), program.join("petrunner")).unwrap();
    // The stand-in window is the shell itself: told "setup", it runs the script of that name. No new program is written and then run.
    std::os::unix::fs::symlink("/bin/sh", program.join("petrunner-window")).unwrap();
    let start = |name: &str, words: &[&str]| {
        let home = base.join(name);
        fs::create_dir_all(&home).unwrap();
        fs::write(home.join("setup"), "echo setup >> opened\n").unwrap();
        // No desktop is there, so she ends at once, after what she does on a start.
        Command::new(program.join("petrunner")).args(words).current_dir(&home)
            .env_clear().env("HOME", &home).env("XDG_RUNTIME_DIR", &home).env("XDG_CONFIG_HOME", home.join("config"))
            .envs(std::env::var_os("LD_LIBRARY_PATH").map(|v| ("LD_LIBRARY_PATH", v)))
            .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().unwrap();
        home
    };
    let opened = |home: &Path| fs::read_to_string(home.join("opened")).map_or(0, |all| all.lines().count());

    let new = start("new", &[]);
    let begin = Instant::now();
    while opened(&new) == 0 && begin.elapsed() < Duration::from_secs(10) { std::thread::sleep(Duration::from_millis(20)); }
    assert_eq!(opened(&new), 1, "a first start");
    start("new", &[]);

    let linked = start("linked", &["--linked"]);
    let command = start("command", &["size", "300"]);
    fs::create_dir_all(base.join("old/config/petrunner")).unwrap();
    fs::write(base.join("old/config/petrunner/settings.json"), "{\"size\":260}").unwrap();
    let old = start("old", &[]);
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!([&new, &linked, &command, &old].map(|home| opened(home)), [1, 0, 0, 0]);
    assert_eq!(fs::read_to_string(old.join("config/petrunner/settings.json")).unwrap(), "{\"size\":260}");

    fs::remove_file(program.join("petrunner-window")).unwrap();
    let without = start("without", &[]);
    assert!(!without.join("config/petrunner/setup").exists(), "no window, so it is offered again");
    fs::remove_dir_all(base).unwrap();
    fs::remove_dir_all(program).unwrap();
}

#[cfg(windows)]
fn program(local: &Path, words: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_petrunner"));
    command.args(words).env_clear().env("LOCALAPPDATA", local).env("APPDATA", local.join("config")).env("USERPROFILE", local)
        .envs(std::env::var_os("SystemRoot").map(|v| ("SystemRoot", v))).stdin(Stdio::null());
    command
}

#[cfg(windows)]
fn run(local: &Path, words: &[&str]) -> (Option<i32>, String) {
    let out = program(local, words).output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
}

#[cfg(windows)]
fn place(name: &str) -> std::path::PathBuf {
    let local = std::env::temp_dir().join(format!("pr-{name}-{}", std::process::id()));
    let _ = fs::remove_dir_all(&local);
    fs::create_dir_all(local.join("petrunner")).unwrap();
    local
}

#[cfg(windows)]
#[test]
fn a_folder_that_is_not_yours_alone_is_refused() {
    let local = place("refused");
    fs::write(local.join(r"petrunner\door"), "").unwrap();
    for words in [&["link", "pretend"][..], &[], &["quit"]] {
        let (code, said) = run(&local, words);
        assert!(code == Some(1) && said.contains("refused"), "{words:?}: {code:?} {said}");
    }
    fs::remove_dir_all(&local).unwrap();
}

#[cfg(windows)]
#[test]
fn a_link_starts_her_and_she_outlives_it() {
    use std::io::Read;
    use std::sync::mpsc;
    use std::time::Duration;
    let local = place("outlives");
    let mut link = program(&local, &["link", "pretend"]).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let (mut out, mut errors) = (link.stdout.take().unwrap(), link.stderr.take().unwrap());
    drop(link.stdin.take());
    let (told, ended) = mpsc::channel();
    std::thread::spawn(move || {
        let (mut said, mut why) = (String::new(), String::new());
        out.read_to_string(&mut said).unwrap();
        errors.read_to_string(&mut why).unwrap();
        told.send((said, why)).unwrap();
    });
    let heard = ended.recv_timeout(Duration::from_secs(40));
    if heard.is_err() {
        run(&local, &["quit"]);
    }
    let (said, why) = heard.expect("her pipes are not the link's");
    assert!(link.wait().unwrap().success() && said.starts_with(r#"{"t":"want""#), "{said} {why}");

    let (code, why) = run(&local, &["size", "200"]);
    assert_eq!(code, Some(0), "she is still there: {why}");
    let kept = fs::read_to_string(local.join(r"config\petrunner\settings.json")).unwrap();
    assert!(kept.contains(r#""size":200"#), "{kept}");
    let (code, why) = run(&local, &["talk"]);
    assert!(code == Some(1) && why.contains("microphone is off"), "{code:?} {why}");
    for words in [&["freebuff", "on"][..], &["mic", "freebuff"]] {
        let (code, why) = run(&local, words);
        assert!(code == Some(1) && why.contains("on Windows"), "{words:?}: {why}");
    }
    assert_eq!(run(&local, &["quit"]).0, Some(0));
    assert!(!local.join(r"petrunner\door\door").exists(), "she left no door behind");
    let out = program(&local, &["size", "300"]).stdout(Stdio::piped()).spawn().unwrap();
    let mut tries = 0;
    while !local.join(r"petrunner\door\door").exists() && tries < 200 { std::thread::sleep(Duration::from_millis(50)); tries += 1; }
    assert_eq!(run(&local, &["quit"]).0, Some(0));
    assert!(out.wait_with_output().unwrap().status.success());
    fs::remove_dir_all(&local).unwrap();
}
