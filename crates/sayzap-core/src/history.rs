//! Local, searchable history of dictations: an append-only JSON-lines file in the data folder.
//! Nothing leaves the machine; it can be switched off or auto-pruned in Settings.

use std::cell::Cell;
use std::io::{BufRead, BufReader, BufWriter, Write};
use std::path::{Path, PathBuf};

use chrono::{DateTime, Local, NaiveDate, TimeZone, Utc};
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
    /// Precomputed word counts matching `entries` 1:1.
    word_counts: Vec<u64>,
    total_words: u64,
    total_audio_ms: u64,
    sorted_by_id: bool,
    sorted_by_at: bool,
    /// Cached `(local_date, words_today, dictations_today)` so `stats()` is O(1) between mutations.
    today_cache: Cell<Option<(NaiveDate, u64, u64)>>,
}

impl History {
    pub fn load(path: &Path) -> Self {
        let mut entries: Vec<Entry> = Vec::new();
        let mut word_counts = Vec::new();
        let mut total_words = 0u64;
        let mut total_audio_ms = 0u64;
        let mut sorted_by_id = true;
        let mut sorted_by_at = true;
        if let Ok(file) = std::fs::File::open(path) {
            let mut reader = BufReader::with_capacity(64 * 1024, file);
            let mut line = String::new();
            while reader.read_line(&mut line).unwrap_or(0) > 0 {
                if let Ok(e) = serde_json::from_str::<Entry>(&line) {
                    if let Some(prev) = entries.last() {
                        if e.id <= prev.id {
                            sorted_by_id = false;
                        }
                        if e.at < prev.at {
                            sorted_by_at = false;
                        }
                    }
                    let words = crate::cleanup::word_count(&e.text) as u64;
                    total_words += words;
                    total_audio_ms += e.audio_ms;
                    word_counts.push(words);
                    entries.push(e);
                }
                line.clear();
            }
        }
        Self {
            path: path.to_path_buf(),
            entries,
            word_counts,
            total_words,
            total_audio_ms,
            sorted_by_id,
            sorted_by_at,
            today_cache: Cell::new(None),
        }
    }

    pub fn in_memory() -> Self {
        Self {
            path: PathBuf::new(),
            entries: Vec::new(),
            word_counts: Vec::new(),
            total_words: 0,
            total_audio_ms: 0,
            sorted_by_id: true,
            sorted_by_at: true,
            today_cache: Cell::new(None),
        }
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
        if self.sorted_by_id {
            self.entries.binary_search_by_key(&id, |e| e.id).ok().map(|i| &self.entries[i])
        } else {
            self.entries.iter().find(|e| e.id == id)
        }
    }

    pub fn add(&mut self, mut entry: Entry) -> std::io::Result<i64> {
        if let Some(last) = self.entries.last() {
            if entry.id <= last.id {
                entry.id = last.id + 1;
            }
            if entry.at < last.at {
                self.sorted_by_at = false;
            }
        }
        let id = entry.id;
        if !self.path.as_os_str().is_empty() {
            if let Some(dir) = self.path.parent().filter(|p| !p.as_os_str().is_empty()) {
                std::fs::create_dir_all(dir)?;
            }
            let mut buf = Vec::with_capacity(entry.text.len() + entry.raw.len() + 192);
            serde_json::to_writer(&mut buf, &entry).map_err(std::io::Error::other)?;
            buf.push(b'\n');
            let mut f = std::fs::OpenOptions::new().create(true).append(true).open(&self.path)?;
            f.write_all(&buf)?;
        }
        let words = crate::cleanup::word_count(&entry.text) as u64;
        self.total_words += words;
        self.total_audio_ms += entry.audio_ms;
        if let Some((day, wt, dt)) = self.today_cache.get() {
            if entry.at.with_timezone(&Local).date_naive() == day {
                self.today_cache.set(Some((day, wt + words, dt + 1)));
            } else {
                self.today_cache.set(None);
            }
        }
        self.word_counts.push(words);
        self.entries.push(entry);
        Ok(id)
    }

    pub fn delete(&mut self, id: i64) -> std::io::Result<()> {
        let pos = if self.sorted_by_id {
            self.entries.binary_search_by_key(&id, |e| e.id).ok()
        } else {
            self.entries.iter().position(|e| e.id == id)
        };
        let Some(idx) = pos else {
            return Ok(());
        };
        let removed = self.entries.remove(idx);
        let words = self.word_counts.remove(idx);
        self.total_words = self.total_words.saturating_sub(words);
        self.total_audio_ms = self.total_audio_ms.saturating_sub(removed.audio_ms);
        self.today_cache.set(None);
        self.rewrite()
    }

    pub fn clear(&mut self) -> std::io::Result<()> {
        self.entries.clear();
        self.word_counts.clear();
        self.total_words = 0;
        self.total_audio_ms = 0;
        self.sorted_by_id = true;
        self.sorted_by_at = true;
        self.today_cache.set(None);
        self.rewrite()
    }

