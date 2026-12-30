use std::path::{Path, PathBuf};

pub const MODELS: [&str; 2] = ["sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8", "sherpa-onnx-supertonic-3-tts-int8-2026-05-11"];

pub struct Check { pub name: &'static str, pub ok: bool, pub help: String }

pub fn checks(_exe: &Path, _speech: &Path, _search: &[PathBuf]) -> Vec<Check> { vec![] }
pub fn offer(_config: &Path, _open: impl FnOnce() -> Result<(), String>) -> Result<(), String> { Ok(()) }
pub fn keep(_config: &Path, _finished: bool) -> std::io::Result<()> { Ok(()) }
pub fn kept(_config: &Path) -> Option<bool> { None }

#[cfg(test)]
mod tests {
    use super::*;

    fn folder(name: &str) -> PathBuf {
        let folder = std::env::temp_dir().join(format!("pr-setup-{}-{name}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        folder
    }

    #[test]
    fn offered_once_to_a_new_user_only() {
        let base = folder("once");
        let (config, mut opened) = (base.join("petrunner"), 0);
        for _ in 0..2 { offer(&config, || { opened += 1; Ok(()) }).unwrap(); }
        assert_eq!((opened, kept(&config)), (1, None), "offered, neither finished nor skipped");
        let old = base.join("old");
        std::fs::create_dir_all(&old).unwrap();
        std::fs::write(old.join("settings.json"), "kept as it is").unwrap();
        offer(&old, || panic!("she has been here before")).unwrap();
        assert_eq!(std::fs::read_to_string(old.join("settings.json")).unwrap(), "kept as it is");
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn what_could_not_be_opened_is_offered_again_and_nothing_unsaved_opens() {
        let base = folder("fail");
        let config = base.join("petrunner");
        assert_eq!(offer(&config, || Err("no window".into())), Err("no window".into()));
        let mut opened = false;
        offer(&config, || { opened = true; Ok(()) }).unwrap();
        assert!(opened);
        std::fs::write(base.join("file"), "").unwrap();
        assert!(offer(&base.join("file/petrunner"), || panic!("once cannot be promised")).is_err());
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn finished_and_skipped_are_remembered() {
        let base = folder("kept");
        let config = base.join("petrunner");
        for finished in [false, true] {
            keep(&config, finished).unwrap();
            assert_eq!(kept(&config), Some(finished));
        }
        offer(&config, || panic!("done with it")).unwrap();
        std::fs::remove_dir_all(base).unwrap();
    }

    #[test]
    fn what_is_missing_is_named_with_what_to_do() {
        let base = folder("checks");
        let exe = base.join("petrunner-window");
        let missing = |all: &[Check]| all.iter().filter(|c| !c.ok).map(|c| c.name).collect::<Vec<_>>();
        let search = [base.join("bin")];
        let all = checks(&exe, &base.join("speech"), &search);
        assert_eq!(missing(&all), ["Petrunner program", "Voice program", "Voice download script", "Voice files", "Download tools"]);
        assert!(all.iter().all(|c| c.ok || !c.help.is_empty()));
        assert!(all[4].help.contains("curl") && all[4].help.contains("tar"), "{}", all[4].help);
        let end = std::env::consts::EXE_SUFFIX;
        std::fs::create_dir_all(base.join("bin")).unwrap();
        let script = if cfg!(windows) { "get-voices.cmd" } else { "get-voices.sh" };
        for file in [format!("petrunner{end}"), format!("nr-voice{end}"), script.into()] { std::fs::write(base.join(file), "").unwrap(); }
        for tool in ["curl", "tar", "gzip", "bzip2", "sha256sum", "shasum", "curl.exe", "tar.exe"] { std::fs::write(base.join("bin").join(tool), "").unwrap(); }
        for model in MODELS { std::fs::create_dir_all(base.join("speech").join(model)).unwrap(); }
        assert_eq!(missing(&checks(&exe, &base.join("speech"), &search)), Vec::<&str>::new());
        std::fs::remove_dir_all(base).unwrap();
    }
}
