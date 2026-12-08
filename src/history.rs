//! How often and how recently items were used.

use std::collections::BTreeMap;
use std::path::PathBuf;
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result};
use serde::{Deserialize, Serialize};

const HALF_LIFE_DAYS: f64 = 14.0;

#[derive(Default)]
pub struct History {
    path: PathBuf,
    entries: BTreeMap<String, Entry>,
}

/// A use counts 1 and loses half its weight every `HALF_LIFE_DAYS`.
#[derive(Serialize, Deserialize, Clone, Copy)]
struct Entry {
    score: f64,
    /// When `score` was computed, in Unix seconds.
    at: u64,
}

impl Entry {
    fn score_at(self, now: u64) -> f64 {
        let days = now.saturating_sub(self.at) as f64 / 86400.0;
        self.score * 0.5_f64.powf(days / HALF_LIFE_DAYS)
    }
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

impl History {
    pub fn load(mode: &str) -> Result<Self> {
        let dir = crate::config::xdg_dir("XDG_STATE_HOME", ".local/state")?;
        let path = dir.join(format!("rofinq/{mode}-history.json"));
        let entries = match std::fs::read(&path) {
            // A damaged history is not worth refusing to open for.
            Ok(json) => serde_json::from_slice(&json).unwrap_or_default(),
            Err(_) => BTreeMap::new(),
        };
        Ok(Self { path, entries })
    }

    pub fn score(&self, id: &str) -> f64 {
        self.entries.get(id).map_or(0.0, |e| e.score_at(now()))
    }

    /// Used ids, highest score first.
    pub fn ranked(&self) -> Vec<String> {
        let mut ids: Vec<_> = self.entries.keys().cloned().collect();
        ids.sort_by(|a, b| self.score(b).total_cmp(&self.score(a)));
        ids
    }

    pub fn record(&mut self, id: &str) -> Result<()> {
        let entry = Entry { score: self.score(id) + 1.0, at: now() };
        self.entries.insert(id.to_owned(), entry);
        let save = || -> Result<()> {
            std::fs::create_dir_all(self.path.parent().context("no parent directory")?)?;
            let temporary = self.path.with_extension("tmp");
            std::fs::write(&temporary, serde_json::to_vec(&self.entries)?)?;
            Ok(std::fs::rename(temporary, &self.path)?)
        };
        save().with_context(|| format!("saving {}", self.path.display()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn old_uses_fade() {
        let entry = Entry { score: 4.0, at: 0 };
        assert_eq!(entry.score_at(0), 4.0);
        assert!((entry.score_at(14 * 86400) - 2.0).abs() < 1e-9);
    }
}
