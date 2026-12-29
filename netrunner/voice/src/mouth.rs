use crate::light::resampled;
use regress::Regex;
use std::borrow::Cow;
use std::f64::consts::PI;
use std::sync::LazyLock;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

const RATE: u32 = 16_000;
const HOP: usize = RATE as usize / 50;
const WINDOW: usize = 640;
const ORDER: usize = 14;
const HOLD: usize = 7;
const PAUSE: usize = 9;
const AROUND: usize = 9;
const EARLY: usize = 2;
const LATE: usize = 3;
const SOUND: f64 = 0.2;
const FAR: f64 = 0.05;
const FAINT: f64 = 0.6;
const CLEAR: f64 = 1.5;

pub fn mouth_track(samples: &[f32], rate: u32, text: &str) -> String {
    let pcm = if rate == RATE { Cow::Borrowed(samples) } else { Cow::Owned(resampled(samples, rate as i32, RATE as i32)) };
    let loud: Vec<f32> = pcm.chunks(HOP).map(|c| (c.iter().map(|&x| f64::from(x) * f64::from(x)).sum::<f64>() / HOP as f64).sqrt() as f32).collect();
    let n = loud.len();
    let mut sorted = loud.clone();
    sorted.sort_by(f32::total_cmp);
    let top = sorted.get((n as f64 * 0.92) as usize).map_or(0.0, |&v| f64::from(v)).max(1e-3);
    let heard = |v: f32| f64::from(v) >= top * 0.07;
    let mut voiced: Vec<bool> = loud.iter().map(|&v| heard(v)).collect();
    let mut from = 0;
    for i in 0..=n {
        if i == n || voiced[i] {
            if i - from < PAUSE && from > 0 && i < n {
                voiced[from..i].fill(true);
            }
            from = i + 1;
        }
    }
    let want: Vec<u8> = (0..n)
        .map(|i| {
            if !voiced[i.saturating_sub(LATE)..n.min(i + EARLY + 1)].contains(&true) {
                return 0;
            }
            let near: Vec<f64> = loud[i.saturating_sub(AROUND)..n.min(i + AROUND + 1)].iter().filter(|&&v| heard(v)).map(|&v| f64::from(v)).collect();
            if f64::from(loud[i]) > near.iter().sum::<f64>() / near.len().max(1) as f64 { 2 } else { 1 }
        })
        .collect();
    let mut track = drawings(&want);

    let said = vowels_in(text);
    let long: f64 = said.iter().map(|v| v.long).sum();
    let mut spoken = vec![0.0];
    for &v in &voiced {
        spoken.push(spoken[spoken.len() - 1] + f64::from(u8::from(v)));
    }
    let mut past = 0.0;
    let places: Vec<f64> = said
        .iter()
        .map(|v| {
            past += v.long;
            (past - v.long * 0.4) / long * spoken[n]
        })
        .collect();
    let (mut last, mut from) = (0, 0);
    while from < n {
        if track[from] != 2 {
            from += 1;
            continue;
        }
        let to = from + track[from..].iter().take_while(|&&d| d == 2).count();
        let peak = (from..to).fold(from, |best, i| if loud[i] > loud[best] { i } else { best });
        let (mut like, mut all) = ([0.0; 5], 0.0);
        for i in from..to {
            let v = f64::from(loud[i]);
            if v >= 0.4 * f64::from(loud[peak]) {
                all += v;
                for (sum, s) in like.iter_mut().zip(sounds(&pcm, i * HOP + HOP / 2)) {
                    *sum += s * v;
                }
            }
        }
        let mut best = [0, 1, 2, 3, 4];
        best.sort_by(|&a, &b| like[b].total_cmp(&like[a]));
        if said.is_empty() {
            if like[best[0]] - like[best[1]] > CLEAR * all {
                last = best[0];
            }
        } else {
            let all = if all == 0.0 { 1.0 } else { all };
            let mut good = f64::NEG_INFINITY;
            for (v, place) in said.iter().zip(&places) {
                let fit = SOUND * (like[v.shape] - like[best[0]]) / all - FAR * (place - spoken[peak]).abs() - if v.weak { FAINT } else { 0.0 };
                if fit > good {
                    (good, last) = (fit, v.shape);
                }
            }
        }
        track[from..to].fill(2 + last as u8);
        from = to;
    }
    track.into_iter().map(|d| char::from(b'0' + d)).collect()
}

