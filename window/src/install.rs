use std::{env, fs, io::Write, path::{Path, PathBuf}, process::{Command, Stdio}};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Job { Claude, OpenCode, Pi, Freebuff }

pub const CLAUDE: &str = "/plugin install petrunner --marketplace VenTheZone/petrunner";

fn claude(exe: &Path) -> Command {
    let mut cmd = Command::new(exe);
    cmd.args(["plugin", "install", "petrunner", "--marketplace", "VenTheZone/petrunner"])
        .env("GIT_TERMINAL_PROMPT", "0");
    cmd
}

fn run(cmd: &mut Command) -> Result<(), String> {
    #[cfg(windows)] {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000);
    }
    let status = cmd.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null()).status().map_err(|e| e.kind().to_string())?;
    if status.success() { Ok(()) } else { Err(status.to_string()) }
}

impl Job {
    pub fn start(self) -> Result<String, String> {
        match self {
            Self::Freebuff => petrunner::freebuff::command("add-hooks"),
            Self::Claude => {
                let paths = env::var_os("PATH").unwrap_or_default();
                let exe = env::split_paths(&paths).filter(|p| p.is_absolute()).map(|p| p.join(if cfg!(windows) { "claude.exe" } else { "claude" }))
                    .find(|p| p.is_file()).ok_or("Claude Code not found. Copy the command and run it in Claude Code.")?;
                run(&mut claude(&exe)).map_err(|why| format!("Claude Code: {why}. Retry or use the command in Claude Code."))?;
                Ok("Plugin installed. Start a new Claude Code session and type /petrunner.".into())
            }
            Self::Pi | Self::OpenCode => {
                let home = env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" }).map(PathBuf::from).filter(|p| p.is_absolute()).ok_or("No home folder found.")?;
                self.plugin(&home)
            }
        }
    }

    fn plugin(self, home: &Path) -> Result<String, String> {
        let (relative, bytes): (&str, &[u8]) = match self {
            Self::OpenCode => (".config/opencode/plugins/petrunner.ts", include_bytes!("../../plugins/opencode/petrunner.ts")),
            Self::Pi => (".pi/agent/extensions/petrunner/index.ts", include_bytes!("../../plugins/pi/index.ts")),
            _ => unreachable!(),
        };
        let path = home.join(relative);
        let why = |e: std::io::Error| format!("{}: {}. Check permissions and retry.", path.display(), e.kind());
        fs::create_dir_all(path.parent().unwrap()).map_err(why)?;
        let state = match fs::File::create_new(&path) {
            Ok(mut file) => {
                if let Err(e) = file.write_all(bytes) { drop(file); let _ = fs::remove_file(&path); return Err(why(e)); }
                "installed"
            }
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {
                let meta = fs::symlink_metadata(&path).map_err(why)?;
                if !meta.is_file() || meta.len() != bytes.len() as u64 || fs::read(&path).map_err(why)? != bytes {
                    return Err(format!("{} differs. Nothing replaced. Move it aside before retrying.", path.display()));
                }
                "already installed"
            }
            Err(e) => return Err(why(e)),
        };
        Ok(format!("Plugin {state}. Restart your agent and send a prompt."))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn only_the_chosen_plugin_and_never_overwrite() {
        let home = std::env::temp_dir().join(format!("pr-plugins-{}", std::process::id()));
        fs::create_dir(&home).unwrap();
        let pi = home.join(".pi/agent/extensions/petrunner/index.ts");
        let oc = home.join(".config/opencode/plugins/petrunner.ts");
        Job::Pi.plugin(&home).unwrap();
        assert!(!oc.exists());
        assert_eq!(fs::read(&pi).unwrap(), include_bytes!("../../plugins/pi/index.ts"));
        assert!(Job::Pi.plugin(&home).unwrap().contains("already"));
        fs::write(&pi, "mine").unwrap();
        assert!(Job::Pi.plugin(&home).is_err());
        assert_eq!(fs::read(&pi).unwrap(), b"mine");
        Job::OpenCode.plugin(&home).unwrap();
        assert_eq!(fs::read(&oc).unwrap(), include_bytes!("../../plugins/opencode/petrunner.ts"));
        #[cfg(unix)] {
            fs::remove_file(&oc).unwrap();
            std::os::unix::fs::symlink(home.join("missing"), &oc).unwrap();
            assert!(Job::OpenCode.plugin(&home).is_err());
            assert!(!home.join("missing").exists());
        }
        fs::remove_dir_all(home).unwrap();
    }

    #[test]
    fn claude_uses_only_the_public_marketplace() {
        let cmd = claude(std::path::Path::new("stand-in"));
        assert_eq!(cmd.get_args().collect::<Vec<_>>(), ["plugin", "install", "petrunner", "--marketplace", "VenTheZone/petrunner"]);
        #[cfg(unix)] {
            assert!(run(&mut std::process::Command::new("false")).is_err());
            assert!(run(&mut std::process::Command::new("true")).is_ok());
        }
    }
}

#[cfg(test)]
#[test]
fn download_only_on_request_and_retry_after_failure() {
    let dir = env::temp_dir().join(format!("pr speech {}", std::process::id()));
    fs::create_dir(&dir).unwrap();
    let exe = dir.join("Petrunner.app/Contents/MacOS/petrunner-window");
    let script = dir.join(petrunner::setup::SCRIPT);
    assert!(speech(&exe, false).is_err());
    fs::write(&script, "exit 1").unwrap();
    let mut cmd = speech(&exe, false).unwrap();
    assert_eq!(cmd.get_args().last().unwrap(), "--yes");
    assert!(!cmd.get_args().any(|arg| arg == "voice4"));
    assert_eq!(speech(&exe, true).is_ok(), cfg!(target_os = "linux"));
    assert!(!dir.join("called").exists());
    assert!(run(&mut cmd).is_err());
    fs::write(&script, if cfg!(windows) { "Set-Content -Path called -Value $args[0]" } else { "echo \"$1\" > called" }).unwrap();
    run(&mut speech(&exe, false).unwrap().current_dir(&dir)).unwrap();
    assert_eq!(fs::read_to_string(dir.join("called")).unwrap().trim(), "--yes");
    fs::remove_dir_all(dir).unwrap();
}
