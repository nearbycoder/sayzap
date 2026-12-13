//! Rule-based tidying. Runs on every dictation (it's instant), with or without the language
//! model, and is the fallback whenever the model's output doesn't pass the sanity checks.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

use crate::settings::Replacement;
use crate::styles::Style;

#[derive(Clone, Debug)]
pub struct TidyOptions<'a> {
    pub remove_fillers: bool,
    pub spoken_commands: bool,
    pub replacements: &'a [Replacement],
    /// ISO code of the dictation's language, when known.
    pub language: Option<&'a str>,
    pub style: Style,
}

impl Default for TidyOptions<'_> {
    fn default() -> Self {
        Self { remove_fillers: true, spoken_commands: true, replacements: &[], language: None, style: Style::Clean }
    }
}

/// English hesitation sounds. "Like" and "you know" are only treated as fillers when they're set
/// off by commas; anywhere else they're left to the language model (they're often real words).
// Case-sensitive on purpose: "Erm" is a filler, "ERM" is an acronym.
const FILLERS: &str = r"(?:[Uu]h+m*|[Uu]m+|[Ee]r+m+|[Ee]r+|[Aa]h+|[Ee]h+|[Hh]m+|[Mm]h*m+|[Uu]hm+)";

static RE_PARA: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[,;:]?\s*\bnew paragraph\b[,.;:]?\s*").expect("valid regex"));
static RE_LINE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"(?i)[,;:]?\s*\bnew line\b[,.;:]?\s*").expect("valid regex"));
static RE_START: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"(?m)^\s*(?:\b{FILLERS}\b[,.…]*\s*)+")).expect("valid regex"));
// "Okay, so, groceries…" — a throat-clearing opener at the very start.
static RE_OPENER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^(?i:okay|ok|alright|all right),?\s+(?i:so)\b,?\s+").expect("valid regex"));
// "…yesterday. Um, uh, could we" → "…yesterday. Could we"
static RE_SENTENCE: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r#"([.?!…]["”’']?\s+)(?:{FILLERS}\b[,.…]*\s+)+(\p{{Ll}})"#)).expect("valid regex"));
static RE_END: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r",?\s*\b{FILLERS}\b\s*([.?!])")).expect("valid regex"));
// Trailing filler after a comma at end-of-utterance: "hello, um" → "hello" (avoids dangling comma).
static RE_END_COMMA: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r",\s*\b{FILLERS}\b[,.…]*\s*$")).expect("valid regex"));
// A run of fillers, each set off by commas: ", um, " / ", like, you know, ".
static RE_WRAPPED: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r",\s*(?:(?:\b{FILLERS}\b|\blike\b|\byou know\b)[.…]*\s*,\s*)+")).expect("valid regex"));
// Bare hesitations: " uh " → " ", "so uh, we" → "so we"
static RE_MID: LazyLock<Regex> = LazyLock::new(|| Regex::new(&format!(r"\s*\b{FILLERS}\b[,.…]*(\s|$)")).expect("valid regex"));
// A removed filler can leave ", ," or ",." behind.
static RE_DOUBLE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r",\s*([,.?!])").expect("valid regex"));
// Matches words, times (`4pm`, `3:30`), decimals (`3.5`), and percentages (`50%`) without swallowing
// sentence-ending periods (e.g. `Monday. No wait, Tuesday.`).
static RE_CORRECTION: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"\b((?:[\p{L}\p{N}][\p{L}\p{N}:']*(?:\.\d+)?\b|\d+(?:\.\d+)?%))([,.;]?)\s+((?i:no,?\s+wait|wait,?\s+no|sorry|i\s+mean|or\s+rather|actually|no))([,.;]?)\s+((?:[\p{L}\p{N}][\p{L}\p{N}:']*(?:\.\d+)?\b|\d+(?:\.\d+)?%))",
    )
    .expect("valid regex")
});

