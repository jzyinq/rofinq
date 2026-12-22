//! What the overlay shows and what its keys do, independent of how it is drawn.

use anyhow::{Context, Result, bail};

use crate::config::{Action, Config, Keys};
use crate::css::Stylesheet;
use crate::launch::Launch;
use crate::modes::{self, Item, MAX_ITEMS, Mode, Request};
use crate::render::View;
use crate::{template, theme};

/// With several modes, how much a match counts for each mode that comes after its own.
/// Enough to rank an open window above its app, but not a poor match above a good one.
const ORDER_BONUS: u32 = 50;

/// A mode and its keys.
struct Source {
    mode: Box<dyn Mode>,
    keys: Keys,
}

pub struct Session {
    /// In the order they were asked for.
    sources: Vec<Source>,
    config: Config,
    /// Replaces the one of the mode.
    prompt: Option<String>,
    /// Problems to show to the user, such as a broken config.
    errors: Vec<String>,
    /// Kept apart, because applying another theme can solve it.
    theme_error: Option<String>,
    /// Both of them.
    error: Option<String>,
    /// A mode is done while rofinq is still open, such as the theme picker after
    /// saving.
    pub finished: bool,
    /// The look on screen, as the config or a selected theme item asks for it.
    shown: theme::Look,
    query: String,
    /// Byte offset in `query`.
    caret: usize,
    items: Vec<Item>,
    selected: usize,
    /// What the last frame showed.
    pub first: usize,
    pub page: usize,
    pub columns: usize,
}

/// What the overlay has to do after a key.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Nothing,
    Redraw,
    Paste,
    Cancel,
    /// Close, then call `run` with this key.
    Run(String),
    /// Call `apply` with this key, and stay open.
    Apply(String),
}

impl Session {
    /// Mistakes must not lock the user out, so this shows whatever works.
    pub fn open(
        request: &Request,
        config: &Result<Config>,
        theme_error: Option<String>,
    ) -> Result<Self> {
        let mut errors: Vec<String> = config.as_ref().err().map(describe).into_iter().collect();
        let config = config.as_ref().ok().cloned().unwrap_or_default();
        let mut sources = Vec::new();
        for name in &request.modes {
            let step = std::time::Instant::now();
            let mode = modes::create(name, request, &config);
            crate::timing(&format!("mode {name} read"), step);
            match mode {
                Ok(mode) => {
                    let keys = config.keys(&*mode).or_else(|e| {
                        errors.push(describe(&e));
                        Config::default().keys(&*mode)
                    })?;
                    sources.push(Source { mode, keys });
                }
                Err(e) => errors.push(format!("{name}: {e:#}")),
            }
        }
        if sources.is_empty() {
            bail!(errors.iter().chain(&theme_error).cloned().collect::<Vec<_>>().join("\n"));
        }
        let shown = theme::Look::from(&config);
        let mut session = Self {
            sources,
            config,
            prompt: request.prompt.clone(),
            errors,
            theme_error,
            error: None,
            shown,
            finished: false,
            query: String::new(),
            caret: 0,
            items: Vec::new(),
            selected: 0,
            first: 0,
            page: 1,
            columns: 1,
        };
        session.join_errors();
        let step = std::time::Instant::now();
        session.search();
        crate::timing("first search", step);
        Ok(session)
    }

    fn join_errors(&mut self) {
        let all: Vec<&String> = self.errors.iter().chain(&self.theme_error).collect();
        self.error =
            (!all.is_empty()).then(|| all.iter().map(|e| e.as_str()).collect::<Vec<_>>().join(" "));
    }

    /// How much larger to draw on a screen of this logical size.
    pub fn zoom(&self, screen: (u32, u32)) -> f32 {
        self.config.zoom(screen)
    }