fn drawings(want: &[u8]) -> Vec<u8> {
    let n = want.len();
    let mut cost = [(); 3].map(|()| vec![f64::INFINITY; n + 1]);
    let mut since = [(); 3].map(|()| vec![0; n + 1]);
    let wrong = |w: u8, l: u8| match () {
        () if w == l => 0.0,
        () if w == 0 || l == 0 => 3.0,
        () if w > l => 1.0,
        () => 0.5,
    };
    let sum = [0, 1, 2].map(|l| {
        let mut s = vec![0.0];
        for &w in want {
            s.push(s[s.len() - 1] + wrong(w, l));
        }
        s
    });
    let beside = |cost: &[Vec<f64>; 3], l: usize, at: usize| (if l > 0 { cost[l - 1][at] } else { f64::INFINITY }, if l < 2 { cost[l + 1][at] } else { f64::INFINITY });
    for i in 1..=n {
        for l in 0..3 {
            let Some(latest) = i.checked_sub(if i < n { HOLD } else { 1 }) else { continue };
            for from in (0..=latest).rev() {
                let before = if from > 0 {
                    let (low, high) = beside(&cost, l, from);
                    low.min(high)
                } else if l > 0 {
                    f64::INFINITY
                } else {
                    0.0
                };
                let all = before + sum[l][i] - sum[l][from];
                if all < cost[l][i] {
                    cost[l][i] = all;
                    since[l][i] = from;
                }
            }
        }
    }
    let mut track = vec![0; n];
    let (mut i, mut l) = (n, 0);
    while i > 0 {
        let from = since[l][i];
        track[from..i].fill(l as u8);
        i = from;
        if i > 0 {
            let (low, high) = beside(&cost, l, i);
            l = if low < high { l - 1 } else { l + 1 };
        }
    }
    track
}

struct Vowel {
    shape: usize,
    long: f64,
    weak: bool,
}

const WEAK: &str = "a an the of to and or in on at it is was be for with that this you your i me my we so can just as but if then do does are am from his her our";
const WORDS: &str = "the:e a:e of:a was:a what:a one:a once:a some:a come:a done:a none:a love:a does:a gone:o from:a front:a month:a lovely:ai other:ae another:eae
mother:ae brother:ae nothing:ai something:ai someone:aa coming:ai money:ai monday:ae color:ae enough:ia touch:a young:a double:ae trouble:ae country:ai because:io to:u do:u two:u who:u you:u
your:o you're:o four:o door:o floor:o poor:o move:u remove:iu prove:u improve:iu lose:u whose:u could:u would:u should:u put:u push:u pull:u full:u into:iu today:ue i:a i'm:a i'll:a i've:a i'd:a eye:a eyes:a buy:a
said:e says:e again:ee any:ei many:ei been:i they:e they're:e their:e there:e where:e were:e are:a have:a haven't:ae gave:e give:i live:i given:ie heart:a great:e break:e steak:e bread:e
head:e ready:ei already:oei read:i dead:e instead:ie weather:ee ahead:ee people:ie key:i keys:i idea:aia being:ii doing:ui going:oi seeing:ii maybe:ei every:ei everything:eii
different:ie business:ii minute:ie minutes:ie know:o known:o show:o shows:o shown:o own:o low:o slow:o grow:o below:io follow:oo window:io yellow:eo tomorrow:eoo throw:o
okay:oe ok:oe build:i built:i friend:e view:u review:iu new:u news:u water:oe want:o watch:o wash:o warm:o war:o word:e words:e work:e works:e world:e working:ei password:ae
usually:uuei actual:aue real:i really:ii create:ie created:iee area:eia client:ae quiet:ae science:ae video:iio audio:oio radio:eio image:ii message:ei package:ai language:ai
change:e changed:e changes:ei file:a files:a server:ee machine:ei police:ei engine:ei blood:a flood:a sure:u hour:a hours:a our:a only:oi most:o both:o post:o host:o old:o hold:o told:o
cold:o kind:a find:a mind:a behind:ia wild:a child:a sign:a try:a chan:a proxy:oi netrunner:eae naïve:ai café:ae ocean:oe hi:a shh:u hm:u hmm:u through:u though:o although:oo laugh:a bye:a goodbye:ua beautiful:uiu heard:e early:ei truth:u queue:u wait:e";
const LETTERS: [&str; 26] = ["e", "i", "i", "i", "i", "e", "i", "e", "a", "e", "e", "e", "e", "e", "o", "i", "u", "a", "e", "i", "u", "i", "au", "e", "a", "i"];
const ONES: [&str; 20] = ["zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen", "fifteen", "sixteen", "seventeen", "eighteen", "nineteen"];
const TENS: [&str; 10] = ["", "", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];