pub fn tidy(input: &str, opts: &TidyOptions) -> String {
    let mut t = normalize_spaces(input);
    let english = opts.language.is_none_or(|l| l.starts_with("en"));

    if opts.spoken_commands && english {
        t = spoken_commands(t);
    }
    // Hesitation sounds are language-specific ("um" means "at" in German, "eh" is a word in
    // Spanish and Italian), so the rules only run on English; the language model handles the rest.
    if opts.remove_fillers && english {
        t = remove_fillers(t);
        t = collapse_stutters(t);
        t = apply_corrections(t);
    }
    for r in opts.replacements {
        t = apply_replacement(t, r);
    }
    t = fix_punctuation_spacing(t);
    let out = capitalize_start(t);
    let final_slice = if opts.style == Style::Chat { chat_tail(out.trim()) } else { out.trim() };
    match out {
        Cow::Owned(s) if final_slice.len() == s.len() => s,
        _ => final_slice.to_owned(),
    }
}

/// Strips `\r`, collapses runs of horizontal spaces/tabs/NBSP to a single ASCII space, and trims
/// each line in a single pass with zero allocations when the input is already clean.
fn normalize_spaces(t: &str) -> Cow<'_, str> {
    let mut prev_space = false;
    let mut at_line_start = true;
    let mut needs_work = false;
    for c in t.chars() {
        if c == '\n' {
            if prev_space {
                needs_work = true;
                break;
            }
            at_line_start = true;
            prev_space = false;
        } else if c == '\r' || c == '\t' || c == '\u{00A0}' {
            needs_work = true;
            break;
        } else if c == ' ' {
            if at_line_start || prev_space {
                needs_work = true;
                break;
            }
            prev_space = true;
        } else {
            at_line_start = false;
            prev_space = false;
        }
    }
    if prev_space {
        needs_work = true;
    }
    if !needs_work {
        return Cow::Borrowed(t);
    }

    let mut out = String::with_capacity(t.len());
    for (line_idx, raw_line) in t.split('\n').enumerate() {
        if line_idx > 0 {
            out.push('\n');
        }
        let line = raw_line.trim_matches(|c: char| matches!(c, ' ' | '\t' | '\r' | '\u{00A0}'));
        let mut prev_sp = false;
        for c in line.chars() {
            if c == '\r' {
                continue;
            }
            if matches!(c, ' ' | '\t' | '\u{00A0}') {
                if !prev_sp {
                    out.push(' ');
                    prev_sp = true;
                }
            } else {
                out.push(c);
                prev_sp = false;
            }
        }
    }
    Cow::Owned(out)
}

fn replace_cow<'a>(input: Cow<'a, str>, re: &Regex, rep: &str) -> Cow<'a, str> {
    match re.replace_all(&input, rep) {
        Cow::Borrowed(_) => input,
        Cow::Owned(s) => Cow::Owned(s),
    }
}

