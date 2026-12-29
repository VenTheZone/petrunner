use crate::light::Audio;
use crate::{Error, Pinned, files, whole};
use data_encoding::BASE64;
use libloading::Library;
use std::ffi::{CStr, CString, c_char, c_void};
use std::mem::{MaybeUninit, offset_of};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const MODEL: [Pinned; 2] = [
    ("qwen-talker-0.6b-base-Q4_K_M-fine8.gguf", &[(693_908_576, "5453488a58c320bb9462d402bfda43655698556a7ea56f165b839ccf2888ad21")]),
    ("qwen-tokenizer-12hz-Q4_K_M.gguf", &[(254_974_752, "cf3788b4d50aaa665fb6e57c170396aae03a3555fea52d2b5d0cda902d658039")]),
];
const ENGINE: &str = "libnr-voice4.so";
const MOODS: [&str; 5] = ["cheeky", "happy", "sorry", "surprised", "calm"];

const CARD: i64 = 1100 << 20;
const MAIN: u64 = 1000 << 20;

const RATE: i32 = 24_000;
const STEPS: f64 = 12.5;
const STEP: usize = 1920;
const CONTEXT: i32 = 560;
const STEPS_MAX: i32 = 330;
const TEXT_MAX: usize = 200;
const SPEAKER: usize = 1024;
const TRACKS: usize = 16;
const VALUES: u16 = 2048;

pub struct Voice4 {
    engine: Engine,
    moods: Vec<Sample>,
}

impl Voice4 {
    pub fn load(folder: &Path) -> Result<Voice4, Error> {
        let engine = Some(folder.join(ENGINE)).filter(|f| cfg!(unix) && f.is_file()).ok_or_else(|| Error::Missing(folder.join(ENGINE)))?;
        let found = files(folder, MODEL)?;
        let moods = MOODS.iter().map(|mood| Sample::read(&folder.join(format!("{mood}.json")))).collect::<Result<_, _>>()?;
        let api = Api::load(&engine)?;
        let free = unsafe { (api.gpu_free)() };
        if free < 0 {
            return Err(Error::NoCard);
        }
        if free < CARD || main_free().is_some_and(|free| free < MAIN) {
            return Err(Error::NoRoom);
        }
        whole(&found, MODEL)?;
        let [talker, codec] = found.map(|f| PathBuf::from(f.unwrap_or_default()));
        let engine = Engine::load(api, &talker, &codec).ok_or_else(|| Error::Load(folder.into()))?;
        Ok(Voice4 { engine, moods })
    }

    pub fn say(&mut self, text: &str, mood: Option<&str>) -> Result<Audio, Error> {
        self.say_until(text, mood, &Arc::default())
    }

    pub(crate) fn say_until(&mut self, text: &str, mood: Option<&str>, stop: &Arc<AtomicBool>) -> Result<Audio, Error> {
        if text.chars().nth(TEXT_MAX).is_some() {
            return Err(Error::TooLong);
        }
        if !text.chars().any(char::is_alphanumeric) {
            return Err(Error::Nothing);
        }
        let line = CString::new(text.replace('\0', " ")).map_err(|_| Error::Nothing)?;
        let sample = &self.moods[MOODS.iter().position(|m| Some(*m) == mood).unwrap_or(0)];
        let most = most_steps(text);
        for _ in 0..2 {
            let sound = self.engine.speak(&line, sample, most, stop)?;
            if sound.len() < most as usize * STEP {
                return trimmed(&sound).map(|samples| Audio { samples, rate: RATE as u32 }).ok_or(Error::Nothing);
            }
        }
        Err(Error::RanOn)
    }
}

fn most_steps(text: &str) -> i32 {
    let digits = text.chars().filter(char::is_ascii_digit).count();
    let seconds = 2.0 + 0.12 * text.chars().count() as f64 + 0.5 * digits as f64;
    ((STEPS * seconds) as i32).min(STEPS_MAX)
}

fn trimmed(sound: &[f32]) -> Option<Vec<f32>> {
    const RATE: usize = self::RATE as usize;
    let loud = |x: &f32| x.abs() > 0.02;
    let (first, last) = (sound.iter().position(loud)?, sound.iter().rposition(loud)?);
    let line = &sound[first.saturating_sub(RATE / 40)..(last + RATE / 10).min(sound.len())];
    let mut out = vec![0.0; RATE / 10];
    out.extend(line.iter().map(|x| x.clamp(-1.0, 1.0)));
    out.resize(out.len() + RATE / 4, 0.0);
    Some(out)
}

