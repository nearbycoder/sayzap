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

/// English hesitation sounds. Words like "like" and "you know" are left to the language model:
/// they're fillers only some of the time.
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

fn remove_fillers(t: &str) -> String {
    static MID: OnceLock<Regex> = OnceLock::new();
    static START: OnceLock<Regex> = OnceLock::new();
    static END: OnceLock<Regex> = OnceLock::new();
    // ", um," → "," ; " uh " → " "
    let mid = re(&MID, &format!(r"(,?)\s*\b{FILLERS}\b[,.…]*(\s|$)"));
    let start = re(&START, &format!(r"(?m)^\s*\b{FILLERS}\b[,.…]*\s*"));
    let end = re(&END, &format!(r",?\s*\b{FILLERS}\b\s*([.?!])"));
    let t = start.replace_all(t, "");
    let t = end.replace_all(&t, "$1").into_owned();
    // ", uh," wrapped in commas: drop the filler and both commas ("we should, uh, go" → "we should
    // go"), unless the comma belongs to a discourse marker ("Well, um, I think" → "Well, I think").
    const DISCOURSE: &[&str] = &["well", "so", "okay", "ok", "yes", "yeah", "no", "oh", "now", "anyway", "actually", "right", "alright", "hey", "hi", "hello", "first", "also", "and", "but"];
    let src = t.clone();
    let t = mid.replace_all(&t, |c: &regex::Captures| {
        let whole = c.get(0).unwrap();
        let had_comma_before = !c[1].is_empty();
        let followed_by_comma = whole.as_str().trim_end().ends_with(',');
        let tail = &c[2];
        if !had_comma_before {
            return tail.to_string();
        }
        let prev_word = src[..whole.start()].split_whitespace().last().unwrap_or("").trim_matches(|ch: char| !ch.is_alphanumeric()).to_lowercase();
        if DISCOURSE.contains(&prev_word.as_str()) || !followed_by_comma {
            format!(",{tail}")
        } else {
            tail.to_string()
        }
    });
    // A removed filler can leave ", ," or ",." behind.
    static DOUBLE: OnceLock<Regex> = OnceLock::new();
    let t = re(&DOUBLE, r",\s*([,.?!])").replace_all(&t, "$1");
    t.into_owned()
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
