pub mod custom;
pub mod drun;
pub mod pages;
pub mod run;
pub mod theme;
pub mod window;

use anyhow::{Context, Result, bail};

use crate::config::Config;
use crate::history::History;
use crate::theme::{Kind, Look};

pub const NAMES: [&str; 7] = ["window", "drun", "run", KDE, GNOME, STDIN, THEME];
/// Opens the settings of KDE Plasma.
pub const KDE: &str = "kde";
/// Opens the settings of GNOME and its extensions.
pub const GNOME: &str = "gnome";
/// Shows what is piped into rofinq.
pub const STDIN: &str = "stdin";
/// Chooses a theme.
pub const THEME: &str = "theme";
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
    /// `theme layout` and `theme colors` list only those, `theme` both.
    pub theme_kind: Option<Kind>,
}

impl Request {
    /// Without any mode, this shows windows and applications.
    pub fn parse(arguments: &[&str], config: &Config) -> Result<Self> {
        let mut request = Self::default();
        let mut arguments = arguments.iter().peekable();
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
                if *argument == THEME {
                    request.theme_kind = match arguments.peek() {
                        Some(&&"layout") => Some(Kind::Layout),
                        Some(&&"colors") => Some(Kind::Colors),
                        _ => None,
                    };
                    if request.theme_kind.is_some() {
                        arguments.next();
                    }
                }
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
        KDE => Box::new(pages::PagesMode::kde()?),
        GNOME => Box::new(pages::PagesMode::gnome()?),
        STDIN => Box::new(custom::CustomMode::stdin(&request.input)),
        THEME => {
            let kinds = match request.theme_kind {
                Some(kind) => vec![kind],
                None => vec![Kind::Layout, Kind::Colors],
            };
            Box::new(theme::ThemeMode::new(config, &kinds))
        }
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
    /// Whether an action that stayed open has finished the job, so rofinq can close.
    fn finished(&self) -> bool {
        false
    }
    /// How rofinq looks while an item is selected, before anything is saved.
    fn look(&self, _id: &str) -> Option<Look> {
        None
    }
    fn run(&mut self, action: &str, id: &str, config: &Config) -> Result<()>;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_theme_kinds() {
        let config = Config::default();
        let parse = |args: &[&str]| Request::parse(args, &config).map(|r| (r.modes, r.theme_kind));
        assert_eq!(parse(&["theme", "colors"]).unwrap(), (vec![THEME.into()], Some(Kind::Colors)));
        assert_eq!(parse(&["theme", "layout"]).unwrap().1, Some(Kind::Layout));
        let both = parse(&["theme", "colors", "drun"]).unwrap();
        assert_eq!(both, (vec![THEME.into(), "drun".into()], Some(Kind::Colors)));
        assert_eq!(parse(&["theme"]).unwrap(), (vec![THEME.into()], None));
        assert_eq!(parse(&["theme", "drun"]).unwrap().0, vec![THEME.to_owned(), "drun".into()]);
        assert!(parse(&["colors"]).is_err());
    }
}
