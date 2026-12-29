use std::f32::consts::{PI, TAU};

const CYAN: u32 = 0x00f0ff;
const YELLOW: u32 = 0xfcee0a;
const GREEN: u32 = 0x39ff9c;
const RED: u32 = 0xff3b5c;
const PALE: u32 = 0xd8f6ff;

#[derive(Clone, Debug, PartialEq)]
pub struct Sign { pub kind: String, pub text: String, pub lines: Vec<(bool, String)>, pub seconds: f32, pub end: Option<bool> }

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Shape {
    Fill { points: Vec<[f32; 2]>, top: u32, low: u32 },
    Line { points: Vec<[f32; 2]>, closed: bool, width: f32, color: u32 },
    Block { at: [f32; 4], round: f32, color: u32 },
    Text { x: f32, y: f32, text: String, color: u32 },
}

#[derive(Clone, Debug, PartialEq, serde::Serialize)]
pub struct Board { pub at: [f32; 4], pub wide: f32, pub letter: f32, pub shapes: Vec<Shape> }

fn bar(i: usize) -> f32 { (0.3 + 0.6 * ((i as f64 * 12.9898).sin() * 43758.5453 % 1.).abs()) as f32 }

fn glyphs(s: &str) -> Vec<&str> {
    let mut from = vec![];
    let mut before = ' ';
    for (i, c) in s.char_indices() {
        let joins = matches!(c as u32, 0x300..=0x36f | 0x200b..=0x200f | 0x20d0..=0x20ff | 0xfe00..=0xfe0f | 0x1f3fb..=0x1f3ff);
        if from.is_empty() || !joins && before != '\u{200d}' { from.push(i); }
        before = c;
    }
    let ends = from.iter().skip(1).copied().chain([s.len()]);
    from.iter().zip(ends).map(|(a, b)| &s[*a..b]).collect()
}

struct Pen { shapes: Vec<Shape>, em: f32, cell: f32, fade: f32 }
impl Pen {
    fn ink(&self, color: u32, alpha: f32) -> u32 { ((alpha * self.fade).clamp(0., 1.) * 255.).round() as u32 * 0x100_0000 + color }
    fn block(&mut self, at: [f32; 4], round: f32, color: u32, alpha: f32) { let color = self.ink(color, alpha); self.shapes.push(Shape::Block { at, round, color }); }
    fn write(&mut self, text: impl Into<String>, x: f32, y: f32, color: u32) { let (text, color) = (text.into().replace(char::is_control, " "), self.ink(color, 1.)); if !text.is_empty() { self.shapes.push(Shape::Text { x, y, text, color }); } }
    fn width(&self, glyph: &str) -> f32 {
        self.em * match glyph.chars().next().map_or(0, |c| c as u32) {
            0x1100..=0x115f | 0x2e80..=0xa4cf | 0xac00..=0xd7a3 | 0xf900..=0xfaff | 0xfe30..=0xfe6f | 0xff00..=0xff60 | 0xffe0..=0xffe6 | 0x20000..=0x3fffd => 1f32.max(self.cell),
            0x1f300..=0x1faff | 0x2600..=0x27bf => 1.25,
            _ => self.cell,
        }
    }
    fn long(&self, s: &str) -> f32 { glyphs(s).iter().map(|g| self.width(g)).sum() }
    fn wrap(&self, s: &str, wide: f32) -> Vec<String> {
        let (mut rows, mut used) = (vec![String::new()], 0.);
        for g in glyphs(s) {
            let w = self.width(g);
            if used > 0. && used + w > wide + 1e-3 { rows.push(String::new()); used = 0.; }
            rows.last_mut().expect("one row").push_str(g);
            used += w;
        }
        rows
    }
    fn cut(&self, s: &str, wide: f32) -> String { if self.wrap(s, wide).len() > 1 { self.wrap(s, wide - self.cell * self.em).swap_remove(0) + "…" } else { s.into() } }
    fn lines(&mut self, n: usize, [x, y, w]: [f32; 3], step: f32, from: usize, color: impl Fn(usize) -> (u32, f32)) {
        for i in 0..n { let (c, a) = color(i); self.block([x, y + i as f32 * step, w * bar(from + i), (self.em * 0.22).max(1.)], 0., c, a); }
    }
    fn icon(&mut self, name: &str, [x, y]: [f32; 2], size: f32, color: u32, t: f32, thick: f32) {
        let ring = |cx: f32, cy: f32, rx: f32, ry: f32| (0..24).map(|i| { let a = i as f32 / 24. * TAU; [cx + rx * a.cos(), cy + ry * a.sin()] }).collect::<Vec<_>>();
        let (open, closed) = (|p: &[[f32; 2]]| (p.to_vec(), false), |p: &[[f32; 2]]| (p.to_vec(), true));
        let lines = match name {
            "run" => vec![open(&[[-0.4, -0.3], [-0.08, 0.], [-0.4, 0.3]]), open(&[[0.05, 0.32], [0.42, 0.32]])],
            "read" => vec![closed(&[[-0.32, -0.42], [0.32, -0.42], [0.32, 0.42], [-0.32, 0.42]]), open(&[[-0.17, -0.18], [0.17, -0.18]]), open(&[[-0.17, 0.02], [0.17, 0.02]]), open(&[[-0.17, 0.22], [0.17, 0.22]])],
            "edit" => vec![closed(&[[-0.4, 0.4], [-0.32, 0.12], [0.24, -0.42], [0.42, -0.24], [-0.12, 0.32]])],
            "search" => vec![(ring(-0.1, -0.1, 0.3, 0.3), true), open(&[[0.12, 0.12], [0.42, 0.42]])],
            "fetch" => { let w = |o: f32| 0.42 * ((t / 3. + o) * PI).cos().abs(); vec![(ring(0., 0., 0.42, 0.42), true), open(&[[-0.42, 0.], [0.42, 0.]]), (ring(0., 0., w(0.), 0.42), true), (ring(0., 0., w(0.5), 0.42), true)] }
            "ok" => vec![open(&[[-0.38, 0.02], [-0.1, 0.3], [0.4, -0.28]])],
            "failed" => vec![open(&[[-0.3, -0.3], [0.3, 0.3]]), open(&[[0.3, -0.3], [-0.3, 0.3]])],
            _ => vec![((0..32).map(|i| { let (a, r) = (i as f32 / 32. * TAU + t * 0.8, if i % 4 < 2 { 0.42 } else { 0.3 }); [r * a.cos(), r * a.sin()] }).collect(), true), (ring(0., 0., 0.12, 0.12), true)],
        };
        let (width, color) = ((self.em * 0.11 * thick).max(1.), self.ink(color, 1.));
        for (points, closed) in lines { self.shapes.push(Shape::Line { points: points.into_iter().map(|[a, b]| [x + a * size, y + b * size]).collect(), closed, width, color }); }
    }

