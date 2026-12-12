//! Writing styles and per-app rules ("Slack → Chat", "Mail → Email").

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Default)]
#[serde(rename_all = "snake_case")]
pub enum Style {
    /// Punctuation, capitalization, fillers and self-corrections fixed; wording kept.
    #[default]
    Clean,
    Email,
    Chat,
    Notes,
    CodeComment,
    /// Exactly what the speech model heard (rule-based tidy only, no language model).
    Verbatim,
}

impl Style {
    pub const ALL: [Style; 6] = [Style::Clean, Style::Email, Style::Chat, Style::Notes, Style::CodeComment, Style::Verbatim];

    pub fn label(self) -> &'static str {
        match self {
            Style::Clean => "Clean",
            Style::Email => "Email",
            Style::Chat => "Chat message",
            Style::Notes => "Notes",
            Style::CodeComment => "Code comment",
            Style::Verbatim => "Verbatim",
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Style::Clean => "clean",
            Style::Email => "email",
            Style::Chat => "chat",
            Style::Notes => "notes",
            Style::CodeComment => "code_comment",
            Style::Verbatim => "verbatim",
        }
    }

    pub fn from_id(id: &str) -> Option<Style> {
        Style::ALL.into_iter().find(|s| s.id() == id)
    }

    pub fn blurb(self) -> &'static str {
        match self {
            Style::Clean => "Fixes punctuation, drops um and uh, applies your self-corrections. Keeps your words.",
            Style::Email => "Turns what you said into a tidy email body with paragraphs.",
            Style::Chat => "Short, natural message. No stiff punctuation.",
            Style::Notes => "Crisp bullet points, one idea each.",
            Style::CodeComment => "Concise technical comment text with identifiers kept exact.",
            Style::Verbatim => "Exactly what you said, lightly tidied. No AI rewrite.",
        }
    }

    /// Whether this style asks the language model (when AI cleanup is on).
    pub fn uses_llm(self) -> bool {
        !matches!(self, Style::Verbatim)
    }
}

/// The focused app, as the platform layer reports it.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct AppInfo {
    /// Bundle id (macOS), executable name (Windows), WM_CLASS or app id (Linux).
    pub id: String,
    /// Human-readable name.
    pub name: String,
    pub window_title: String,
    /// The process id, when known.
    pub pid: Option<u32>,
}

/// "When I dictate into <app>, use <style>."
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct AppRule {
    /// Case-insensitive text matched against the app id, name (and, if `match_title`, the window title).
    pub matcher: String,
    pub style: Style,
    #[serde(default)]
    pub match_title: bool,
    #[serde(default = "yes")]
    pub enabled: bool,
}

fn yes() -> bool {
    true
}

impl AppRule {
    pub fn new(matcher: &str, style: Style) -> Self {
        Self { matcher: matcher.into(), style, match_title: false, enabled: true }
    }

    pub fn matches(&self, app: &AppInfo) -> bool {
        if !self.enabled {
            return false;
        }
        let m = self.matcher.trim();
        if m.is_empty() {
            return false;
        }
        crate::contains_ignore_case_any(&app.id, m)
            || crate::contains_ignore_case_any(&app.name, m)
            || (self.match_title && crate::contains_ignore_case_any(&app.window_title, m))
    }
}

/// Sensible starting rules; users edit them freely.
pub fn default_rules() -> Vec<AppRule> {
    vec![
        AppRule::new("slack", Style::Chat),
        AppRule::new("discord", Style::Chat),
        AppRule::new("teams", Style::Chat),
        AppRule::new("telegram", Style::Chat),
        AppRule::new("whatsapp", Style::Chat),
        AppRule::new("com.apple.mobilesms", Style::Chat),
        AppRule::new("com.apple.mail", Style::Email),
        AppRule::new("outlook", Style::Email),
        AppRule::new("thunderbird", Style::Email),
        AppRule { matcher: "gmail".into(), style: Style::Email, match_title: true, enabled: true },
        AppRule::new("code", Style::CodeComment),
        AppRule::new("xcode", Style::CodeComment),
        AppRule::new("jetbrains", Style::CodeComment),
        AppRule::new("zed", Style::CodeComment),
    ]
}

/// The style for a dictation into `app`: the first matching rule, else the default.
pub fn style_for(app: Option<&AppInfo>, rules: &[AppRule], default: Style) -> (Style, Option<usize>) {
    if let Some(app) = app {
        for (i, rule) in rules.iter().enumerate() {
            if rule.matches(app) {
                return (rule.style, Some(i));
            }
        }
    }
    (default, None)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn app(id: &str, name: &str, title: &str) -> AppInfo {
        AppInfo { id: id.into(), name: name.into(), window_title: title.into(), pid: None }
    }

    #[test]
    fn rules_match_across_platform_ids() {
        let rules = default_rules();
        assert_eq!(style_for(Some(&app("com.tinyspeck.slackmacgap", "Slack", "")), &rules, Style::Clean).0, Style::Chat);
        assert_eq!(style_for(Some(&app("slack.exe", "Slack", "")), &rules, Style::Clean).0, Style::Chat);
        assert_eq!(style_for(Some(&app("Slack", "slack", "")), &rules, Style::Clean).0, Style::Chat);
        assert_eq!(style_for(Some(&app("com.apple.mail", "Mail", "")), &rules, Style::Clean).0, Style::Email);
        assert_eq!(style_for(Some(&app("firefox", "Firefox", "Inbox - Gmail")), &rules, Style::Clean).0, Style::Email);
        assert_eq!(style_for(Some(&app("firefox", "Firefox", "News")), &rules, Style::Clean).0, Style::Clean);
        assert_eq!(style_for(None, &rules, Style::Notes).0, Style::Notes);
    }

    #[test]
    fn disabled_and_blank_rules_never_match() {
        let mut r = AppRule::new("slack", Style::Chat);
        r.enabled = false;
        assert!(!r.matches(&app("slack", "Slack", "")));
        assert!(!AppRule::new("  ", Style::Chat).matches(&app("slack", "Slack", "")));
    }

    #[test]
    fn ids_round_trip() {
        for s in Style::ALL {
            assert_eq!(Style::from_id(s.id()), Some(s));
        }
    }
}
