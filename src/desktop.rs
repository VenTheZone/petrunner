#[cfg(target_os = "linux")]
use std::process::{Command, Stdio};

#[cfg(target_os = "linux")]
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

#[cfg(windows)]
pub fn look() -> (bool, bool) {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW};
    use windows_sys::Win32::UI::WindowsAndMessaging::{SPI_GETCLIENTAREAANIMATION, SystemParametersInfoW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    let (mut light, mut length, mut moves) = (1u32, 4u32, 1i32);
    unsafe {
        let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
        if RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), wide("AppsUseLightTheme").as_ptr(), RRF_RT_REG_DWORD, std::ptr::null_mut(), (&raw mut light).cast(), &mut length) != 0 { light = 1; }
        if SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION, 0, (&raw mut moves).cast(), 0) == 0 { moves = 1; }
    }
    (light == 0, moves == 0)
}

#[cfg(target_os = "macos")]
pub fn look() -> (bool, bool) {
    use objc2_foundation::{NSString, NSUserDefaults};
    let style = NSUserDefaults::standardUserDefaults().stringForKey(&NSString::from_str("AppleInterfaceStyle"));
    let dark = style.is_some_and(|style| style.to_string() == "Dark");
    let calm = objc2_app_kit::NSWorkspace::sharedWorkspace().accessibilityDisplayShouldReduceMotion();
    (dark, calm)
}