    fn body(&mut self, s: &Sign, t: f32, calm: bool, [x, y, w, h]: [f32; 4]) {
        let (em, row) = (self.em, self.em * 1.28);
        let step = row * 0.62;
        let full = |n: f32| n.max(0.) as usize;
        let beside = |size: f32| (x + size + em * 0.8, w - size - em);
        match s.kind.as_str() {
            "run" => {
                let all = glyphs(&s.text);
                let typed = if calm { all.len() } else { full(t * 40.) };
                let said = format!("$ {}", all[..typed.min(all.len())].concat());
                let n = full(h / row).max(1);
                let (mut rows, mut more) = (self.wrap(&format!("{said}0"), w), false);
                rows.last_mut().expect("one row").pop();
                if typed >= all.len() && rows.len() > n {
                    rows = self.wrap(&said, w);
                    more = rows.len() > n;
                    if more { let end = self.cut(&(rows[n - 1].clone() + &rows[n]), w); rows.truncate(n - 1); rows.push(end); }
                }
                let last = rows.split_off(rows.len().saturating_sub(n));
                for (i, r) in last.iter().enumerate() { self.write(r.as_str(), x, y + (i as f32 + 0.5) * row, PALE); }
                if !more && (calm || t % 1. < 0.6) { self.block([x + self.long(last.last().map_or("", |r| r)) + em * 0.1, y + (last.len() as f32 - 0.95) * row, em * 0.5, row * 0.85], 0., GREEN, 1.); }
            }
            "read" => {
                self.write(self.cut(&s.text, w), x, y + 0.5 * row, PALE);
                let n = full((h - row) / step);
                let page = n.saturating_sub(1).max(1);
                let at = if calm { 1 } else { 1 + full(t / 1.6) % page };
                self.lines(n, [x, y + row * 1.25, w], step, if calm { 0 } else { full(t / 1.6 / page as f32) * (n.max(1) - 1) }, |i| if i == at { (YELLOW, 1.) } else { (CYAN, 0.45) });
            }
            "edit" => {
                let n = full(h / row).saturating_sub(1);
                let till = if calm { s.lines.len() } else { (full(t / 0.22) + 1).min(s.lines.len()) };
                let line = |pen: &mut Pen, (add, text): &(bool, String), i: usize| { let text = pen.cut(&format!("{}{text}", if *add { '+' } else { '-' }), w); pen.write(text, x, y + (i as f32 + 0.5) * row, if *add { GREEN } else { RED }); };
                if n < 1 && !s.lines.is_empty() { return line(self, &s.lines[0], 0); }
                self.write(self.cut(&s.text, w), x, y + 0.5 * row, PALE);
                if s.lines.is_empty() { return self.lines(if calm { n } else { n.min(1 + full(t / 0.4) % (n + 1)) }, [x, y + row * 1.35, w], row * 0.7, 0, |_| (GREEN, 1.)); }
                for (i, l) in s.lines[till.saturating_sub(n)..till].iter().enumerate() { line(self, l, i + 1); }
            }
            "search" => {
                if !s.text.is_empty() { self.write(self.cut(&format!("\"{}\"", s.text), w), x, y + 0.5 * row, PALE); }
                self.lines(full((h - row) / step), [x, y + row * 1.25, w], step, 0, |_| (CYAN, 0.35));
                let a = if calm { 0.8 } else { t * 1.3 };
                self.icon("search", [x + w * (0.5 + 0.38 * a.sin()), y + row + (h - row) * (0.5 + 0.2 * (a * 2.3).sin())], row * 1.7, YELLOW, t, 1.3);
            }
            "fetch" => {
                let size = h.min(row * 3.);
                self.icon("fetch", [x + size / 2., y + h / 2.], size * 0.95, CYAN, if calm { 0.6 } else { t }, 1.);
                let (x, w) = beside(size);
                self.write(self.cut(&s.text, w), x, y + h / 2. - row * 0.4, PALE);
                for i in 0..6 { let (c, a) = if !calm && full(t * 6.) % 6 == i { (YELLOW, 1.) } else { (CYAN, 0.4) }; self.block([x + em * i as f32 * 0.7, y + h / 2. + row * 0.45, em * 0.4, em * 0.3], 0., c, a); }
            }
            _ => {
                let size = h.min(row * 3.);
                self.icon("tool", [x + size / 2., y + h / 2.], size * 0.95, CYAN, if calm { 0. } else { t }, 1.);
                let (x, w) = beside(size);
                self.write(self.cut(&s.text, w), x, y + h / 2., PALE);
            }
        }
    }
}

