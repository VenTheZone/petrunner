use crate::{Error, Pinned, THREADS, files, whole};
use sherpa_onnx::{GenerationConfig, OfflineTts, OfflineTtsConfig, OfflineTtsModelConfig, OfflineTtsSupertonicModelConfig};
use std::collections::HashMap;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

const FOLDER: &str = "sherpa-onnx-supertonic-3-tts-int8-2026-05-11";
const VOICE: i32 = 1;
const FILES: [Pinned; 7] = [
    ("duration_predictor.int8.onnx", &[(3_700_147, "c3eb91414d5ff8a7a239b7fe9e34e7e2bf8a8140d8375ffb14718b1c639325db")]),
    ("text_encoder.int8.onnx", &[(36_416_150, "c7befd5ea8c3119769e8a6c1486c4edc6a3bc8365c67621c881bbb774b9902ff")]),
    ("vector_estimator.int8.onnx", &[(78_400_833, "20cd86fa5c6effedfda0e7cffe5b0569ca401c440a0c3a1d72bf39286c0db3fd")]),
    ("vocoder.int8.onnx", &[(25_991_073, "e923d60f53f95eb1ce235f1dc33ec56d9c057823c96fa6f8acf98f32b0da6152")]),
    ("tts.json", &[(8_253, "42078d3aef1cd43ab43021f3c54f47d2d75ceb4e75f627f118890128b06a0d09")]),
    ("unicode_indexer.bin", &[(262_144, "8402ca48e5189a8950138580b0fff64db6f072f24ac07cd54ba8b2fbb9883b30")]),
    ("voice.bin", &[(517_168, "67d5209b0ee8ce6c74105ffbe12fe6a7628aea3b4ba2fcb308a4a67938a93ce8")]),
];
const STEPS: i32 = 8;
const BETWEEN: f64 = 0.3;
const TEXT_MAX: usize = 10_000;
const RAISED_BY: f64 = 2.0;

#[derive(Clone, Copy)]
struct Mood {
    speed: f64,
    semitones: f64,
    pause: f64,
    db: f32,
}

const fn mood(speed: f64, semitones: f64, pause: f64, db: f32) -> Mood {
    Mood { speed, semitones, pause, db }
}

const PLAIN: Mood = mood(0.95, RAISED_BY, 1.0, 0.0);
const MOODS: [(&str, Mood); 5] = [
    ("happy", mood(1.00, 2.6, 0.85, 1.0)),
    ("cheeky", mood(0.95, 2.3, 1.25, 0.0)),
    ("sorry", mood(0.88, 1.3, 1.8, -2.0)),
    ("surprised", mood(1.00, 2.9, 1.0, 1.0)),
    ("calm", mood(0.90, 1.5, 1.8, -1.0)),
];

#[derive(Debug)]
pub struct Audio {
    pub samples: Vec<f32>,
    pub rate: u32,
}

pub struct Light(OfflineTts);

impl Light {
    pub fn load(folder: &Path) -> Result<Light, Error> {
        let found = Light::files(folder)?;
        whole(&found, FILES)?;
        let [duration_predictor, text_encoder, vector_estimator, vocoder, tts_json, unicode_indexer, voice_style] = found;
        let supertonic = OfflineTtsSupertonicModelConfig { duration_predictor, text_encoder, vector_estimator, vocoder, tts_json, unicode_indexer, voice_style };
        let model = OfflineTtsModelConfig { supertonic, num_threads: THREADS, ..Default::default() };
        let config = OfflineTtsConfig { model, max_num_sentences: 1, silence_scale: 0.2, ..Default::default() };
        OfflineTts::create(&config).map(Light).ok_or_else(|| Error::Load(folder.join(FOLDER)))
    }

    pub(crate) fn files(folder: &Path) -> Result<[Option<String>; 7], Error> {
        files(&folder.join(FOLDER), FILES)
    }

    pub fn say(&self, text: &str, mood: Option<&str>) -> Result<Audio, Error> {
        self.line(text, mood, 0.0, &Arc::default())
    }

