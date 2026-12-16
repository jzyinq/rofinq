pub mod custom;
pub mod drun;
pub mod run;
pub mod themes;
pub mod window;

use anyhow::{Context, Result, bail};

use crate::config::Config;
use crate::history::History;

pub const NAMES: [&str; 5] = ["window", "drun", "run", STDIN, THEMES];
/// Shows what is piped into rofinq.
pub const STDIN: &str = "stdin";
/// Chooses a theme.
pub const THEMES: &str = "themes";
/// What themes call several modes in one list.
pub const COMBI: &str = "combi";

/// `run` can match thousands of programs, and nobody scrolls that far.
pub const MAX_ITEMS: usize = 1000;

/// What to show, from the command line.
#[derive(Debug, Clone, Default)]
pub struct Request {
    pub modes: Vec<String>,
    pub prompt: Option<String>,
    /// The items for `stdin`.
    pub input: String,
}

impl Request {
    /// Without any mode, this shows windows and applications.
    pub fn parse(arguments: &[&str], config: &Config) -> Result<Self> {
        let mut request = Self::default();
        let mut arguments = arguments.iter();
        while let Some(argument) = arguments.next() {
            if *argument == "--prompt" {
                let prompt = arguments.next().context("--prompt needs a text")?;
                request.prompt = Some(prompt.to_string());
            } else if argument.starts_with('-') {
                bail!("unknown option {argument}");
            } else if request.modes.iter().any(|mode| mode == argument) {
                bail!("{argument} is there twice");
            } else if !config.modes().contains(argument) {
                bail!("unknown mode {argument:?}, use one or more of {:?}", config.modes());
            } else {
                request.modes.push(argument.to_string());
            }
        }
        if request.modes.is_empty() {
            request.modes.extend(["window", "drun"].map(String::from));
        }
        Ok(request)
    }

    pub fn reads_stdin(&self) -> bool {
        self.modes.iter().any(|mode| mode == STDIN)
    }
}

/// One row of the list.
#[derive(Debug, Clone)]
pub struct Item {
    /// The name of the mode it belongs to.
    pub mode: String,
    /// What the item is called in a list with several modes.
    pub label: String,
    pub id: String,
    pub title: String,
    pub subtitle: String,
    /// A name from the icon theme, or a path. Empty for none.
    pub icon: String,
}

/// Opens a mode and reads its items.
pub fn create(name: &str, request: &Request, config: &Config) -> Result<Box<dyn Mode>> {
    Ok(match name {
        "window" => Box::new(window::WindowMode::new()?),
        "drun" => Box::new(drun::DrunMode::new()?),
        "run" => Box::new(run::RunMode::new(config)?),
        STDIN => Box::new(custom::CustomMode::stdin(&request.input)),
        THEMES => Box::new(themes::ThemesMode::new(config)),
        _ => {
            let settings = config.modes.get(name).context("there is no such mode")?;
            Box::new(custom::CustomMode::new(name, settings, config)?)
        }
    })
}

/// Enough to decide between similar matches, not to beat a better one.
fn habit_bonus(history: &History, id: &str) -> u32 {
    (history.score(id).ln_1p() * 8.0).min(30.0) as u32
}

/// A source of items and what can be done with them.
pub trait Mode: Send {
    fn name(&self) -> &str;
    /// Search box placeholder.
    fn prompt(&self) -> &str;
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
    /// Whether an action happens while the overlay stays open, and changes how it looks.
    fn stays_open(&self, _action: &str) -> bool {
        false
    }
    fn run(&mut self, action: &str, id: &str, config: &Config) -> Result<()>;
}
