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
