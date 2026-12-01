//! Rule-based tidying. Runs on every dictation (it's instant), with or without the language
//! model, and is the fallback whenever the model's output doesn't pass the sanity checks.

use std::sync::OnceLock;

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

fn re(cell: &'static OnceLock<Regex>, pattern: &str) -> &'static Regex {
    cell.get_or_init(|| Regex::new(pattern).expect("valid regex"))
}

/// English hesitation sounds. "Like" and "you know" are only treated as fillers when they're set
/// off by commas; anywhere else they're left to the language model (they're often real words).
// Case-sensitive on purpose: "Erm" is a filler, "ERM" is an acronym.
const FILLERS: &str = r"(?:[Uu]h+m*|[Uu]m+|[Ee]r+m+|[Ee]r+|[Aa]h+|[Ee]h+|[Hh]m+|[Mm]h*m+|[Uu]hm+)";

pub fn tidy(input: &str, opts: &TidyOptions) -> String {
    let mut t = input.replace('\r', "");
    t = normalize_spaces(&t);
    let english = opts.language.is_none_or(|l| l.starts_with("en"));

    if opts.spoken_commands && english {
        t = spoken_commands(&t);
    }
    // Hesitation sounds are language-specific ("um" means "at" in German, "eh" is a word in
    // Spanish and Italian), so the rules only run on English; the language model handles the rest.
    if opts.remove_fillers && english {
        t = remove_fillers(&t);
        t = collapse_stutters(&t);
        t = apply_corrections(&t);
    }
    for r in opts.replacements {
        t = apply_replacement(&t, r);
    }
    t = fix_punctuation_spacing(&t);
    t = capitalize_start(&t);
    if opts.style == Style::Chat {
        t = chat_tail(&t);
    }
    t.trim().to_string()
}

fn normalize_spaces(t: &str) -> String {
    static R: OnceLock<Regex> = OnceLock::new();
    let lines: Vec<String> = t.split('\n').map(|l| re(&R, r"[ \t\u{00A0}]+").replace_all(l, " ").trim().to_string()).collect();
    lines.join("\n")
}

fn spoken_commands(t: &str) -> String {
    static PARA: OnceLock<Regex> = OnceLock::new();
    static LINE: OnceLock<Regex> = OnceLock::new();
    // "…ready. New paragraph. Next…" → "…ready.\n\nNext…"
    let t = re(&PARA, r"(?i)[,;:]?\s*\bnew paragraph\b[,.;:]?\s*").replace_all(t, "\n\n");
    let t = re(&LINE, r"(?i)[,;:]?\s*\bnew line\b[,.;:]?\s*").replace_all(&t, "\n");
    t.into_owned()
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

fn wrapped_pattern() -> String {
    // A run of fillers, each set off by commas: ", um, " / ", like, you know, ".
    format!(r",\s*(?:(?:\b{FILLERS}\b|\blike\b|\byou know\b)[.…]*\s*,\s*)+")
}

fn remove_fillers(t: &str) -> String {
    static START: OnceLock<Regex> = OnceLock::new();
    static OPENER: OnceLock<Regex> = OnceLock::new();
    static SENTENCE: OnceLock<Regex> = OnceLock::new();
    static END: OnceLock<Regex> = OnceLock::new();
    static WRAPPED: OnceLock<Regex> = OnceLock::new();
    static MID: OnceLock<Regex> = OnceLock::new();
    static DOUBLE: OnceLock<Regex> = OnceLock::new();
    let start = re(&START, &format!(r"(?m)^\s*\b{FILLERS}\b[,.…]*\s*"));
    // "Okay, so, groceries…" — a throat-clearing opener at the very start.
    let opener = re(&OPENER, r"^(?i:okay|ok|alright|all right),?\s+(?i:so)\b,?\s+");
    // "…yesterday. Um, could we" → "…yesterday. Could we"
    let sentence = re(&SENTENCE, &format!(r#"([.?!…]["”’']?\s+){FILLERS}\b[,.…]*\s+(\p{{Ll}})"#));
    let end = re(&END, &format!(r",?\s*\b{FILLERS}\b\s*([.?!])"));
    let wrapped = re(&WRAPPED, &wrapped_pattern());
    // Bare hesitations: " uh " → " ", "so uh, we" → "so we"
    let mid = re(&MID, &format!(r"\s*\b{FILLERS}\b[,.…]*(\s|$)"));

    let t = start.replace_all(t, "");
    let t = opener.replace(&t, "");
    let t = sentence.replace_all(&t, |c: &regex::Captures| format!("{}{}", &c[1], c[2].to_uppercase()));
    let t = end.replace_all(&t, "$1").into_owned();
    let src = t.clone();
    let t = wrapped.replace_all(&t, |c: &regex::Captures| {
        let m = c.get(0).unwrap();
        if keeps_comma(&src, m.start(), m.end()) { ", ".to_string() } else { " ".to_string() }
    });
    let t = mid.replace_all(&t, "$1");
    // A removed filler can leave ", ," or ",." behind.
    let t = re(&DOUBLE, r",\s*([,.?!])").replace_all(&t, "$1");
    t.into_owned()
}

/// Whether the commas around a removed filler should leave one comma behind.
fn keeps_comma(t: &str, start: usize, end: usize) -> bool {
    let sentence_start = t[..start].rfind(['.', '?', '!', '\n']).map_or(0, |i| i + 1);
    let sentence_end = t[end..].find(['.', '?', '!', '\n']).map_or(t.len(), |i| end + i);
    let before: Vec<&str> = t[sentence_start..start].split_whitespace().collect();
    let word = |w: &str| w.trim_matches(|ch: char| !ch.is_alphanumeric()).to_lowercase();
    // "Well, um," / "Hi Priya, um," — the comma belongs to the opener.
    if before.len() <= 3 && before.first().is_some_and(|w| DISCOURSE.contains(&word(w).as_str())) {
        return true;
    }
    if before.last().is_some_and(|w| BINDING.contains(&word(w).as_str())) {
        return false;
    }
    // In a list ("oat milk, coffee, uh, limes") the comma separates items; elsewhere the commas
    // were only there because of the filler.
    static WRAPPED: OnceLock<Regex> = OnceLock::new();
    let rest = re(&WRAPPED, &wrapped_pattern()).replace_all(&t[sentence_start..sentence_end], " ");
    rest.matches(',').count() >= 2
}

/// Applies spoken self-corrections between two words of the same kind: "Tuesday, no wait,
/// Wednesday" → "Wednesday", "at 3, sorry, 4" → "at 4", "tell Maya, I mean, Priya" → "tell Priya".
/// Anything less clear-cut is left for the language model.
fn apply_corrections(t: &str) -> String {
    static CORRECTION: OnceLock<Regex> = OnceLock::new();
    let r = re(
        &CORRECTION,
        r"\b([\p{L}\p{N}][\p{L}\p{N}:']*)([,.;]?)\s+((?i:no,?\s+wait|wait,?\s+no|sorry|i\s+mean|or\s+rather|actually|no))([,.;]?)\s+([\p{L}\p{N}][\p{L}\p{N}:']*)\b",
    );
    let mut out = t.to_string();
    for _ in 0..3 {
        let src = out.clone();
        let next = r.replace_all(&src, |c: &regex::Captures| {
            let (a, marker, b) = (&c[1], c[3].to_lowercase(), &c[5]);
            let a_start = c.get(1).unwrap().start();
            let sentence_start = src[..a_start].trim_end().is_empty() || src[..a_start].trim_end().ends_with(['.', '?', '!', '\n']);
            // A bare "no" only counts when it's set off by commas: "Tuesday, no, Wednesday".
            let bare_no = marker == "no" && (c[2].is_empty() || c[4].is_empty());
            match (kind(a, sentence_start), kind(b, false)) {
                (Some(x), Some(y)) if x == y && !bare_no => {
                    if a.chars().next().is_some_and(char::is_uppercase) {
                        let mut ch = b.chars();
                        ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default()
                    } else {
                        b.to_string()
                    }
                }
                _ => c[0].to_string(),
            }
        });
        if next == src {
            break;
        }
        out = next.into_owned();
    }
    out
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
    let l = w.to_lowercase();
    if DAYS.contains(&l.as_str()) {
        return Some(1);
    }
    // "May" and "March" are also words; only capitalized, mid-sentence ones count as months.
    if MONTHS.contains(&l.as_str()) && w.chars().next().is_some_and(char::is_uppercase) {
        return Some(2);
    }
    let digits = l.trim_end_matches(['%']).trim_end_matches("am").trim_end_matches("pm");
    if NUMBERS.contains(&l.as_str()) || (!digits.is_empty() && digits.chars().all(|c| c.is_ascii_digit() || c == ':' || c == '.') && digits.chars().next().is_some_and(|c| c.is_ascii_digit())) {
        return Some(3);
    }
    // A name: capitalized, not shouting, not the sentence's first word, not "I".
    let mut chars = w.chars();
    let proper = chars.next().is_some_and(char::is_uppercase) && w.chars().count() >= 2 && chars.all(|c| !c.is_uppercase());
    (proper && !sentence_start).then_some(4)
}

fn collapse_stutters(t: &str) -> String {
    // "I I think", "the the" — only short function words, where a repeat is never intended
    // ("that that" and "so so" can be grammatical, so they're left alone).
    const WORDS: &[&str] = &["i", "the", "a", "an", "to", "we", "you", "it", "and", "of", "in", "is", "my", "this"];
    let norm = |w: &str| w.trim_end_matches([',', '-']).to_lowercase();
    t.split('\n')
        .map(|line| {
            let mut kept: Vec<String> = Vec::new();
            for w in line.split(' ') {
                let repeat = kept.last().is_some_and(|prev: &String| {
                    let p = norm(prev);
                    !p.is_empty() && WORDS.contains(&p.as_str()) && p == norm(w) && !prev.ends_with(['.', '!', '?'])
                });
                if repeat {
                    let prev = kept.pop().unwrap_or_default();
                    // Keep sentence-start capitalization on the surviving copy.
                    if prev.chars().next().is_some_and(char::is_uppercase) {
                        let mut c = w.chars();
                        let first: String = c.next().map(|f| f.to_uppercase().collect()).unwrap_or_default();
                        kept.push(first + c.as_str());
                        continue;
                    }
                }
                kept.push(w.to_string());
            }
            kept.join(" ")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn apply_replacement(t: &str, r: &Replacement) -> String {
    let from = r.from.trim();
    if from.is_empty() {
        return t.to_string();
    }
    let escaped = regex::escape(from);
    // Whole words only when the phrase starts/ends with word characters.
    let lead = if from.chars().next().is_some_and(|c| c.is_alphanumeric()) { r"\b" } else { "" };
    let tail = if from.chars().last().is_some_and(|c| c.is_alphanumeric()) { r"\b" } else { "" };
    let pattern = format!("{}{lead}{escaped}{tail}", if r.case_sensitive { "" } else { "(?i)" });
    match Regex::new(&pattern) {
        Ok(re) => re.replace_all(t, regex::NoExpand(r.to.as_str())).into_owned(),
        Err(_) => t.to_string(),
    }
}

fn fix_punctuation_spacing(t: &str) -> String {
    static BEFORE: OnceLock<Regex> = OnceLock::new();
    static AFTER: OnceLock<Regex> = OnceLock::new();
    static MULTI: OnceLock<Regex> = OnceLock::new();
    static LEAD: OnceLock<Regex> = OnceLock::new();
    let t = re(&BEFORE, r"[ \t]+([,.;:!?])").replace_all(t, "$1");
    // "word,word" → "word, word" (but not numbers like 1,000 or 3.5, nor URLs/emails)
    let t = re(&AFTER, r"([,;])([A-Za-z])").replace_all(&t, "$1 $2");
    let t = re(&MULTI, r"[ \t]{2,}").replace_all(&t, " ");
    let t = re(&LEAD, r"(?m)^[ \t]*[,;:][ \t]*").replace_all(&t, "");
    t.trim().to_string()
}

fn capitalize_start(t: &str) -> String {
    let mut out = String::with_capacity(t.len());
    let mut cap_next = true;
    let mut prev_newline = false;
    for c in t.chars() {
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
    out
}

/// Chat messages read more naturally without a full stop after a single sentence.
fn chat_tail(t: &str) -> String {
    let trimmed = t.trim_end();
    let sentences = trimmed.matches(['.', '!', '?']).count();
    if sentences == 1 && trimmed.ends_with('.') && !trimmed.ends_with("..") {
        return trimmed[..trimmed.len() - 1].to_string();
    }
    trimmed.to_string()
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

/// Counts words the way a user would (for stats).
pub fn word_count(text: &str) -> usize {
    text.split_whitespace().filter(|w| w.chars().any(char::is_alphanumeric)).count()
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
        assert_eq!(t("Okay so the plan is simple."), "The plan is simple.");
        assert_eq!(t("Okay, sounds good."), "Okay, sounds good.");
    }

    #[test]
    fn same_kind_self_corrections_apply() {
        assert_eq!(t("We can ship it Tuesday, no wait, Wednesday."), "We can ship it Wednesday.");
        assert_eq!(t("We should ship the beta on Monday. No wait, Tuesday. Let me know."), "We should ship the beta on Tuesday. Let me know.");
        assert_eq!(t("Let's meet at 3, sorry, 4pm."), "Let's meet at 4pm.");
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
        assert_eq!(tidy("essays zapped", &opts), "Essays zapped");
        assert_eq!(tidy("cost $x today", &opts), "Cost $1 today");
    }

    #[test]
    fn punctuation_spacing_and_numbers() {
        assert_eq!(t("hello , world ."), "Hello, world.");
        assert_eq!(t("it costs 1,000 dollars or 3.5 euros"), "It costs 1,000 dollars or 3.5 euros");
        assert_eq!(t("one,two"), "One, two");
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
    fn helpers() {
        assert_eq!(with_trailing_space("Hi.", true), "Hi. ");
        assert_eq!(with_trailing_space("Hi.\n", true), "Hi.\n");
        assert_eq!(with_trailing_space("", true), "");
        assert_eq!(word_count("Hello, world — it's 3 pm."), 5);
    }
}