fn main_free() -> Option<u64> {
    let info = std::fs::read_to_string("/proc/meminfo").ok()?;
    let line = info.lines().find_map(|l| l.strip_prefix("MemAvailable:"))?;
    Some(line.trim().strip_suffix("kB")?.trim().parse::<u64>().ok()? * 1024)
}

struct Sample {
    words: CString,
    speaker: Vec<f32>,
    codes: Vec<i32>,
}

impl Sample {
    fn read(file: &Path) -> Result<Sample, Error> {
        let bytes = std::fs::read(file).map_err(|_| Error::Missing(file.into()))?;
        Sample::parse(&bytes).ok_or_else(|| Error::Damaged(file.into()))
    }

    fn parse(bytes: &[u8]) -> Option<Sample> {
        let json: serde_json::Value = serde_json::from_slice(bytes).ok()?;
        let bytes = |key: &str| BASE64.decode(json[key].as_str()?.as_bytes()).ok();
        let words = CString::new(json["words"].as_str().filter(|w| !w.trim().is_empty())?).ok()?;
        let (speaker, codes) = (bytes("speaker")?, bytes("codes")?);
        let ((speaker, []), (codes, [])) = (speaker.as_chunks::<4>(), codes.as_chunks::<2>()) else { return None };
        let speaker: Vec<f32> = speaker.iter().map(|b| f32::from_le_bytes(*b)).collect();
        let codes: Vec<u16> = codes.iter().map(|b| u16::from_le_bytes(*b)).collect();
        let steps = codes.len() / TRACKS;
        let fits = speaker.len() == SPEAKER && speaker.iter().all(|x| x.is_finite()) && codes.len() == steps * TRACKS && codes.iter().all(|c| *c < VALUES);
        (fits && steps > 0 && steps as i32 + STEPS_MAX + 20 <= CONTEXT).then(|| Sample { words, speaker, codes: codes.into_iter().map(i32::from).collect() })
    }
}

const ABI: i32 = 7;

#[repr(C)]
struct InitParams {
    abi_version: i32,
    talker_path: *const c_char,
    codec_path: *const c_char,
    use_fa: bool,
    clamp_fp16: bool,
    max_batch: i32,
    codec_chunk_sec: f32,
    device: *const c_char,
    talker_ctx: i32,
    text_on_host: bool,
    drop_file_pages: bool,
}

#[repr(C)]
struct TtsParams {
    abi_version: i32,
    text: *const c_char,
    lang: *const c_char,
    instruct: *const c_char,
    speaker: *const c_char,
    ref_audio_24k: *const f32,
    ref_n_samples: i32,
    ref_text: *const c_char,
    seed: i64,
    max_new_tokens: i32,
    temperature: f32,
    top_k: i32,
    top_p: f32,
    repetition_penalty: f32,
    subtalker_temperature: f32,
    subtalker_top_k: i32,
    subtalker_top_p: f32,
    dump_dir: *const c_char,
    cancel: Option<unsafe extern "C" fn(*mut c_void) -> bool>,
    cancel_user_data: *mut c_void,
    on_chunk: Option<unsafe extern "C" fn(*const f32, i32, *mut c_void) -> bool>,
    on_chunk_user_data: *mut c_void,
    ref_spk_emb: *const f32,
    ref_spk_dim: i32,
    ref_codes: *const i32,
    ref_t: i32,
}

#[cfg(target_pointer_width = "64")]
const _: () = {
    assert!(size_of::<InitParams>() == 56 && size_of::<TtsParams>() == 176);
    assert!(offset_of!(InitParams, codec_chunk_sec) == 32 && offset_of!(InitParams, drop_file_pages) == 53);
    assert!(offset_of!(TtsParams, seed) == 64 && offset_of!(TtsParams, dump_dir) == 104 && offset_of!(TtsParams, ref_t) == 168);
};

enum Context {}