    pub fn say_unraised(&self, text: &str, mood: Option<&str>) -> Result<Audio, Error> {
        self.line(text, mood, RAISED_BY, &Arc::default())
    }

    pub(crate) fn say_until(&self, text: &str, mood: Option<&str>, raised: bool, stop: &Arc<AtomicBool>) -> Result<Audio, Error> {
        self.line(text, mood, if raised { 0.0 } else { RAISED_BY }, stop)
    }

    fn line(&self, text: &str, mood: Option<&str>, added: f64, stop: &Arc<AtomicBool>) -> Result<Audio, Error> {
        if text.chars().nth(TEXT_MAX).is_some() {
            return Err(Error::TooLong);
        }
        let text = text.replace('\0', " ");
        if text.trim().is_empty() {
            return Err(Error::Nothing);
        }
        let rate = self.0.sample_rate();
        let plan = plan(mood, added, rate);
        let between = BETWEEN * f64::from(plan.from) / f64::from(rate);
        let how = GenerationConfig {
            sid: VOICE,
            num_steps: STEPS,
            speed: plan.speed,
            extra: Some(HashMap::from([("lang".into(), "en".into()), ("silence_duration".into(), between.into())])),
            ..Default::default()
        };
        let flag = stop.clone();
        let audio = self.0.generate_with_config(&text, &how, Some(move |_: &[f32], _: f32| !flag.load(Ordering::Relaxed))).ok_or(Error::Nothing)?;
        if stop.load(Ordering::Relaxed) {
            return Err(Error::Cancelled);
        }
        if audio.samples().is_empty() {
            return Err(Error::Nothing);
        }
        Ok(Audio { samples: shape(audio.samples().to_vec(), rate, &plan), rate: rate as u32 })
    }
}

struct Plan {
    speed: f32,
    from: i32,
    pause: f64,
    db: f32,
}

fn plan(mood: Option<&str>, added: f64, rate: i32) -> Plan {
    let m = MOODS.iter().find(|(name, _)| Some(*name) == mood).map_or(PLAIN, |(_, m)| *m);
    let up = m.semitones - added;
    let from = if up == 0.0 { rate } else { (f64::from(rate) * 2f64.powf(up / 12.0) / 50.0).round() as i32 * 50 };
    Plan { speed: (m.speed * f64::from(rate) / f64::from(from)) as f32, from, pause: m.pause, db: m.db }
}

fn shape(mut samples: Vec<f32>, rate: i32, plan: &Plan) -> Vec<f32> {
    if plan.from != rate {
        samples = resampled(&samples, plan.from, rate);
    }
    if plan.pause != 1.0 {
        samples = paused(&samples, rate as usize, plan.pause);
    }
    if plan.db != 0.0 {
        let peak = samples.iter().fold(0.0f32, |peak, x| peak.max(x.abs()));
        let gain = 10f32.powf(plan.db / 20.0).min(0.99 / peak.max(f32::MIN_POSITIVE));
        samples.iter_mut().for_each(|x| *x *= gain);
    }
    samples
}

pub(crate) fn resampled(samples: &[f32], from: i32, to: i32) -> Vec<f32> {
    const WIDE: usize = 64;
    let (mut a, mut b) = (from as usize, to as usize);
    while b != 0 {
        (a, b) = (b, a % b);
    }
    let (down, up) = (from as usize / a, to as usize / a);
    let cutoff = 0.93 * (up as f64 / down as f64).min(1.0);
    let weights: Vec<f32> = (0..up)
        .flat_map(|place| {
            let taps: Vec<f64> = (0..=2 * WIDE)
                .map(|tap| {
                    let away = tap as f64 - WIDE as f64 - place as f64 / up as f64;
                    let x = std::f64::consts::PI * cutoff * away;
                    let sinc = if x == 0.0 { 1.0 } else { x.sin() / x };
                    let edge = std::f64::consts::PI * (away / (WIDE + 1) as f64).clamp(-1.0, 1.0);
                    sinc * (0.42 + 0.5 * edge.cos() + 0.08 * (2.0 * edge).cos())
                })
                .collect();
            let sum: f64 = taps.iter().sum();
            taps.into_iter().map(move |w| (w / sum) as f32)
        })
        .collect();
    (0..samples.len() * up / down)
        .map(|n| {
            let (at, place) = (n * down / up, n * down % up);
            let first = at.saturating_sub(WIDE);
            let weights = &weights[place * (2 * WIDE + 1) + (first + WIDE - at)..(place + 1) * (2 * WIDE + 1)];
            dot(&samples[first..], weights)
        })
        .collect()
}

