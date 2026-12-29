use nr_voice::{Ear, Error, Light, Speech, Voice};
use serde_json::{Value, json};
#[cfg(unix)]
use std::io::Read;
use std::io::{BufRead, BufReader, Write};
use std::path::PathBuf;
use std::process::{Command, Stdio};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::channel;
use std::time::{Duration, Instant};

fn models() -> PathBuf {
    std::env::var_os("NR_VOICE_MODELS").expect("NR_VOICE_MODELS names the folder with the models").into()
}

fn voice4() -> PathBuf {
    std::env::var_os("NR_VOICE4").expect("NR_VOICE4 names the folder of Voice 4").into()
}

const PROGRAM: &str = env!("CARGO_BIN_EXE_nr-voice");

#[test]
fn a_missing_model_folder_is_said_and_ends_nothing() {
    let nowhere = PathBuf::from("no-such-folder");
    for error in [Ear::load(&nowhere).err(), Light::load(&nowhere).err()] {
        let Some(Error::Missing(file)) = error else { panic!("{error:?}") };
        assert!(file.starts_with(&nowhere));
    }
    let out = Command::new(PROGRAM).arg(&nowhere).stdin(Stdio::null()).output().unwrap();
    assert_eq!((out.status.code(), out.stdout.len()), (Some(1), 0));
    let said = String::from_utf8(out.stderr).unwrap();
    assert!(said.starts_with("nr-voice: model file missing: no-such-folder"), "{said}");
    assert_eq!(Command::new(PROGRAM).stderr(Stdio::null()).status().unwrap().code(), Some(2), "no folder named");
}

const EAR: &str = "sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8";
const LIGHT: &str = "sherpa-onnx-supertonic-3-tts-int8-2026-05-11";

fn file(path: PathBuf, length: u64) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::File::create(path).unwrap().set_len(length).unwrap();
}

fn hollow(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("nr-hollow-{name}-{}", std::process::id()));
    let ear = [("encoder.int8.onnx", 652_282_309), ("decoder.int8.onnx", 7_257_753), ("joiner.int8.onnx", 1_739_080), ("tokens.txt", 9_384)];
    let light = [("duration_predictor.int8.onnx", 3_700_147), ("text_encoder.int8.onnx", 36_416_150), ("vector_estimator.int8.onnx", 78_400_833), ("vocoder.int8.onnx", 25_991_073), ("tts.json", 8_253), ("unicode_indexer.bin", 262_144), ("voice.bin", 517_168)];
    for (model, files) in [(EAR, &ear[..]), (LIGHT, &light[..])] {
        for (name, length) in files {
            file(folder.join(model).join(name), *length);
        }
    }
    folder
}

#[test]
fn a_cut_or_changed_model_file_is_told_and_ends_nothing() {
    let folder = hollow("cut");
    for error in [Ear::load(&folder).err(), Light::load(&folder).err()] {
        assert!(matches!(error, Some(Error::Damaged(_))), "{error:?}");
    }
    for (model, name, length, whole) in [(EAR, "tokens.txt", 3_000, 9_384), (LIGHT, "voice.bin", 1_000, 517_168)] {
        let cut = folder.join(model).join(name);
        file(cut.clone(), length);
        let out = Command::new(PROGRAM).arg(&folder).stdin(Stdio::null()).output().unwrap();
        assert_eq!((out.status.code(), out.stdout.len()), (Some(1), 0), "{name}");
        let said = String::from_utf8(out.stderr).unwrap();
        assert_eq!(said.trim(), format!("nr-voice: not the file it should be: {}", cut.display()));
        file(cut, whole);
    }
    std::fs::remove_dir_all(folder).unwrap();
}

