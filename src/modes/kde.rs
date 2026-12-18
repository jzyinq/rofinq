use anyhow::{Context, Result, bail};

use super::{Item, KDE, Mode, habit_bonus};
use crate::config::Config;
use crate::history::History;
use crate::icons;
use crate::kcm::{self, Page};
use crate::launch::Launch;
use crate::matcher::Matcher;

/// Opens pages of KDE's System Settings and Info Center.
pub struct KdeMode {
    /// Most used first, then by name.
    pages: Vec<Page>,
    history: History,
}

impl KdeMode {
    pub fn new() -> Result<Self> {
        let history = History::load(KDE)?;
        let mut pages = kcm::installed_pages();
        if pages.is_empty() {
            bail!("found no settings of KDE Plasma, which the mode {KDE:?} shows");
        }
        pages.sort_by_cached_key(|page| page.name.to_lowercase());
        pages.sort_by(|a, b| history.score(&b.id).total_cmp(&history.score(&a.id)));
        Ok(Self { pages, history })
    }

    fn page(&self, id: &str) -> Result<&Page> {
        self.pages.iter().find(|page| page.id == id).context("that page is gone")
    }
}

impl Mode for KdeMode {
    fn name(&self) -> &str {
        KDE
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
                    mode: KDE.to_owned(),
                    label: if page.info_center { "Info" } else { "Settings" }.to_owned(),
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
