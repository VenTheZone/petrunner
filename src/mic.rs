#![cfg_attr(all(not(target_os = "linux"), feature = "stand-in-mic"), allow(dead_code, unused_imports))]
use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
#[cfg(target_os = "linux")]
use futures::executor::block_on;
#[cfg(target_os = "linux")]
use pulseaudio::{Client, protocol};
#[cfg(target_os = "linux")]
use std::os::unix::net::UnixStream;
use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use std::time::{Duration, Instant};

pub const MOST: Duration = Duration::from_secs(60);
pub const RATE: u32 = 16_000;
const STEP: Duration = Duration::from_millis(20);
const WAIT: Duration = Duration::from_secs(3);
const SILENT: Duration = Duration::from_secs(3);
const NONE: &str = "I found no microphone.";
const GONE: &str = "The microphone you chose is not there. Pick another on the Voice page.";
const SHUT: &str = "I could not open the microphone.";
#[cfg(target_os = "macos")]
const FORBIDDEN: &str = "macOS does not let me use the microphone: allow Petrunner in System Settings, Privacy & Security, Microphone.";
#[cfg(windows)]
const FORBIDDEN: &str = "Windows does not let me use the microphone: allow it in the privacy settings for the microphone, for desktop apps too.";

pub enum Did {
    Closed(Vec<f32>),
    Failed(&'static str),
}

pub struct Mic { _stop: mpsc::Sender<()>, peak: Arc<AtomicU32> }

impl Mic {
    pub fn open(id: String, tell: impl FnOnce(Did) + Send + 'static) -> Mic {
        let (stop, stopped) = mpsc::channel();
        let peak = Arc::new(AtomicU32::new(0));
        let level = peak.clone();
        let _ = std::thread::Builder::new().name("mic".into()).spawn(move || tell(record(&id, &stopped, &level)));
        Mic { _stop: stop, peak }
    }
    pub fn level(&self) -> u32 { self.peak.load(SeqCst) }
}

type Heard = Arc<Mutex<Vec<f32>>>;

#[derive(Clone)]
struct Sink { heard: Heard, peak: Arc<AtomicU32>, last: Arc<Mutex<Instant>> }
impl Sink {
    fn take(&self, sound: impl Iterator<Item = f32>) {
        let mut all = self.heard.lock().unwrap_or_else(PoisonError::into_inner);
        let mut most = 0f32;
        for x in sound {
            let x = if x.is_finite() { x.clamp(-1., 1.) } else { 0. };
            most = most.max(x.abs());
            if all.len() < MOST.as_secs() as usize * RATE as usize { all.push(x); }
        }
        self.peak.store((most * 100.) as u32, SeqCst);
        *self.last.lock().unwrap_or_else(PoisonError::into_inner) = Instant::now();
    }
}

#[cfg(target_os = "linux")]
fn server() -> Option<Client> {
    let socket = UnixStream::connect(pulseaudio::socket_path_from_env()?).ok()?;
    socket.set_read_timeout(Some(WAIT)).and_then(|()| socket.set_write_timeout(Some(WAIT))).ok()?;
    let cookie = pulseaudio::cookie_path_from_env().and_then(|path| std::fs::read(path).ok()).unwrap_or_else(|| vec![0; 256]);
    Client::new_unix(c"petrunner", socket, Some(cookie)).ok()
}

#[cfg(target_os = "linux")]
fn hears_the_room(source: &protocol::SourceInfo) -> bool { source.monitor_of_sink_index.is_none() }

#[cfg(target_os = "linux")]
pub fn devices() -> Vec<(String, String)> {
    let Some(all) = server().and_then(|server| block_on(server.list_sources()).ok()) else { return vec![] };
    all.into_iter().filter(hears_the_room).map(|source| {
        let id = source.name.to_string_lossy().into_owned();
        (id.clone(), source.description.map_or(id, |name| name.to_string_lossy().into_owned()))
    }).collect()
}

#[cfg(target_os = "linux")]
enum Open { Server(#[allow(dead_code)] pulseaudio::RecordStream), Alsa(#[allow(dead_code)] cpal::Stream) }

#[cfg(target_os = "linux")]
fn open(chosen: &str, into: Sink) -> Result<Open, &'static str> {
    match server() {
        Some(server) => on_server(&server, chosen, into),
        None => on_alsa(chosen, into),
    }
}

#[cfg(target_os = "linux")]
fn on_server(server: &Client, chosen: &str, into: Sink) -> Result<Open, &'static str> {
    let source = if chosen.is_empty() { block_on(server.source_info_by_name(protocol::DEFAULT_SOURCE.to_owned())).map_err(|_| NONE)? }
        else { block_on(server.list_sources()).map_err(|_| NONE)?.into_iter().find(|s| s.name.to_string_lossy() == chosen).ok_or(GONE)? };
    if !hears_the_room(&source) { return Err(if chosen.is_empty() { NONE } else { GONE }); }
    let fragment = RATE / 50 * 4;
    let params = protocol::RecordStreamParams {
        sample_spec: protocol::SampleSpec { format: protocol::SampleFormat::Float32Le, sample_rate: RATE, channels: 1 },
        channel_map: protocol::ChannelMap::mono(),
        source_index: Some(source.index),
        buffer_attr: protocol::stream::BufferAttr { max_length: u32::MAX, fragment_size: fragment, ..Default::default() },
        flags: protocol::stream::StreamFlags { adjust_latency: true, no_move: true, ..Default::default() },
        ..Default::default()
    };
    let heard = move |sound: &[u8]| into.take(sound.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)));
    block_on(server.create_record_stream(params, heard)).map(Open::Server).map_err(|_| SHUT)
}

