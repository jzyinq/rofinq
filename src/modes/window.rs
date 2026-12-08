use anyhow::{Context, Result, bail};

use super::{Item, Mode};
use crate::config::Config;
use crate::icons;
use crate::matcher::Matcher;
use crate::windows::{self, Window};

pub struct WindowMode {
    windows: Vec<Window>,
}

impl WindowMode {
    pub fn new() -> Result<Self> {
        Ok(Self { windows: windows::list()? })
    }
}

impl Mode for WindowMode {
    fn name(&self) -> &str {
        "window"
    }

    fn prompt(&self) -> &str {
        "Switch to window…"
    }

    fn actions(&self) -> &'static [&'static str] {
        &["focus", "close"]
    }

    fn default_keys(&self) -> &'static [(&'static str, &'static str)] {
        &[("Enter", "focus"), ("Shift+Delete", "close")]
    }

    fn placeholders(&self) -> &'static [&'static str] {
        &["id", "title", "app_id", "pid"]
    }

    fn values(&self, id: &str) -> Result<Vec<String>> {
        let w = self.windows.iter().find(|w| w.id == id).context("that window is gone")?;
        Ok(vec![w.id.clone(), w.title.clone(), w.app_id.clone(), w.pid.to_string()])
    }

    fn search(&self, query: &str) -> Vec<(u32, Item)> {
        let mut matcher = Matcher::new(query);
        matcher
            .rank(&self.windows, |m, w| m.fuzzy(&format!("{} {}", w.app_id, w.title)))
            .into_iter()
            .map(|(score, w)| {
                let item = Item {
                    mode: self.name().to_owned(),
                    label: "Window".to_owned(),
                    id: w.id.clone(),
                    title: w.title.clone(),
                    subtitle: w.app_id.clone(),
                    icon: icons::or_fallback(&w.icon),
                };
                (score, item)
            })
            .collect()
    }

    /// Row 0 is the current window, so start on the previous one, like Alt+Tab.
    fn initial_row(&self) -> usize {
        usize::from(self.windows.len() > 1)
    }

    fn run(&mut self, action: &str, id: &str, _: &Config) -> Result<()> {
        match action {
            "focus" => windows::focus(id),
            "close" => windows::close(id),
            _ => bail!("unknown action {action:?}"),
        }
    }
}