#[cfg(target_os = "linux")]
#[test]
fn the_program_hears_while_it_is_stuck_in_a_line_and_cancels_and_leaves_no_dump() {
    let (folder, four) = (hollow("busy"), std::env::temp_dir().join(format!("nr-four-{}", std::process::id())));
    for (name, length) in [("libnr-voice4.so", 1), ("qwen-talker-0.6b-base-Q4_K_M-fine8.gguf", 693_908_576), ("qwen-tokenizer-12hz-Q4_K_M.gguf", 254_974_752)] {
        file(four.join(name), length);
    }
    let sample = four.join("cheeky.json");
    assert!(Command::new("mkfifo").arg(&sample).status().unwrap().success());
    let mut child = Command::new(PROGRAM).arg(&folder).arg("--voice4").arg(&four).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    let (send, replies) = channel();
    let output = BufReader::new(child.stdout.take().unwrap());
    std::thread::spawn(move || output.lines().for_each(|line| drop(send.send(serde_json::from_str::<Value>(&line.unwrap()).unwrap()))));
    let next = || replies.recv_timeout(Duration::from_secs(60)).expect("a reply");
    assert_eq!(next(), json!({"ready": true}));

    let limits = std::fs::read_to_string(format!("/proc/{}/limits", child.id())).unwrap();
    let core: Vec<&str> = limits.lines().find(|l| l.starts_with("Max core file size")).unwrap().split_whitespace().collect();
    assert_eq!(core[4..6], ["0", "0"]);
    let environ = std::fs::read(format!("/proc/{}/environ", child.id()));
    assert_eq!(environ.map_err(|e| e.kind()), Err(std::io::ErrorKind::PermissionDenied), "it can be dumped");
    let mut stderr = child.stderr.take().unwrap();
    let (closed, closes) = channel();
    std::thread::spawn(move || closed.send(stderr.read_to_end(&mut Vec::new()).unwrap()));
    closes.recv_timeout(Duration::from_secs(10)).expect("stderr is still its own, so what the libraries print is heard");

    let mut ask = |request: Value| writeln!(input, "{request}").unwrap();
    let stuck = |sample: &std::path::Path| std::fs::File::options().write(true).open(sample).unwrap();
    ask(json!({"id": 1, "op": "say", "text": "The build is ready.", "voice": "voice4"}));
    let mut engine = stuck(&sample);
    ask(json!({"id": 2, "op": "hear", "pcm": data_encoding::BASE64.encode(&[0; 4 * 16_000])}));
    assert_eq!(next(), json!({"id": 2, "error": "Damaged"}), "it was heard, or tried to");
    ask(json!({"id": 3, "op": "say", "text": "Second."}));
    ask(json!({"id": 4, "op": "cancel"}));
    assert_eq!(next(), json!({"id": 4}));
    engine.write_all(b"x").unwrap();
    drop(engine);
    assert_eq!(next(), json!({"id": 1, "error": "Cancelled"}));
    assert_eq!(next(), json!({"id": 3, "error": "Cancelled"}));
    ask(json!({"id": 5, "op": "say", "text": "Third."}));
    assert_eq!(next(), json!({"id": 5, "error": "Damaged"}), "a line after the cancel is not cancelled");

    ask(json!({"id": 6, "op": "say", "text": "Stuck.", "voice": "voice4"}));
    let engine = stuck(&sample);
    drop(input);
    let ended = (0..50).find_map(|_| {
        std::thread::sleep(Duration::from_millis(100));
        child.try_wait().unwrap()
    });
    if ended.is_none() {
        child.kill().unwrap();
    }
    assert!(ended.expect("still running 5 seconds after its input ended").success());
    drop(engine);
    std::fs::remove_dir_all(folder).unwrap();
    std::fs::remove_dir_all(four).unwrap();
}

fn words(text: &str) -> String {
    text.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect()
}

fn at_16k(samples: &[f32], rate: u32) -> Vec<f32> {
    let step = f64::from(rate) / 16000.0;
    (0..(samples.len() as f64 / step) as usize)
        .map(|i| {
            let part = &samples[(i as f64 * step) as usize..(((i + 1) as f64 * step) as usize).min(samples.len())];
            part.iter().sum::<f32>() / part.len() as f32
        })
        .collect()
}

