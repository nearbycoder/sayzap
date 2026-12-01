//! Local, searchable history of dictations: an append-only JSON-lines file in the data folder.
//! Nothing leaves the machine; it can be switched off or auto-pruned in Settings.

use std::io::Write;
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, Utc};
use serde::{Deserialize, Serialize};

use crate::styles::Style;

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct Entry {
    /// Unix milliseconds; unique per entry.
    pub id: i64,
    pub at: DateTime<Utc>,
    /// What was inserted.
    pub text: String,
    /// What the speech model heard (before cleanup).
    pub raw: String,
    #[serde(default)]
    pub app: Option<String>,
    #[serde(default)]
    pub style: Style,
    #[serde(default)]
    pub language: Option<String>,
    #[serde(default)]
    pub audio_ms: u64,
    /// Whether the text reached the app (false: it was left on the clipboard).
    #[serde(default = "yes")]
    pub inserted: bool,
}

fn yes() -> bool {
    true
}

pub struct History {
    path: PathBuf,
    /// Oldest first.
    entries: Vec<Entry>,
}

impl History {
    pub fn load(path: &Path) -> Self {
        let entries = std::fs::read_to_string(path)
            .map(|text| text.lines().filter_map(|l| serde_json::from_str::<Entry>(l).ok()).collect())
            .unwrap_or_default();
        Self { path: path.to_path_buf(), entries }
    }

