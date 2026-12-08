use anyhow::{Context, Result, bail};

use super::{Item, Mode, habit_bonus};
use crate::config::Config;
use crate::desktop::{self, App};
use crate::history::History;
use crate::icons;
use crate::launch::Launch;
use crate::matcher::Matcher;

/// Launches applications from their desktop files.
pub struct DrunMode {
    /// Most used first, then by name.
    apps: Vec<App>,
    history: History,
}

impl Mode for DrunMode {
    fn name(&self) -> &str {
        "drun"
    }

    fn prompt(&self) -> &str {
        "Launch application…"
    }

    fn actions(&self) -> &'static [&'static str] {
        &["launch", "launch-in-terminal"]
    }

    fn default_keys(&self) -> &'static [(&'static str, &'static str)] {
        &[("Enter", "launch"), ("Shift+Enter", "launch-in-terminal")]
    }

    fn placeholders(&self) -> &'static [&'static str] {
        &["id", "name", "path"]
    }

    fn values(&self, id: &str) -> Result<Vec<String>> {
        let app = self.app(id)?;
        Ok(vec![app.id.clone(), app.name.clone(), app.path.display().to_string()])
    }

    fn search(&self, query: &str) -> Vec<(u32, Item)> {
        let mut matcher = Matcher::new(query);
        matcher
            .rank(&self.apps, |m, app| {
                // Matches outside the name must be literal and rank below good name matches.
                let score = match (m.fuzzy(&app.name), m.substring(&app.search_text)) {
                    (Some(name), other) => (name + 20).max(other.unwrap_or(0)),
                    (None, other) => other?,
                };
                Some(score + habit_bonus(&self.history, &app.id))
            })
            .into_iter()
            .map(|(score, app)| {
                let item = Item {
                    mode: self.name().to_owned(),
                    label: "App".to_owned(),
                    id: app.id.clone(),
                    title: app.name.clone(),
                    subtitle: app.description.clone(),
                    icon: icons::or_fallback(&app.icon),
                };
                (score, item)
            })
            .collect()
    }

    fn run(&mut self, action: &str, id: &str, config: &Config) -> Result<()> {
        let app = self.app(id)?;
        let terminal = match action {
            "launch" => app.terminal,
            "launch-in-terminal" => true,
            _ => bail!("unknown action {action:?}"),
        };
        let command = match &app.command[..] {
            [] => vec!["gapplication".into(), "launch".into(), app.id.clone()],
            command => command.to_vec(),
        };
        Launch { id, command, terminal, dir: app.working_dir.as_deref() }
            .start(config)
            .with_context(|| format!("launching {}", app.name))?;
        self.history.record(id)
    }
}

impl DrunMode {
    pub fn new() -> Result<Self> {
        let history = History::load("drun")?;
        let mut apps = desktop::installed_apps()?;
        apps.sort_by_cached_key(|app| app.name.to_lowercase());
        apps.sort_by(|a, b| history.score(&b.id).total_cmp(&history.score(&a.id)));
        Ok(Self { apps, history })
    }

    fn app(&self, id: &str) -> Result<&App> {
        self.apps.iter().find(|app| app.id == id).context("that application is gone")
    }
}
