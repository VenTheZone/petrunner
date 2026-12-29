#![cfg_attr(windows, windows_subsystem = "windows")]

use data_encoding::BASE64;
use nr_voice::{Ear, Error, Speech, Voice, mouth_track};
use serde_json::{Map, Value, json};
use std::fs::File;
use std::io::{BufRead, Read, Write};
#[cfg(unix)]
use std::os::fd::AsFd;
use std::path::PathBuf;
use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

const LINE_MAX: u64 = 16 << 20;

fn main() -> ExitCode {
    let Some(options) = options() else {
        eprintln!("usage: nr-voice <the folder with the two models> [--raised] [--voice4 <its folder>] [--idle <seconds>]");
        return ExitCode::from(2);
    };
    match run(options) {
        Ok(()) => unsafe { libc::_exit(0) },
        Err(e) => {
            eprintln!("nr-voice: {e}");
            ExitCode::FAILURE
        }
    }
}

struct Options {
    folder: PathBuf,
    voice4: Option<PathBuf>,
    raised: bool,
    idle: Duration,
}

fn options() -> Option<Options> {
    let mut args = std::env::args_os().skip(1);
    let mut options = Options { folder: args.next()?.into(), voice4: None, raised: false, idle: Duration::from_secs(120) };
    while let Some(arg) = args.next() {
        match arg.to_str()? {
            "--raised" => options.raised = true,
            "--voice4" => options.voice4 = Some(args.next()?.into()),
            "--idle" => options.idle = Duration::from_secs(args.next()?.to_str()?.parse().ok()?),
            _ => return None,
        }
    }
    Some(options)
}

fn point(from: i32, to: i32) -> std::io::Result<()> {
    if unsafe { libc::dup2(to, from) } < 0 {
        return Err(std::io::Error::last_os_error());
    }
    #[cfg(windows)]
    {
        use windows_sys::Win32::System::Console::{STD_ERROR_HANDLE, STD_OUTPUT_HANDLE, SetStdHandle};
        unsafe { SetStdHandle(if from == 1 { STD_OUTPUT_HANDLE } else { STD_ERROR_HANDLE }, libc::get_osfhandle(from) as _) };
    }
    Ok(())
}

fn nowhere() -> std::io::Result<i32> {
    #[cfg(unix)]
    let name = c"/dev/null";
    #[cfg(windows)]
    let name = c"NUL";
    let fd = unsafe { libc::open(name.as_ptr(), libc::O_WRONLY) };
    if fd < 0 { Err(std::io::Error::last_os_error()) } else { Ok(fd) }
}

#[cfg(unix)]
fn no_dump() -> std::io::Result<()> {
    let none = libc::rlimit { rlim_cur: 0, rlim_max: 0 };
    if unsafe { libc::setrlimit(libc::RLIMIT_CORE, &none) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    #[cfg(target_os = "linux")]
    if unsafe { libc::prctl(libc::PR_SET_DUMPABLE, 0) } != 0 {
        return Err(std::io::Error::last_os_error());
    }
    Ok(())
}

#[cfg(windows)]
fn no_dump() -> std::io::Result<()> {
    use windows_sys::Win32::System::Diagnostics::Debug::{EXCEPTION_POINTERS, SEM_FAILCRITICALERRORS, SEM_NOGPFAULTERRORBOX, SetErrorMode, SetUnhandledExceptionFilter};
    unsafe extern "system" fn end(_: *const EXCEPTION_POINTERS) -> i32 {
        1
    }
    unsafe {
        SetErrorMode(SEM_FAILCRITICALERRORS | SEM_NOGPFAULTERRORBOX);
        SetUnhandledExceptionFilter(Some(end));
    }
    #[cfg(target_env = "msvc")]
    {
        unsafe extern "C" {
            fn _set_abort_behavior(flags: u32, mask: u32) -> u32;
        }
        unsafe { _set_abort_behavior(0, 1 | 2) };
    }
    Ok(())
}

#[cfg(unix)]
fn end_with_parent() {
    let parent = std::os::unix::process::parent_id();
    std::thread::spawn(move || {
        while std::os::unix::process::parent_id() == parent {
            std::thread::sleep(Duration::from_millis(500));
        }
        unsafe { libc::_exit(0) }
    });
}

#[cfg(windows)]
fn end_with_parent() {
    use windows_sys::Win32::Foundation::{CloseHandle, INVALID_HANDLE_VALUE};
    use windows_sys::Win32::System::Diagnostics::ToolHelp::{CreateToolhelp32Snapshot, PROCESSENTRY32W, Process32FirstW, Process32NextW, TH32CS_SNAPPROCESS};
    use windows_sys::Win32::System::Threading::{INFINITE, OpenProcess, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    let parent = unsafe {
        let all = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0);
        if all == INVALID_HANDLE_VALUE {
            return;
        }
        let mut one = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..std::mem::zeroed() };
        let mut there = Process32FirstW(all, &mut one);
        while there != 0 && one.th32ProcessID != std::process::id() {
            there = Process32NextW(all, &mut one);
        }
        CloseHandle(all);
        if there == 0 {
            return;
        }
        OpenProcess(PROCESS_SYNCHRONIZE, 0, one.th32ParentProcessID)
    };
    if parent.is_null() {
        return;
    }
    let parent = parent as usize;
    std::thread::spawn(move || {
        unsafe {
            WaitForSingleObject(parent as _, INFINITE);
            libc::_exit(0)
        }
    });
}

