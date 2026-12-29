use crate::look::*;
use gpui::{prelude::*, *};
use gpui_base::slider::{Slider, SliderIndicator, SliderState, SliderThumb, SliderTrack};
use std::{cell::Cell, rc::Rc};

fn show(view: &ScrollHandle, b: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
    let v = view.bounds();
    let by = if b.top() < v.top() || b.size.height > v.size.height { v.top() - b.top() } else { (v.bottom() - b.bottom()).min(px(0.)) };
    if by == px(0.) { return; }
    let view = view.clone();
    window.defer(cx, move |window, _| { view.set_offset(view.offset() + point(px(0.), by)); window.refresh(); });
}

pub fn focus<K: Into<ElementId>>(key: K, view: Option<&ScrollHandle>, window: &mut Window, cx: &mut App) -> (FocusHandle, Option<impl IntoElement + use<K>>) {
    let state = window.use_keyed_state(key, cx, |_, cx| (cx.focus_handle().tab_index(0).tab_stop(true), Rc::new(Cell::new(false)), Rc::new(Cell::new(false))));
    let (handle, was, due) = state.read(cx).clone();
    let sight = view.map(|view| sight(&handle, view, &was, &due, window));
    (handle, sight)
}

pub fn sight(handle: &FocusHandle, view: &ScrollHandle, was: &Rc<Cell<bool>>, due: &Rc<Cell<bool>>, window: &Window) -> impl IntoElement + use<> {
    let on = handle.is_focused(window);
    if on && !was.get() && window.last_input_was_keyboard() { due.set(true); }
    was.set(on);
    let (view, due) = (view.clone(), due.clone());
    canvas(move |b, window, cx| if due.take() { show(&view, b, window, cx); }, |_, _, _, _| {}).absolute().inset(px(-4.))
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind { Plain, Chosen, Off }

pub fn button(key: impl Into<SharedString>, label: impl Into<SharedString>, kind: Kind, view: Option<&ScrollHandle>, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let (key, label): (SharedString, SharedString) = (key.into(), label.into());
    let d = div().id(key.clone()).relative().flex().flex_none().items_center().justify_center().min_h(px(36.)).px(px(14.)).border_2().rounded(px(6.))
        .text_size(px(BODY)).font_weight(FontWeight::BOLD).role(Role::Button).aria_label(label.clone()).child(label);
    if kind == Kind::Off { return d.border_color(ink(LINE)).text_color(ink(MUTED)); }
    let (handle, sight) = focus(key, view, window, cx);
    d.track_focus(&handle).cursor_pointer().focus_visible(|s| s.border_color(ink(CYAN)))
        .map(|d| if kind == Kind::Chosen { d.bg(ink(YELLOW)).border_color(ink(YELLOW)).text_color(ink(DEEP)).hover(|s| s.opacity(0.9)) } else { d.border_color(ink(EDGE)).text_color(ink(TEXT)).hover(|s| s.bg(ink(LINE))) })
        .children(sight)
}

pub fn choices(key: impl Into<SharedString>, label: &str, names: &[SharedString], chosen: Option<usize>, view: &ScrollHandle, pick: impl Fn(&usize, &mut Window, &mut App) + 'static, window: &mut Window, cx: &mut App) -> Stateful<Div> {
    let key: SharedString = key.into();
    let (handle, sight) = focus(key.clone(), Some(view), window, cx);
    let (pick, count) = (Rc::new(pick), names.len());
    let turn = pick.clone();
    div().id(key.clone()).relative().flex().flex_wrap().gap(px(6.)).p(px(2.)).border_2().rounded(px(8.)).border_color(transparent_black())
        .track_focus(&handle).focus_visible(|s| s.border_color(ink(CYAN))).role(Role::RadioGroup).aria_label(SharedString::from(label.to_owned()))
        .on_key_down(move |event, window, cx| {
            let step = match event.keystroke.key.as_str() { "left" | "up" => count.saturating_sub(1), "right" | "down" => 1, _ => return };
            if event.keystroke.modifiers.modified() || count == 0 { return; }
            cx.stop_propagation();
            turn(&chosen.map_or(0, |c| (c + step) % count), window, cx);
        })
        .children(names.iter().enumerate().map(|(i, name)| {
            let (pick, on) = (pick.clone(), chosen == Some(i));
            div().id(SharedString::from(format!("{key}-{i}"))).flex().items_center().min_h(px(32.)).px(px(12.)).border_2().rounded(px(6.)).cursor_pointer()
                .text_size(px(BODY)).font_weight(FontWeight::BOLD).role(Role::RadioButton).aria_label(name.clone()).aria_selected(on)
                .map(|d| if on { d.bg(ink(YELLOW)).border_color(ink(YELLOW)).text_color(ink(DEEP)) } else { d.border_color(ink(EDGE)).text_color(ink(TEXT)).hover(|s| s.bg(ink(LINE))) })
                .on_click(move |_, window, cx| pick(&i, window, cx)).child(name.clone())
        }))
        .children(sight)
}

pub fn slider(state: &Entity<SliderState>, label: SharedString, view: &ScrollHandle, window: &mut Window, cx: &mut App) -> Div {
    let (handle, sight) = focus(SharedString::from(format!("slider-{label}")), Some(view), window, cx);
    let at = state.read(cx).percentage().end;
    let on = handle.is_focused(window);
    div().relative().px(px(12.)).py(px(2.)).border_2().rounded(px(8.)).border_color(if on { ink(CYAN) } else { transparent_black() })
        .child(Slider::new(state).accessibility_label(label).track_focus(&handle).w_full().child(
            SliderTrack::new(state).w_full().h(px(24.)).flex().items_center().cursor_pointer().child(
                SliderIndicator::new(state).relative().w_full().h(px(6.)).rounded(px(3.)).bg(ink(EDGE))
                    .child(div().absolute().left_0().top_0().bottom_0().w(relative(at)).rounded(px(3.)).bg(ink(YELLOW)))
                    .child(SliderThumb::new(state).absolute().left(relative(at)).top(px(-6.)).ml(px(-9.)).size(px(18.)).rounded_full().bg(ink(TEXT)).border_2().border_color(ink(DEEP))))))
        .children(sight)
}

pub fn card(title: impl Into<SharedString>) -> Div {
    div().flex().flex_col().flex_none().gap(px(10.)).p(px(16.)).bg(ink(PANEL)).border_1().border_color(ink(LINE)).rounded(px(10.))
        .child(div().text_size(px(HEAD)).font_weight(FontWeight::BOLD).text_color(ink(CYAN)).child(title.into()))
}
pub fn note(text: impl Into<SharedString>) -> Div { div().text_size(px(SMALL)).text_color(ink(MUTED)).child(text.into()) }
pub fn words(text: impl Into<SharedString>) -> Div { div().text_size(px(BODY)).child(text.into()) }
pub fn row() -> Div { div().flex().flex_wrap().items_center().gap(px(8.)) }