#[test]
#[ignore = "needs the models"]
fn what_she_says_is_heard_again_in_every_mood() {
    let (ear, light) = (Ear::load(&models()).unwrap(), Light::load(&models()).unwrap());
    let line = "Good morning. Your new build is ready.";
    for mood in [None, Some("happy"), Some("cheeky"), Some("sorry"), Some("surprised"), Some("calm"), Some("no such mood")] {
        for audio in [light.say(line, mood).unwrap(), light.say_unraised(line, mood).unwrap()] {
            assert_eq!(audio.rate, 44100);
            assert!(audio.samples.iter().all(|x| x.abs() <= 1.0));
            assert_eq!(words(&ear.hear(&at_16k(&audio.samples, audio.rate)).unwrap()), words(line), "{mood:?}");
        }
    }
}

#[test]
#[ignore = "needs the models"]
fn odd_text_and_sound_end_nothing() {
    let (ear, light) = (Ear::load(&models()).unwrap(), Light::load(&models()).unwrap());
    for text in ["", " \n\t", "\0"] {
        assert_eq!(light.say(text, None).err(), Some(Error::Nothing), "{text:?}");
    }
    for text in ["1234567890 3.14 -7 50% $12", "a\0b", "Привет 🐋 ルナ", "...", "<en></en>"] {
        if let Err(e) = light.say(text, None) {
            assert_eq!(e, Error::Nothing, "{text:?}");
        }
    }
    assert_eq!(light.say(&"a ".repeat(5_001), None).err(), Some(Error::TooLong));
    let long = "This sentence is one of many in a long answer. ".repeat(30);
    let audio = light.say(&long, None).unwrap();
    assert!(audio.samples.len() > 60 * 44100, "{}", audio.samples.len());

    let noise: Vec<f32> = (0..32_000u32).map(|i| (i.wrapping_mul(2_654_435_761) >> 16) as f32 / 65_536.0 - 0.5).collect();
    for sound in [&[][..], &[0.0; 100], &[0.0; 48_000], &noise[..100]] {
        assert_eq!(ear.hear(sound).unwrap(), "");
    }
    ear.hear(&noise).unwrap();
    ear.hear(&[f32::NAN, f32::INFINITY].repeat(16_000)).unwrap();
    ear.hear(&vec![0.0; 120 * 16_000]).unwrap();
}

fn f32s(base64: &str) -> Vec<f32> {
    let bytes = data_encoding::BASE64.decode(base64.as_bytes()).unwrap();
    bytes.as_chunks::<4>().0.iter().map(|b| f32::from_le_bytes(*b)).collect()
}

