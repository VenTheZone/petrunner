use cpal::traits::{DeviceTrait, HostTrait, StreamTrait};
use futures::executor::block_on;
use pulseaudio::{Client, protocol};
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

fn server() -> Option<Client> {
    let socket = UnixStream::connect(pulseaudio::socket_path_from_env()?).ok()?;
    socket.set_read_timeout(Some(WAIT)).and_then(|()| socket.set_write_timeout(Some(WAIT))).ok()?;
    let cookie = pulseaudio::cookie_path_from_env().and_then(|path| std::fs::read(path).ok()).unwrap_or_else(|| vec![0; 256]);
    Client::new_unix(c"petrunner", socket, Some(cookie)).ok()
}

fn hears_the_room(source: &protocol::SourceInfo) -> bool { source.monitor_of_sink_index.is_none() }

pub fn devices() -> Vec<(String, String)> {
    let Some(all) = server().and_then(|server| block_on(server.list_sources()).ok()) else { return vec![] };
    all.into_iter().filter(hears_the_room).map(|source| {
        let id = source.name.to_string_lossy().into_owned();
        (id.clone(), source.description.map_or(id, |name| name.to_string_lossy().into_owned()))
    }).collect()
}

enum Open { Server(#[allow(dead_code)] pulseaudio::RecordStream), Alsa(#[allow(dead_code)] cpal::Stream) }

fn open(chosen: &str, into: Sink) -> Result<Open, &'static str> {
    match server() {
        Some(server) => on_server(&server, chosen, into),
        None => on_alsa(chosen, into),
    }
}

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

fn record(chosen: &str, stopped: &mpsc::Receiver<()>, peak: &Arc<AtomicU32>) -> Did {
    let over = || matches!(stopped.try_recv(), Err(mpsc::TryRecvError::Disconnected));
    if over() { return Did::Closed(vec![]); }
    let into = Sink { heard: Heard::default(), peak: peak.clone(), last: Arc::new(Mutex::new(Instant::now() + WAIT)) };
    let stream = match open(chosen, into.clone()) { Ok(stream) => stream, Err(why) => return Did::Failed(why) };
    let end = Instant::now() + MOST;
    while stopped.recv_timeout(STEP) == Err(mpsc::RecvTimeoutError::Timeout) && Instant::now() < end && into.last.lock().unwrap_or_else(PoisonError::into_inner).elapsed() < SILENT {}
    match stream {
        Open::Server(stream) => { let _ = block_on(stream.delete()); }
        Open::Alsa(stream) => drop(stream),
    }
    let samples = std::mem::take(&mut *into.heard.lock().unwrap_or_else(PoisonError::into_inner));
    Did::Closed(samples)
}
