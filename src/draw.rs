use crate::Figure;
use cosmic_text::{Attrs, Buffer, Color, Ellipsize, EllipsizeHeightLimit, Family, FontSystem, Metrics, Shaping, SwashCache, Weight, Wrap};

pub const SIZE: f32 = 15.;
const LINE: i32 = 21;
const PAD: i32 = 16;
pub const RADIUS: i32 = 16;
const RIM: f32 = 2.;
const EDGE: f32 = 2.;
const WIDE: i32 = 340;
const NARROW: i32 = 190;
const LINES: usize = 10;
const ROW: i32 = 30;
const MARK: i32 = 22;
const SIGN: i32 = 40;
const ICON: i32 = 40;
const NAMED: i32 = 180;
const RED: [u8; 3] = [200, 30, 54];

const OUTLINE: [u8; 3] = [32, 24, 76];
struct Colours { paper: [u8; 3], ink: [u8; 3], soft: [u8; 3], lit: [u8; 3] }
const LIGHT: Colours = Colours { paper: [255, 255, 255], ink: [27, 26, 51], soft: [86, 88, 112], lit: [231, 234, 248] };
const DARK: Colours = Colours { paper: [37, 40, 62], ink: [242, 243, 250], soft: [184, 188, 214], lit: [60, 66, 102] };

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum Action { Figure(Figure), Quiet, Hide, Settings, Quit, Copy }
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Row { pub label: String, pub chosen: Option<bool>, pub action: Option<Action> }

pub struct Card {
    pub w: i32,
    pub h: i32,
    pub pixels: Vec<u8>,
    pub rows: Vec<(usize, i32, i32, Action)>,
}

pub struct Letters { fonts: FontSystem, shapes: SwashCache }

impl Letters {
    pub fn new() -> Letters { Letters { fonts: FontSystem::new(), shapes: SwashCache::new() } }

