use regress::{Match, Regex};
use std::fmt;
use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

macro_rules! re {
    ($pattern:expr, $flags:expr) => {{
        static PATTERN: std::sync::LazyLock<Regex> = std::sync::LazyLock::new(|| Regex::with_flags(AsRef::<str>::as_ref(&$pattern), $flags).expect("a pattern of this file"));
        &*PATTERN
    }};
}

const SCAN_CAP: usize = 64 * 1024;
const PIECE_MIN: usize = 40;
const PIECE_MAX: usize = 200;

fn len16(s: &str) -> usize {
    s.chars().map(char::len_utf16).sum()
}
fn space(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || c == '\u{feff}'
}
fn trim_start(s: &str) -> &str {
    s.trim_start_matches(space)
}
fn trim(s: &str) -> &str {
    s.trim_matches(space)
}
fn test(pattern: &Regex, s: &str) -> bool {
    pattern.find(s).is_some()
}
fn group<'t>(m: &Match, text: &'t str, n: usize) -> &'t str {
    m.group(n).map_or("", |r| &text[r])
}

fn scrub(text: &str, secrets: &[&str]) -> String {
    const NAME: &str = "(?:code|token|key|secret|password|passwd|access_token|refresh_token|api_key|apikey|client_secret)";
    let mut text = text.to_owned();
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        text = text.replace(secret, "***");
    }
    text = re!(format!(r#"([?&]{NAME}=)[^&\s"'#]*"#), "i").replace_all(&text, "$1***");
    let pair = re!(r#"(?<![?&\w-])(["']?)((?:[\w-]{0,64}[_-])?(?:token|key|apikey|secret|password|passwd))\1(\s*[=:]\s*)("[^"]*"|'[^']*'|[^\s&"',;}#]+)"#, "i");
    text = pair.replace_all_with(&text, |m| {
        let (quote, name, sep, value) = (group(m, &text, 1), group(m, &text, 2), group(m, &text, 3), group(m, &text, 4));
        let around = if value.starts_with(['"', '\'']) { &value[..1] } else { "" };
        format!("{quote}{name}{quote}{sep}{around}***{around}")
    });
    text = re!(r#"\b(authorization|proxy-authorization|[\w-]{0,64}-(?:key|token|secret)) *: *(?:(?:Bearer|Basic|Token) +)?[^\s'"]+"#, "i").replace_all(&text, "$1: ***");
    text = re!(r"\bBearer +[\w.~+/=-]+", "i").replace_all(&text, "Bearer ***");
    re!(r"\b(?:sk[-_]|gh[pousr]_|xox[bpas]-)[\w-]{8,}", "").replace_all(&text, "***")
}

const WORD: &str = r"(?:pass(?:word|wd|phrase|code|key)|secret|token|credential|(?:api|access|private|secret)[ _-]?key|(?:verification|2fa|mfa|auth(?:entication)?|activation|pairing|login|security|recovery|backup|access|one[ _-]?time)[ _-]?code)s?(?![a-z0-9_]|-(?!>))";
const PIN: &str = r"(?<![a-z])(?:pins?|pwd|otp)(?![a-z0-9_]|-(?!>))";
const CLOSE: &str = r#"["'”’*_)\]\x60]*"#;
const FILE: &str = r"\.(?:ts|tsx|js|jsx|mjs|cjs|py|rs|go|java|json|md|css|html|sh|nix|toml|yml|yaml|lock|txt|sql)";

fn has_label(s: &str) -> bool {
    test(re!(format!(r"{WORD}|{PIN}{CLOSE} *(?:[:=]|(?:is|was)(?![a-z]))"), "iu"), s)
}
fn bare_label(s: &str) -> bool {
    test(re!(format!(r"^[^\p{{L}}\p{{N}}_-]*[\w-]*?(?:{WORD}|{PIN})[^\p{{L}}\p{{N}}]*$"), "iu"), s)
}
fn ends_in_colon(s: &str) -> bool {
    test(re!(r#":["'”’*_)\]\x60]*$"#, ""), s)
}
fn end_marks(s: &str) -> &str {
    re!(r"(?<![.!?])[.!?]*$", "").find(s).map_or("", |m| &s[m.range()])
}

const MODEL: &str = r"(?:gpt|claude|qwen|deepseek|gemini|glm|llama)(?:-?v?\d{1,2}(?:\.\d{1,2})?)?(?:-(?:[a-z]{1,8}|v?\d{1,2}(?:\.\d{1,2})?|\d{4}))*";

fn is_code(word: &str, from: usize) -> bool {
    len16(word) >= from
        && test(re!(r"\p{L}", "u"), word)
        && test(re!(r"\p{N}", "u"), word)
        && !test(re!(format!(r"^(?:v?\d+(?:\.\d+)+(?:-[a-z]+\.?\d*)?|\d+(?:[.,]\d+)*(?:st|nd|rd|th|ns|us|µs|ms|s|secs?|mins?|h|hrs?|d|days?|x|k|px|bytes?|[kmgt]i?b(?:it)?(?:ps|\/s)?|[kmg]?hz)|\S*{FILE}(?::\d+){{0,2}}|\d{{1,3}}d?-[a-z]{{2,12}}|{MODEL}|sha256|sha512|base64|python3|ipv4|ipv6|oauth2|x86_64|win32|es202\d)(?:['’]s)?$"), "i"), word)
}

fn mask(sentence: &str) -> String {
    let from = if has_label(sentence) || test(re!(r"\b(?:log|sign)(?:s|ged|ging|ed|ing)?[ -]?in\b", "i"), sentence) { 6 } else { 16 };
    const SPAN: &str = r#"(?:\x60[^\x60]*\x60|"[^"]*"|'[^']*'|“[^”]*”|‘[^’]*’)"#;
    let mut sentence = re!(format!("({WORD}{CLOSE} +){SPAN}"), "iu").replace_all(sentence, "$1a hidden value");
    let before_value = re!(
        format!(r#"(?=((?:{WORD}{CLOSE} +(?:is|was|to|as)|{PIN}{CLOSE} +(?:is|was)) +(?=["'“‘\x60]|\S*\p{{N}})|{WORD}.{{0,40}}?(?::(?!(?<=\p{{N}}:)\p{{N}})|[=→⇒]|->| [-–—]+ )|{PIN}{CLOSE} *[:=]))"#),
        "iu"
    );
    let count = re!(format!(r"^tokens?{CLOSE}(?: (?:usage|count|limit|budget))?(?: *[:=]| +is +)$"), "iu");
    let number = re!(r#"^ *\p{N}+(?:[.,]\p{N}+)*(?=[.,;:!?)\]}"'”’*_\x60]*(?:\s|$))"#, "u");
    let mut head = sentence.len();
    for m in before_value.find_iter(&sentence) {
        let Some(label) = m.group(1) else { continue };
        if !(test(count, &sentence[label.clone()]) && test(number, &sentence[label.end..])) {
            head = head.min(label.end);
        }
    }
    let rest = &sentence[head..];
    if test(re!(r"[^\s*_.\x60]", ""), rest) {
        sentence = format!("{} a hidden value{}", &sentence[..head], end_marks(rest));
    }
    sentence = re!(r"(?<![\p{L}\p{N}_*])\*{2,}|(?<!\*)\*{2,}(?![\p{L}\p{N}_*])|\x60+", "u").replace_all(&sentence, "");
    sentence = re!(r"[\p{L}\p{N}](?:\S*[\p{L}\p{N}])?", "u").replace_all_with(&sentence, |m| {
        let word = &sentence[m.range()];
        if is_code(word, from) { "a code".to_owned() } else { word.to_owned() }
    });
    re!(" {2,}", "").replace_all(&sentence, " ")
}

const GUARD: &str = ";\x01";
const DROPPED: char = '\x02';
const ITEM: &str = "\x03";
const HEAD: &str = "\x04";

fn guard(markdown: &str) -> String {
    re!(r"^(?=[ \t]*(?:[>|<\x60~*+-]|\d{1,3}[.)]))|(?<=[:=])(?=[*_~\x60]+(?!\S))", "m").replace_all(markdown, GUARD)
}

fn clean(markdown: &str) -> String {
    let delimiter = re!(r"^[ \t]*(?:\|[ \t]*)?:?-+:?[ \t]*\|[-:| \t]*$", "");
    let markers = re!(r"^[ \t]*(?:>[ \t]?)*(?:(?:#{1,6}|[-*+]|\d{1,3}[.)])[ \t]+)?(?:\[[ xX]\][ \t]+)?", "");
    let quote = re!(r"^[ \t]*(?:>[ \t]?)+", "");
    let lines: Vec<&str> = markdown.split('\n').collect();
    let mut kept: Vec<String> = vec![];
    let (mut fence, mut quoted, mut table) = (String::new(), false, false);
    for (i, &line) in lines.iter().enumerate() {
        let bare = markers.replace(line, "");
        if !fence.is_empty() {
            let end = if quoted { quote.replace(line, "") } else { line.to_owned() };
            let end = trim(&end);
            if end.starts_with(&fence) && end.chars().all(|c| fence.starts_with(c)) {
                fence.clear();
            }
            continue;
        }
        let open = re!(r"^[ \t]*(\x60{3,}(?=[^\x60]*$)|~{3,})", "").find(&bare).map(|m| group(&m, &bare, 1).to_owned());
        let inside = table;
        table = if table { line.contains('|') } else { test(re!(r"^[ \t]*\|", ""), line) || (line.contains('|') && test(delimiter, lines.get(i + 1).copied().unwrap_or(""))) };
        if open.is_some() || table {
            quoted = test(quote, line);
            kept.push(match &open {
                Some(_) => format!("\n{DROPPED}\n"),
                None if inside => String::new(),
                None => format!("\n{DROPPED}{DROPPED}\n"),
            });
            fence = open.unwrap_or_default();
            continue;
        }
        if test(re!(r"^[ \t]*\[[^\]]+\]:[ \t]", ""), line) || test(re!(r"^[ \t]*(?:-{3,}|_{3,}|\*{3,})[ \t]*$", ""), line) {
            kept.push(String::new());
        } else if test(re!(r"^[ \t]*(?:>[ \t]?)*(?:[-*+]|\d{1,3}[.)])[ \t]", ""), line) {
            kept.extend([ITEM.to_owned(), bare]);
        } else if test(re!(r"^[ \t]*(?:>[ \t]?)*#{1,6}[ \t]", ""), line) {
            kept.extend([HEAD.to_owned(), bare]);
            if i < lines.len() - 1 {
                kept.push(HEAD.to_owned());
            }
        } else {
            kept.push(bare);
        }
    }
    let mut text = re!(r"<!--(?:(?!<!--)[\s\S])*?-->", "").replace_all(&kept.join("\n"), "");
    text = re!(r"(\*{1,2})\*\*\*\1", "").replace_all(&text, "$1a hidden value$1");
    let mut code: Vec<String> = vec![];
    let mut held = String::with_capacity(text.len());
    let mut last = 0;
    for m in re!(r"(?<!\x60)(\x60+)([^\x60\n]+)\1", "").find_iter(&text) {
        held += &text[last..m.start()];
        held += &format!("\0{}\0", code.len());
        code.push(group(&m, &text, 2).to_owned());
        last = m.end();
    }
    held += &text[last..];
    text = re!(r"<!--[\s\S]*$", "").replace(&held, "");
    text = re!(r"!?\[([^\[\]\n]*)\](?:\((?:[^()\n]|\([^()\n]*\))*\)|\[[^\[\]\n]*\])", "").replace_all(&text, "$1");
    text = re!(r"<br[ \t]*\/?>", "i").replace_all(&text, " ");
    text = re!(r"<\/?[a-z][^<>\n]*>", "i").replace_all(&text, "");
    text = re!(r"(?<!\S)\*\*\*(?=[^\s*])([^*\n]*[^\s*])\*\*\*(?!\*)", "").replace_all(&text, "$1");
    text = text.replace("***", "a hidden value");
    text = re!(r"(?<![\w*])\*(?=[^\s*])([^*\n]*[^\s*])\*(?![\w*])", "").replace_all(&text, "$1");
    text = re!(r"(?<!\*)\*\*(?!(?<=\w\*\*)\w)(?=[^\s*])([^*\n]*[^\s*])(?!(?<=\w)\*\*\w)\*\*(?!\*)", "").replace_all(&text, "$1");
    text = re!(r"(?<!\w)(__?)(?=[^\s_])([^_\n]*[^\s_])\1(?!\w)", "").replace_all(&text, "$2");
    text = re!(r"~~([^~\n]+)~~", "").replace_all(&text, "$1");
    text = re!(r"\x00(\d+)\x00", "").replace_all_with(&text, |m| {
        let inner = group(m, &text, 1).parse::<usize>().ok().and_then(|i| code.get(i));
        format!("`{}`", inner.map_or("", String::as_str))
    });
    text = text.replace("***", "a hidden value");
    text = re!(r#"(?<![ \t])[ \t]*(?:\b(?:https?|wss?|ftp|file):\/\/|\bwww\.)[^\s<>\x60]*[^\s<>.,;:!?'")\]\x60]"#, "i").replace_all(&text, "");
    text = re!(r"[^\s<>\x60]+", "").replace_all_with(&text, |m| {
        let run = &text[m.range()];
        match (run.find("://"), run.rfind('@')) {
            (Some(from), Some(at)) if at > from => format!("{}{}", &run[..from + 3], &run[at + 1..]),
            _ => run.to_owned(),
        }
    });
    let path = re!(r#"(?<![^\s"'\x60()<>,;:])(?:[^\s\/"'\x60()<>,;:]*\/){2,}[^\s\/"'\x60()<>,;:]*"#, "");
    path.replace_all_with(&text, |m| {
        let run = &text[m.range()];
        let bare = re!(r"(?<![.!?])[.!?]+$", "").replace(run, "");
        if !test(re!(format!(r"^(?:\.\.?|~)?\/|{FILE}(?::\d+){{0,2}}$"), "i"), &bare) && is_code(&bare, 6) {
            return run.to_owned();
        }
        let run = re!(r"(?<!\/)\/+(?=[.!?]*$)", "").replace(run, "");
        run.rsplit('/').next().unwrap_or_default().to_owned()
    })
}

fn hide_lists(text: &str) -> String {
    let introduces = re!(format!(r"(?:{WORD}(?<=s)[^.!?]{{0,40}}|{PIN}(?<=s){CLOSE} *):{CLOSE}$"), "iu");
    let (mut last, mut item, mut hiding) = ("", false, false);
    let lines: Vec<&str> = text.split('\n').collect();
    let mut kept: Vec<&str> = vec![];
    for (i, &line) in lines.iter().enumerate() {
        let before = if i == 0 { "" } else { trim(lines[i - 1]) };
        if line == ITEM {
            if !hiding && !item && (test(introduces, last) || bare_label(last)) {
                hiding = true;
                kept.extend(["", "a hidden value"]);
            } else if !hiding {
                kept.push(line);
            }
            continue;
        }
        let ends = hiding && (line == HEAD || line.starts_with(DROPPED) || (!trim(line).is_empty() && before.is_empty() && !ends_in_colon(last)));
        if ends {
            hiding = false;
        }
        if !trim(line).is_empty() && line != HEAD {
            item = before == ITEM || (item && !before.is_empty() && before != HEAD);
            last = trim(line);
        }
        if ends {
            kept.push("");
        }
        if !hiding {
            kept.push(line);
        }
    }
    kept.join("\n")
}

fn sentences(text: &str) -> Vec<&str> {
    let mut parts = vec![];
    let mut last = 0;
    for m in re!(r" (?<=[.!?][\x60*]* )(?<!\b(?:e\.g|i\.e|vs|cf|approx|mrs?|dr)\. )", "i").find_iter(text) {
        parts.push(&text[last..m.start()]);
        last = m.end();
    }
    parts.push(&text[last..]);
    parts
}

fn blocks(text: &str) -> Vec<&str> {
    let mut parts = vec![];
    let mut last = 0;
    for m in re!(r"\n[ \t]*\n", "").find_iter(text) {
        parts.push(&text[last..m.start()]);
        last = m.end();
    }
    parts.push(&text[last..]);
    parts
}

fn ended(text: &str) -> String {
    if trim(text).is_empty() || test(re!(r#"[.!?…,;:]["'”’*_)\]\x60]*\s*$"#, ""), text) { text.to_owned() } else { format!("{}.", text.trim_end_matches(space)) }
}

fn items_ended(block: &str, mut labelled: bool) -> String {
    let joined = re!(r"\s+", "").replace_all(block, " ");
    let items: Vec<&str> = joined.split(['\x03', '\x04']).collect();
    let mut out = vec![];
    for (i, &item) in items.iter().enumerate() {
        let last = i == items.len() - 1;
        labelled = labelled || (!last && has_label(item));
        out.push(if last || labelled { item.to_owned() } else { ended(item) });
    }
    trim_start(&re!(" {2,}", "").replace_all(&out.join(" "), " ")).to_owned()
}

fn read(markdown: &str, secrets: &[&str]) -> Vec<String> {
    let text = hide_lists(&clean(&scrub(&guard(markdown), secrets).replace(GUARD, "")));
    let blocks = blocks(&text);
    let mut labelled = false;
    let mut all = vec![];
    for (i, block) in blocks.iter().enumerate() {
        let line = items_ended(block, labelled);
        let flat = trim(&line);
        let mut said: Vec<String> = sentences(&line).into_iter().map(trim).filter(|p| test(re!(r"[\p{L}\p{N}]", "u"), p)).map(mask).collect();
        if flat.starts_with(DROPPED) {
            labelled = false;
            all.push(if flat.len() == 1 { "A code block." } else { "A table." }.to_owned());
            continue;
        }
        let Some(first) = said.first_mut() else { continue };
        if labelled {
            *first = format!("a hidden value{}", end_marks(first));
        }
        labelled = (ends_in_colon(flat) && has_label(flat)) || bare_label(flat);
        if i < blocks.len() - 1 {
            let last = said.pop().unwrap_or_default();
            said.push(ended(&last));
        }
        all.append(&mut said);
    }
    all
}

pub fn speakable(markdown: &str) -> String {
    let text = re!(r"[\x60\x02-\x04]+", "").replace_all(&clean(markdown), "");
    trim(&re!(r"\s+", "").replace_all(&text, " ")).to_owned()
}

pub fn pieces(line: &str) -> Vec<String> {
    let mut parts: Vec<&str> = vec![];
    for mut sentence in sentences(line) {
        while len16(sentence) > PIECE_MAX {
            let room = PIECE_MAX.min(len16(sentence) - PIECE_MIN);
            let mut units = 0;
            let end = sentence.char_indices().find(|(_, c)| {
                units += c.len_utf16();
                units > room
            });
            let head = &sentence[..end.map_or(sentence.len(), |(at, _)| at)];
            let comma = [", ", "; ", ": "].iter().filter_map(|mark| head.rfind(mark)).max().map(|at| at + 1);
            let at = comma.filter(|at| len16(&head[..*at]) >= PIECE_MIN).or_else(|| head.rfind(' ').filter(|at| *at > 0)).unwrap_or(head.len());
            parts.push(&sentence[..at]);
            sentence = trim_start(&sentence[at..]);
        }
        parts.push(sentence);
    }
    let mut joined: Vec<String> = vec![];
    for part in parts {
        match joined.last_mut() {
            Some(last) if len16(last).min(len16(part)) < PIECE_MIN && len16(last) + len16(part) < PIECE_MAX => {
                last.push(' ');
                last.push_str(part);
            }
            _ => joined.push(part.to_owned()),
        }
    }
    joined
}

#[derive(Debug)]
pub struct TooLong;

impl fmt::Display for TooLong {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("This answer is too long to be read aloud.")
    }
}

impl std::error::Error for TooLong {}

pub fn aloud(markdown: &str, secrets: &[&str]) -> Result<Vec<String>, TooLong> {
    if len16(markdown) > SCAN_CAP || len16(&guard(markdown)) > SCAN_CAP {
        return Err(TooLong);
    }
    let text = read(markdown, secrets).join(" ");
    Ok(if text.is_empty() { vec![] } else { pieces(&text) })
}

pub struct Her<'a> {
    pub name: &'a str,
    pub default: &'a str,
}

const STOP: &str = r"\b(?:stop|cancel|never ?mind|forget (?:it|that))\b";
const ANSWER: &str = r"\b(?:yes(?: sir)?|yeah|yep|yup|ok|okay|sure|alright|all right|no|nope|not now|i approve|approved?|both|allow(?: it)?|deny|go ahead|do it|proceed)\b";
const FILLER: [&str; 13] = ["", "no", "ok", "okay", "please", "now", "it", "that", "claude", "hey", "just", "um", "uh"];

fn plain(text: &str) -> String {
    text.nfd().filter(|c| !is_combining_mark(*c)).collect::<String>().to_lowercase().replace('’', "'")
}

fn written(name: &str) -> Option<String> {
    let name = plain(name);
    let letters: Vec<&str> = re!(r"[\p{L}\p{N}]", "u").find_iter(&name).map(|m| &name[m.range()]).collect();
    (!letters.is_empty()).then(|| format!(r"(?<![\p{{L}}\p{{N}}']){}(?![\p{{L}}\p{{N}}'])", letters.join(r"[^\p{L}\p{N}]{0,2}")))
}

fn made(pattern: &str) -> Regex {
    Regex::with_flags(pattern, "u").expect("only letters and digits of a name go into a pattern")
}

fn only(sought: &str, heard: &str, her: &Her) -> bool {
    if len16(trim(heard)) > 60 {
        return false;
    }
    let words_sought = made(sought);
    let rest = |said: &str| {
        let words = re!(r"[^\p{L}\p{N}']+", "u").replace_all(said, " ");
        let left = words_sought.replace_all(&words, "");
        left != words && left.split(' ').all(|w| FILLER.contains(&w))
    };
    let own: Vec<String> = ["Netrunner", her.default].into_iter().filter_map(written).collect();
    let known = made(&own.join("|")).replace_all(&plain(heard), " ");
    if rest(&known) {
        return true;
    }
    let Some(typed) = written(her.name) else { return false };
    let before = format!(r"(?:{sought})(?:[^\p{{L}}\p{{N}}]+(?:it|now|please))?[^\p{{L}}\p{{N}}]+");
    let after = if test(re!(r"\b(?:never|not|cannot|dont|cant|wont|nothing|nobody|without)\b|n't\b", ""), &plain(her.name)) {
        String::new()
    } else {
        format!(r"|{typed}(?=[^\p{{L}}\p{{N}}]+(?:please[^\p{{L}}\p{{N}}]+)?(?:{sought}))")
    };
    rest(&made(&format!(r"(?<={before}|\bhey ){typed}|(?<=^\s*|[,.!?;:]\s*){typed}(?=\s*(?:[,.!?;:]|$)){after}")).replace_all(&known, " "))
}

pub fn is_stop(heard: &str, her: &Her) -> bool {
    only(STOP, heard, her)
}

pub fn is_answer(heard: &str, her: &Her) -> bool {
    only(ANSWER, heard, her)
}