    pub fn in_memory() -> Self {
        Self { path: PathBuf::new(), entries: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Newest first.
    pub fn recent(&self) -> impl Iterator<Item = &Entry> {
        self.entries.iter().rev()
    }

    pub fn get(&self, id: i64) -> Option<&Entry> {
        self.entries.iter().find(|e| e.id == id)
    }

    pub fn add(&mut self, mut entry: Entry) -> std::io::Result<i64> {
        if let Some(last) = self.entries.last() {
            if entry.id <= last.id {
                entry.id = last.id + 1;
            }
        }
        let id = entry.id;
        if !self.path.as_os_str().is_empty() {
            if let Some(dir) = self.path.parent() {
                std::fs::create_dir_all(dir)?;
            }
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path)?;
            writeln!(f, "{}", serde_json::to_string(&entry).map_err(std::io::Error::other)?)?;
        }
        self.entries.push(entry);
        Ok(id)
    }

    pub fn delete(&mut self, id: i64) -> std::io::Result<()> {
        self.entries.retain(|e| e.id != id);
        self.rewrite()
    }

    pub fn clear(&mut self) -> std::io::Result<()> {
        self.entries.clear();
        self.rewrite()
    }

    /// Drops entries older than `days`.
    pub fn prune(&mut self, days: u32, now: DateTime<Utc>) -> std::io::Result<usize> {
        let cutoff = now - chrono::Duration::days(days as i64);
        let before = self.entries.len();
        self.entries.retain(|e| e.at >= cutoff);
        let removed = before - self.entries.len();
        if removed > 0 {
            self.rewrite()?;
        }
        Ok(removed)
    }

    fn rewrite(&self) -> std::io::Result<()> {
        if self.path.as_os_str().is_empty() {
            return Ok(());
        }
        let mut out = String::new();
        for e in &self.entries {
            out.push_str(&serde_json::to_string(e).map_err(std::io::Error::other)?);
            out.push('\n');
        }
        crate::write_atomic(&self.path, out.as_bytes())
    }

    /// Case-insensitive search over the text, the raw transcript and the app name. Every word of
    /// the query must match somewhere. Newest first.
    pub fn search(&self, query: &str) -> Vec<&Entry> {
        let terms: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
        self.entries
            .iter()
            .rev()
            .filter(|e| {
                if terms.is_empty() {
                    return true;
                }
                let hay = format!("{} {} {}", e.text, e.raw, e.app.as_deref().unwrap_or("")).to_lowercase();
                terms.iter().all(|t| hay.contains(t.as_str()))
            })
            .collect()
    }

    pub fn stats(&self, now: DateTime<Utc>) -> Stats {
        let today = now.with_timezone(&Local).date_naive();
        let mut s = Stats::default();
        for e in &self.entries {
            let words = crate::cleanup::word_count(&e.text) as u64;
            s.total_words += words;
            s.total_audio_ms += e.audio_ms;
            s.dictations += 1;
            if e.at.with_timezone(&Local).date_naive() == today {
                s.words_today += words;
                s.dictations_today += 1;
            }
        }
        s
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Stats {
    pub words_today: u64,
    pub dictations_today: u64,
    pub total_words: u64,
    pub total_audio_ms: u64,
    pub dictations: u64,
}

impl Stats {
    /// Typing at 40 wpm vs. speaking: minutes saved.
    pub fn minutes_saved(&self) -> u64 {
        let typing_minutes = self.total_words as f64 / 40.0;
        let speaking_minutes = self.total_audio_ms as f64 / 60_000.0;
        (typing_minutes - speaking_minutes).max(0.0).round() as u64
    }
}

pub fn entry(text: &str, raw: &str, app: Option<String>, style: Style, language: Option<String>, audio_ms: u64, inserted: bool, now: DateTime<Utc>) -> Entry {
    Entry { id: now.timestamp_millis(), at: now, text: text.into(), raw: raw.into(), app, style, language, audio_ms, inserted }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn add_search_delete_and_persist() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.jsonl");
        let mut h = History::load(&path);
        let now = at("2026-11-30T12:00:00Z");
        let a = h.add(entry("Ship it on Tuesday.", "um ship it on tuesday", Some("Slack".into()), Style::Chat, Some("en".into()), 2100, true, now)).unwrap();
        let b = h.add(entry("Hallo Welt", "hallo welt", Some("Mail".into()), Style::Email, Some("de".into()), 900, true, now)).unwrap();
        assert!(b > a, "ids stay unique even within the same millisecond");
        assert_eq!(h.search("tuesday").len(), 1);
        assert_eq!(h.search("SLACK ship").len(), 1);
        assert_eq!(h.search("um").len(), 1, "raw transcript is searchable");
        assert_eq!(h.search("").len(), 2);
        assert_eq!(h.search("nothing").len(), 0);
        let reloaded = History::load(&path);
        assert_eq!(reloaded.len(), 2);
        assert_eq!(reloaded.recent().next().unwrap().text, "Hallo Welt");
        h.delete(a).unwrap();
        assert_eq!(History::load(&path).len(), 1);
        h.clear().unwrap();
        assert!(History::load(&path).is_empty());
    }

    #[test]
    fn prunes_old_entries_and_tolerates_junk_lines() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("h.jsonl");
        let mut h = History::load(&path);
        h.add(entry("old", "old", None, Style::Clean, None, 0, true, at("2026-01-01T00:00:00Z"))).unwrap();
        h.add(entry("new", "new", None, Style::Clean, None, 0, true, at("2026-11-29T00:00:00Z"))).unwrap();
        std::fs::OpenOptions::new().append(true).open(&path).unwrap().write_all(b"garbage\n").unwrap();
        let mut h = History::load(&path);
        assert_eq!(h.len(), 2);
        assert_eq!(h.prune(30, at("2026-11-30T00:00:00Z")).unwrap(), 1);
        assert_eq!(History::load(&path).recent().next().unwrap().text, "new");
    }

    #[test]
    fn stats_count_words_and_time_saved() {
        let mut h = History::in_memory();
        let now = Utc::now();
        h.add(entry(&"word ".repeat(400), "", None, Style::Clean, None, 60_000, true, now)).unwrap();
        let s = h.stats(now);
        assert_eq!(s.total_words, 400);
        assert_eq!(s.words_today, 400);
        assert_eq!(s.minutes_saved(), 9); // 10 min typing − 1 min talking
    }
}
