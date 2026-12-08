use std::collections::BTreeMap;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};

use super::{Item, Mode, habit_bonus};
use crate::config::Config;
use crate::history::History;
use crate::launch::{self, Launch};
use crate::matcher::Matcher;
use crate::template;

/// Runs programs from `$PATH`, or a typed command line.
pub struct RunMode {
    programs: BTreeMap<String, PathBuf>,
    /// Program names and earlier command lines, most used first.
    commands: Vec<String>,
    history: History,
}

impl RunMode {
    pub fn new(config: &Config) -> Result<Self> {
        let mut programs = BTreeMap::new();
        for dir in std::env::split_paths(&config.search_path()) {
            for entry in std::fs::read_dir(dir).into_iter().flatten().flatten() {
                let path = entry.path();
                let Ok(name) = entry.file_name().into_string() else { continue };
                if !programs.contains_key(&name) && launch::is_executable_file(&path) {
                    programs.insert(name, path);
                }
            }
        }
        let mut mode = Self { programs, commands: Vec::new(), history: History::load("run")? };
        let used = mode.history.ranked();
        mode.commands = used.iter().filter(|c| mode.item(c).is_some()).cloned().collect();
        mode.commands.extend(mode.programs.keys().filter(|name| !used.contains(name)).cloned());
        Ok(mode)
    }

    fn item(&self, command: &str) -> Option<Item> {
        let subtitle = match self.programs.get(command) {
            Some(path) => path.display().to_string(),
            None => {
                let program = template::split(command).ok()?.swap_remove(0);
                if !self.programs.contains_key(&program) && !launch::is_executable(&program) {
                    return None;
                }
                "Run command".to_owned()
            }
        };
        Some(Item {
            mode: self.name().to_owned(),
            label: "Command".to_owned(),
            id: command.to_owned(),
            title: command.to_owned(),
            subtitle,
            icon: "utilities-terminal".to_owned(),
        })
    }
}

impl Mode for RunMode {
    fn name(&self) -> &str {
        "run"
    }

    fn prompt(&self) -> &str {
        "Run command…"
    }

    fn actions(&self) -> &'static [&'static str] {
        &["run", "run-in-terminal"]
    }

    fn default_keys(&self) -> &'static [(&'static str, &'static str)] {
        &[("Enter", "run"), ("Shift+Enter", "run-in-terminal")]
    }

    fn placeholders(&self) -> &'static [&'static str] {
        &["command"]
    }

    fn values(&self, id: &str) -> Result<Vec<String>> {
        Ok(vec![id.to_owned()])
    }

    fn search(&self, query: &str) -> Vec<(u32, Item)> {
        let mut matcher = Matcher::new(query);
        let mut commands: Vec<(u32, &str)> = matcher
            .rank(&self.commands, |m, command| {
                let exact = if command == query.trim() { 40 } else { 0 };
                Some(m.fuzzy(command)? + exact + habit_bonus(&self.history, command))
            })
            .into_iter()
            .map(|(score, command)| (score, command.as_str()))
            .collect();
        // The text itself: what you want once it has arguments, else a last resort.
        let typed = query.trim();
        if !typed.is_empty() && !self.programs.contains_key(typed) {
            commands.retain(|(_, command)| *command != typed);
            if typed.contains(char::is_whitespace) {
                let best = commands.first().map_or(0, |(score, _)| *score);
                commands.insert(0, (best + 1, typed));
            } else {
                commands.push((0, typed));
            }
        }
        commands.into_iter().filter_map(|(score, c)| Some((score, self.item(c)?))).collect()
    }

    fn run(&mut self, action: &str, id: &str, config: &Config) -> Result<()> {
        let terminal = match action {
            "run" => false,
            "run-in-terminal" => true,
            _ => bail!("unknown action {action:?}"),
        };
        let command = match self.programs.get(id) {
            Some(path) => vec![path.to_str().context("unsupported file name")?.to_owned()],
            None => template::split(id)?,
        };
        let name = command[0].rsplit('/').next().unwrap_or_default().to_owned();
        Launch { id: &name, command, terminal, dir: None }.start(config)?;
        self.history.record(id)
    }
}
