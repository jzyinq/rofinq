use anyhow::{Context, Result, bail};

use super::{GNOME, Item, KDE, Mode, habit_bonus};
use crate::config::Config;
use crate::desktop::App;
use crate::gnome_pages;
use crate::history::History;
use crate::icons;
use crate::kcm;
use crate::launch::Launch;
use crate::matcher::Matcher;

/// A page of the desktop's settings.
#[derive(Debug, Clone, PartialEq)]
pub struct Page {
    /// Such as `kcm_nightlight`.
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    /// Other text to find the page by: untranslated name, description, keywords.
    pub search_text: String,
    pub command: Vec<String>,
    /// What it is called in a list with several modes.
    pub label: &'static str,
}

impl Default for Page {
    fn default() -> Self {
        let [id, name, description, icon, search_text] = Default::default();
        let command = Vec::new();
        Self { id, name, description, icon, search_text, command, label: "Settings" }
    }
}

impl From<App> for Page {
    fn from(app: App) -> Self {
        Self {
            id: app.id,
            name: app.name,
            description: app.description,
            icon: app.icon,
            search_text: app.search_text,
            command: app.command,
            ..Self::default()
        }
    }
}

/// Opens the settings of KDE Plasma or GNOME.
pub struct PagesMode {
    name: &'static str,
    /// Most used first, then by name.
    pages: Vec<Page>,
    history: History,
}

impl PagesMode {
    pub fn kde() -> Result<Self> {
        Self::new(KDE, "KDE Plasma", kcm::installed_pages())
    }

    pub fn gnome() -> Result<Self> {
        Self::new(GNOME, "GNOME", gnome_pages::installed_pages())
    }

    fn new(name: &'static str, desktop: &str, mut pages: Vec<Page>) -> Result<Self> {
        let history = History::load(name)?;
        if pages.is_empty() {
            bail!("found no settings of {desktop}, which the mode {name:?} shows");
        }
        pages.sort_by_cached_key(|page| page.name.to_lowercase());
        pages.sort_by(|a, b| history.score(&b.id).total_cmp(&history.score(&a.id)));
        Ok(Self { name, pages, history })
    }

    fn page(&self, id: &str) -> Result<&Page> {
        self.pages.iter().find(|page| page.id == id).context("that page is gone")
    }
}

impl Mode for PagesMode {
    fn name(&self) -> &str {
        self.name
    }

    fn prompt(&self) -> &str {
        "Search settings…"
    }

    fn actions(&self) -> &'static [&'static str] {
        &["open"]
    }

    fn default_keys(&self) -> &'static [(&'static str, &'static str)] {
        &[("Enter", "open")]
    }

    fn placeholders(&self) -> &'static [&'static str] {
        &["id", "name"]
    }

    fn values(&self, id: &str) -> Result<Vec<String>> {
        let page = self.page(id)?;
        Ok(vec![page.id.clone(), page.name.clone()])
    }

    fn search(&self, query: &str) -> Vec<(u32, Item)> {
        let mut matcher = Matcher::new(query);
        matcher
            .rank(&self.pages, |m, page| {
                // As for applications, so that both rank well in one list.
                let score = match (m.fuzzy(&page.name), m.substring(&page.search_text)) {
                    (Some(name), other) => (name + 20).max(other.unwrap_or(0)),
                    (None, other) => other?,
                };
                Some(score + habit_bonus(&self.history, &page.id))
            })
            .into_iter()
            .map(|(score, page)| {
                let item = Item {
                    mode: self.name.to_owned(),
                    label: page.label.to_owned(),
                    id: page.id.clone(),
                    title: page.name.clone(),
                    subtitle: page.description.clone(),
                    icon: icons::or_fallback(&page.icon),
                };
                (score, item)
            })
            .collect()
    }

    fn run(&mut self, action: &str, id: &str, config: &Config) -> Result<()> {
        if action != "open" {
            bail!("unknown action {action:?}");
        }
        let page = self.page(id)?;
        Launch { id, command: page.command.clone(), terminal: false, dir: None }
            .start(config)
            .with_context(|| format!("opening {}", page.name))?;
        self.history.record(id)
    }
}
