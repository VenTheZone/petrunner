use std::process::{Command, Stdio};

pub fn look() -> (bool, bool) {
    const LOOK: &str = "org.freedesktop.appearance";
    let ask = |space: &str, key: &str| {
        let out = Command::new("dbus-send").args(["--session", "--print-reply=literal", "--reply-timeout=2000", "--dest=org.freedesktop.portal.Desktop", "/org/freedesktop/portal/desktop", "org.freedesktop.portal.Settings.Read"])
            .arg(format!("string:{space}")).arg(format!("string:{key}")).stdin(Stdio::null()).stderr(Stdio::null()).output().ok()?;
        String::from_utf8_lossy(&out.stdout).split_whitespace().last().map(String::from)
    };
    let dark = ask(LOOK, "color-scheme").as_deref() == Some("1");
    let calm = ask(LOOK, "reduced-motion").as_deref() == Some("1") || ask("org.gnome.desktop.interface", "enable-animations").as_deref() == Some("false");
    (dark, calm)
}