    fn lay(&mut self, text: &str, heavy: bool, width: f32, lines: usize, scale: f32) -> (Buffer, i32, f32) {
        let mut laid = Buffer::new(&mut self.fonts, Metrics::new(SIZE * scale, LINE as f32 * scale));
        laid.set_wrap(Wrap::WordOrGlyph);
        laid.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(lines)));
        laid.set_size(Some(width), None);
        laid.set_text(text, &Attrs::new().family(Family::SansSerif).weight(if heavy { Weight::SEMIBOLD } else { Weight::NORMAL }), Shaping::Advanced, None);
        laid.shape_until_scroll(&mut self.fonts, false);
        let widest = laid.layout_runs().map(|run| run.line_w).fold(0., f32::max).ceil().min(width);
        laid.set_size(Some(widest + 1.), None);
        laid.shape_until_scroll(&mut self.fonts, false);
        let count = laid.layout_runs().count().min(lines) as i32;
        (laid, count, widest)
    }

    fn ink(&mut self, laid: &mut Buffer, pixels: &mut [u8], (wide, high): (i32, i32), (x, y): (i32, i32), [r, g, b]: [u8; 3]) {
        laid.draw(&mut self.fonts, &mut self.shapes, Color::rgb(r, g, b), |dx, dy, w, h, colour| {
            for py in y + dy..y + dy + h as i32 {
                for px in x + dx..x + dx + w as i32 {
                    if (0..wide).contains(&px) && (0..high).contains(&py) { over(&mut pixels[(py * wide + px) as usize * 4..][..4], [colour.r(), colour.g(), colour.b()], colour.a() as f32 / 255.); }
                }
            }
        });
    }

    pub fn bubble(&mut self, parts: &[(&str, bool)], max: (i32, i32), scale: u32, dark: bool, button: Option<(&str, Action)>) -> Card {
        let (colours, s) = (if dark { &DARK } else { &LIGHT }, scale as i32);
        let room = (WIDE.min(max.0) - PAD * 2).max(1);
        let foot = if button.is_some() { ROW + 6 } else { 0 };
        let mut left = (((max.1 - PAD * 2 - foot) / LINE).max(1) as usize).min(LINES);
        let mut laid = vec![];
        let (last, others) = match parts.split_last() { Some((last, others)) if !others.is_empty() => (Some(last), others), _ => (None, parts) };
        let mut lay = |letters: &mut Letters, &(text, heavy): &(&str, bool), left: &mut usize| {
            if *left == 0 { return; }
            let one = letters.lay(text, heavy, (room * s) as f32, if heavy { 1 } else { *left }, scale as f32);
            *left = left.saturating_sub(one.1 as usize);
            laid.push(one);
        };
        if let Some(last) = last { lay(self, last, &mut left); }
        for part in others { lay(self, part, &mut left); }
        if last.is_some() { laid.rotate_left(1); }
        let mut pressed = button.map(|(word, action)| (self.lay(word, true, (room * s) as f32, 1, scale as f32), action));
        let wide = pressed.as_ref().map_or(0, |(one, _)| (one.2 / scale as f32).ceil() as i32 + 28);
        let w = ((laid.iter().map(|l| l.2).fold(0., f32::max) / scale as f32).ceil() as i32).max(wide) + PAD * 2;
        let h = laid.iter().map(|l| l.1).sum::<i32>() * LINE + PAD * 2 + foot;
        let mut pixels = paper(w, h, scale, colours);
        let mut top = PAD;
        for (buffer, lines, widest) in &mut laid {
            let rtl = buffer.layout_runs().next().is_some_and(|run| run.rtl);
            let x = if rtl { (w - PAD) * s - *widest as i32 - 1 } else { PAD * s };
            self.ink(buffer, &mut pixels, (w * s, h * s), (x, top * s), colours.ink);
            top += *lines * LINE;
        }
        let mut rows = vec![];
        if let Some(((buffer, _, widest), action)) = &mut pressed {
            let area = [(w - PAD - wide) * s, (top + 6) * s, (w - PAD) * s, (top + 6 + ROW) * s];
            shape(&mut pixels, (w * s, h * s), area, (8 * s) as f32, colours.ink, |_| true);
            shape(&mut pixels, (w * s, h * s), [area[0] + 2 * s, area[1] + 2 * s, area[2] - 2 * s, area[3] - 2 * s], (6 * s) as f32, colours.lit, |_| true);
            self.ink(buffer, &mut pixels, (w * s, h * s), ((area[0] + area[2] - *widest as i32) / 2, area[1] + (ROW - LINE) / 2 * s), colours.ink);
            rows.push((0, top + 6, top + 6 + ROW, action.clone()));
        }
        Card { w, h, pixels, rows }
    }

    pub fn sign(&mut self, listening: bool, name: &str, max: (i32, i32), scale: u32, dark: bool) -> Card {
        let (colours, s) = (if dark { &DARK } else { &LIGHT }, scale as i32);
        let room = NAMED.min(max.0 - ICON - PAD).max(1) * s;
        let mut laid = vec![];
        if listening { laid.push((self.lay("LISTENING", true, room as f32, 1, scale as f32), colours.ink)); }
        if !name.is_empty() { laid.push((self.lay(name, false, room as f32, 1, scale as f32), if listening { colours.soft } else { colours.ink })); }
        let text = laid.iter().map(|l| (l.0.2 / scale as f32).ceil() as i32).max();
        let (w, h) = (ICON + text.map_or(0, |text| text + 12), (laid.len() as i32 * LINE + 16).max(SIGN));
        let size = (w * s, h * s);
        let mut pixels = paper(w, h, scale, colours);
        let (cx, cy) = (ICON / 2 * s + s, h * s / 2);
        let part = |pixels: &mut Vec<u8>, [left, top, right, bottom]: [i32; 4], radius: i32, colour| shape(pixels, size, [cx + left * s, cy + top * s, cx + right * s, cy + bottom * s], (radius * s) as f32, colour, |_| true);
        if listening {
            let edge = (RIM * s as f32) as i32;
            shape(&mut pixels, size, [edge, edge, size.0 - edge, size.1 - edge], ((RADIUS - RIM as i32) * s) as f32, RED, |deep| deep < 3. * s as f32);
            shape(&mut pixels, size, [cx - 10 * s, cy - 10 * s, cx + 10 * s, cy + 10 * s], (10 * s) as f32, RED, |deep| deep < 2. * s as f32);
            part(&mut pixels, [-5, -5, 5, 5], 5, RED);
        } else {
            shape(&mut pixels, size, [cx - 9 * s, cy - 9 * s, cx + 9 * s, cy + 7 * s], (8 * s) as f32, colours.ink, |deep| deep < 2. * s as f32);
            shape(&mut pixels, size, [cx - 10 * s, cy - 10 * s, cx + 10 * s, cy - s], 0., colours.paper, |_| true);
            part(&mut pixels, [-5, -13, 5, 2], 5, colours.ink);
            part(&mut pixels, [-1, 7, 1, 11], 0, colours.ink);
            part(&mut pixels, [-6, 11, 6, 13], 1, colours.ink);
        }
        let mut top = (h - laid.len() as i32 * LINE) / 2;
        for ((buffer, _, _), colour) in &mut laid {
            self.ink(buffer, &mut pixels, size, (ICON * s, top * s), *colour);
            top += LINE;
        }
        Card { w, h, pixels, rows: vec![] }
    }

    pub fn menu(&mut self, rows: &[Row], lit: Option<usize>, max: (i32, i32), scale: u32, dark: bool) -> Card {
        let (colours, s) = (if dark { &DARK } else { &LIGHT }, scale as i32);
        let most = WIDE.min(max.0);
        let mut laid: Vec<(Buffer, f32)> = rows.iter().map(|row| {
            let room = (most - PAD * 2 - if row.chosen.is_some() { MARK } else { 0 }).max(1);
            let (buffer, _, widest) = self.lay(&row.label, row.action.is_none(), (room * s) as f32, 1, scale as f32);
            (buffer, widest)
        }).collect();
        let widest = rows.iter().zip(&laid).map(|(row, l)| (l.1 / scale as f32).ceil() as i32 + if row.chosen.is_some() { MARK } else { 0 }).max().unwrap_or(0);
        let (w, h) = ((widest + PAD * 2).clamp(NARROW.min(most), most), rows.len() as i32 * ROW + PAD * 2);
        let size = (w * s, h * s);
        let mut pixels = paper(w, h, scale, colours);
        let mut clickable = vec![];
        for (n, (row, (buffer, _))) in rows.iter().zip(&mut laid).enumerate() {
            let top = PAD + n as i32 * ROW;
            if let Some(action) = &row.action {
                clickable.push((n, top, top + ROW, action.clone()));
                if lit == Some(n) { shape(&mut pixels, size, [(PAD - 8) * s, top * s, (w - PAD + 8) * s, (top + ROW) * s], (8 * s) as f32, colours.lit, |_| true); }
            }
            let mut x = PAD;
            if let Some(chosen) = row.chosen {
                let (cx, cy) = ((x + 6) * s, (top + ROW / 2) * s);
                let ring = [cx - 6 * s, cy - 6 * s, cx + 6 * s, cy + 6 * s];
                shape(&mut pixels, size, ring, (6 * s) as f32, colours.ink, |inside| inside < 1.5 * s as f32);
                if chosen { shape(&mut pixels, size, [cx - 3 * s, cy - 3 * s, cx + 3 * s, cy + 3 * s], (3 * s) as f32, colours.ink, |_| true); }
                x += MARK;
            }
            let ink = if row.action.is_some() { colours.ink } else { colours.soft };
            self.ink(buffer, &mut pixels, size, (x * s, (top + (ROW - LINE) / 2) * s), ink);
        }
        Card { w, h, pixels, rows: clickable }
    }
}