fn dot(a: &[f32], b: &[f32]) -> f32 {
    let n = a.len().min(b.len());
    let ((a, a_rest), (b, b_rest)) = (a[..n].as_chunks::<8>(), b[..n].as_chunks::<8>());
    let rest: f32 = a_rest.iter().zip(b_rest).map(|(x, y)| x * y).sum();
    let mut sums = [0.0f32; 8];
    for (a, b) in a.iter().zip(b) {
        for i in 0..8 {
            sums[i] += a[i] * b[i];
        }
    }
    rest + sums.iter().sum::<f32>()
}

fn paused(samples: &[f32], rate: usize, factor: f64) -> Vec<f32> {
    let frame = rate / 100;
    let floor = samples.iter().fold(0.0f32, |peak, x| peak.max(x.abs())) / 50.0;
    let quiet: Vec<bool> = samples.chunks(frame).map(|f| (f.iter().map(|x| x * x).sum::<f32>() / f.len() as f32).sqrt() <= floor).collect();
    let mut out = Vec::with_capacity(samples.len());
    let (mut taken, mut i) = (0, 0);
    while i < quiet.len() {
        let start = i;
        while i < quiet.len() && quiet[i] == quiet[start] {
            i += 1;
        }
        if !quiet[start] || i - start < 10 || start == 0 || i == quiet.len() {
            continue;
        }
        let length = (i - start) * frame;
        let wanted = (length as f64 * factor).round() as usize;
        let middle = start * frame + length / 2;
        if wanted > length {
            out.extend_from_slice(&samples[taken..middle]);
            out.resize(out.len() + wanted - length, 0.0);
            taken = middle;
        } else {
            let cut = length - wanted;
            out.extend_from_slice(&samples[taken..middle - cut / 2]);
            taken = middle - cut / 2 + cut;
        }
    }
    out.extend_from_slice(&samples[taken..]);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const RATE: i32 = 44100;

    fn tone(hz: f64, seconds: f64) -> Vec<f32> {
        (0..(seconds * f64::from(RATE)) as usize).map(|i| (0.5 * (std::f64::consts::TAU * hz * i as f64 / f64::from(RATE)).sin()) as f32).collect()
    }
    fn quiet(seconds: f64) -> Vec<f32> {
        vec![0.0; (seconds * f64::from(RATE)) as usize]
    }
    fn rms(s: &[f32]) -> f64 {
        (s.iter().map(|x| f64::from(*x).powi(2)).sum::<f64>() / s.len() as f64).sqrt()
    }
    fn hz(s: &[f32]) -> f64 {
        let s = &s[1000..s.len() - 1000];
        let ups: Vec<f64> = s.windows(2).enumerate().filter(|(_, w)| w[0] < 0.0 && w[1] >= 0.0).map(|(i, w)| i as f64 + f64::from(-w[0] / (w[1] - w[0]))).collect();
        (ups.len() - 1) as f64 * f64::from(RATE) / (ups[ups.len() - 1] - ups[0])
    }
    fn up(semitones: f64) -> f64 {
        2f64.powf(semitones / 12.0)
    }

    #[test]
    fn each_mood_changes_what_the_table_says_and_no_mood_nothing() {
        for (mood, speed, semitones, pause, db) in [
            (None, 0.95, 2.0, 1.0, 0.0),
            (Some("happy"), 1.00, 2.6, 0.85, 1.0),
            (Some("cheeky"), 0.95, 2.3, 1.25, 0.0),
            (Some("sorry"), 0.88, 1.3, 1.8, -2.0),
            (Some("surprised"), 1.00, 2.9, 1.0, 1.0),
            (Some("calm"), 0.90, 1.5, 1.8, -1.0),
            (Some("furious"), 0.95, 2.0, 1.0, 0.0),
            (Some(""), 0.95, 2.0, 1.0, 0.0),
        ] {
            for added in [0.0, 2.0] {
                let p = plan(mood, added, RATE);
                let raised = f64::from(p.from) / f64::from(RATE);
                assert!((raised / up(semitones - added) - 1.0).abs() < 0.001, "{mood:?} {added}: {raised}");
                assert!((f64::from(p.speed) * raised - speed).abs() < 1e-4, "{mood:?} {added}: {}", p.speed);
                assert_eq!((p.pause, p.db), (pause, db), "{mood:?}");
            }
        }
        let p = plan(None, 2.0, RATE);
        assert_eq!((p.speed, p.from), (0.95, RATE));
        let line = [tone(300.0, 0.5), quiet(0.3), tone(300.0, 0.5)].concat();
        assert_eq!(shape(line.clone(), RATE, &p), line);
    }

    #[test]
    fn raising_shortens_by_the_same_as_it_raises() {
        let p = plan(None, 0.0, RATE);
        let out = shape(tone(1000.0, 2.0), RATE, &p);
        let factor = f64::from(p.from) / f64::from(RATE);
        assert!((out.len() as f64 - 2.0 * f64::from(RATE) / factor).abs() < 2.0, "{}", out.len());
        assert!((hz(&out) / (1000.0 * factor) - 1.0).abs() < 0.001, "{}", hz(&out));
        assert!((1200.0 * (factor / up(2.0)).log2()).abs() < 1.0, "within a cent of two semitones");
    }

    #[test]
    fn raising_does_not_alias_and_keeps_the_highs() {
        let p = plan(None, 0.0, RATE);
        for high in [20_500.0, 21_000.0, 21_800.0] {
            let out = shape(tone(high, 1.0), RATE, &p);
            let db = 20.0 * (rms(&out[1000..out.len() - 1000]) / rms(&tone(high, 1.0))).log10();
            assert!(db < -40.0, "{high} Hz left {db:.1} dB");
        }
        for kept in [200.0, 4000.0, 12_000.0, 16_000.0] {
            let out = shape(tone(kept, 1.0), RATE, &p);
            let db = 20.0 * (rms(&out[1000..out.len() - 1000]) / rms(&tone(kept, 1.0))).log10();
            assert!(db.abs() < 1.0, "{kept} Hz changed by {db:.1} dB");
        }
    }

    #[test]
    fn only_quiet_of_a_tenth_of_a_second_inside_the_line_is_stretched() {
        let line = [quiet(0.3), tone(300.0, 0.5), quiet(0.2), tone(300.0, 0.5), quiet(0.05), tone(300.0, 0.5), quiet(0.4)].concat();
        for pause in [1.8, 0.85] {
            let out = shape(line.clone(), RATE, &Plan { speed: 0.95, from: RATE, pause, db: 0.0 });
            let grown = out.len() as f64 - line.len() as f64;
            assert!((grown / f64::from(RATE) - 0.2 * (pause - 1.0)).abs() < 0.025, "{pause}: {grown}");
            assert_eq!(out[..(0.7 * f64::from(RATE)) as usize], line[..(0.7 * f64::from(RATE)) as usize]);
            assert_eq!(out[out.len() - RATE as usize..], line[line.len() - RATE as usize..]);
        }
    }

    #[test]
    fn louder_and_softer_by_the_table_and_never_clipped() {
        let line = tone(300.0, 0.5);
        for db in [1.0, -2.0] {
            let out = shape(line.clone(), RATE, &Plan { speed: 0.95, from: RATE, pause: 1.0, db });
            assert!((20.0 * (rms(&out) / rms(&line)).log10() - f64::from(db)).abs() < 0.01);
        }
        let full: Vec<f32> = line.iter().map(|x| x * 1.95).collect();
        let out = shape(full, RATE, &Plan { speed: 0.95, from: RATE, pause: 1.0, db: 1.0 });
        assert!(out.iter().all(|x| x.abs() <= 1.0));
    }
}