pub(crate) fn draw(s: &Sign, seconds: f32, [w, h]: [f32; 2], squeeze: [f32; 2], em: f32, cell: f32, small: bool, grown: f32, calm: bool) -> Vec<Shape> {
    let mut pen = Pen { shapes: vec![], em, cell, fade: grown };
    let (tone, over) = match s.end { Some(true) => (GREEN, Some("ok")), Some(false) => (RED, Some("failed")), None => (CYAN, None) };
    let line = (em * 0.1).max(1.);
    if small {
        pen.block([0., 0., w, w], w / 2., tone, 1.);
        pen.block([line, line, w - 2. * line, w - 2. * line], w / 2. - line, 0x030e16, 1.);
        pen.icon(over.unwrap_or(&s.kind), [w / 2., h / 2.], w * 0.5, tone, if calm { 0. } else { seconds }, 1.2);
        return pen.shapes;
    }
    let (base, c, pad) = (h * 0.84, em * 0.8, em * 0.7);
    let (top, low) = (pen.ink(CYAN, 0.3), pen.ink(CYAN, 0.02));
    pen.shapes.push(Shape::Fill { points: vec![[w * 0.12, base], [w * 0.88, base], [w * 0.42, h], [w * 0.36, h]], top, low });
    let frame = vec![[c + line, line], [w - line, line], [w - line, base - c], [w - c - line, base], [line, base], [line, c + line]];
    let dark = pen.ink(0x030e16, 0.84);
    pen.shapes.push(Shape::Fill { points: frame.clone(), top: dark, low: dark });
    for (much, alpha) in [(1.1, 0.05), (0.75, 0.08), (0.4, 0.14), (0.1, 1.)] { let color = pen.ink(tone, alpha); pen.shapes.push(Shape::Line { points: frame.clone(), closed: true, width: (em * much).max(1.), color }); }
    pen.icon(&s.kind, [pad + em * 0.55, pad + em * 0.35], em, tone, 0., 1.);
    let name = match s.kind.as_str() { "run" => "RUN", "read" => "READ", "edit" => "EDIT", "search" => "SEARCH", "fetch" => "WEB", _ => "TOOL" };
    pen.write(name, pad + em * 1.5, pad + em * 0.4, tone);
    let clock = format!("{}:{:02}", seconds as u64 / 60, seconds as u64 % 60);
    pen.write(clock.as_str(), w - pad - pen.long(&clock), pad + em * 0.4, YELLOW);
    let head = pad + em * 1.15;
    let high = base - head - pad * 0.5;
    pen.block([pad, head - em * 0.15, w - 2. * pad, (line * 0.6).max(1.)], 0., CYAN, 0.35);
    pen.fade = grown * if over.is_some() { 0.3 } else { 1. };
    pen.body(s, if over.is_some() { 1e4 } else { seconds }, calm, [pad, head + em * 0.1, w - 2. * pad, high]);
    pen.fade = grown;
    if let Some(over) = over { pen.icon(over, [w / 2., head + high / 2.], (high * 0.85).min(em * 4.), tone, 0., 2.6); }
    let mut y = line;
    while y < base {
        let (left, right) = ((c + 2. * line - y).max(line), w - line - (y + c - base).max(0.));
        pen.block([left, y, right - left, em * 0.1], 0., 0, 0.16);
        y += em * 0.3;
    }
    let up = |y: f32| (h + (y - h) * grown) * squeeze[1];
    for shape in &mut pen.shapes {
        match shape {
            Shape::Fill { points, .. } | Shape::Line { points, .. } => points.iter_mut().for_each(|p| *p = [p[0] * squeeze[0], up(p[1])]),
            Shape::Block { at: [x, y, w, h], .. } => (*x, *y, *w, *h) = (*x * squeeze[0], up(*y), *w * squeeze[0], *h * grown * squeeze[1]),
            Shape::Text { x, y, .. } => (*x, *y) = (*x * squeeze[0], up(*y)),
        }
    }
    pen.shapes
}