fn over(pixel: &mut [u8], [r, g, b]: [u8; 3], alpha: f32) {
    for (under, on) in pixel.iter_mut().zip([b, g, r, 255]) { *under = (on as f32 * alpha + *under as f32 * (1. - alpha)).round() as u8; }
}

fn inside(x: f32, y: f32, [left, top, right, bottom]: [f32; 4], radius: f32) -> f32 {
    let (px, py) = ((x - (left + right) / 2.).abs() - ((right - left) / 2. - radius), (y - (top + bottom) / 2.).abs() - ((bottom - top) / 2. - radius));
    radius - px.max(0.).hypot(py.max(0.)) - px.max(py).min(0.)
}

fn shape(pixels: &mut [u8], (wide, high): (i32, i32), area: [i32; 4], radius: f32, colour: [u8; 3], part: impl Fn(f32) -> bool) {
    for y in area[1].max(0)..area[3].min(high) {
        for x in area[0].max(0)..area[2].min(wide) {
            let deep = inside(x as f32 + 0.5, y as f32 + 0.5, area.map(|v| v as f32), radius);
            if part(deep) { over(&mut pixels[(y * wide + x) as usize * 4..][..4], colour, (deep + 0.5).clamp(0., 1.)); }
        }
    }
}

fn paper(w: i32, h: i32, scale: u32, colours: &Colours) -> Vec<u8> {
    let (s, wide, high) = (scale as f32, w * scale as i32, h * scale as i32);
    let area = [0., 0., wide as f32, high as f32];
    let mut pixels = Vec::with_capacity((wide * high) as usize * 4);
    for y in 0..high {
        for x in 0..wide {
            let deep = inside(x as f32 + 0.5, y as f32 + 0.5, area, RADIUS as f32 * s);
            let cover = |from: f32| (deep - from * s + 0.5).clamp(0., 1.);
            let (all, line, sheet) = (cover(0.), cover(RIM), cover(RIM + EDGE));
            let mix = |c: usize| (255. * (all - line) + OUTLINE[c] as f32 * (line - sheet) + colours.paper[c] as f32 * sheet).round() as u8;
            pixels.extend_from_slice(&[mix(2), mix(1), mix(0), (255. * all).round() as u8]);
        }
    }
    pixels
}

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: [u8; 3], b: [u8; 3]) -> f64 {
        let light = |c: [u8; 3]| c.iter().zip([0.2126, 0.7152, 0.0722]).map(|(v, part)| { let v = *v as f64 / 255.; part * if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }).sum::<f64>();
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn the_letters_are_large_enough_and_stand_out() {
        assert!(SIZE >= 14.);
        for c in [LIGHT, DARK] {
            for (ink, paper) in [(c.ink, c.paper), (c.ink, c.lit), (c.soft, c.paper)] { assert!(contrast(ink, paper) >= 4.5, "{ink:?} on {paper:?}: {}", contrast(ink, paper)); }
        }
    }

    fn inked(card: &Card, scale: u32, colours: &Colours) -> Option<(i32, i32, i32, i32)> {
        let empty = paper(card.w, card.h, scale, colours);
        assert_eq!(card.pixels.len(), empty.len());
        let wide = (card.w as u32 * scale) as usize;
        card.pixels.chunks_exact(4).zip(empty.chunks_exact(4)).enumerate().filter(|(_, (a, b))| a != b)
            .map(|(i, _)| (((i % wide) as u32 / scale) as i32, ((i / wide) as u32 / scale) as i32))
            .fold(None, |all, (x, y)| Some(all.map_or((x, y, x, y), |(l, t, r, b): (i32, i32, i32, i32)| (l.min(x), t.min(y), r.max(x), b.max(y)))))
    }

    #[test]
    fn long_and_non_latin_text_stays_inside() {
        let mut letters = Letters::new();
        let texts = [
            "All done.".to_string(),
            "A sentence of many short words, ".repeat(100),
            "Donaudampfschifffahrtsgesellschaftskapitänsmützenhalterung".repeat(20),
            "鲸鱼女孩说：任务已经完成了，请查看屏幕。".repeat(30),
            "クジラの女の子は承認を待っています。".repeat(30),
            "أحتاج إلى موافقتك. إنها على شاشتك. ".repeat(20),
            "אני צריכה את האישור שלך. ".repeat(20),
            "Cheers 🎉🐳 नमस्ते — Привет — ".repeat(30),
        ];
        for text in &texts {
            for (scale, max) in [(1, (1000, 1000)), (2, (1000, 1000)), (1, (180, 120))] {
                let card = letters.bubble(&[("проект-鲸鱼-with-a-very-long-folder-name-that-goes-on", true), (text, false)], max, scale, false, None);
                let what = format!("{} at {scale} in {max:?}: {} x {}", &text[..text.floor_char_boundary(30)], card.w, card.h);
                assert!(card.w <= max.0.min(WIDE) && card.h <= max.1.min(PAD * 2 + LINE * (LINES as i32)), "{what}");
                let (l, t, r, b) = inked(&card, scale, &LIGHT).expect("words are there");
                assert!(l >= PAD - 3 && t >= PAD - 4 && r < card.w - PAD + 3 && b < card.h - PAD + 4, "{what}: ink {l} {t} {r} {b}");
            }
        }
        let short = letters.bubble(&[("All done.", false)], (1000, 1000), 1, false, None);
        assert!(short.w < 140 && short.h == PAD * 2 + LINE, "{} x {}", short.w, short.h);
        let long = letters.bubble(&[(&texts[1], false)], (1000, 1000), 1, false, None);
        assert_eq!((long.w > 250, long.h), (true, PAD * 2 + LINE * LINES as i32), "cut after so many lines");
    }

    #[test]
    fn the_last_paragraph_is_always_there() {
        let mut letters = Letters::new();
        let long = "鲸鱼女孩说任务完成了请查看屏幕".repeat(60);
        for max in [(1000, 1000), (200, 120)] {
            let ends = |letters: &mut Letters, last: &str| letters.bubble(&[("title", true), (&long, false), (last, false)], max, 1, false, None);
            let (one, other) = (ends(&mut letters, "The rest is on screen."), ends(&mut letters, "Zzz zzz zzz zzz zzz."));
            assert!(one.h <= max.1, "{}", one.h);
            let changed: Vec<i32> = one.pixels.chunks_exact(4).zip(other.pixels.chunks_exact(4)).enumerate().filter(|(_, (a, b))| a != b).map(|(i, _)| (i / one.w as usize) as i32).collect();
            assert!(!changed.is_empty() && changed.iter().all(|&y| y >= one.h - PAD - 2 * LINE), "{max:?}: its own lines at the foot, and only there");
        }
    }

    #[test]
    fn listening_is_shown_by_more_than_its_colour() {
        let mut letters = Letters::new();
        for scale in [1, 2] {
            let rest = letters.sign(false, "my-project", (1000, 1000), scale, false);
            let open = letters.sign(true, "my-project", (1000, 1000), scale, false);
            assert!(rest.h >= 24 && rest.w >= 24 && open.w > ICON && open.h >= LINE * 2, "{} x {}, {} x {}", rest.w, rest.h, open.w, open.h);
            let red = |card: &Card| card.pixels.chunks_exact(4).filter(|p| p[..3] == [RED[2], RED[1], RED[0]]).count();
            assert!(red(&rest) == 0 && red(&open) > 200, "{} {}", red(&rest), red(&open));
        }
        assert!(contrast(RED, LIGHT.paper) >= 4.5 && contrast(RED, DARK.paper) >= 2.5, "{}", contrast(RED, DARK.paper));
        let long = letters.sign(true, &"a-very-long-folder-name".repeat(20), (1000, 1000), 1, false);
        assert!(long.w <= ICON + NAMED + PAD, "{}", long.w);
        let none = letters.sign(false, "", (1000, 1000), 1, false);
        assert_eq!((none.w, none.h), (SIGN, SIGN));
    }

    #[test]
    fn a_button_stands_below_the_words_and_inside_the_card() {
        let mut letters = Letters::new();
        for max in [(1000, 1000), (200, 140)] {
            let card = letters.bubble(&[("You said", true), (&"many words ".repeat(80), false), ("Not sent.", false)], max, 1, false, Some(("Copy", Action::Copy)));
            let [(_, top, bottom, action)] = &card.rows[..] else { panic!("one button") };
            assert!(*action == Action::Copy && bottom - top >= 24 && *bottom <= card.h - PAD && card.h <= max.1 && card.w <= max.0, "{top} {bottom} {} x {}", card.w, card.h);
        }
    }

    #[test]
    fn the_corners_are_round_and_the_edge_is_her_outline() {
        let card = paper(100, 60, 1, &DARK);
        let at = |x: usize, y: usize| { let p = &card[(y * 100 + x) * 4..][..4]; [p[2], p[1], p[0], p[3]] };
        assert_eq!(at(0, 0)[3], 0, "nothing in the corner");
        assert_eq!(at(50, 0), [255, 255, 255, 255], "the white rim");
        assert_eq!(at(50, 2), [OUTLINE[0], OUTLINE[1], OUTLINE[2], 255], "her line");
        assert_eq!(at(50, 30), [DARK.paper[0], DARK.paper[1], DARK.paper[2], 255]);
    }

    #[test]
    fn the_rows_of_the_menu() {
        let row = |label: &str, chosen, action| Row { label: label.into(), chosen, action };
        let rows = [
            row("Figure", None, None),
            row("Puppet", Some(true), Some(Action::Figure(Figure::Puppet))),
            row("Chibi", Some(false), Some(Action::Figure(Figure::Chibi))),
            row(&"a-row-with-a-very-long-name".repeat(4), None, Some(Action::Hide)),
            row("Quit", None, Some(Action::Quit)),
        ];
        let mut letters = Letters::new();
        for (scale, dark) in [(1, false), (2, true)] {
            let card = letters.menu(&rows, None, (1000, 1000), scale, dark);
            assert!(card.w >= NARROW && card.w <= WIDE && card.h == PAD * 2 + ROW * 5, "{} x {}", card.w, card.h);
            assert_eq!(card.rows.iter().map(|r| r.0).collect::<Vec<_>>(), [1, 2, 3, 4], "a heading cannot be clicked");
            assert!(card.rows.iter().all(|r| r.2 - r.1 >= 24 && r.1 >= PAD && r.2 <= card.h - PAD));
            let colours = if dark { &DARK } else { &LIGHT };
            let (l, _, r, _) = inked(&card, scale, colours).unwrap();
            assert!(l >= PAD - 3 && r < card.w - PAD + 3, "{l} {r} of {}", card.w);
            let lit = letters.menu(&rows, Some(2), (1000, 1000), scale, dark);
            let changed: Vec<i32> = card.pixels.chunks_exact(4).zip(lit.pixels.chunks_exact(4)).enumerate().filter(|(_, (a, b))| a != b)
                .map(|(i, _)| (i / (card.w as usize * scale as usize) / scale as usize) as i32).collect();
            let (top, bottom) = (card.rows[1].1, card.rows[1].2);
            assert!(!changed.is_empty() && changed.iter().all(|y| (top..bottom).contains(y)), "the row under the pointer is lit, no other");
        }
        let small = letters.menu(&rows, None, (150, 120), 1, false);
        assert!(small.w <= 150, "{}", small.w);
    }
}