macro_rules! re {
    ($pattern:literal) => {{
        static PATTERN: LazyLock<Regex> = LazyLock::new(|| Regex::with_flags($pattern, "u").expect("a pattern of this file"));
        &*PATTERN
    }};
}

fn test(pattern: &Regex, s: &str) -> bool {
    pattern.find(s).is_some()
}

fn spoken(n: u32) -> String {
    if n < 20 {
        return ONES[n as usize].into();
    }
    if n < 100 {
        let one = if !n.is_multiple_of(10) { format!(" {}", ONES[n as usize % 10]) } else { String::new() };
        return format!("{}{one}", TENS[n as usize / 10]);
    }
    let (size, name) = [(1_000_000_000, "billion"), (1_000_000, "million"), (1000, "thousand"), (100, "hundred")].into_iter().find(|&(size, _)| n >= size).expect("100 or more");
    let rest = if !n.is_multiple_of(size) { format!(" {}", spoken(n % size)) } else { String::new() };
    format!("{} {name}{rest}", spoken(n / size))
}

fn digits(s: &str) -> String {
    if s.len() > 9 || (s.len() > 1 && s.starts_with('0')) {
        s.bytes().map(|d| ONES[usize::from(d - b'0')]).collect::<Vec<_>>().join(" ")
    } else {
        spoken(s.parse().expect("digits"))
    }
}

fn letters(word: &str) -> String {
    word.bytes().filter(u8::is_ascii_lowercase).map(|c| LETTERS[usize::from(c - b'a')]).collect()
}

fn pair(two: &str) -> Option<&'static str> {
    Some(match two {
        "ee" | "ea" | "ie" | "ei" | "ey" => "i",
        "ai" | "ay" => "e",
        "oa" | "oe" | "oi" | "oy" => "o",
        "oo" | "ew" | "eu" | "ue" | "ui" => "u",
        "ou" | "ow" | "uy" => "a",
        "au" | "aw" => "o",
        _ => return None,
    })
}