    pub fn view(&self) -> View<'_> {
        let (mode, prompt) = match &self.sources[..] {
            [source] => (source.mode.name(), source.mode.prompt()),
            _ => (modes::COMBI, "Search…"),
        };
        View {
            mode,
            prompt: self.prompt.as_deref().unwrap_or(prompt),
            error: self.error.as_deref(),
            query: &self.query,
            caret: self.caret,
            items: &self.items,
            selected: self.selected,
            first: self.first,
            legend: self.legend(),
        }
    }

    /// The keys that work on the selected item, and what they do.
    fn legend(&self) -> Vec<(String, String)> {
        let Some(item) = self.items.get(self.selected) else { return Vec::new() };
        let source = self.sources.iter().find(|s| s.mode.name() == item.mode);
        let keys = source.into_iter().flat_map(|s| &s.keys);
        let mut legend: Vec<_> = keys.map(|(key, a)| (key.clone(), a.label())).collect();
        // The usual ones first, the others by name.
        legend.sort_by_key(|(key, _)| match key.as_str() {
            "Enter" => 0,
            "Shift+Enter" => 1,
            _ => 2,
        });
        legend
    }

    fn search(&mut self) {
        let blank = self.query.trim().is_empty();
        let mut found = Vec::new();
        for (i, source) in self.sources.iter().enumerate() {
            let bonus = (self.sources.len() - 1 - i) as u32 * ORDER_BONUS;
            let items = source.mode.search(&self.query).into_iter().take(MAX_ITEMS);
            found.extend(items.map(|(score, item)| (score + bonus, item)));
        }
        // Without a query the modes stay in order, one after the other. A single
        // mode has already sorted its items.
        if !blank && self.sources.len() > 1 {
            found.sort_by_key(|(score, _)| std::cmp::Reverse(*score));
        }
        self.items = found.into_iter().map(|(_, item)| item).collect();
        let initial = if blank { self.sources[0].mode.initial_row() } else { 0 };
        self.selected = initial.min(self.items.len().saturating_sub(1));
        self.first = 0;
    }

    pub fn select(&mut self, item: usize) {
        self.selected = item;
    }

    pub fn scroll(&mut self, lines: isize) {
        self.step(lines * self.columns as isize);
    }

    /// Up and Down keep the column, and do nothing past the first or last line.
    fn vertical(&mut self, lines: isize) {
        let columns = self.columns.max(1);
        let last = self.items.len().saturating_sub(1);
        let line = (self.selected / columns).checked_add_signed(lines);
        if let Some(line) = line.filter(|line| *line <= last / columns) {
            self.selected = (line * columns + self.selected % columns).min(last);
        }
    }

    fn step(&mut self, by: isize) {
        let last = self.items.len().saturating_sub(1);
        self.selected = self.selected.saturating_add_signed(by).min(last);
    }

    pub fn insert(&mut self, text: &str) {
        let text: String = text.chars().filter(|c| !c.is_control()).collect();
        self.query.insert_str(self.caret, &text);
        self.caret += text.len();
        self.search();
    }

    fn remove(&mut self, from: usize, to: usize) {
        if from < to {
            self.query.replace_range(from..to, "");
            self.caret = from;
            self.search();
        }
    }

    /// The caret position one character or word to the left.
    fn left(&self, word: bool) -> usize {
        let before = &self.query[..self.caret];
        if word {
            let trimmed = before.trim_end();
            trimmed
                .rfind(char::is_whitespace)
                .map_or(0, |i| i + trimmed[i..].chars().next().map_or(0, char::len_utf8))
        } else {
            before.char_indices().next_back().map_or(0, |(i, _)| i)
        }
    }

    fn right(&self, word: bool) -> usize {
        let after = &self.query[self.caret..];
        if word {
            let start = after.len() - after.trim_start().len();
            self.caret + after[start..].find(char::is_whitespace).map_or(after.len(), |i| start + i)
        } else {
            self.caret + after.chars().next().map_or(0, char::len_utf8)
        }
    }

    /// Handles a key, named as by `normalize_key`, and the text it types.
    pub fn press(&mut self, key: &str, text: Option<&str>) -> Outcome {
        if self.has_key(key) {
            return if self.items.is_empty() {
                Outcome::Nothing
            } else if self.stays_open(key) {
                Outcome::Apply(key.into())
            } else {
                Outcome::Run(key.into())
            };
        }
        let page = self.page as isize;
        match key {
            "Escape" => return Outcome::Cancel,
            "Ctrl+V" | "Shift+Insert" => return Outcome::Paste,
            "Up" => self.vertical(-1),
            "Down" => self.vertical(1),
            "PageUp" => self.step(-page),
            "PageDown" => self.step(page),
            // Nothing else uses these, and with columns there has to be a way sideways.
            "Tab" => self.step(1),
            "Shift+Tab" => self.step(-1),
            // In a grid, they move sideways. Home, End and Ctrl move the caret.
            "Left" if self.columns > 1 => self.step(-1),
            "Right" if self.columns > 1 => self.step(1),
            "Left" => self.caret = self.left(false),
            "Right" => self.caret = self.right(false),
            "Ctrl+Left" => self.caret = self.left(true),
            "Ctrl+Right" => self.caret = self.right(true),
            "Home" | "Ctrl+A" => self.caret = 0,
            "End" | "Ctrl+E" => self.caret = self.query.len(),
            "Backspace" | "Shift+Backspace" => self.remove(self.left(false), self.caret),
            "Ctrl+Backspace" | "Ctrl+W" => self.remove(self.left(true), self.caret),
            "Delete" => self.remove(self.caret, self.right(false)),
            "Ctrl+Delete" => self.remove(self.caret, self.right(true)),
            "Ctrl+U" => self.remove(0, self.query.len()),
            _ => match text.filter(|t| t.chars().any(|c| !c.is_control())) {
                Some(text) => self.insert(text),
                None => return Outcome::Nothing,
            },
        }
        Outcome::Redraw
    }

    /// Does what a key is bound to, with the selected item.
    pub fn run(&mut self, key: &str) -> Result<()> {
        let Item { mode, id, .. } = self.items.get(self.selected).context("nothing is selected")?;
        let source = self.sources.iter_mut().find(|s| s.mode.name() == *mode);
        let Source { mode, keys } = source.context("unknown mode")?;
        let action = keys.get(key).with_context(|| format!("{key} is not bound"))?;
        match action {
            Action::Mode(action) => mode.run(action, id, &self.config),
            Action::Exec { command, .. } => {
                let (names, values) = (mode.placeholders(), mode.values(id)?);
                let value =
                    |name: &str| names.iter().position(|n| *n == name).map(|i| values[i].clone());
                let command: Vec<String> =
                    command.iter().map(|a| template::fill(a, value)).collect::<Result<_>>()?;
                Launch { id: "custom", command, terminal: false, dir: None }
                    .start(&self.config)
                    .with_context(|| key.to_owned())
            }
        }
    }

    fn stays_open(&self, key: &str) -> bool {
        let Some(item) = self.items.get(self.selected) else { return false };
        let source = self.sources.iter().find(|s| s.mode.name() == item.mode);
        source.is_some_and(|s| match s.keys.get(key) {
            Some(Action::Mode(action)) => s.mode.stays_open(action),
            _ => false,
        })
    }

    /// Does what a key is bound to while the overlay is open, such as going on to the
    /// next list, and returns the look of what is selected then. On failure, nothing
    /// changes but the error.
    pub fn apply(&mut self, key: &str) -> Option<Stylesheet> {
        let mode = self.items.get(self.selected).map(|item| item.mode.clone());
        if let Err(e) = self.run(key) {
            self.theme_error = Some(describe(&e));
            self.join_errors();
            return None;
        }
        let source = self.sources.iter().find(|s| Some(s.mode.name()) == mode.as_deref());
        if source.is_some_and(|s| s.mode.finished()) {
            self.finished = true;
            return None;
        }
        // A new list, so start from its top.
        self.query.clear();
        self.caret = 0;
        self.search();
        self.selected = 0;
        self.preview()
    }

    /// The stylesheet of the selected item's look, if it differs from the one on
    /// screen. Nothing is saved. What does not load is left out, with the error.
    pub fn preview(&mut self) -> Option<Stylesheet> {
        let item = self.items.get(self.selected)?;
        let source = self.sources.iter().find(|s| s.mode.name() == item.mode)?;
        let look = source.mode.look(&item.id)?;
        if look == self.shown {
            return None;
        }
        let (sheet, error) = theme::load_or_default(&look, &self.config);
        self.shown = look;
        self.theme_error = error;
        self.join_errors();
        Some(sheet)
    }

    /// Whether a key does something with the selected item. Without one, whether
    /// it could.
    pub fn has_key(&self, key: &str) -> bool {
        let selected = self.items.get(self.selected).map(|item| item.mode.as_str());
        let mut sources = self.sources.iter();
        sources.any(|s| selected.is_none_or(|m| m == s.mode.name()) && s.keys.contains_key(key))
    }
}

