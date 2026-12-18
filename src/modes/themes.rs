//! Lists layouts, then colors, or only one of them. The selected one shows at once.
//! Enter goes on to the next list, and after the last one saves what was chosen.

use anyhow::{Context, Result, bail};

use super::{Item, Mode, THEME};
use crate::config::{self, Config};
use crate::matcher::Matcher;
use crate::theme::{self, Kind, Look, Part};

pub struct ThemesMode {
    /// One list for each kind, with the one in use first.
    steps: Vec<(Kind, Vec<Part>)>,
    step: usize,
    /// What was chosen so far, and the rest as in the config.
    chosen: Look,
    /// Saved after the last list.
    saved: bool,
}

impl ThemesMode {
    pub fn new(config: &Config, kinds: &[Kind]) -> Self {
        let chosen = Look::from(config);
        let all = theme::list();
        let steps = kinds
            .iter()
            .map(|&kind| {
                let mut parts: Vec<Part> = all.iter().filter(|p| p.kind == kind).cloned().collect();
                let name = chosen.get(kind).unwrap_or_default();
                let in_use = match parts.iter().position(|p| p.name == name) {
                    Some(i) => parts.remove(i),
                    // A path, or a file that is gone.
                    None => Part {
                        kind,
                        name: name.to_owned(),
                        description: String::new(),
                        path: String::new(),
                    },
                };
                parts.insert(0, in_use);
                (kind, parts)
            })
            .collect();
        Self { steps, step: 0, chosen, saved: false }
    }

    fn kind(&self) -> Kind {
        self.steps[self.step].0
    }

    fn part(&self, name: &str) -> Option<&Part> {
        self.steps[self.step].1.iter().find(|p| p.name == name)
    }

    fn last(&self) -> bool {
        self.step + 1 == self.steps.len()
    }
}

/// What a row says about a layout or colors.
pub fn subtitle(description: &str, in_use: bool) -> String {
    if in_use {
        format!("In use. {description}").trim_end().to_owned()
    } else {
        description.to_owned()
    }
}

impl Mode for ThemesMode {
    fn name(&self) -> &str {
        THEME
    }

    fn prompt(&self) -> &str {
        match self.kind() {
            Kind::Layout => "Choose a layout…",
            _ => "Choose colors…",
        }
    }

    fn actions(&self) -> &'static [&'static str] {
        &["apply"]
    }

    fn default_keys(&self) -> &'static [(&'static str, &'static str)] {
        &[("Enter", "apply")]
    }

    /// Even after the last list, so that what does not load shows its error.
    fn stays_open(&self, action: &str) -> bool {
        action == "apply"
    }

    fn finished(&self) -> bool {
        self.saved
    }

    fn look(&self, id: &str) -> Option<Look> {
        let part = self.part(id)?;
        let mut look = self.chosen.clone();
        look.set(self.kind(), Some(&part.name));
        Some(look)
    }

    fn placeholders(&self) -> &'static [&'static str] {
        &["kind", "name", "path"]
    }

    fn values(&self, id: &str) -> Result<Vec<String>> {
        let part = self.part(id).context("that one is gone")?;
        Ok(vec![self.kind().setting().to_owned(), part.name.clone(), part.path.clone()])
    }

    fn search(&self, query: &str) -> Vec<(u32, Item)> {
        let (kind, parts) = &self.steps[self.step];
        let mut matcher = Matcher::new(query);
        let ranked = matcher.rank(parts, |m, part| {
            match (m.fuzzy(&part.name), m.substring(&part.description)) {
                (Some(name), other) => Some((name + 20).max(other.unwrap_or(0))),
                (None, other) => other,
            }
        });
        let item = |(score, part): (u32, &Part)| {
            let in_use = part.name == parts[0].name;
            let item = Item {
                mode: THEME.to_owned(),
                label: kind.label().to_owned(),
                id: part.name.clone(),
                title: part.name.clone(),
                subtitle: subtitle(&part.description, in_use),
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
        let name = self.part(id).context("that one is gone")?.name.clone();
        let mut chosen = self.chosen.clone();
        chosen.set(self.kind(), Some(&name));
        // What does not load is not chosen.
        theme::load(&chosen, config)?;
        self.chosen = chosen;
        if !self.last() {
            self.step += 1;
            return Ok(());
        }
        for (kind, _) in &self.steps {
            config::save(kind.setting(), self.chosen.get(*kind))?;
        }
        // A `theme` from before layouts and colors is one of them now.
        if config.theme.is_some() && Look::from(config).theme.is_none() {
            config::save("theme", None)?;
        }
        self.saved = true;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_is_in_use() {
        let mut config = Config::default();
        config.theme = Some("catppuccin-mocha".to_owned());
        let mut mode = ThemesMode::new(&config, &[Kind::Layout, Kind::Colors]);
        let first = |mode: &ThemesMode| mode.search("")[0].1.id.clone();
        assert_eq!(first(&mode), "rounded");
        mode.run("apply", "compact", &config).unwrap();
        assert_eq!(first(&mode), "catppuccin-mocha");
    }
}