fn spoken_commands(t: Cow<'_, str>) -> Cow<'_, str> {
    // Both commands contain "new "; skip both regex engines on the 99% of inputs without it.
    if !crate::contains_ignore_case(&t, "new ") {
        return t;
    }
    // "…ready. New paragraph. Next…" → "…ready.\n\nNext…"
    let t = replace_cow(t, &RE_PARA, "\n\n");
    replace_cow(t, &RE_LINE, "\n")
}

/// Sentence-ish openers whose comma stays when a filler follows ("Well, um, I think" → "Well, I think").
const DISCOURSE: &[&str] = &["well", "so", "okay", "ok", "yes", "yeah", "no", "oh", "now", "anyway", "actually", "right", "alright", "hey", "hi", "hello", "dear", "thanks", "first", "also"];
/// Words a comma never follows, so commas around a filler after them were only ever the filler's
/// ("could we, like, move" → "could we move", "and, um, limes" → "and limes").
const BINDING: &[&str] = &[
    "and", "or", "but", "nor", "so", "because", "then", "if", "that", "the", "a", "an", "to", "of", "with", "for", "in", "on", "at",
    "from", "by", "into", "is", "was", "are", "were", "be", "been", "i", "we", "you", "they", "he", "she", "it", "my", "our", "your",
    "their", "this", "these", "those", "can", "could", "should", "would", "will", "might", "must", "do", "did", "have", "has", "had",
    "just", "really", "very", "maybe", "think",
];

fn in_ascii_list(word: &str, list: &[&str]) -> bool {
    let trimmed = word.trim_matches(|ch: char| !ch.is_alphanumeric());
    trimmed.is_ascii() && list.iter().any(|&cand| trimmed.eq_ignore_ascii_case(cand))
}

fn remove_fillers(t: Cow<'_, str>) -> Cow<'_, str> {
    let t = replace_cow(t, &RE_START, "");
    let t = match RE_OPENER.replace(&t, "") {
        Cow::Borrowed(_) => t,
        Cow::Owned(s) => Cow::Owned(s),
    };
    let t = match RE_SENTENCE.replace_all(&t, |c: &regex::Captures| format!("{}{}", &c[1], c[2].to_uppercase())) {
        Cow::Borrowed(_) => t,
        Cow::Owned(s) => Cow::Owned(s),
    };
    let t = replace_cow(t, &RE_END, "$1");
    let t = if t.contains(',') {
        let t = replace_cow(t, &RE_END_COMMA, "");
        match RE_WRAPPED.replace_all(&t, |c: &regex::Captures| {
            let m = c.get(0).unwrap();
            if keeps_comma(&t, m.start(), m.end()) { ", " } else { " " }
        }) {
            Cow::Borrowed(_) => t,
            Cow::Owned(s) => Cow::Owned(s),
        }
    } else {
        t
    };
    let t = replace_cow(t, &RE_MID, "$1");
    if t.contains(',') {
        replace_cow(t, &RE_DOUBLE, "$1")
    } else {
        t
    }
}

/// Whether the commas around a removed filler should leave one comma behind.
fn keeps_comma(t: &str, start: usize, end: usize) -> bool {
    let sentence_start = t[..start].rfind(['.', '?', '!', '\n']).map_or(0, |i| i + 1);
    let sentence_end = t[end..].find(['.', '?', '!', '\n']).map_or(t.len(), |i| end + i);
    let mut words = t[sentence_start..start].split_whitespace();
    let first = words.next();
    let mut last = first;
    let mut count = usize::from(first.is_some());
    for w in words {
        last = Some(w);
        count += 1;
    }
    // "Well, um," / "Hi Priya, um," — the comma belongs to the opener.
    if count <= 3 && first.is_some_and(|w| in_ascii_list(w, DISCOURSE)) {
        return true;
    }
    if last.is_some_and(|w| in_ascii_list(w, BINDING)) {
        return false;
    }
    // In a list ("oat milk, coffee, uh, limes") the comma separates items; elsewhere the commas
    // were only there because of the filler. Count non-filler commas without allocating.
    let sentence = &t[sentence_start..sentence_end];
    let total_commas = sentence.bytes().filter(|&b| b == b',').count();
    let filler_commas: usize = RE_WRAPPED.find_iter(sentence).map(|m| m.as_str().bytes().filter(|&b| b == b',').count()).sum();
    total_commas.saturating_sub(filler_commas) >= 2
}

/// Applies spoken self-corrections between two words of the same kind: "Tuesday, no wait,
/// Wednesday" → "Wednesday", "at 3, sorry, 4" → "at 4", "tell Maya, I mean, Priya" → "tell Priya".
/// Anything less clear-cut is left for the language model.
fn apply_corrections(mut t: Cow<'_, str>) -> Cow<'_, str> {
    for _ in 0..3 {
        let mut out: Option<String> = None;
        let mut copied = 0usize;
        for c in RE_CORRECTION.captures_iter(&t) {
            let (a, marker, b) = (&c[1], &c[3], &c[5]);
            let whole = c.get(0).unwrap();
            let a_start = c.get(1).unwrap().start();
            let before = t[..a_start].trim_end();
            let sentence_start = before.is_empty() || before.ends_with(['.', '?', '!', '\n']);
            // A bare "no" only counts when it's set off by commas: "Tuesday, no, Wednesday".
            let bare_no = marker.eq_ignore_ascii_case("no") && (c[2].is_empty() || c[4].is_empty());
            if let (Some(x), Some(y)) = (kind(a, sentence_start), kind(b, false))
                && x == y
                && !bare_no
            {
                let buf = out.get_or_insert_with(|| String::with_capacity(t.len()));
                buf.push_str(&t[copied..whole.start()]);
                if a.chars().next().is_some_and(char::is_uppercase) {
                    let mut ch = b.chars();
                    if let Some(first) = ch.next() {
                        buf.extend(first.to_uppercase());
                        buf.push_str(ch.as_str());
                    }
                } else {
                    buf.push_str(b);
                }
                copied = whole.end();
            }
        }
        match out {
            Some(mut buf) => {
                buf.push_str(&t[copied..]);
                t = Cow::Owned(buf);
            }
            None => break,
        }
    }
    t
}

/// What kind of word a correction swaps: day, month, number/time, or a name.
fn kind(w: &str, sentence_start: bool) -> Option<u8> {
    const DAYS: &[&str] = &["monday", "tuesday", "wednesday", "thursday", "friday", "saturday", "sunday", "today", "tomorrow", "yesterday", "tonight"];
    const MONTHS: &[&str] = &["january", "february", "march", "april", "may", "june", "july", "august", "september", "october", "november", "december"];
    const NUMBERS: &[&str] = &[
        "zero", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten", "eleven", "twelve", "thirteen", "fourteen",
        "fifteen", "sixteen", "seventeen", "eighteen", "nineteen", "twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty",
        "ninety", "hundred", "thousand", "million", "noon", "midnight", "half",
    ];
    if w.is_ascii() {
        if DAYS.iter().any(|&d| w.eq_ignore_ascii_case(d)) {
            return Some(1);
        }
        // "May" and "March" are also words; only capitalized ones count as months.
        if w.as_bytes().first().is_some_and(u8::is_ascii_uppercase) && MONTHS.iter().any(|&m| w.eq_ignore_ascii_case(m)) {
            return Some(2);
        }
        if NUMBERS.iter().any(|&n| w.eq_ignore_ascii_case(n)) {
            return Some(3);
        }
        let mut digits = w.trim_end_matches('%');
        if digits.len() >= 2 && (digits[digits.len() - 2..].eq_ignore_ascii_case("am") || digits[digits.len() - 2..].eq_ignore_ascii_case("pm")) {
            digits = &digits[..digits.len() - 2];
        }
        if digits.as_bytes().first().is_some_and(u8::is_ascii_digit)
            && digits.bytes().all(|b| b.is_ascii_digit() || b == b':' || b == b'.')
        {
            return Some(3);
        }
    }
    // A name: capitalized, not shouting, not the sentence's first word, not "I".
    if sentence_start {
        return None;
    }
    let mut chars = w.chars();
    let first_upper = chars.next().is_some_and(char::is_uppercase);
    if !first_upper {
        return None;
    }
    let mut saw_second = false;
    for c in chars {
        saw_second = true;
        if c.is_uppercase() {
            return None;
        }
    }
    saw_second.then_some(4)
}

fn collapse_stutters(t: Cow<'_, str>) -> Cow<'_, str> {
    // "I I think", "the the" — only short function words, where a repeat is never intended
    // ("that that" and "so so" can be grammatical, so they're left alone).
    const WORDS: &[&str] = &["i", "the", "a", "an", "to", "we", "you", "it", "and", "of", "in", "is", "my", "this"];
    fn norm(w: &str) -> &str {
        w.trim_end_matches([',', '-'])
    }

    // Fast path: check whether any adjacent stutter exists before allocating.
    let has_stutter = t.split('\n').any(|line| {
        let mut prev: Option<&str> = None;
        for w in line.split(' ') {
            if let Some(p) = prev {
                let pn = norm(p);
                if !pn.is_empty()
                    && pn.is_ascii()
                    && !p.ends_with(['.', '!', '?'])
                    && pn.eq_ignore_ascii_case(norm(w))
                    && WORDS.iter().any(|&cand| pn.eq_ignore_ascii_case(cand))
                {
                    return true;
                }
            }
            prev = Some(w);
        }
        false
    });
    if !has_stutter {
        return t;
    }

    let mut out = String::with_capacity(t.len());
    for (line_idx, line) in t.split('\n').enumerate() {
        if line_idx > 0 {
            out.push('\n');
        }
        let mut kept: Vec<Cow<'_, str>> = Vec::new();
        for w in line.split(' ') {
            let repeat = kept.last().is_some_and(|prev| {
                let p = norm(prev);
                !p.is_empty()
                    && p.is_ascii()
                    && !prev.ends_with(['.', '!', '?'])
                    && p.eq_ignore_ascii_case(norm(w))
                    && WORDS.iter().any(|&cand| p.eq_ignore_ascii_case(cand))
            });
            if repeat {
                let prev = kept.pop().unwrap_or_default();
                // Keep sentence-start capitalization on the surviving copy.
                if prev.chars().next().is_some_and(char::is_uppercase) {
                    let mut c = w.chars();
                    let first: String = c.next().map(|f| f.to_uppercase().collect()).unwrap_or_default();
                    kept.push(Cow::Owned(first + c.as_str()));
                    continue;
                }
            }
            kept.push(Cow::Borrowed(w));
        }
        for (i, w) in kept.iter().enumerate() {
            if i > 0 {
                out.push(' ');
            }
            out.push_str(w);
        }
    }
    Cow::Owned(out)
}

fn is_word_char(c: char) -> bool {
    c.is_alphanumeric() || c == '_'
}

fn apply_replacement<'a>(t: Cow<'a, str>, r: &Replacement) -> Cow<'a, str> {
    let from = r.from.trim();
    if from.is_empty() {
        return t;
    }
    let need_lead = from.chars().next().is_some_and(char::is_alphanumeric);
    let need_tail = from.chars().last().is_some_and(char::is_alphanumeric);

    // Zero-regex fast path for case-sensitive or ASCII-needle replacements (UTF-8 guarantees ASCII
    // bytes never occur inside multi-byte sequences, so arbitrary Unicode haystacks are safe).
    if r.case_sensitive || from.is_ascii() {
        let hay = t.as_bytes();
        let needle = from.as_bytes();
        if needle.len() > hay.len() {
            return t;
        }
        let mut out: Option<String> = None;
        let mut copied = 0usize;
        let mut i = 0usize;
        while i + needle.len() <= hay.len() {
            let matched = if r.case_sensitive {
                &hay[i..i + needle.len()] == needle
            } else {
                hay[i..i + needle.len()].eq_ignore_ascii_case(needle)
            };
            if matched {
                let lead_ok = !need_lead || t[..i].chars().next_back().is_none_or(|c| !is_word_char(c));
                let end = i + needle.len();
                let tail_ok = !need_tail || t[end..].chars().next().is_none_or(|c| !is_word_char(c));
                if lead_ok && tail_ok {
                    let buf = out.get_or_insert_with(|| String::with_capacity(t.len()));
                    buf.push_str(&t[copied..i]);
                    buf.push_str(&r.to);
                    i = end;
                    copied = end;
                    continue;
                }
            }
            // Advance by one UTF-8 character so slicing `t[..i]` always lands on a char boundary.
            i += t[i..].chars().next().map_or(1, char::len_utf8);
        }
        return match out {
            Some(mut buf) => {
                buf.push_str(&t[copied..]);
                Cow::Owned(buf)
            }
            None => t,
        };
    }

    // Unicode case-insensitive fallback.
    let escaped = regex::escape(from);
    let lead = if need_lead { r"\b" } else { "" };
    let tail = if need_tail { r"\b" } else { "" };
    let pattern = format!("(?i){lead}{escaped}{tail}");
    match Regex::new(&pattern) {
        Ok(re) => match re.replace_all(&t, regex::NoExpand(r.to.as_str())) {
            Cow::Borrowed(_) => t,
            Cow::Owned(s) => Cow::Owned(s),
        },
        Err(_) => t,
    }
}

/// Fused single-pass punctuation spacing fix (zero regexes, zero allocations when clean):
/// - strips spaces/tabs before `[,.;:!?]`
/// - inserts a space after `,` or `;` when followed by any Unicode letter (keeps `1,000` intact)
/// - collapses runs of spaces/tabs to a single space
/// - strips leading `,` `;` `:` at line starts
fn fix_punctuation_spacing(t: Cow<'_, str>) -> Cow<'_, str> {
    fn needs_fix(s: &str) -> bool {
        let mut at_line_start = true;
        let mut prev: Option<char> = None;
        for c in s.chars() {
            if c == '\n' {
                at_line_start = true;
                prev = Some(c);
                continue;
            }
            if at_line_start {
                if matches!(c, ',' | ';' | ':') {
                    return true;
                }
                if !matches!(c, ' ' | '\t') {
                    at_line_start = false;
                }
            }
            if matches!(c, ',' | '.' | ';' | ':' | '!' | '?') && matches!(prev, Some(' ' | '\t')) {
                return true;
            }
            if c.is_alphabetic() && matches!(prev, Some(',' | ';')) {
                return true;
            }
            if matches!(c, ' ' | '\t') && matches!(prev, Some(' ' | '\t')) {
                return true;
            }
            prev = Some(c);
        }
        false
    }

    if !needs_fix(&t) {
        return t;
    }

    let mut out = String::with_capacity(t.len() + 8);
    for (line_idx, raw_line) in t.split('\n').enumerate() {
        if line_idx > 0 {
            out.push('\n');
        }
        let mut line = raw_line;
        // Strip leading `[ \t]*[,;:][ \t]*` (including repeated leading separators left by filler removal).
        loop {
            let trimmed = line.trim_start_matches([' ', '\t']);
            if let Some(rest) = trimmed.strip_prefix([',', ';', ':']) {
                line = rest.trim_start_matches([' ', '\t']);
            } else {
                break;
            }
        }
        let mut prev_space = false;
        let mut prev_comma_semi = false;
        for c in line.chars() {
            if matches!(c, ' ' | '\t') {
                prev_space = true;
                prev_comma_semi = false;
            } else if matches!(c, ',' | '.' | ';' | ':' | '!' | '?') {
                prev_space = false;
                out.push(c);
                prev_comma_semi = matches!(c, ',' | ';');
            } else {
                if prev_space || (prev_comma_semi && c.is_alphabetic()) {
                    out.push(' ');
                }
                prev_space = false;
                prev_comma_semi = false;
                out.push(c);
            }
        }
        if prev_space {
            out.push(' ');
        }
    }
    Cow::Owned(out)
}

fn capitalize_start(t: Cow<'_, str>) -> Cow<'_, str> {
    let needs_cap = {
        let trimmed = t.trim();
        let mut cap_next = true;
        let mut prev_newline = true;
        let mut found = false;
        for c in trimmed.chars() {
            if cap_next && c.is_alphabetic() {
                if c.is_lowercase() {
                    found = true;
                    break;
                }
                cap_next = false;
                prev_newline = false;
                continue;
            }
            if c == '\n' {
                cap_next = true;
                prev_newline = true;
            } else if !c.is_whitespace() && !prev_newline {
                cap_next = false;
            }
            if !c.is_whitespace() {
                prev_newline = false;
            }
        }
        found
    };
    if !needs_cap {
        return match t {
            Cow::Borrowed(s) => Cow::Borrowed(s.trim()),
            Cow::Owned(s) => {
                let trimmed = s.trim();
                if trimmed.len() == s.len() { Cow::Owned(s) } else { Cow::Owned(trimmed.to_owned()) }
            }
        };
    }

    let trimmed = t.trim();

    let mut out = String::with_capacity(trimmed.len());
    let mut cap_next = true;
    let mut prev_newline = true;
    for c in trimmed.chars() {
        if cap_next && c.is_alphabetic() {
            out.extend(c.to_uppercase());
            cap_next = false;
            prev_newline = false;
            continue;
        }
        if c == '\n' {
            cap_next = true;
            prev_newline = true;
        } else if !c.is_whitespace() && !prev_newline {
            cap_next = false;
        }
        if !c.is_whitespace() {
            prev_newline = false;
        }
        out.push(c);
    }
    Cow::Owned(out)
}

/// Chat messages read more naturally without a full stop after a single sentence.
fn chat_tail(t: &str) -> &str {
    let trimmed = t.trim_end();
    let sentences = trimmed.matches(['.', '!', '?']).count();
    if sentences == 1 && trimmed.ends_with('.') && !trimmed.ends_with("..") {
        return &trimmed[..trimmed.len() - 1];
    }
    trimmed
}

/// Joins inserted text to what's already in the field: a trailing space so the next dictation
/// (or typing) doesn't run into this one.
pub fn with_trailing_space(text: &str, enabled: bool) -> String {
    if enabled && !text.is_empty() && !text.ends_with(char::is_whitespace) {
        format!("{text} ")
    } else {
        text.to_string()
    }
}

/// True for scripts that do not delimit words with spaces (Han/Kanji, Hiragana, Katakana, Thai).
pub(crate) fn is_unspaced_script(c: char) -> bool {
    matches!(
        c as u32,
        0x3040..=0x309F // Hiragana
        | 0x30A0..=0x30FF // Katakana
        | 0x3400..=0x4DBF // CJK Unified Ideographs Extension A
        | 0x4E00..=0x9FFF // CJK Unified Ideographs
        | 0xF900..=0xFAFF // CJK Compatibility Ideographs
        | 0x0E00..=0x0E7F // Thai
    )
}

/// Counts words the way a user would (for stats, AI threshold, and token budgets).
/// Handles both space-delimited languages and unspaced CJK/Thai scripts.
pub fn word_count(text: &str) -> usize {
    let mut count = 0usize;
    let mut in_word = false;
    for c in text.chars() {
        if is_unspaced_script(c) {
            if in_word {
                count += 1;
                in_word = false;
            }
            count += 1;
        } else if c.is_alphanumeric() {
            in_word = true;
        } else if c.is_whitespace() && in_word {
            count += 1;
            in_word = false;
        }
    }
    if in_word {
        count += 1;
    }
    count
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(s: &str) -> String {
        tidy(s, &TidyOptions::default())
    }

    #[test]
    fn removes_hesitations_and_keeps_commas_sane() {
        assert_eq!(t("Um, so I was thinking we should, uh, move it."), "So I was thinking we should move it.");
        assert_eq!(t("I think, um, that works"), "I think that works");
        assert_eq!(t("Well, um, I think so"), "Well, I think so");
        assert_eq!(t("uh hello there"), "Hello there");
        assert_eq!(t("It's fine, um."), "It's fine.");
        assert_eq!(t("hello, um"), "Hello");
        assert_eq!(t("Hmm. Let me think about it"), "Let me think about it");
        assert_eq!(t("The umbrella is under the erm table"), "The umbrella is under the table");
        assert_eq!(t("Ahh, okay"), "Okay");
    }

    #[test]
    fn fillers_in_lists_keep_the_list_commas() {
        assert_eq!(
            t("Okay, so, groceries, um, oat milk, coffee beans, dark roast, uh, limes, and, like, you know, tortillas."),
            "Groceries, oat milk, coffee beans, dark roast, limes, and tortillas."
        );
        assert_eq!(t("We need milk, eggs, and, um, bread."), "We need milk, eggs, and bread.");
    }

    #[test]
    fn comma_wrapped_like_and_you_know_are_fillers() {
        assert_eq!(t("Could we, like, move our call to Thursday?"), "Could we move our call to Thursday?");
        assert_eq!(t("This retries the request, like, three times with backoff, and then it gives up."), "This retries the request three times with backoff, and then it gives up.");
        assert_eq!(t("It was, you know, pretty good."), "It was pretty good.");
        assert_eq!(t("I like apples and you know it."), "I like apples and you know it.");
        assert_eq!(t("Hi Priya, um, thanks for the notes."), "Hi Priya, thanks for the notes.");
    }

    #[test]
    fn sentence_start_fillers_keep_capitals() {
        assert_eq!(t("Thanks for the notes. Um, could we talk?"), "Thanks for the notes. Could we talk?");
        assert_eq!(t("Thanks. Um, uh, could we talk?"), "Thanks. Could we talk?");
        assert_eq!(t("Okay so the plan is simple."), "The plan is simple.");
        assert_eq!(t("Okay, sounds good."), "Okay, sounds good.");
    }

    #[test]
    fn same_kind_self_corrections_apply() {
        assert_eq!(t("We can ship it Tuesday, no wait, Wednesday."), "We can ship it Wednesday.");
        assert_eq!(t("We should ship the beta on Monday. No wait, Tuesday. Let me know."), "We should ship the beta on Tuesday. Let me know.");
        assert_eq!(t("Let's meet at 3, sorry, 4pm."), "Let's meet at 4pm.");
        assert_eq!(t("It takes 3.5, no wait, 4.5 hours."), "It takes 4.5 hours.");
        assert_eq!(t("Save 50%, sorry, 60% on memory."), "Save 60% on memory.");
        assert_eq!(t("Tell Maya, I mean, Priya about it."), "Tell Priya about it.");
        assert_eq!(t("Ten, I mean, eleven people are coming."), "Eleven people are coming.");
        assert_eq!(t("Tuesday, no, Wednesday works."), "Wednesday works.");
        // Not the same kind of word, or not clearly a correction: left alone.
        assert_eq!(t("Is it ready, no, not yet."), "Is it ready, no, not yet.");
        assert_eq!(t("I'm sorry I mean it."), "I'm sorry I mean it.");
        assert_eq!(t("Tuesday no Wednesday"), "Tuesday no Wednesday");
        assert_eq!(t("OK, sorry, I missed that."), "OK, sorry, I missed that.");
    }

    #[test]
    fn keeps_real_words_that_look_like_fillers() {
        assert_eq!(t("Uhura and Erma met Ahmed."), "Uhura and Erma met Ahmed.");
        assert_eq!(t("The ERM system is down"), "The ERM system is down");
    }

    #[test]
    fn collapses_function_word_stutters_only() {
        assert_eq!(t("I I think the the plan is fine"), "I think the plan is fine");
        assert_eq!(t("It was so so good"), "It was so so good");
        assert_eq!(t("I know that that is true"), "I know that that is true");
    }

    #[test]
    fn spoken_commands_make_line_breaks() {
        assert_eq!(t("Hi Sam. New paragraph. Thanks for the notes"), "Hi Sam.\n\nThanks for the notes");
        assert_eq!(t("first item new line second item"), "First item\nSecond item");
        let opts = TidyOptions { spoken_commands: false, ..Default::default() };
        assert_eq!(tidy("first new line second", &opts), "First new line second");
    }

    #[test]
    fn replacements_are_whole_word_and_literal() {
        let reps = vec![
            Replacement { from: "say zap".into(), to: "Sayzap".into(), case_sensitive: false },
            Replacement { from: "my email".into(), to: "jane@example.com".into(), case_sensitive: false },
            Replacement { from: "$x".into(), to: "$1".into(), case_sensitive: false },
        ];
        let opts = TidyOptions { replacements: &reps, ..Default::default() };
        assert_eq!(tidy("I love Say Zap, send it to my email.", &opts), "I love Sayzap, send it to jane@example.com.");
        assert_eq!(tidy("Say Zap — it’s fast!", &opts), "Sayzap — it’s fast!");
        assert_eq!(tidy("essays zapped", &opts), "Essays zapped");
        assert_eq!(tidy("cost $x today", &opts), "Cost $1 today");
    }

    #[test]
    fn punctuation_spacing_and_numbers() {
        assert_eq!(t("hello , world ."), "Hello, world.");
        assert_eq!(t("it costs 1,000 dollars or 3.5 euros"), "It costs 1,000 dollars or 3.5 euros");
        assert_eq!(t("one,two"), "One, two");
        assert_eq!(t("bonjour,ça va"), "Bonjour, ça va");
        assert_eq!(t("- first\n- second"), "- First\n- Second");
        assert_eq!(t("¿hola?\n¿qué tal?"), "¿Hola?\n¿Qué tal?");
    }

    #[test]
    fn chat_drops_a_lone_full_stop() {
        let opts = TidyOptions { style: Style::Chat, ..Default::default() };
        assert_eq!(tidy("sounds good, see you then.", &opts), "Sounds good, see you then");
        assert_eq!(tidy("Done. See you then.", &opts), "Done. See you then.");
        assert_eq!(tidy("Really?", &opts), "Really?");
    }

    #[test]
    fn other_languages_skip_english_rules() {
        let opts = TidyOptions { language: Some("de"), ..Default::default() };
        assert_eq!(tidy("ich ich glaube, ähm, das passt new line", &opts), "Ich ich glaube, ähm, das passt new line");
        assert_eq!(tidy("das Meeting ist morgen um 10 Uhr, er kommt auch", &opts), "Das Meeting ist morgen um 10 Uhr, er kommt auch");
        let es = TidyOptions { language: Some("es"), ..Default::default() };
        assert_eq!(tidy("eh, ¿vienes mañana?", &es), "Eh, ¿vienes mañana?");
    }

    #[test]
    fn helpers_and_cjk_word_count() {
        assert_eq!(with_trailing_space("Hi.", true), "Hi. ");
        assert_eq!(with_trailing_space("Hi.\n", true), "Hi.\n");
        assert_eq!(with_trailing_space("", true), "");
        assert_eq!(word_count("Hello, world — it's 3 pm."), 5);
        assert_eq!(word_count("今日はいい天気ですね"), 10);
        assert_eq!(word_count("Sayzap を使って音声入力します"), 12);
    }
}