#[cfg(test)]
mod tests {
    use super::*;
    fn sign(kind: &str, text: &str) -> Sign { Sign { kind: kind.into(), text: text.into(), lines: vec![], seconds: 0., end: None } }
    fn drawn(s: &Sign, seconds: f32) -> Vec<(String, u32)> {
        let shapes = draw(s, seconds, [215., 100.], [1., 1.], 11., 0.6, false, 1., false);
        for shape in &shapes { if let Shape::Text { x, y, text, .. } = shape { let long = glyphs(text).len() as f32 * 6.6; assert!(*x >= 0. && x + long <= 215.5 && *y > 0. && *y < 84., "{text} leaves the board"); } }
        shapes.into_iter().filter_map(|s| if let Shape::Text { text, color, .. } = s { Some((text, color)) } else { None }).collect()
    }
    #[test]
    fn a_command_is_typed_and_a_long_one_cut() {
        let s = sign("run", "cargo test");
        let said = |t| drawn(&s, t)[2].0.clone();
        assert_eq!([said(0.), said(0.13), said(9.)], ["$ ", "$ cargo", "$ cargo test"]);
        assert_eq!(drawn(&s, 75.)[..2], [("RUN".to_string(), 0xff00f0ff), ("1:15".to_string(), 0xfffcee0a)]);
        let long = drawn(&sign("run", &"x".repeat(300)), 60.);
        assert!(long[2].0.starts_with("$ xxx") && long.last().unwrap().0.ends_with('…'), "its start says what it is");
    }
    #[test]
    fn changed_lines_come_one_by_one() {
        let s = Sign { lines: (0..12).map(|i| (i > 4, format!("line {i} {}", "y".repeat(50)))).collect(), ..sign("edit", "web/cache.ts") };
        let first = drawn(&s, 0.);
        assert_eq!(first[2].0, "web/cache.ts");
        assert!(first.len() == 4 && first[3].0.starts_with("-line 0") && first[3].0.ends_with('…') && first[3].1 == 0xffff3b5c);
        let last = drawn(&s, 9.);
        assert!(last.last().unwrap().0.starts_with("+line 11") && last.last().unwrap().1 == 0xff39ff9c);
    }
    #[test]
    fn every_kind_at_every_size() {
        for kind in ["run", "read", "edit", "search", "fetch", "tool", "nobody knows this"] {
            for size in [[1., 1.], [24., 24.], [150., 30.], [400., 150.]] {
                for (end, small, grown, calm) in [(None, false, 1., false), (Some(true), false, 0.5, true), (Some(false), true, 0., false)] {
                    let s = Sign { end, lines: vec![(true, "e\u{301}👩‍💻日本".into())], ..sign(kind, "日本語\n👩‍💻\u{202e}") };
                    let shapes = draw(&s, 3.7, size, [0.9, 1.1], 11., 0.6, small, grown, calm);
                    assert!(!shapes.is_empty() && !format!("{shapes:?}").contains("NaN") && !shapes.iter().any(|s| matches!(s, Shape::Text { text, .. } if text.contains('\n'))));
                }
            }
        }
        assert_eq!(glyphs("e\u{301}👩‍💻日"), ["e\u{301}", "👩‍💻", "日"]);
    }
}
