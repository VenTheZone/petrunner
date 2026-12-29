use std::{fs, path::{Path, PathBuf}};

pub fn add() -> Result<String, String> {
    let set = |name: &str| std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute());
    let data = set("XDG_DATA_HOME").or_else(|| set("HOME").map(|home| home.join(".local/share"))).ok_or("HOME is not set")?;
    let (icon, entry) = (data.join("petrunner/icon.png"), data.join("applications/petrunner.desktop"));
    let text = std::env::current_exe().ok().and_then(|exe| entry_for(&exe, &icon)).ok_or("the path to her cannot be written into an entry")?;
    for (path, what) in [(&icon, &include_bytes!("../icon/petrunner.png")[..]), (&entry, text.as_bytes())] {
        fs::create_dir_all(path.parent().expect("a folder")).and_then(|()| fs::write(path, what)).map_err(|e| format!("{}: {}", path.display(), e.kind()))?;
    }
    Ok(format!("She is in your app launcher: {}", entry.display()))
}

fn entry_for(exe: &Path, icon: &Path) -> Option<String> {
    let (exe, icon) = (exe.to_str()?, icon.to_str()?);
    if [exe, icon].iter().any(|p| p.contains(char::is_control)) { return None; }
    let value = |s: &str| s.replace('\\', "\\\\");
    let quoted: String = exe.chars().flat_map(|c| match c { '"' | '`' | '$' | '\\' => vec!['\\', c], '%' => vec!['%', '%'], _ => vec![c] }).collect();
    Some(format!("[Desktop Entry]\nType=Application\nName=Petrunner\nComment=A character that stands on your desktop\nExec=\"{}\"\nTryExec={}\nIcon={}\nCategories=Utility;\nTerminal=false\n", value(&quoted), value(exe), value(icon)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_path_to_her_stays_one_word() {
        let entry = entry_for(Path::new("/home/a b/100%/$x\\y\"/petrunner"), Path::new("/i.png")).unwrap();
        assert!(entry.contains("\nExec=\"/home/a b/100%%/\\\\$x\\\\\\\\y\\\\\"/petrunner\"\n"), "{entry}");
        assert!(entry.contains("\nTryExec=/home/a b/100%/$x\\\\y\"/petrunner\n"), "{entry}");
        assert_eq!(entry_for(Path::new("/a\nExec=evil"), Path::new("/i.png")), None);
    }
}
