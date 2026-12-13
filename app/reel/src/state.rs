//! Watch state. One small JSON file on the stick, optional remote sync.

use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct WatchEntry {
    /// Stable key: provider id, share path, or file path.
    pub media_id: String,
    pub title: String,
    #[serde(default)]
    pub show: String,
    #[serde(default)]
    pub season: u32,
    #[serde(default)]
    pub episode: u32,
    #[serde(default)]
    pub episode_title: String,
    pub position_secs: f64,
    #[serde(default)]
    pub duration_secs: f64,
    #[serde(default)]
    pub played: bool,
    #[serde(default = "now")]
    pub updated: u64,
    #[serde(default)]
    pub provider: String,
    #[serde(default)]
    pub provider_id: String,
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct WatchState {
    #[serde(default)]
    pub version: u32,
    #[serde(default)]
    pub entries: Vec<WatchEntry>,
}

impl WatchState {
    pub fn path() -> PathBuf {
        super::settings::state_dir().join("watch.json")
    }

    pub fn load() -> WatchState {
        match fs::read_to_string(Self::path()) {
            Ok(t) => serde_json::from_str(&t).unwrap_or_default(),
            Err(_) => WatchState::default(),
        }
    }

    pub fn save(&self) -> io::Result<()> {
        let dir = super::settings::ensure_state_dir()?;
        let path = dir.join("watch.json");
        let tmp = dir.join("watch.json.tmp");
        let text = serde_json::to_string_pretty(self).map_err(io::Error::other)?;
        fs::write(&tmp, text)?;
        fs::rename(tmp, path)?;
        Ok(())
    }

    /// Add or update an entry. Newer `updated` wins, so a merge from the
    /// network can never roll back a position the user just watched.
    pub fn upsert(&mut self, entry: WatchEntry) {
        let mut entry = entry;
        entry.updated = now();
        if let Some(old) = self.entries.iter_mut().find(|e| e.media_id == entry.media_id) {
            if old.updated > entry.updated + 5 {
                return;
            }
            *old = entry;
        } else {
            self.entries.push(entry);
        }
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.updated));
        self.entries.truncate(500);
        self.version = 1;
    }

    pub fn continue_watching(&self, limit: usize) -> Vec<&WatchEntry> {
        self.entries
            .iter()
            .filter(|e| !e.played && e.position_secs > 5.0)
            .take(limit)
            .collect()
    }

    pub fn merge(&mut self, other: WatchState) {
        for mut e in other.entries {
            if let Some(mine) = self.entries.iter_mut().find(|m| m.media_id == e.media_id) {
                if e.updated > mine.updated {
                    std::mem::swap(mine, &mut e);
                }
            } else {
                self.entries.push(e);
            }
        }
        self.entries.sort_by_key(|e| std::cmp::Reverse(e.updated));
        self.version = 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, pos: f64) -> WatchEntry {
        WatchEntry {
            media_id: id.into(),
            title: "Show".into(),
            show: "Show".into(),
            season: 1,
            episode: 2,
            episode_title: String::new(),
            position_secs: pos,
            duration_secs: 1440.0,
            played: false,
            updated: 1,
            provider: String::new(),
            provider_id: String::new(),
        }
    }

    #[test]
    fn upsert_replaces_and_sorts() {
        let mut s = WatchState::default();
        s.upsert(entry("a", 10.0));
        s.upsert(entry("b", 20.0));
        s.upsert(entry("a", 55.0));
        assert_eq!(s.entries.len(), 2);
        assert_eq!(s.entries.iter().find(|e| e.media_id == "a").unwrap().position_secs, 55.0);
        assert_eq!(s.continue_watching(10).len(), 2);
    }

    #[test]
    fn merge_keeps_newest() {
        let mut a = WatchState::default();
        let mut b = WatchState::default();
        a.upsert(entry("x", 30.0));
        a.entries[0].updated = 10;
        b.upsert(entry("x", 90.0));
        b.entries[0].updated = 20;
        a.merge(b);
        assert_eq!(a.entries[0].position_secs, 90.0);
    }
}
