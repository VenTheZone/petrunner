use crate::{Error, Pinned, THREADS, files, whole};
use sherpa_onnx::{OfflineRecognizer, OfflineRecognizerConfig, OfflineTransducerModelConfig};
use std::path::Path;

const FOLDER: &str = "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8";
const EXTERNAL: u64 = 42_502_569;
const ENCODER: Pinned = ("encoder.int8.onnx", &[(652_282_309, "92a10bd9c23936ea0566c29f963bc57c2a5df4261b6a8921c39abea66557ca8b"), (652_282_309, "928beda4b0aeebed5f577a60d7047a798228073fc3d32782ed3e7526f5760353"), (EXTERNAL, "742e2e690c0e3c4196a7563c78152828e6c11a8c91f8c9152844ea8541355837")]);
const WEIGHTS: Pinned = ("encoder.int8.weights", &[(609_820_416, "b6678f0e972a038eb45f0f891c3a6be4a810131570e1d4b4702112a7b5aacfbb")]);
const DECODER: Pinned = ("decoder.int8.onnx", &[(7_257_753, "4d097bae3bac5c96018d5293ba39f1b657296102b142affda40378f38b020f41")]);
const JOINER: Pinned = ("joiner.int8.onnx", &[(1_739_080, "77a29f3e5ac7d37074e0af465391b80f314015d5b97f0f90c6c7767f1d56f428")]);
const TOKENS: Pinned = ("tokens.txt", &[(9_384, "ec182b70dd42113aff6c5372c75cac58c952443eb22322f57bbd7f53977d497d")]);
const FILES: [Pinned; 4] = [ENCODER, DECODER, JOINER, TOKENS];
const RATE: usize = 16_000;
const MIN_HEARD: usize = RATE / 2;
const PADDED: usize = RATE * 3 / 2;

pub struct Ear(OfflineRecognizer);

impl Ear {
    pub const HEARD_MAX: usize = 60 * RATE;

    pub fn load(folder: &Path) -> Result<Ear, Error> {
        let found = Ear::files(folder)?;
        let kept = folder.join(FOLDER);
        whole(&found, FILES)?;
        if std::fs::metadata(kept.join(ENCODER.0)).is_ok_and(|m| m.len() == EXTERNAL) {
            whole(&files(&kept, [WEIGHTS])?, [WEIGHTS])?;
        }
        let [encoder, decoder, joiner, tokens] = found;
        let mut config = OfflineRecognizerConfig::default();
        config.model_config.transducer = OfflineTransducerModelConfig { encoder, decoder, joiner };
        config.model_config.tokens = tokens;
        config.model_config.num_threads = THREADS;
        config.model_config.model_type = Some("nemo_transducer".into());
        OfflineRecognizer::create(&config).map(Ear).ok_or_else(|| Error::Load(folder.join(FOLDER)))
    }

    pub(crate) fn files(folder: &Path) -> Result<[Option<String>; 4], Error> {
        files(&folder.join(FOLDER), FILES)
    }

    pub(crate) fn is_too_short(samples: &[f32]) -> bool {
        samples.len() < MIN_HEARD
    }

    pub fn hear(&self, samples: &[f32]) -> Result<String, Error> {
        if Ear::is_too_short(samples) {
            return Ok(String::new());
        }
        let mut sound: Vec<f32> = samples.iter().take(Ear::HEARD_MAX).map(|x| if x.is_finite() { *x } else { 0.0 }).collect();
        sound.resize(sound.len().max(PADDED), 0.0);
        let stream = self.0.create_stream();
        stream.accept_waveform(RATE as i32, &sound);
        self.0.decode(&stream);
        Ok(stream.get_result().ok_or(Error::Nothing)?.text.trim().to_owned())
    }
}