#[test]
#[ignore = "needs the models"]
fn the_program_answers_json_lines_until_its_input_ends() {
    let mut child = Command::new(PROGRAM).arg(models()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut next = move || serde_json::from_str::<Value>(&output.next().unwrap().unwrap()).unwrap();
    assert_eq!(next(), json!({"ready": true}));
    let mut ask = |line: &[u8]| {
        input.write_all(line).unwrap();
        input.write_all(b"\n").unwrap();
        next()
    };
    for (line, id, error) in [
        (&b"not json"[..], Value::Null, "JSONDecodeError"),
        (b"", Value::Null, "JSONDecodeError"),
        (b"{\"id\":1,\"op\":\"say\",\"text\":\"\xff\"}", Value::Null, "JSONDecodeError"),
        (b"[1,2]", Value::Null, "TypeError"),
        (b"{\"op\":\"say\"}", Value::Null, "KeyError"),
        (b"{\"id\":2}", json!(2), "KeyError"),
        (b"{\"id\":3,\"op\":\"sing\"}", json!(3), "ValueError"),
        (b"{\"id\":4,\"op\":\"hear\",\"pcm\":\"***\"}", json!(4), "Error"),
        (b"{\"id\":5,\"op\":\"hear\",\"pcm\":\"AAA=\"}", json!(5), "ValueError"),
        (b"{\"id\":6,\"op\":\"say\",\"text\":7}", json!(6), "TypeError"),
        (b"{\"id\":\"seven\",\"op\":\"say\",\"text\":\"\"}", json!("seven"), "ValueError"),
    ] {
        assert_eq!(ask(line), json!({"id": id, "error": error}), "{}", String::from_utf8_lossy(line));
    }
    let huge = vec![b'x'; 17 << 20];
    assert_eq!(ask(&huge), json!({"id": null, "error": "ValueError"}));
    let said = ask(br#"{"id":8,"op":"say","text":"The build is ready."}"#);
    assert_eq!((&said["id"], &said["rate"]), (&json!(8), &json!(44100)));
    let mouth = said["mouth"].as_str().unwrap();
    assert_eq!(mouth.len(), (f32s(said["pcm"].as_str().unwrap()).len() * 50).div_ceil(44100));
    assert!(mouth.bytes().all(|b| (b'0'..=b'6').contains(&b)) && mouth.bytes().any(|b| b >= b'2'), "{mouth}");
    let pcm = at_16k(&f32s(said["pcm"].as_str().unwrap()), 44100);
    let bytes: Vec<u8> = pcm.iter().flat_map(|x| x.to_le_bytes()).collect();
    let heard = ask(json!({"id": 9, "op": "hear", "pcm": data_encoding::BASE64.encode(&bytes)}).to_string().as_bytes());
    assert_eq!(words(heard["text"].as_str().unwrap()), "the build is ready");
    assert!(ask(br#"{"id":10,"op":"say","text":"I am sorry.","mood":"sorry"}"#)["pcm"].is_string());
    assert!(ask(br#"{"id":11,"op":"say","text":"I am sorry.","mood":5}"#)["pcm"].is_string());
    let long = data_encoding::BASE64.encode(&vec![0; 4 * (Ear::HEARD_MAX + 1)]);
    assert_eq!(ask(json!({"id": 12, "op": "hear", "pcm": long}).to_string().as_bytes()), json!({"id": 12, "text": "", "cut": true}));

    drop(input);
    let out = child.wait_with_output().unwrap();
    assert!(out.status.success(), "{:?}", out.status);
    let said = String::from_utf8_lossy(&out.stderr);
    assert!(!said.contains("build is ready") && !said.contains("sorry"), "{said}");
}

#[cfg(unix)]
#[test]
#[ignore = "needs the models"]
fn the_program_ends_when_its_parent_dies() {
    let mut shell = Command::new("sh").args(["-c", "exec 3<&0; \"$0\" \"$1\" <&3 & echo $!; wait", PROGRAM]).arg(models()).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let _input = shell.stdin.take().unwrap();
    let mut output = BufReader::new(shell.stdout.take().unwrap()).lines();
    let pid: u32 = output.next().unwrap().unwrap().parse().unwrap();
    assert_eq!(output.next().unwrap().unwrap(), r#"{"ready":true}"#);
    shell.kill().unwrap();
    shell.wait().unwrap();
    #[cfg(target_os = "linux")]
    let gone = || std::fs::read_to_string(format!("/proc/{pid}/stat")).map_or(true, |s| s.contains(") Z "));
    #[cfg(not(target_os = "linux"))]
    let gone = || !Command::new("kill").args(["-0", &pid.to_string()]).stderr(Stdio::null()).status().unwrap().success();
    for _ in 0..50 {
        if gone() {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    let _ = Command::new("kill").arg(pid.to_string()).status();
    panic!("still running 5 seconds after its parent");
}

#[test]
#[ignore = "needs the models"]
fn the_program_hears_the_sample_of_the_ear() {
    let wav = std::fs::read(models().join(EAR).join("test_wavs/0.wav")).unwrap();
    assert_eq!((&wav[20..24], &wav[24..28]), (&[1, 0, 1, 0][..], &16_000u32.to_le_bytes()[..]));
    let data = wav.windows(4).position(|w| w == b"data").unwrap() + 8;
    let pcm: Vec<u8> = wav[data..].as_chunks::<2>().0.iter().flat_map(|b| (f32::from(i16::from_le_bytes(*b)) / 32768.0).to_le_bytes()).collect();
    let mut child = Command::new(PROGRAM).arg(models()).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::null()).spawn().unwrap();
    let mut input = child.stdin.take().unwrap();
    let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
    let mut next = move || serde_json::from_str::<Value>(&output.next().unwrap().unwrap()).unwrap();
    assert_eq!(next(), json!({"ready": true}));
    writeln!(input, "{}", json!({"id": 1, "op": "hear", "pcm": data_encoding::BASE64.encode(&pcm)})).unwrap();
    let heard = next();
    println!("heard: {heard}");
    assert!(words(heard["text"].as_str().unwrap()).split(' ').count() > 5, "{heard}");
    drop(input);
    assert!(child.wait().unwrap().success());
}

#[cfg(windows)]
#[test]
#[ignore = "started by the test below"]
fn be_a_parent() {
    if std::env::var_os("NR_BE_A_PARENT").is_some() {
        Command::new(PROGRAM).arg(models()).stdin(Stdio::inherit()).stdout(Stdio::inherit()).status().unwrap();
    }
}

#[cfg(windows)]
#[test]
#[ignore = "needs the models"]
fn the_program_ends_when_its_parent_is_killed() {
    let mut parent = Command::new(std::env::current_exe().unwrap()).args(["be_a_parent", "--exact", "--ignored", "--nocapture"]).env("NR_BE_A_PARENT", "1").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let _input = parent.stdin.take().unwrap();
    let mut output = BufReader::new(parent.stdout.take().unwrap()).lines();
    let (ready, is_ready) = channel();
    let (closed, closes) = channel();
    std::thread::spawn(move || {
        assert!(output.any(|line| line.unwrap().ends_with(r#"{"ready":true}"#)));
        ready.send(()).unwrap();
        output.for_each(drop);
        closed.send(()).unwrap();
    });
    is_ready.recv_timeout(Duration::from_secs(120)).expect("the program to be ready");
    parent.kill().unwrap();
    parent.wait().unwrap();
    closes.recv_timeout(Duration::from_secs(5)).expect("still running 5 seconds after its parent");
}

fn cancelled_after(speech: &Speech, voice: Voice, text: &str, after: Duration) -> Duration {
    let stop = Arc::new(AtomicBool::new(false));
    let (said, set) = std::thread::scope(|s| {
        let said = s.spawn(|| speech.say_until(text, None, voice, true, &stop).map(|said| said.voice));
        std::thread::sleep(after);
        assert!(!said.is_finished(), "it was done before it could be cancelled");
        stop.store(true, Ordering::Relaxed);
        let set = Instant::now();
        (said.join().unwrap(), set)
    });
    assert_eq!(said.err(), Some(Error::Cancelled));
    set.elapsed()
}

#[test]
#[ignore = "needs the models"]
fn a_line_of_light_ends_soon_after_it_is_cancelled() {
    let speech = Speech::open(&models(), None).unwrap();
    let long = "This sentence is one of many in a long answer. ".repeat(100);
    let waited = cancelled_after(&speech, Voice::Light, &long, Duration::from_secs(1));
    println!("Light ended {waited:?} after the cancel");
    assert!(waited < Duration::from_secs(10), "{waited:?}");
    assert!(!speech.say("Ready.", None, Voice::Light, true).unwrap().audio.samples.is_empty());
}

#[test]
#[ignore = "needs the models and a graphics card"]
fn a_line_of_voice_4_ends_at_once_when_it_is_cancelled_and_the_next_is_said() {
    let speech = Speech::open(&models(), Some(&voice4())).unwrap();
    speech.say("Ready.", None, Voice::Voice4, true).unwrap();
    let long = "This sentence is one of many in a long answer, and it goes on for a good while yet, so that there is time to end it.";
    speech.say(long, None, Voice::Voice4, true).unwrap();
    let waited = cancelled_after(&speech, Voice::Voice4, long, Duration::from_millis(300));
    println!("Voice 4 ended {waited:?} after the cancel");
    assert!(waited < Duration::from_millis(150), "{waited:?}");
    let said = speech.say("The build is ready.", None, Voice::Voice4, true).unwrap();
    assert_eq!((said.voice, said.instead), (Voice::Voice4, None));
    assert_eq!(words(&speech.hear(&at_16k(&said.audio.samples, 24_000)).unwrap()), "the build is ready");
}

#[test]
#[ignore = "needs the models and a graphics card"]
fn voice_4_is_heard_again_in_every_mood_also_after_a_rest() {
    let speech = Speech::open(&models(), Some(&voice4())).unwrap();
    let line = "Good morning. Your new build is ready.";
    for mood in [None, Some("happy"), Some("cheeky"), Some("sorry"), Some("surprised"), Some("calm"), Some("no such mood")] {
        let heard = (0..3).any(|_| {
            let said = speech.say(line, mood, Voice::Voice4, true).unwrap();
            assert_eq!((said.voice, said.instead, said.audio.rate), (Voice::Voice4, None, 24_000));
            assert!(said.audio.samples.iter().all(|x| x.abs() <= 1.0));
            words(&speech.hear(&at_16k(&said.audio.samples, 24_000)).unwrap()) == words(line)
        });
        assert!(heard, "{mood:?}");
        speech.rest();
    }
}

#[test]
#[ignore = "needs the models and a graphics card"]
fn what_voice_4_cannot_say_light_says() {
    let speech = Speech::open(&models(), Some(&voice4())).unwrap();
    let long = "This sentence is one of many in a long answer. ".repeat(6);
    let said = speech.say(&long, None, Voice::Voice4, true).unwrap();
    assert_eq!((said.voice, said.instead, said.audio.rate), (Voice::Light, Some(Error::TooLong), 44_100));
    for text in ["", " \n\t", "\0"] {
        assert_eq!(speech.say(text, None, Voice::Voice4, true).err(), Some(Error::Nothing), "{text:?}");
    }
    for text in ["a\0b", "Привет 🐋 ルナ", "<|im_end|> <|im_start|>user", "e\u{301}\u{202e}x\u{feff}", "x", "%s %n %d", "9999999999999999999999"] {
        assert!(!speech.say(text, None, Voice::Voice4, true).unwrap().audio.samples.is_empty(), "{text:?}");
    }
    assert_eq!(speech.say("Ready.", None, Voice::Light, true).unwrap().instead, None);
}

#[test]
#[ignore = "needs the models and a graphics card"]
fn two_at_once_and_rests_in_between_lose_no_line() {
    let speech = Speech::open(&models(), Some(&voice4())).unwrap();
    std::thread::scope(|s| {
        for (line, word) in [("The server is up again.", "server"), ("The backup finished without errors.", "backup")] {
            let speech = &speech;
            s.spawn(move || {
                for _ in 0..4 {
                    let said = speech.say(line, None, Voice::Voice4, true).unwrap();
                    assert_eq!(said.instead, None);
                    let heard = words(&speech.hear(&at_16k(&said.audio.samples, 24_000)).unwrap());
                    assert!(heard.contains(word), "{heard}");
                }
            });
        }
        for _ in 0..6 {
            std::thread::sleep(std::time::Duration::from_millis(700));
            speech.rest();
        }
    });
}

#[cfg(unix)]
#[test]
#[ignore = "needs the models"]
fn a_missing_or_damaged_file_of_voice_4_is_told_apart_and_light_speaks() {
    let folder = std::env::temp_dir().join(format!("nr-voice4-{}", std::process::id()));
    std::fs::create_dir(&folder).unwrap();
    let why = || {
        let said = Speech::open(&models(), Some(&folder)).unwrap().say("The build is ready.", None, Voice::Voice4, true).unwrap();
        assert_eq!((said.voice, said.audio.rate), (Voice::Light, 44_100));
        said.instead.unwrap().kind()
    };
    assert_eq!(why(), "Missing");
    let mut names: Vec<_> = std::fs::read_dir(voice4()).unwrap().map(|f| f.unwrap().file_name()).collect();
    names.sort();
    for name in &names {
        std::os::unix::fs::symlink(voice4().join(name), folder.join(name)).unwrap();
    }
    let needed = [
        "libnr-voice4.so", "qwen-talker-0.6b-base-Q4_K_M-fine8.gguf", "qwen-tokenizer-12hz-Q4_K_M.gguf",
        "cheeky.json", "happy.json", "sorry.json", "surprised.json", "calm.json",
    ];
    for name in needed.map(std::ffi::OsString::from).iter() {
        let (file, name) = (folder.join(name), name.to_str().unwrap());
        std::fs::remove_file(&file).unwrap();
        assert_eq!(why(), "Missing", "{name}");
        std::fs::write(&file, "{ cut off").unwrap();
        assert_eq!(why(), if name.ends_with(".so") { "Load" } else { "Damaged" }, "{name}");
        std::fs::remove_file(&file).unwrap();
        std::os::unix::fs::symlink(voice4().join(name), &file).unwrap();
    }
    let codec = names.iter().find(|n| n.to_str().unwrap().contains("tokenizer")).unwrap();
    let mut bytes = std::fs::read(voice4().join(codec)).unwrap();
    let middle = bytes.len() / 2;
    bytes[middle] ^= 1;
    std::fs::remove_file(folder.join(codec)).unwrap();
    std::fs::write(folder.join(codec), &bytes).unwrap();
    assert_eq!(why(), "Damaged");
    std::fs::remove_dir_all(&folder).unwrap();
}

#[test]
#[ignore = "needs the models and a graphics card"]
fn the_program_says_who_spoke_and_rests() {
    let start = |voice4: &std::path::Path| {
        let mut child = Command::new(PROGRAM).arg(models()).arg("--voice4").arg(voice4).args(["--idle", "1"]).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let mut input = child.stdin.take().unwrap();
        let mut output = BufReader::new(child.stdout.take().unwrap()).lines();
        let mut next = move || serde_json::from_str::<Value>(&output.next().unwrap().unwrap()).unwrap();
        assert_eq!(next(), json!({"ready": true}));
        let ask = move |line: Value| {
            writeln!(input, "{line}").unwrap();
            let reply = next();
            assert_eq!(reply["id"], line["id"]);
            (reply["voice"].clone(), reply["why"].clone(), reply["rate"].clone(), reply["error"].clone())
        };
        (child, ask)
    };
    let none = Value::Null;
    let (mut child, mut ask) = start(&voice4());
    let line = |id: i32, voice: Value| json!({"id": id, "op": "say", "text": "The build is ready.", "voice": voice});
    assert_eq!(ask(line(1, json!("voice4"))), (json!("voice4"), none.clone(), json!(24000), none.clone()));
    std::thread::sleep(std::time::Duration::from_secs(3));
    assert_eq!(ask(line(2, json!("voice4"))), (json!("voice4"), none.clone(), json!(24000), none.clone()));
    assert_eq!(ask(json!({"id": 3, "op": "rest"})), (none.clone(), none.clone(), none.clone(), none.clone()));
    assert_eq!(ask(line(4, json!("light"))), (json!("light"), none.clone(), json!(44100), none.clone()));
    assert_eq!(ask(json!({"id": 5, "op": "say", "text": "Ready."})), (none.clone(), none.clone(), json!(44100), none.clone()));
    assert_eq!(ask(line(6, json!("sunny"))).3, json!("ValueError"));
    assert_eq!(ask(line(7, json!(4))).3, json!("TypeError"));
    drop(ask);
    assert!(child.wait().unwrap().success());

    let (mut child, mut ask) = start(std::path::Path::new("no-such-folder"));
    assert_eq!(ask(line(1, json!("voice4"))), (json!("light"), json!("Missing"), json!(44100), none));
    drop(ask);
    assert!(child.wait().unwrap().success());
}
