use gpui::{Hsla, rgb};

pub const BG: u32 = 0x07070d;
pub const DEEP: u32 = 0x05050a;
pub const SKY: u32 = 0x14284f;
pub const SHORE: u32 = 0x78acdd;
pub const PANEL: u32 = 0x120f1f;
pub const LINE: u32 = 0x2a2140;
pub const EDGE: u32 = 0x6a5f8a;
pub const YELLOW: u32 = 0xfcee0a;
pub const CYAN: u32 = 0x00f0ff;
pub const PINK: u32 = 0xff2a6d;
pub const GREEN: u32 = 0x39ff88;
pub const TEXT: u32 = 0xe6e3f5;
pub const MUTED: u32 = 0x8a84a8;
pub const UI: &str = "Rajdhani";
pub const MONO: &str = "Share Tech Mono";

pub const SMALL: f32 = 14.;
pub const BODY: f32 = 16.;
pub const HEAD: f32 = 19.;
pub const TITLE: f32 = 28.;

pub fn ink(c: u32) -> Hsla { rgb(c).into() }

#[cfg(test)]
mod tests {
    use super::*;

    fn contrast(a: u32, b: u32) -> f64 {
        let light = |c: u32| [16, 8, 0].iter().zip([0.2126, 0.7152, 0.0722]).map(|(shift, part)| { let v = (c >> shift & 255) as f64 / 255.; part * if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) } }).sum::<f64>();
        let (a, b) = (light(a), light(b));
        (a.max(b) + 0.05) / (a.min(b) + 0.05)
    }

    #[test]
    fn letters_stand_out_and_are_large_enough() {
        assert!([SMALL, BODY, HEAD, TITLE].iter().all(|size| *size >= 14.));
        for ground in [BG, DEEP, PANEL] {
            for ink in [TEXT, MUTED, CYAN, YELLOW, GREEN, PINK] { assert!(contrast(ink, ground) >= 4.5, "{ink:06x} on {ground:06x}: {}", contrast(ink, ground)); }
            assert!(contrast(EDGE, ground) >= 3., "the edge of a control on {ground:06x}: {}", contrast(EDGE, ground));
            assert!(contrast(CYAN, ground) >= 3., "the focus ring");
        }
        assert!(contrast(DEEP, YELLOW) >= 4.5, "the letters of what is chosen");
    }
}