#[cfg(target_os = "linux")]
fn on_alsa(chosen: &str, into: Sink) -> Result<Open, &'static str> {
    if !chosen.is_empty() { return Err(GONE); }
    let device = cpal::default_host().default_input_device().ok_or(NONE)?;
    let stream = device.build_input_stream(
        cpal::StreamConfig { channels: 1, sample_rate: RATE, buffer_size: cpal::BufferSize::Default },
        move |sound: &[f32], _: &cpal::InputCallbackInfo| into.take(sound.iter().copied()),
        |_| {},
        Some(WAIT),
    ).map_err(|_| SHUT)?;
    stream.play().map_err(|_| SHUT)?;
    Ok(Open::Alsa(stream))
}

#[cfg(target_os = "linux")]
fn close(stream: Open) {
    match stream {
        Open::Server(stream) => { let _ = block_on(stream.delete()); }
        Open::Alsa(stream) => drop(stream),
    }
}

#[cfg(not(target_os = "linux"))]
pub fn devices() -> Vec<(String, String)> {
    let Ok(all) = cpal::default_host().input_devices() else { return vec![] };
    all.filter_map(|d| Some((d.id().ok()?.to_string(), d.description().ok()?.name().to_string()))).collect()
}

#[cfg(windows)]
const CONSENT: &str = r"SOFTWARE\Microsoft\Windows\CurrentVersion\CapabilityAccessManager\ConsentStore\microphone";

#[cfg(windows)]
fn denied(key: &str) -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let apps = format!(r"{key}\NonPackaged");
    [(HKEY_LOCAL_MACHINE, key), (HKEY_CURRENT_USER, key), (HKEY_CURRENT_USER, &apps)].into_iter().any(|(root, key)| {
        let (mut value, mut length) = ([0u16; 16], 32u32);
        let failed = unsafe { RegGetValueW(root, wide(key).as_ptr(), wide("Value").as_ptr(), RRF_RT_REG_SZ, std::ptr::null_mut(), value.as_mut_ptr().cast(), &mut length) };
        failed == 0 && value.starts_with(&wide("Deny"))
    })
}

#[cfg(any(not(target_os = "linux"), test))]
struct Resample { step: f64, room: f64, sum: f64 }
#[cfg(any(not(target_os = "linux"), test))]
impl Resample {
    fn new(rate: u32) -> Resample { let step = f64::from(rate) / f64::from(RATE); Resample { step, room: step, sum: 0. } }
    fn push(&mut self, x: f32, out: &mut Vec<f32>) {
        let mut left = 1.;
        while left >= self.room {
            out.push(((self.sum + f64::from(x) * self.room) / self.step) as f32);
            left -= self.room;
            (self.room, self.sum) = (self.step, 0.);
        }
        self.sum += f64::from(x) * left;
        self.room -= left;
    }
}