    /// Drops entries older than `days`.
    pub fn prune(&mut self, days: u32, now: DateTime<Utc>) -> std::io::Result<usize> {
        let cutoff = now - chrono::Duration::days(days as i64);
        // Zero-allocation fast path when no entries have expired (the common case at startup).
        if !self.entries.iter().any(|e| e.at < cutoff) {
            return Ok(0);
        }
        let before = self.entries.len();
        let mut keep_entries = Vec::with_capacity(self.entries.len());
        let mut keep_words = Vec::with_capacity(self.word_counts.len());
        let mut total_words = 0u64;
        let mut total_audio_ms = 0u64;
        for (e, w) in self.entries.drain(..).zip(self.word_counts.drain(..)) {
            if e.at >= cutoff {
                total_words += w;
                total_audio_ms += e.audio_ms;
                keep_entries.push(e);
                keep_words.push(w);
            }
        }
        self.entries = keep_entries;
        self.word_counts = keep_words;
        self.total_words = total_words;
        self.total_audio_ms = total_audio_ms;
        let removed = before - self.entries.len();
        if removed > 0 {
            self.today_cache.set(None);
            self.rewrite()?;
        }
        Ok(removed)
    }

    fn rewrite(&self) -> std::io::Result<()> {
        if self.path.as_os_str().is_empty() {
            return Ok(());
        }
        crate::write_atomic_with(&self.path, |file| {
            let mut w = BufWriter::with_capacity(64 * 1024, file);
            for e in &self.entries {
                serde_json::to_writer(&mut w, e).map_err(std::io::Error::other)?;
                w.write_all(b"\n")?;
            }
            w.flush()
        })
    }

    /// Case-insensitive search over the text, the raw transcript and the app name. Every word of
    /// the query must match somewhere. Newest first.
    pub fn search(&self, query: &str) -> Vec<&Entry> {
        let terms: Vec<String> = query.split_whitespace().map(|t| t.to_lowercase()).collect();
        if terms.is_empty() {
            return self.entries.iter().rev().collect();
        }
        let all_ascii = terms.iter().all(|t| t.is_ascii());
        self.entries
            .iter()
            .rev()
            .filter(|e| {
                let raw_differs = e.raw != e.text;
                if all_ascii {
                    return terms.iter().all(|term| {
                        crate::contains_ignore_case(&e.text, term)
                            || (raw_differs && crate::contains_ignore_case(&e.raw, term))
                            || e.app.as_deref().is_some_and(|a| crate::contains_ignore_case(a, term))
                    });
                }
                // Lowercase non-ASCII fields at most once per entry across all query terms.
                let text_lc = e.text.to_lowercase();
                let raw_lc = raw_differs.then(|| e.raw.to_lowercase());
                let app_lc = e.app.as_deref().map(str::to_lowercase);
                terms.iter().all(|term| {
                    text_lc.contains(term.as_str())
                        || raw_lc.as_deref().is_some_and(|r| r.contains(term.as_str()))
                        || app_lc.as_deref().is_some_and(|a| a.contains(term.as_str()))
                })
            })
            .collect()
    }

    pub fn stats(&self, now: DateTime<Utc>) -> Stats {
        let today = now.with_timezone(&Local).date_naive();
        let (words_today, dictations_today) = match self.today_cache.get() {
            Some((day, wt, dt)) if day == today => (wt, dt),
            _ => {
                // Compute UTC bounds of the local calendar day once rather than converting every
                // entry's timestamp to Local time.
                let bounds = today.and_hms_opt(0, 0, 0).and_then(|start| {
                    let next = today.succ_opt()?.and_hms_opt(0, 0, 0)?;
                    let lo = Local.from_local_datetime(&start).earliest()?.with_timezone(&Utc);
                    let hi = Local.from_local_datetime(&next).earliest()?.with_timezone(&Utc);
                    Some((lo, hi))
                });
                let mut wt = 0u64;
                let mut dt = 0u64;
                for (e, &words) in self.entries.iter().zip(&self.word_counts).rev() {
                    if let Some((lo, hi)) = bounds {
                        if e.at < lo {
                            if self.sorted_by_at {
                                break;
                            }
                            continue;
                        }
                        if e.at < hi {
                            wt += words;
                            dt += 1;
                        }
                    } else if e.at.with_timezone(&Local).date_naive() == today {
                        wt += words;
                        dt += 1;
                    }
                }
                self.today_cache.set(Some((today, wt, dt)));
                (wt, dt)
            }
        };
        Stats {
            words_today,
            dictations_today,
            total_words: self.total_words,
            total_audio_ms: self.total_audio_ms,
            dictations: self.entries.len() as u64,
        }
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

#[allow(clippy::too_many_arguments)]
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
