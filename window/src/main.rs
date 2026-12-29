#![cfg_attr(all(windows, not(test)), windows_subsystem = "windows")]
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

fn main() -> ExitCode {
    let folder = petrunner::door::folder();
    let told = match one::first(&folder) {
        Ok(Some(told)) => Some(told),
        Ok(None) => { println!("petrunner: the settings window is open already"); return ExitCode::SUCCESS; }
        Err(why) => { eprintln!("petrunner: {why}"); None }
    };
    let calm = petrunner::desktop::look().1;
    gpui_platform::application().with_quit_mode(QuitMode::LastWindowClosed).run(move |cx: &mut App| {
        cx.text_system().add_fonts(FONTS.iter().map(|f| (*f).into()).collect()).expect("the fonts");
        gpui_base::init(cx);
        let theme = Theme::global_mut(cx);
        theme.cursor_blink = CursorBlink::steady();
        let c = &mut theme.tokens.colors;
        (c.foreground, c.muted_foreground, c.background, c.surface, c.border, c.ring, c.selection) = (ink(TEXT), ink(MUTED), ink(BG), transparent_black(), ink(EDGE), ink(CYAN), ink(CYAN).opacity(0.3));
        let options = WindowOptions {
            window_bounds: Some(WindowBounds::Windowed(Bounds::centered(None, size(px(1280.), px(860.)), cx))), window_min_size: Some(size(px(900.), px(600.))),
            app_id: Some("petrunner-settings".into()), titlebar: Some(TitlebarOptions { title: Some("Petrunner settings".into()), ..Default::default() }), ..Default::default()
        };
        let opened = cx.open_window(options, move |window, cx| {
            if let Some(told) = told { window.spawn(cx, async move |cx| while let Ok(mut from) = told.recv().await { if cx.update(|window, _| window.activate_window()).is_ok() { let _ = std::io::Write::write_all(&mut from, b"1"); } }).detach(); }
            let view = cx.new(|cx| view::View::new(folder, calm, window, cx));
            cx.new(|cx| Root::new(view, window, cx))
        });
        cx.spawn(async move |_| if let Err(e) = opened.await {
            eprintln!("petrunner: no window can be opened: {e:#}");
            std::process::exit(1);
        }).detach();
        cx.activate(true);
    });
    ExitCode::SUCCESS
}
