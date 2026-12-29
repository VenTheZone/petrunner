pub const CHANCE: f64 = 0.3;
pub const CLOUD: [f64; 3] = [0.08, 0.1, 0.07];
const MOST: f64 = 6.;

pub type Line = (usize, f64, f64);
fn on(picture: usize, seconds: f64) -> Line { (picture, seconds, 0.) }
struct Scene<'a> { first: &'a [Line], again: &'a [Line], times: f64 }
const EVER: f64 = f64::INFINITY;
fn scene(name: &str) -> Option<Scene<'static>> {
    let (first, again, times): (&'static [Line], &'static [Line], f64) = match name {
        "hooray" => (&[], &[(1, 0.2, 0.), (2, 0.2, 0.), (3, 0.2, 0.), (4, 0.2, 0.), (5, 0.2, 0.), (6, 0.2, 0.)], 3.),
        "you" => (&[(1, 0.5, 0.), (2, 0.1, 0.)], &[(3, 2.4, 0.)], 1.),
        "nap" => (&[(1, 0.8, 0.), (2, 0.7, 0.), (3, 0.9, 0.)], &[(4, 1.3, 0.), (5, 0.9, 0.)], 1.),
        "snack" => (&[(1, 0.7, 0.), (2, 0.6, 0.)], &[(3, 0.25, 0.), (4, 0.25, 0.)], 5.),
        "run" => (&[], &[(1, 0.12, 0.), (2, 0.12, 0.), (3, 0.12, 0.), (2, 0.12, 0.)], 8.),
        "sulk" => (&[], &[(1, 0.4, 0.), (2, 0.4, 0.)], 5.),
        "hello" => (&[(1, 0.12, -0.8), (1, 0.12, -0.4), (2, 0.12, 0.)], &[(3, 0.2, 0.), (4, 0.2, 0.)], 7.),
        "whale" => (&[(1, 0.4, 0.), (2, 0.3, 0.)], &[(3, 0.3, 0.), (2, 0.3, 0.)], 6.),
        "think" => (&[], &[(2, 0.7, 0.), (1, 0.7, 0.)], EVER),
        "facepalm" | "tada" => (&[(1, 0.4, 0.)], &[(2, 1., 0.)], EVER),
        "hair" => (&[(1, 0.7, 0.)], &[(2, 1., 0.)], EVER),
        "creep" => (&[], &[(1, 0.6, 0.), (2, 0.6, 0.)], EVER),
        "eat" => (&[(1, 0.6, 0.)], &[(2, 0.4, 0.), (3, 1.1, 0.), (1, 0.5, 0.)], EVER),
        "coffee" => (&[], &[(1, 1.1, 0.), (2, 1.2, 0.)], EVER),
        "burger" => (&[(1, 0.9, 0.)], &[(2, 0.4, 0.), (3, 1.3, 0.)], EVER),
        "peek" => (&[(1, 0.7, 0.)], &[(2, 0.8, 0.), (3, 0.8, 0.)], EVER),
        "wink" => (&[(1, 0.7, 0.)], &[(2, 1.6, 0.), (1, 0.8, 0.)], EVER),
        "puff" => (&[(1, 0.5, 0.), (2, 1.4, 0.)], &[(3, 1., 0.)], EVER),
        "type" => (&[], &[(1, 0.15, 0.), (2, 0.15, 0.)], EVER),
        _ => return None,
    };
    Some(Scene { first, again, times })
}
pub fn picture_at(name: &str, count: usize, mut t: f64) -> Option<Line> {
    let all: Vec<Line> = (1..=count).map(|n| on(n, 0.35)).collect();
    let Scene { first, again, times } = scene(name).unwrap_or(Scene { first: &[], again: &all, times: EVER });
    let long = |list: &[Line]| list.iter().map(|l| l.1).sum::<f64>();
    if again.is_empty() || t >= MOST.min(long(first) + long(again) * times) { return None; }
    for line in first { t -= line.1; if t < 0. { return Some(*line); } }
    t %= long(again);
    Some(*again.iter().find(|l| { t -= l.1; t < 0. }).unwrap_or(&again[again.len() - 1]))
}
pub fn still_of(name: &str) -> Line { scene(name).map_or(on(1, 0.), |s| s.again[0]) }

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn scenes_end() {
        assert_eq!(picture_at("hello", 4, 0.).map(|l| (l.0, l.2)), Some((1, -0.8)));
        assert_eq!(picture_at("hello", 4, 0.5).map(|l| l.0), Some(3));
        assert_eq!(picture_at("you", 3, 3.), None);
        assert_eq!(picture_at("point", 2, 0.4).map(|l| l.0), Some(2));
        assert_eq!(picture_at("point", 2, 6.), None);
        assert_eq!(picture_at("nothing", 0, 0.), None);
    }
}