fn describe(error: &anyhow::Error) -> String {
    format!("{error:#}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn edits_the_query() {
        let request = Request { modes: vec!["run".into()], ..Default::default() };
        let mut session = Session::open(&request, &Ok(Config::default()), None).unwrap();
        let mut press = |keys: &[&str]| {
            for key in keys {
                let text = Some(*key).filter(|k| k.chars().count() == 1);
                session.press(key, text);
            }
            (session.query.clone(), session.caret)
        };
        assert_eq!(press(&["a", "ż", " ", "b", "c"]), ("aż bc".into(), 6));
        assert_eq!(press(&["Ctrl+Left", "Left", "Backspace"]), ("a bc".into(), 1));
        assert_eq!(press(&["Ctrl+Right", "x"]), ("a bcx".into(), 5));
        assert_eq!(press(&["Ctrl+Backspace", "Home", "Delete"]), (" ".into(), 0));
        assert_eq!(press(&["Ctrl+Delete", "Backspace", "Delete", "Right"]), ("".into(), 0));
    }

    #[test]
    fn moves_in_a_grid() {
        let input = "a\nb\nc\nd\ne\nf\ng".into();
        let request = Request { modes: vec!["stdin".into()], input, ..Default::default() };
        let mut session = Session::open(&request, &Ok(Config::default()), None).unwrap();
        session.columns = 3;
        // a b c
        // d e f
        // g
        let mut press = |keys: &[&str]| {
            keys.iter()
                .map(|key| (session.press(key, None), session.selected).1)
                .collect::<Vec<_>>()
        };
        assert_eq!(press(&["Up", "Left", "Down", "Down", "Down", "Right"]), [0, 0, 3, 6, 6, 6]);
        assert_eq!(press(&["Left", "Up", "Right", "Right", "Down"]), [5, 2, 3, 4, 6]);
    }
}