fn vowels_of(word: &str) -> String {
    let bare: String = word.nfd().filter(|&c| !is_combining_mark(c)).collect();
    let known = |w: &str| WORDS.split_whitespace().find_map(|entry| entry.strip_prefix(w)?.strip_prefix(':'));
    let stem = || bare.strip_suffix(['s', 'd']).filter(|_| bare.chars().count() > 3).and_then(known);
    if let Some(vowels) = known(word).or_else(|| known(&bare)).or_else(stem) {
        return vowels.into();
    }
    if !bare.contains(['a', 'e', 'i', 'o', 'u', 'y']) {
        return letters(&bare);
    }
    let mut w = bare.replace('\'', "");
    for (pattern, with) in [(re!("eigh"), "ay"), (re!("igh"), "I"), (re!("qu"), "kw"), (re!("^y|(?<=[aeiou])y(?=[aeiou])"), "j"), (re!("tion|sion"), "shen"), (re!("[ct]i(?=ou|a)"), "sh")] {
        w = pattern.replace_all(&w, with);
    }
    w = re!("(i|e)?ous(?=$|ly$)").replace(&w, "es");
    w = re!("gu(?=[ei])").replace_all(&w, "g");
    if test(re!("[aeiouyI].*[^aeiouy]e$"), &w) && !test(re!("[^aeiouylr]le$"), &w) {
        w = re!("e$").replace(&w, "E");
    } else if test(re!("[aeiouyI].*[^aeiouytd]ed$"), &w) {
        w = re!("ed$").replace(&w, "Ed");
    } else if test(re!("[aeiouyI].*[^aeiouyszxcgh]es$"), &w) {
        w = re!("es$").replace(&w, "Es");
    } else if test(re!("[aeiouyI].*[^aeiouy]e(ly|ment|ful|less)$"), &w) {
        w = re!("e(?=(ly|ment|ful|less)$)").replace(&w, "E");
    }
    let (mut out, mut between, mut i) = (String::new(), String::new(), 0);
    while let Some(c) = w[i..].chars().next() {
        if !"aeiouyI".contains(c) {
            if c != 'E' {
                between.push(c);
            }
            i += c.len_utf8();
            continue;
        }
        let (rest, after) = (&w[i..], &w[i + 1..]);
        let two = if test(re!("^aw[aeiouy]"), rest) {
            None
        } else if rest == "ie" && out.is_empty() {
            Some("a")
        } else {
            rest.get(..2).and_then(pair)
        };
        let open = test(re!("^([^aeiouywxE](E|e|i|y|ur[eE])|[bdfgt]lE?e?$)"), after);
        let v = if let Some(two) = two {
            let mut v = if test(re!("^ea([dl]?th$|r[^aeiouys])"), rest) { "e" } else { two };
            if rest.starts_with("ow") && i + 2 == w.len() && !out.is_empty() {
                v = "o";
            }
            if test(re!("^ou(r|gh?t)"), rest) {
                v = "o";
            }
            if rest.starts_with("ould") {
                v = "u";
            }
            v
        } else {
            match c {
                'I' => "a",
                'a' if test(re!("^l[lkt]"), after) || test(re!("^r[aeiou]?$"), after) && between.ends_with('w') => "o",
                'a' if after.starts_with('r') && !test(re!("^r[Eei]"), after) => "a",
                'a' if open || !out.is_empty() && after.chars().count() < 3 => "e",
                'a' => "a",
                'e' if after.is_empty() && out.is_empty() || test(re!("^[^aeiouywxrE][Ee]$"), after) => "i",
                'e' => "e",
                'i' if after.starts_with('r') => "e",
                'i' if test(re!("^[^aeiouywxE]E|^[bdfgt]lE?e?$|^(nd|ld|gn)$"), after) => "a",
                'i' => "i",
                'o' if (after == "n" || after == "r") && !out.is_empty() => "e",
                'o' if test(re!("^([tpxbd](?![aou])|ck)"), after) && !open => "a",
                'o' => "o",
                'u' if after.starts_with('r') => "e",
                'u' if open || after.is_empty() || test(re!("^[^aeiouywx][aou]"), after) => "u",
                'u' if test(re!("^(sh|ll)"), after) && between.ends_with(['b', 'p', 'f']) => "u",
                'u' => "a",
                _ if after.is_empty() && !out.is_empty() => "i",
                _ if after.is_empty() || open => "a",
                _ => "i",
            }
        };
        out.push_str(v);
        between.clear();
        i += if two.is_some() { 2 } else { 1 };
    }
    out
}

fn vowels_in(text: &str) -> Vec<Vowel> {
    let plain = re!(r"(?<=\d),(?=\d{3})").replace_all(text, "");
    let plain = re!(r"\d+(\.\d+)*").replace_all_with(&plain, |m| format!(" {} ", plain[m.range()].split('.').map(digits).collect::<Vec<_>>().join(" point ")));
    let plain = plain.replace('%', " percent ").replace('&', " and ").replace('’', "'");
    let mut said = vec![];
    for m in re!(r"[\p{Script=Latin}\p{M}']+").find_iter(&plain) {
        let word = &plain[m.range()];
        let w = word.to_lowercase();
        let caps = test(re!(r"^\p{Lu}{2,4}$"), word) && !test(re!("^(OK|NOT|AND|THE|ALL|YES|NO|END|TALK|MUTE|CALL|STOP|SEND)$"), word);
        let all = if caps { letters(&w) } else { vowels_of(&w) };
        let long = if all.len() == 1 && w.encode_utf16().count() > 3 { 1.5 } else { 1.0 };
        let weak = !caps && WEAK.split(' ').any(|x| x == w);
        said.extend(all.chars().filter_map(|v| "aeiou".find(v)).map(|shape| Vowel { shape, long, weak }));
    }
    said
}