struct Api {
    gpu_free: unsafe extern "C" fn() -> i64,
    init_defaults: unsafe extern "C" fn(*mut InitParams),
    init: unsafe extern "C" fn(*const InitParams) -> *mut Context,
    free: unsafe extern "C" fn(*mut Context),
    tts_defaults: unsafe extern "C" fn(*mut TtsParams),
    synthesize: unsafe extern "C" fn(*mut Context, *const TtsParams, *mut c_void) -> i32,
}

unsafe extern "C" fn quiet(_level: i32, _message: *const c_char, _data: *mut c_void) {}

unsafe extern "C" fn take(samples: *const f32, length: i32, data: *mut c_void) -> bool {
    let sound = unsafe { &mut *data.cast::<Vec<f32>>() };
    let Ok(length) = usize::try_from(length) else { return false };
    if samples.is_null() || length > sound.capacity() - sound.len() {
        return false;
    }
    sound.extend_from_slice(unsafe { std::slice::from_raw_parts(samples, length) });
    true
}

unsafe extern "C" fn stopped(data: *mut c_void) -> bool {
    unsafe { &*data.cast::<AtomicBool>() }.load(Ordering::Relaxed)
}

impl Api {
    fn load(file: &Path) -> Result<Api, Error> {
        let load = || -> Result<Api, libloading::Error> {
            unsafe {
                let library = Library::new(file)?;
                if library.get::<unsafe extern "C" fn() -> i32>(b"qt_abi_version\0").is_ok_and(|abi| abi() != ABI) {
                    return Err(libloading::Error::DlOpenUnknown);
                }
                let log_set: unsafe extern "C" fn(unsafe extern "C" fn(i32, *const c_char, *mut c_void), *mut c_void) = *library.get(b"qt_log_set\0")?;
                let api = Api {
                    gpu_free: *library.get(b"qt_gpu_free\0")?,
                    init_defaults: *library.get(b"qt_init_default_params\0")?,
                    init: *library.get(b"qt_init\0")?,
                    free: *library.get(b"qt_free\0")?,
                    tts_defaults: *library.get(b"qt_tts_default_params\0")?,
                    synthesize: *library.get(b"qt_synthesize\0")?,
                };
                log_set(quiet, std::ptr::null_mut());
                std::mem::forget(library);
                Ok(api)
            }
        };
        load().map_err(|_| Error::Load(file.into()))
    }
}

struct Engine {
    api: Api,
    context: *mut Context,
}

unsafe impl Send for Engine {}

impl Engine {
    fn load(api: Api, talker: &Path, codec: &Path) -> Option<Engine> {
        let [talker, codec] = [talker, codec].map(|f| CString::new(f.to_str()?).ok());
        let (talker, codec) = (talker?, codec?);
        let mut params = MaybeUninit::<InitParams>::zeroed();
        let mut params = unsafe {
            (api.init_defaults)(params.as_mut_ptr());
            params.assume_init()
        };
        if params.abi_version != ABI {
            return None;
        }
        params.talker_path = talker.as_ptr();
        params.codec_path = codec.as_ptr();
        params.talker_ctx = CONTEXT;
        params.text_on_host = true;
        params.drop_file_pages = true;
        let context = unsafe { (api.init)(&params) };
        (!context.is_null()).then_some(Engine { api, context })
    }

