//! What the overlay shows and what its keys do, independent of how it is drawn.

use anyhow::{Context, Result, bail};

use crate::config::{Action, Config, Keys};
use crate::launch::Launch;
use crate::modes::{self, Item, MAX_ITEMS, Mode, Request};
use crate::render::View;
use crate::template;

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
    /// A problem to show to the user, such as a broken config.
    error: Option<String>,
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
        errors.extend(theme_error);
        if sources.is_empty() {
            bail!(errors.join("\n"));
        }
        let mut session = Self {
            sources,
            config,
            prompt: request.prompt.clone(),
            error: Some(errors.join(" ")).filter(|e| !e.is_empty()),
            query: String::new(),
            caret: 0,
            items: Vec::new(),
            selected: 0,
            first: 0,
            page: 1,
            columns: 1,
        };
        let step = std::time::Instant::now();
        session.search();
        crate::timing("first search", step);
        Ok(session)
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
            return if self.items.is_empty() { Outcome::Nothing } else { Outcome::Run(key.into()) };
        }
        let page = self.page as isize;
        match key {
            "Escape" => return Outcome::Cancel,
            "Ctrl+V" | "Shift+Insert" => return Outcome::Paste,
            "Up" => self.scroll(-1),
            "Down" => self.scroll(1),
            "PageUp" => self.step(-page),
            "PageDown" => self.step(page),
            // Nothing else uses these, and with columns there has to be a way sideways.
            "Tab" => self.step(1),
            "Shift+Tab" => self.step(-1),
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
}
