use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;
use std::process::{Command, Stdio};

fn run(runtime: &Path, words: &[&str]) -> (Option<i32>, String) {
    let out = Command::new(env!("CARGO_BIN_EXE_petrunner")).args(words)
        .env_clear().env("HOME", runtime).env("XDG_RUNTIME_DIR", runtime).env("XDG_CONFIG_HOME", runtime.join("config"))
        .envs(std::env::var_os("LD_LIBRARY_PATH").map(|v| ("LD_LIBRARY_PATH", v)))
        .stdin(Stdio::null()).output().unwrap();
    (out.status.code(), String::from_utf8_lossy(&out.stderr).into_owned())
}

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