fn run(options: Options) -> Result<(), Box<dyn std::error::Error>> {
    no_dump()?;
    #[cfg(unix)]
    let mut replies = File::from(std::io::stdout().as_fd().try_clone_to_owned()?);
    #[cfg(windows)]
    let mut replies = File::from(std::os::windows::io::AsHandle::as_handle(&std::io::stdout()).try_clone_to_owned()?);
    point(1, 2).or_else(|_| point(1, nowhere()?))?;
    end_with_parent();
    std::panic::set_hook(Box::new(|p| {
        eprintln!("nr-voice: bug at {}", p.location().map(ToString::to_string).unwrap_or_default());
        unsafe { libc::_exit(101) }
    }));

    let speech = Arc::new(Speech::open(&options.folder, options.voice4.as_deref())?);
    let resting = speech.clone();
    std::thread::spawn(move || {
        loop {
            std::thread::sleep(Duration::from_millis(500));
            resting.rest_unused(options.idle);
        }
    });
    let nowhere = nowhere()?;
    point(1, nowhere)?;
    point(2, nowhere)?;
    writeln!(replies, "{}", json!({"ready": true}))?;

    let replies = Arc::new(Mutex::new(replies));
    let hearing = worker(speech.clone(), options.raised, replies.clone());
    let saying = worker(speech.clone(), options.raised, replies.clone());
    let mut stop = Arc::new(AtomicBool::new(false));
    let mut input = std::io::stdin().lock();
    let mut line = Vec::new();
    loop {
        line.clear();
        if (&mut input).take(LINE_MAX).read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if line.len() as u64 == LINE_MAX && !line.ends_with(b"\n") {
            input.skip_until(b'\n')?;
            reply(&replies, json!({"id": null, "error": "ValueError"}));
            continue;
        }
        let request = serde_json::from_slice::<Value>(&line);
        match request.as_ref().ok().and_then(|r| r["op"].as_str()) {
            Some("hear") => hearing.send((request, stop.clone()))?,
            Some("say" | "rest") => saying.send((request, stop.clone()))?,
            _ => {
                reply(&replies, answer(&speech, options.raised, request, &stop));
                if stop.load(Ordering::Relaxed) {
                    stop = Arc::default();
                }
            }
        }
    }
}

type Job = (serde_json::Result<Value>, Arc<AtomicBool>);

fn worker(speech: Arc<Speech>, raised: bool, replies: Arc<Mutex<File>>) -> Sender<Job> {
    let (send, jobs) = channel::<Job>();
    std::thread::spawn(move || {
        for (request, stop) in jobs {
            reply(&replies, answer(&speech, raised, request, &stop));
        }
    });
    send
}

fn reply(replies: &Mutex<File>, reply: Value) {
    if writeln!(replies.lock().unwrap_or_else(PoisonError::into_inner), "{reply}").is_err() {
        unsafe { libc::_exit(1) }
    }
}

fn name(error: Error) -> &'static str {
    match error {
        Error::Nothing | Error::TooLong => "ValueError",
        other => other.kind(),
    }
}

fn answer(speech: &Speech, raised: bool, request: serde_json::Result<Value>, stop: &Arc<AtomicBool>) -> Value {
    let mut id = Value::Null;
    let done = (|| -> Result<Map<String, Value>, &'static str> {
        let request = request.map_err(|_| "JSONDecodeError")?;
        let request = request.as_object().ok_or("TypeError")?;
        id = request.get("id").ok_or("KeyError")?.clone();
        let text = |key| request.get(key).ok_or("KeyError")?.as_str().ok_or("TypeError");
        let mut reply = Map::new();
        match request.get("op").ok_or("KeyError")?.as_str() {
            Some("hear") => {
                let bytes = BASE64.decode(text("pcm")?.as_bytes()).map_err(|_| "Error")?;
                let (words, rest) = bytes.as_chunks::<4>();
                if !rest.is_empty() {
                    return Err("ValueError");
                }
                let samples: Vec<f32> = words.iter().map(|b| f32::from_le_bytes(*b)).collect();
                reply.insert("text".into(), speech.hear(&samples).map_err(name)?.into());
                if samples.len() > Ear::HEARD_MAX {
                    reply.insert("cut".into(), true.into());
                }
            }
            Some("say") => {
                let mood = request.get("mood").and_then(Value::as_str);
                let asked = request.get("voice").map(|v| v.as_str().ok_or("TypeError")).transpose()?;
                let voice = match asked {
                    None | Some("light") => Voice::Light,
                    Some("voice4") => Voice::Voice4,
                    _ => return Err("ValueError"),
                };
                let line = text("text")?;
                let said = speech.say_until(line, mood, voice, raised, stop).map_err(name)?;
                reply.insert("mouth".into(), mouth_track(&said.audio.samples, said.audio.rate, line).into());
                if asked.is_some() {
                    reply.insert("voice".into(), if said.voice == Voice::Voice4 { "voice4" } else { "light" }.into());
                }
                if let Some(why) = said.instead {
                    reply.insert("why".into(), why.kind().into());
                }
                let bytes: Vec<u8> = said.audio.samples.iter().flat_map(|x| x.to_le_bytes()).collect();
                reply.insert("pcm".into(), BASE64.encode(&bytes).into());
                reply.insert("rate".into(), said.audio.rate.into());
            }
            Some("rest") => speech.rest(),
            Some("cancel") => stop.store(true, Ordering::Relaxed),
            _ => return Err("ValueError"),
        }
        Ok(reply)
    })();
    let mut reply = done.unwrap_or_else(|error| Map::from_iter([("error".into(), error.into())]));
    reply.insert("id".into(), id);
    reply.into()
}