const LINES: [[f64; ORDER + 1]; 5] = [
    [-8.8, 10.3, -2.2, 7.0, -1.3, 2.6, -3.1, 1.1, -2.9, 8.9, -0.7, -1.9, 3.6, 10.1, -3.7],
    [-9.0, 10.2, -2.6, 7.8, -0.3, 6.1, -1.2, 2.3, -4.2, 6.3, -2.8, -7.4, 2.7, 10.9, -5.5],
    [-9.8, 10.2, -4.0, 10.0, 0.5, 6.6, -0.6, 3.5, -2.9, 7.5, -2.7, -4.3, 1.8, 10.9, -9.3],
    [-10.4, 10.8, -0.5, 9.3, 0.9, 3.4, -3.6, -1.2, -3.1, 5.4, -3.1, -0.9, 1.7, 7.6, -4.7],
    [-9.8, 10.9, -0.8, 10.5, 0.7, 4.4, -0.9, 2.4, -2.2, 7.9, -1.3, -1.2, -1.9, 6.2, -7.3],
];

fn sounds(pcm: &[f32], mid: usize) -> [f64; 5] {
    let at = |j: Option<usize>| j.and_then(|j| pcm.get(j)).map_or(0.0, |&x| f64::from(x));
    let w: Vec<f64> = (0..WINDOW)
        .map(|i| {
            let j = (mid + i).checked_sub(WINDOW / 2);
            (at(j) - 0.97 * at(j.and_then(|j| j.checked_sub(1)))) * (0.54 - 0.46 * (2.0 * PI * i as f64 / (WINDOW - 1) as f64).cos())
        })
        .collect();
    let like: [f64; ORDER + 1] = std::array::from_fn(|k| (k..WINDOW).map(|i| w[i] * w[i - k]).sum());
    let mut left = like[0] * 1.0001 + 1e-9;
    let mut a = vec![0.0];
    for i in 1..=ORDER {
        let mut k = like[i];
        for j in 1..i {
            k -= a[j] * like[i - j];
        }
        k /= left;
        left *= 1.0 - k * k;
        let mut next: Vec<f64> = (0..i).map(|j| if j > 0 { a[j] - k * a[i - j] } else { 0.0 }).collect();
        next.push(k);
        a = next;
    }
    let mut c = vec![1.0];
    for n in 1..=ORDER {
        let mut v = a[n];
        for k in 1..n {
            v += k as f64 / n as f64 * c[k] * a[n - k];
        }
        c.push(v);
    }
    LINES.map(|line| line.iter().zip(&c).map(|(v, c)| v * c).sum())
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::Value;

    fn tones(parts: &Value, rate: u32) -> Vec<f32> {
        let mut out = vec![];
        for part in parts.as_array().unwrap() {
            let (seconds, loud) = (part[0].as_f64().unwrap(), part[1].as_f64().unwrap());
            out.extend((0..(seconds * f64::from(rate)) as usize).map(|i| (loud * (i as f64 * 2.0 * PI * 300.0 / f64::from(rate)).sin()) as f32));
        }
        out
    }

    fn sung(parts: &[(f64, f64, Option<&str>)]) -> Vec<f32> {
        let (mut out, mut old, mut turn, mut seed) = (vec![], [[0.0; 2]; 4], 0.0, 1.0f64);
        let up = 2f64.powf(2.0 / 12.0);
        for &(seconds, loud, v) in parts {
            let n = (seconds * f64::from(RATE)).round();
            let rings: [f64; 4] = match v.unwrap_or("A") {
                "E" => [731., 2058., 2979., 4300.],
                "I" => [437., 2761., 3372., 4300.],
                "O" => [555., 1035., 2828., 4000.],
                "U" => [440., 1600., 2735., 4000.],
                _ => [936., 1551., 2815., 4300.],
            };
            let mut part = vec![];
            for i in 0..n as usize {
                turn += (225.0 - 20.0 * i as f64 / n) / f64::from(RATE);
                let mut x = 0.0;
                if turn >= 1.0 {
                    turn -= 1.0;
                    x = 1.0;
                }
                if v == Some("?") {
                    seed = (seed * 16807.0) % 2147483647.0;
                    x = seed / 2147483647.0 - 0.5;
                } else {
                    for (k, o) in old.iter_mut().enumerate() {
                        let r = (-PI * (70.0 + 40.0 * k as f64) / f64::from(RATE)).exp();
                        let y = x + 2.0 * r * (2.0 * PI * up * rings[k] / f64::from(RATE)).cos() * o[0] - r * r * o[1];
                        (o[1], o[0]) = (o[0], y);
                        x = y * (1.0 - r);
                    }
                }
                part.push(if v.is_some() { x } else { 0.0 });
            }
            let size = (part.iter().map(|x| x * x).sum::<f64>() / part.len() as f64).sqrt();
            let size = if size > 0.0 { size } else { 1.0 };
            out.extend(part.iter().map(|x| (x / size * loud * 0.5) as f32));
        }
        out
    }

    fn data() -> Value {
        serde_json::from_str(include_str!("../tests/mouth-cases.json")).unwrap()
    }

    #[test]
    fn every_track_of_the_data_file() {
        let (mut ran, mut wrong) = (0, vec![]);
        for group in data()["tracks"].as_array().unwrap() {
            for (at, case) in group["cases"].as_array().unwrap().iter().enumerate() {
                let pcm = match case["sung"].as_array() {
                    Some(parts) => sung(&parts.iter().map(|p| (p[0].as_f64().unwrap(), p[1].as_f64().unwrap(), p[2].as_str())).collect::<Vec<_>>()),
                    None => tones(&case["tones"], RATE),
                };
                let track = mouth_track(&pcm, RATE, case["text"].as_str().unwrap_or(""));
                ran += 1;
                if track != case["track"].as_str().unwrap() {
                    wrong.push(format!("{} #{at}: {track}", group["test"]));
                }
            }
        }
        assert_eq!((ran, wrong), (46, vec![]));
    }

    #[test]
    fn the_track_is_in_step_at_any_rate() {
        let line = serde_json::json!([[0.5, 0], [0.4, 0.5], [0.5, 0]]);
        for rate in [8000, 16_000, 24_000, 44_100, 48_000] {
            let track = mouth_track(&tones(&line, rate), rate, "");
            let (from, to) = (track.find(|d| d != '0').unwrap(), track.rfind(|d| d != '0').unwrap() + 1);
            assert!((from as f64 * 0.02 - 0.5).abs() < 0.1 && (to as f64 * 0.02 - 0.9).abs() < 0.1 && track.len() == 70, "{rate}: {track}");
        }
    }

    #[test]
    fn each_vowel_is_known_by_its_sound_alone() {
        for (at, v) in ["A", "E", "I", "O", "U"].into_iter().enumerate() {
            let (pcm, mut like) = (sung(&[(1.0, 0.5, Some(v))]), [0.0; 5]);
            for i in (2000..14_000).step_by(320) {
                for (sum, s) in like.iter_mut().zip(sounds(&pcm, i)) {
                    *sum += s;
                }
            }
            assert_eq!((0..5).max_by(|&a, &b| like[a].total_cmp(&like[b])), Some(at), "{v}: {like:?}");
        }
    }

    #[test]
    fn the_words_of_a_line_give_their_vowels() {
        for case in data()["words"].as_array().unwrap() {
            let of: String = vowels_in(case[0].as_str().unwrap()).iter().map(|v| ['a', 'e', 'i', 'o', 'u'][v.shape]).collect();
            assert_eq!(of, case[1].as_str().unwrap(), "{}", case[0]);
        }
        assert_eq!(vowels_in("constructor").len(), 3);
    }
}