    fn speak(&mut self, line: &CStr, sample: &Sample, most: i32, stop: &Arc<AtomicBool>) -> Result<Vec<f32>, Error> {
        let mut params = MaybeUninit::<TtsParams>::zeroed();
        let mut params = unsafe {
            (self.api.tts_defaults)(params.as_mut_ptr());
            params.assume_init()
        };
        params.text = line.as_ptr();
        params.lang = c"english".as_ptr();
        params.max_new_tokens = most;
        params.ref_text = sample.words.as_ptr();
        params.ref_spk_emb = sample.speaker.as_ptr();
        params.ref_spk_dim = sample.speaker.len() as i32;
        params.ref_codes = sample.codes.as_ptr();
        params.ref_t = (sample.codes.len() / TRACKS) as i32;
        let mut sound: Vec<f32> = Vec::with_capacity(most as usize * STEP);
        params.on_chunk = Some(take);
        params.on_chunk_user_data = (&raw mut sound).cast();
        params.cancel = Some(stopped);
        params.cancel_user_data = Arc::as_ptr(stop).cast_mut().cast();
        let status = unsafe { (self.api.synthesize)(self.context, &params, std::ptr::null_mut()) };
        if stop.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if status == 0 && sound.iter().all(|x| x.is_finite()) { Ok(sound) } else { Err(Error::Broken) }
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        unsafe { (self.api.free)(self.context) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::is_whole;

    #[test]
    fn a_line_gets_more_time_by_its_length_and_its_digits_but_never_more_than_there_is_room() {
        assert_eq!(most_steps("The build is ready."), 53);
        assert_eq!(most_steps("10 tests"), 49);
        assert_eq!(most_steps(&"9".repeat(TEXT_MAX)), STEPS_MAX);
        assert!(most_steps(&"a".repeat(TEXT_MAX)) < STEPS_MAX);
    }

    #[test]
    fn a_line_is_trimmed_to_its_sound_with_a_moment_before_and_a_pause_after() {
        let sound = [vec![0.01; 24_000], vec![0.5; 12_000], vec![-1.5; 10], vec![0.0; 24_000]].concat();
        let out = trimmed(&sound).unwrap();
        assert_eq!(out.len(), 2400 + 600 + 12_010 + 2399 + 6000);
        assert_eq!((out[2999], out[3000], out[15_000]), (0.01, 0.5, -1.0));
        assert_eq!(trimmed(&[0.5]).unwrap().len(), 2400 + 1 + 6000);
        assert_eq!((trimmed(&[0.01; 500]), trimmed(&[])), (None, None));
    }

    fn sample(words: &str, speaker: usize, codes: &[u16]) -> Vec<u8> {
        let (speaker, codes): (Vec<u8>, Vec<u8>) = (0.5f32.to_le_bytes().repeat(speaker), codes.iter().flat_map(|c| c.to_le_bytes()).collect());
        serde_json::json!({"words": words, "speaker": BASE64.encode(&speaker), "codes": BASE64.encode(&codes)}).to_string().into_bytes()
    }

    #[test]
    fn the_engine_cannot_hand_over_more_sound_than_there_is_room_for() {
        let mut sound: Vec<f32> = Vec::with_capacity(4);
        let data: *mut c_void = (&raw mut sound).cast();
        let piece = [0.5; 3];
        unsafe {
            assert!(take(piece.as_ptr(), 3, data));
            assert!(!take(piece.as_ptr(), 2, data));
            assert!(!take(std::ptr::null(), 1, data));
            assert!(!take(piece.as_ptr(), -1, data));
        }
        assert_eq!((sound.len(), sound.capacity()), (3, 4));
    }

    #[test]
    fn only_a_sample_that_fits_the_model_reaches_the_engine() {
        let good = Sample::parse(&sample("Hello.", SPEAKER, &[7; 2 * TRACKS])).unwrap();
        assert_eq!((good.speaker.len(), good.codes.len(), good.codes[0]), (SPEAKER, 2 * TRACKS, 7));
        for bad in [
            sample("", SPEAKER, &[7; TRACKS]),
            sample("a\0b", SPEAKER, &[7; TRACKS]),
            sample("Hello.", SPEAKER - 1, &[7; TRACKS]),
            sample("Hello.", SPEAKER, &[]),
            sample("Hello.", SPEAKER, &[7; TRACKS + 1]),
            sample("Hello.", SPEAKER, &[VALUES; TRACKS]),
            sample("Hello.", SPEAKER, &[7; 211 * TRACKS]),
            b"{}".to_vec(),
            b"".to_vec(),
            br#"{"words":"a","speaker":"AAA=","codes":"*"}"#.to_vec(),
        ] {
            assert!(Sample::parse(&bad).is_none(), "{}", String::from_utf8_lossy(&bad[..bad.len().min(80)]));
        }
    }

    #[test]
    fn a_file_is_whole_only_with_its_length_and_its_sum() {
        let file = std::env::temp_dir().join(format!("nr-voice-whole-{}", std::process::id()));
        std::fs::write(&file, "abc").unwrap();
        let sum = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
        assert!(is_whole(&file, 3, sum) && is_whole(&file, 3, sum));
        assert!(!is_whole(&file, 4, sum));
        std::thread::sleep(std::time::Duration::from_millis(20));
        std::fs::write(&file, "abd").unwrap();
        assert!(!is_whole(&file, 3, sum));
        std::fs::remove_file(&file).unwrap();
        assert!(!is_whole(&file, 3, sum));
    }
}