#[cfg(not(target_os = "linux"))]
struct Open(#[allow(dead_code)] Option<cpal::Stream>);

#[cfg(not(target_os = "linux"))]
fn close(stream: Open) { drop(stream) }

#[cfg(target_os = "macos")]
fn forbidden() -> bool {
    #[link(name = "AVFoundation", kind = "framework")]
    unsafe extern "C" {}
    let Some(device) = objc2::runtime::AnyClass::get(c"AVCaptureDevice") else { return false };
    let audio = objc2_foundation::NSString::from_str("soun");
    let status: isize = unsafe { objc2::msg_send![device, authorizationStatusForMediaType: &*audio] };
    matches!(status, 1 | 2)
}
#[cfg(windows)]
fn forbidden() -> bool { denied(CONSENT) }

#[cfg(all(not(target_os = "linux"), not(feature = "stand-in-mic")))]
fn refused(e: cpal::Error) -> &'static str { if e.message().is_some_and(|m| m.contains("-2147024891")) { FORBIDDEN } else { SHUT } }

#[cfg(all(not(target_os = "linux"), not(feature = "stand-in-mic")))]
fn stream<T: cpal::SizedSample>(device: &cpal::Device, config: cpal::StreamConfig, into: Sink) -> Result<cpal::Stream, cpal::Error> where f32: cpal::FromSample<T> {
    let (channels, mut resample, mut out) = (usize::from(config.channels).max(1), Resample::new(config.sample_rate), vec![]);
    device.build_input_stream(config, move |sound: &[T], _: &cpal::InputCallbackInfo| {
        out.clear();
        for frame in sound.chunks_exact(channels) {
            let sum: f32 = frame.iter().map(|&x| <f32 as cpal::FromSample<T>>::from_sample_(x)).sum();
            resample.push(sum / channels as f32, &mut out);
        }
        into.take(out.iter().copied());
    }, |_| {}, Some(WAIT))
}

#[cfg(all(not(target_os = "linux"), not(feature = "stand-in-mic")))]
fn open(chosen: &str, into: Sink) -> Result<Open, &'static str> {
    use cpal::SampleFormat::{F32, I16, I32};
    if forbidden() { return Err(FORBIDDEN); }
    let host = cpal::default_host();
    let device = if chosen.is_empty() { host.default_input_device().ok_or(NONE)? }
        else { host.input_devices().map_err(|_| NONE)?.find(|d| d.id().is_ok_and(|id| id.to_string() == chosen)).ok_or(GONE)? };
    let config = device.default_input_config().map_err(refused)?;
    let stream = match config.sample_format() {
        F32 => stream::<f32>(&device, config.config(), into),
        I16 => stream::<i16>(&device, config.config(), into),
        I32 => stream::<i32>(&device, config.config(), into),
        _ => return Err(SHUT),
    }.map_err(refused)?;
    stream.play().map_err(refused)?;
    Ok(Open(Some(stream)))
}

#[cfg(all(not(target_os = "linux"), feature = "stand-in-mic"))]
fn open(_: &str, into: Sink) -> Result<Open, &'static str> {
    if forbidden() { return Err(FORBIDDEN); }
    into.take(std::iter::repeat_n(0.1, RATE as usize));
    Ok(Open(None))
}

fn record(chosen: &str, stopped: &mpsc::Receiver<()>, peak: &Arc<AtomicU32>) -> Did {
    let over = || matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    if over() { return Did::Closed(vec![]); }
    let into = Sink { heard: Heard::default(), peak: peak.clone(), last: Arc::new(Mutex::new(Instant::now() + WAIT)) };
    let stream = match open(chosen, into.clone()) { Ok(stream) => stream, Err(why) => return Did::Failed(why) };
    let end = Instant::now() + MOST;
    while stopped.recv_timeout(STEP) == Err(mpsc::RecvTimeoutError::Timeout) && Instant::now() < end && into.last.lock().unwrap_or_else(PoisonError::into_inner).elapsed() < SILENT {}
    close(stream);
    let samples = std::mem::take(&mut *into.heard.lock().unwrap_or_else(PoisonError::into_inner));
    Did::Closed(samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn any_rate_comes_out_at_hers() {
        for rate in [8_000, 16_000, 44_100, 48_000, 96_000] {
            let (mut resample, mut out) = (Resample::new(rate), vec![]);
            for _ in 0..rate { resample.push(0.5, &mut out); }
            assert!(out.len().abs_diff(RATE as usize) <= 1, "{rate}: {}", out.len());
            assert!(out.iter().all(|x| (x - 0.5).abs() < 1e-4), "{rate}");
        }
        let (mut resample, mut out) = (Resample::new(48_000), vec![]);
        for x in [0.3, 0.6, 0.9, -0.3, -0.6, -0.9] { resample.push(x, &mut out); }
        assert!((out[0] - 0.6).abs() < 1e-6 && (out[1] + 0.6).abs() < 1e-6, "{out:?}");
    }

    #[cfg(windows)]
    #[test]
    fn what_the_privacy_settings_forbid_is_seen() {
        let key = format!(r"Software\petrunner-test-{}", std::process::id());
        let set = |under: &str, value: &str| assert!(std::process::Command::new("reg").args(["add", &format!(r"HKCU\{key}{under}"), "/v", "Value", "/d", value, "/f"]).output().unwrap().status.success());
        assert!(!denied(&key), "nothing is set");
        for under in ["", r"\NonPackaged"] {
            set(under, "Allow");
            assert!(!denied(&key));
            set(under, "Deny");
            assert!(denied(&key), "{under}");
            set(under, "Allow");
        }
        assert!(std::process::Command::new("reg").args(["delete", &format!(r"HKCU\{key}"), "/f"]).output().unwrap().status.success());
    }
}
