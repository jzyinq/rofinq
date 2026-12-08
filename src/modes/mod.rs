pub mod drun;
pub mod run;
pub mod window;

use anyhow::{Result, bail};

use crate::config::Config;
use crate::history::History;

pub const NAMES: [&str; 3] = ["window", "drun", "run"];
/// What themes call several modes in one list.
pub const COMBI: &str = "combi";
/// The classes that themes can use.
pub const CLASSES: [&str; 4] = ["window", "drun", "run", COMBI];

/// Checks the modes to show together. None means the window switcher.
pub fn parse(names: &[&str]) -> Result<Vec<&'static str>> {
    let mut modes = Vec::new();
    for name in names {
        let Some(mode) = NAMES.iter().find(|n| *n == name) else {
            bail!("unknown mode {name:?}, use one or more of {NAMES:?}");
        };
        if modes.contains(mode) {
            bail!("{name} is there twice");
        }
        modes.push(*mode);
    }
    Ok(if modes.is_empty() { vec![NAMES[0]] } else { modes })
}

/// One row of the list.
#[derive(Debug, Clone)]
pub struct Item {
    /// The name of the mode it belongs to.
    pub mode: &'static str,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    /// A name from the icon theme, or a path.
    pub icon: String,
}

/// What an item is called in a list with several modes.
pub fn label(mode: &str) -> &'static str {
    match mode {
        "window" => "Window",
        "drun" => "App",
        _ => "Command",
    }
}

/// Opens a mode and reads its items.
pub fn create(name: &str, config: &Config) -> Result<Box<dyn Mode>> {
    Ok(match name {
        "window" => Box::new(window::WindowMode::new()?),
        "drun" => Box::new(drun::DrunMode::new()?),
        "run" => Box::new(run::RunMode::new(config)?),
        _ => bail!("unknown mode {name:?}, use one of {NAMES:?}"),
    })
}

/// Enough to decide between similar matches, not to beat a better one.
fn habit_bonus(history: &History, id: &str) -> u32 {
    (history.score(id).ln_1p() * 8.0).min(30.0) as u32
}

/// A source of items and what can be done with them.
pub trait Mode: Send {
    fn name(&self) -> &'static str;
    /// Search box placeholder.
    fn prompt(&self) -> &'static str;
    /// Names usable in the config.
    fn actions(&self) -> &'static [&'static str];
    /// Key and action pairs. Keys are written as `normalize_key` returns them.
    fn default_keys(&self) -> &'static [(&'static str, &'static str)];
    /// Names that custom commands can use as `{name}`.
    fn placeholders(&self) -> &'static [&'static str];
    /// The values of `placeholders` for an item, in the same order.
    fn values(&self, id: &str) -> Result<Vec<String>>;
    /// Matching items, best first, with scores that are comparable between modes.
    fn search(&self, query: &str) -> Vec<(u32, Item)>;
    /// The row to preselect when nothing has been typed.
    fn initial_row(&self) -> usize {
        0
    }
    fn run(&mut self, action: &str, id: &str, config: &Config) -> Result<()>;
}
