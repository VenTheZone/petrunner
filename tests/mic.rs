#![cfg(target_os = "linux")]
mod a11y;
use a11y::{ACTIVE, Bus, FRAME, PAGE, TOGGLE, path, App};
use std::time::{Duration, Instant};

#[test]
fn the_button_of_freebuff_is_pressed_once_and_no_other() {
    let desk = Bus::open("one", true);
    let other = desk.start("Other", 1, false);
    let freebuff = desk.start("freebuff", 1, true);
    let (code, said) = desk.mic();
    assert!(code == Some(0) && said.contains("Start dictation"), "{code:?} {said}");
    assert_eq!((freebuff.pressed(), other.pressed()), (vec![1, 0], vec![0]), "not the one in the page inside, nor the other application's");
}

#[test]
fn of_two_only_the_active_window_counts() {
    let desk = Bus::open("two", true);
    let freebuff = desk.start("freebuff", 2, false);
    let (code, said) = desk.mic();
    assert!(code == Some(1) && said.contains("more than one"), "{code:?} {said}");
    assert_eq!(freebuff.pressed(), [0, 0]);
    freebuff.change(FRAME, 1, |frame| frame.states.push(ACTIVE));
    assert_eq!(desk.mic().0, Some(0));
    assert_eq!(freebuff.pressed(), [0, 1]);
}

#[test]
fn a_busy_or_greyed_button_is_left_alone() {
    let desk = Bus::open("busy", true);
    let freebuff = desk.start("freebuff", 1, false);
    for busy in ["Cancel transcription", "Cancel microphone request"] {
        freebuff.change(TOGGLE, 0, |button| { button.real = busy.into(); button.told = "Start dictation".into(); });
        let (code, said) = desk.mic();
        assert!(code == Some(1) && said.contains("still busy"), "{busy}: {code:?} {said}");
    }
    freebuff.change(TOGGLE, 0, |button| { button.real = "Stop dictation".into(); button.states.clear(); });
    let (code, said) = desk.mic();
    assert!(code == Some(1) && said.contains("greyed out"), "{code:?} {said}");
    assert_eq!(freebuff.pressed(), [0]);
}

#[test]
fn where_accessibility_is_off_it_says_so() {
    let desk = Bus::open("off", false);
    let (code, said) = desk.mic();
    assert!(code == Some(1) && said.contains("switched off"), "{code:?} {said}");
}

#[test]
fn a_second_page_beside_the_apps_own_is_not_guessed_at() {
    for button in ["Start dictation", ""] {
        let desk = Bus::open(if button.is_empty() { "beside-empty" } else { "beside" }, true);
        let freebuff = desk.start("freebuff", 1, false);
        if !button.is_empty() { freebuff.change(TOGGLE, 0, |own| (own.real, own.told) = ("Mute".into(), "Mute".into())); }
        freebuff.window_page(0, button);
        let (code, said) = desk.mic();
        assert!(code == Some(1) && said.contains("more than one page"), "{button:?}: {code:?} {said}");
        assert!(freebuff.pressed().iter().all(|&n| n == 0));
    }
}

#[test]
fn a_parent_in_another_program_is_not_followed() {
    let desk = Bus::open("parent", true);
    let other = desk.start("Other", 1, false);
    let freebuff = desk.start("freebuff", 1, false);
    let theirs = (other.name.clone(), path(1));
    freebuff.change(PAGE, 0, |page| page.under = Some(theirs));
    let (code, said) = desk.mic();
    assert!(code == Some(1) && said.contains("no microphone button"), "{code:?} {said}");
    assert_eq!((freebuff.pressed(), other.pressed()), (vec![0], vec![0]));
}

#[test]
fn a_press_that_is_not_confirmed_is_not_called_unanswered() {
    let desk = Bus::open("unsure", true);
    let freebuff = desk.start("freebuff", 1, false);
    freebuff.change(TOGGLE, 0, |button| button.slow_press = 500);
    let (code, said) = desk.mic();
    assert!(code == Some(1) && said.contains("did not confirm"), "{code:?} {said}");
    assert_eq!(freebuff.pressed(), [1]);
}

#[test]
fn the_same_where_the_second_ends_during_the_press() {
    let desk = Bus::open("late", true);
    let freebuff = desk.start("freebuff", 1, false);
    freebuff.change(FRAME, 0, |frame| frame.slow = 180);
    freebuff.change(TOGGLE, 0, |button| (button.slow, button.slow_press) = (180, 500));
    let (code, said) = desk.mic();
    assert!(code == Some(1) && said.contains("did not confirm"), "{code:?} {said}");
    assert_eq!(freebuff.pressed(), [1]);
}

#[test]
fn after_a_second_she_gives_up_and_blames_nobody_wrongly() {
    let desk = Bus::open("slow", true);
    let strangers: Vec<App> = (0..8).map(|_| desk.start("Other", 1, false)).collect();
    for other in &strangers { other.change(75, 0, |root| root.slow = 400); }
    let freebuff = desk.start("freebuff", 1, false);
    let begin = Instant::now();
    let (code, said) = desk.mic();
    let took = begin.elapsed();
    assert!(code == Some(1) && said.contains("another program") && said.contains("pressed nothing"), "{code:?} {said}");
    assert!(took < Duration::from_millis(1500), "{took:?}");
    assert_eq!(freebuff.pressed(), [0]);
}
