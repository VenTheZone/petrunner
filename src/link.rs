use crate::door::{self, Knock};
use crate::words::{self, Reply, Said};
use std::io::{self, Write};
use std::net::Shutdown;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Child, Command, ExitCode, Stdio};
use std::time::{Duration, Instant};

const COMING: Duration = Duration::from_secs(20);

fn kept(name: &str) -> bool {
    matches!(name, "HOME" | "PATH" | "LANG" | "LANGUAGE" | "WAYLAND_DISPLAY" | "DBUS_SESSION_BUS_ADDRESS" | "LD_LIBRARY_PATH" | "FONTCONFIG_FILE" | "FONTCONFIG_PATH")
        || ["LC_", "XDG_", "VK_", "WGPU_", "PULSE_", "PIPEWIRE_", "ALSA_"].iter().any(|start| name.starts_with(start))
}

pub const NO_WINDOW: &str = "The settings window is not there. petrunner-window has to lie beside petrunner.";
pub fn settings_window() -> io::Result<std::path::PathBuf> {
    let window = std::env::current_exe()?.with_file_name("petrunner-window");
    if window.is_file() { Ok(window) } else { Err(io::ErrorKind::NotFound.into()) }
}

pub fn env() -> impl Iterator<Item = (std::ffi::OsString, std::ffi::OsString)> { std::env::vars_os().filter(|v| v.0.to_str().is_some_and(kept)) }

pub fn start_her(exe: &Path, words: &[&str]) -> io::Result<Child> {
    Command::new(exe).args(words).env_clear().envs(env())
        .stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).current_dir("/").process_group(0).spawn()
}

fn reach(folder: &Path, from: &str) -> Result<Knock, String> {
    let (begin, mut started) = (Instant::now(), None::<Child>);
    loop {
        if let Some(knock) = door::knock(folder, from)? { return Ok(knock); }
        match &mut started {
            Some(her) => match her.try_wait() { Ok(Some(end)) if !end.success() => return Err("she could not be started".into()), Ok(Some(_)) => started = None, _ => {} },
            None => started = Some(std::env::current_exe().and_then(|exe| start_her(&exe, &["--linked"])).map_err(|e| format!("she could not be started: {}", e.kind()))?),
        }
        if begin.elapsed() > COMING { return Err("she does not answer".into()); }
        std::thread::sleep(Duration::from_millis(40));
    }
}

pub fn run(harness: &str) -> ExitCode {
    let gone = |why: &str| { eprintln!("petrunner link: {why}"); ExitCode::FAILURE };
    if !words::harness(harness) { return gone("a harness has a name of small letters, digits and -"); }
    let Knock { mut lines, mut out, first } = match reach(&door::folder(), harness) { Ok(knock) => knock, Err(why) => return gone(&why) };
    let say = |line: &str| { let mut to = io::stdout(); let _ = to.write_all(line.as_bytes()).and_then(|()| to.flush()); };
    say(&words::write(&first));
    let back = std::thread::spawn(move || {
        while let Ok(Some(line)) = words::line(&mut lines) { say(&format!("{line}\n")); }
        std::process::exit(0);
    });
    let mut from = io::stdin().lock();
    loop {
        match words::line(&mut from) {
            Ok(Some(line)) => if out.write_all(format!("{line}\n").as_bytes()).is_err() { return ExitCode::SUCCESS; },
            Ok(None) => break,
            Err(e) => return gone(&e.to_string()),
        }
    }
    let _ = out.shutdown(Shutdown::Write);
    let _ = back.join();
    ExitCode::SUCCESS
}

pub fn tell(said: &[Said]) -> Result<bool, String> {
    let Some(Knock { mut lines, mut out, .. }) = door::knock(&door::folder(), words::OWN)? else { return Ok(false) };
    for said in said {
        out.write_all(words::write(said).as_bytes()).map_err(|e| format!("she is gone: {}", e.kind()))?;
        if *said == Said::Quit {
            while let Ok(Some(_)) = words::line(&mut lines) {}
            break;
        }
        let answer = words::line(&mut lines).ok().flatten().ok_or("she is gone")?;
        if let Ok(Reply::No { why }) = serde_json::from_str(&answer) { return Err(why); }
    }
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_of_a_harness_are_not_handed_to_her() {
        for name in ["HOME", "WAYLAND_DISPLAY", "XDG_RUNTIME_DIR", "LC_ALL", "LANG", "PULSE_SERVER", "ALSA_CONFIG_PATH"] { assert!(kept(name), "{name}"); }
        for name in ["ANTHROPIC_API_KEY", "OPENAI_API_KEY", "GITHUB_TOKEN", "AWS_SECRET_ACCESS_KEY", "SSH_AUTH_SOCK", "CLAUDECODE", "XDG", "HOMES"] { assert!(!kept(name), "{name}"); }
    }
}
