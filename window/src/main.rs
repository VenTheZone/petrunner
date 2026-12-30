#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
mod install;
mod client;
mod look;
mod model;
#[cfg_attr(windows, path = "one_windows.rs")]
mod one;
mod stage;
mod ui;
mod view;

use gpui::{prelude::*, *};
use gpui_base::{Root, Theme, input::CursorBlink};
use look::*;
use std::process::ExitCode;

const FONTS: [&[u8]; 3] = [
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../netrunner/window/fonts/rajdhani-500.ttf")),
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../netrunner/window/fonts/rajdhani-700.ttf")),
    include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../netrunner/window/fonts/sharetechmono.ttf")),
];

#[cfg(windows)]
fn tell_in_a_box(what: &str) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MB_SETFOREGROUND, MessageBoxW};
    let wide = |text: &str| text.encode_utf16().chain([0]).collect::<Vec<u16>>();
    unsafe { MessageBoxW(std::ptr::null_mut(), wide(what).as_ptr(), wide("Petrunner settings").as_ptr(), MB_ICONERROR | MB_SETFOREGROUND) };
}

fn main() -> ExitCode {
    #[cfg(all(windows, not(test)))]
    std::panic::set_hook(Box::new(|_| tell_in_a_box("The settings window stopped with a fault.")));
    let folder = petrunner::door::folder();
    let told = match one::first(&folder) {
        Ok(Some(told)) => Some(told),
        Ok(None) => { println!("petrunner: the settings window is open already"); return ExitCode::SUCCESS; }
        Err(why) => { eprintln!("petrunner: {why}"); None }
    };
    let calm = petrunner::desktop::look().1;
    let setup = std::env::args().nth(1).as_deref() == Some("setup");
    gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed).run(move |cx: &mut App| {
        cx.text_system().add_fonts(FONTS.iter().map(|f| (*f).into()).collect()).expect("the fonts");
        gpui_base::init(cx);
        let theme = Theme::global_mut(cx);
        theme.cursor_blink = CursorBlink::steady();
        let c = &mut theme.tokens.colors;
        (c.foreground, c.muted_foreground, c.background, c.surface, c.border, c.ring, c.selection) = (ink(TEXT), ink(MUTED), ink(BG), transparent_black(), ink(EDGE), ink(CYAN), ink(CYAN).opacity(0.3));
        let room = cx.primary_display().map_or(size(px(1280.), px(860.)), |d| d.visible_bounds().size - size(px(32.), px(80.)));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(860.)).min(&room), cx))), window_min_size: Some(size(px(900.), px(600.))),
            app_id: Some("petrunner-settings".into()), titlebar: Some(TitlebarOptions { title: Some("Petrunner settings".into()), ..Default::default() }), ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            if let Some(told) = told { window.spawn(cx, async move |cx| while let Ok(mut from) = told.recv().await { if cx.update(|window, _| window.activate_window()).is_ok() { let _ = std::io::Write::write_all(&mut from, b"1"); } }).detach(); }
            let view = cx.new(|cx| view::View::new(folder, calm, setup, window, cx));
            cx.new(|cx| Root::new(view, window, cx))
        });
        cx.spawn(async move |_| if let Err(e) = opened.await {
            eprintln!("petrunner: no window can be opened: {e:#}");
            #[cfg(windows)]
            tell_in_a_box(&format!("No window can be opened: {e:#}"));
            std::process::exit(1);
        }).detach();
        cx.activate(true);
    });
    ExitCode::SUCCESS
}
