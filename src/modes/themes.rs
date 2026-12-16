//! Lists the themes and applies one while the overlay stays open.

use anyhow::{Context, Result, bail};

use super::{Item, Mode, THEMES};
use crate::config::{self, Config};
use crate::matcher::Matcher;
use crate::theme::{self, Theme};

pub struct ThemesMode {
    /// The one in use first.
    themes: Vec<Theme>,
    current: String,
}

impl ThemesMode {
    pub fn new(config: &Config) -> Self {
        let current = config.theme.clone();
        let mut themes = theme::list();
        let in_use = match themes.iter().position(|t| t.name == current) {
            Some(i) => themes.remove(i),
            // A path, or a file that is gone.
            None => {
                Theme { name: current.clone(), description: String::new(), path: String::new() }
            }
        };
        themes.insert(0, in_use);
        Self { themes, current }
    }
}

/// What a row says about a theme.
pub fn subtitle(description: &str, in_use: bool) -> String {
    if in_use {
        format!("In use. {description}").trim_end().to_owned()
    } else {
        description.to_owned()
    }
}

impl Mode for ThemesMode {
    fn name(&self) -> &str {
        THEMES
    }

    fn prompt(&self) -> &str {
        "Choose a theme…"
    }

    fn actions(&self) -> &'static [&'static str] {
        &["apply"]
    }

    fn default_keys(&self) -> &'static [(&'static str, &'static str)] {
        &[("Enter", "apply")]
    }

    fn stays_open(&self, action: &str) -> bool {
        action == "apply"
    }

    fn placeholders(&self) -> &'static [&'static str] {
        &["name", "path"]
    }

    fn values(&self, id: &str) -> Result<Vec<String>> {
        let theme = self.themes.iter().find(|t| t.name == id).context("that theme is gone")?;
        Ok(vec![theme.name.clone(), theme.path.clone()])
    }

    fn search(&self, query: &str) -> Vec<(u32, Item)> {
        let mut matcher = Matcher::new(query);
        let ranked = matcher.rank(&self.themes, |m, theme| {
            match (m.fuzzy(&theme.name), m.substring(&theme.description)) {
                (Some(name), other) => Some((name + 20).max(other.unwrap_or(0))),
                (None, other) => other,
            }
        });
        let item = |(score, theme): (u32, &Theme)| {
            let item = Item {
                mode: THEMES.to_owned(),
                label: "Theme".to_owned(),
                id: theme.name.clone(),
                title: theme.name.clone(),
                subtitle: subtitle(&theme.description, theme.name == self.current),
                icon: "preferences-desktop-theme".to_owned(),
            };
            (score, item)
        };
        ranked.into_iter().map(item).collect()
    }

    fn run(&mut self, action: &str, id: &str, config: &Config) -> Result<()> {
        if action != "apply" {
            bail!("unknown action {action:?}");
        }
        // A broken theme does not get into the config.
        theme::load(id, config)?;
        config::save_theme(id)?;
        self.current = id.to_owned();
        Ok(())
    }
}
