use std::io;
use std::path::{Path, PathBuf};

pub const MODELS: [&str; 2] = ["sherpa-onnx-nemo-parakeet-tdt-0.6b-v2-int8", "sherpa-onnx-supertonic-3-tts-int8-2026-05-11"];
pub const SCRIPT: &str = if cfg!(windows) { "get-voices.cmd" } else { "get-voices.sh" };
const TOOLS: &[&str] = if cfg!(windows) { &["curl.exe", "tar.exe"] } else if cfg!(target_os = "macos") { &["curl", "tar", "gzip", "bzip2", "shasum"] } else { &["curl", "tar", "gzip", "bzip2", "sha256sum"] };
/// Its own file, so that setup never rewrites her settings.
const MARK: &str = "setup";

pub struct Check { pub name: &'static str, pub ok: bool, pub help: String }

/// Where her voice's files are kept, shared with Netrunner.
pub fn data() -> PathBuf {
    let set = |name| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    #[cfg(unix)]
    let data = set("XDG_DATA_HOME").or_else(|| set("HOME").map(|home| home.join(".local/share")));
    #[cfg(windows)]
    let data = set("LOCALAPPDATA").or_else(|| set("USERPROFILE").map(|home| home.join(r"AppData\Local")));
    data.unwrap_or_default().join("netrunner")
}

/// Where get-voices looks for its tools.
pub fn search() -> Vec<PathBuf> {
    if cfg!(windows) { return std::env::var_os("SystemRoot").map(|root| PathBuf::from(root).join("System32")).into_iter().collect(); }
    std::env::var_os("PATH").map(|path| std::env::split_paths(&path).collect()).unwrap_or_default()
}

/// A file of the download. On the Mac it lies in the app: macOS may start a copy from a folder where nothing is beside it.
pub fn beside(exe: &Path, name: &str) -> Option<PathBuf> {
    let folder = exe.parent()?;
    let around = folder.ends_with("Contents/MacOS").then(|| folder.with_file_name("Resources"));
    [Some(folder.to_path_buf()), around].into_iter().flatten().map(|folder| folder.join(name)).find(|file| file.is_file())
}

pub fn checks(exe: &Path, speech: &Path, search: &[PathBuf]) -> Vec<Check> {
    let check = |name, ok, help: String| Check { name, ok, help };
    let program = |name: &str| exe.with_file_name(format!("{name}{}", std::env::consts::EXE_SUFFIX)).is_file();
    let lacking: Vec<&str> = TOOLS.iter().copied().filter(|tool| !search.iter().any(|folder| folder.join(tool).is_file())).collect();
    vec![
        check("Petrunner program", program("petrunner"), "Unpack the whole download again, and keep its files together.".into()),
        check("Voice program", program("nr-voice"), "Only for voice and microphone. nr-voice has to lie beside petrunner: unpack the whole download again.".into()),
        check("Voice download script", beside(exe, SCRIPT).is_some(), format!("Only for voice and microphone. Take {SCRIPT} from the download.")),
        check("Voice files", MODELS.iter().all(|model| speech.join(model).is_dir()), "Only for voice and microphone. The Voice step can load them.".into()),
        check("Download tools", lacking.is_empty(), format!("Only to load the voice files. Install: {}.", lacking.join(", "))),
    ]
}

/// Opens setup on the first plain start of someone new. It is marked first, so
/// that it cannot come back on every start; a window that would not open gives the mark back.
pub fn offer(config: &Path, open: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
    // Anything of hers already kept there means that she is not new here.
    if std::fs::read_dir(config).is_ok_and(|mut kept| kept.next().is_some()) { return Ok(()); }
    let mark = config.join(MARK);
    match std::fs::create_dir_all(config).and_then(|()| std::fs::File::create_new(&mark)) {
        Ok(_) => {}
        Err(e) if e.kind() == io::ErrorKind::AlreadyExists && mark.exists() => return Ok(()),
        Err(e) => return Err(e.kind().to_string()),
    }
    open().inspect_err(|_| { let _ = std::fs::remove_file(&mark); })
}

pub fn keep(config: &Path, finished: bool) -> io::Result<()> {
    std::fs::create_dir_all(config)?;
    std::fs::write(config.join(MARK), if finished { "done" } else { "skipped" })
}

/// Whether setup was finished or skipped, and which.
pub fn kept(config: &Path) -> Option<bool> {
    match std::fs::read_to_string(config.join(MARK)).ok()?.as_str() { "done" => Some(true), "skipped" => Some(false), _ => None }
}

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
        let in_app = base.join("Petrunner.app/Contents/MacOS/petrunner-window");
        std::fs::create_dir_all(base.join("Petrunner.app/Contents/Resources")).unwrap();
        std::fs::write(base.join("Petrunner.app/Contents/Resources").join(script), "").unwrap();
        assert!(!missing(&checks(&in_app, &base.join("speech"), &search)).contains(&"Voice download script"), "it lies in the app");
        std::fs::remove_dir_all(base).unwrap();
    }
}
