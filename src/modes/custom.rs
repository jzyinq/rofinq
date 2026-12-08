//! Lists that the user provides: modes from the config, and `stdin`.

use std::io::{Read, Write};
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

use anyhow::{Context, Result, anyhow, bail};
use serde::Deserialize;

use super::{Item, MAX_ITEMS, Mode, STDIN};
use crate::config::{Config, expand_home};
use crate::launch::{self, Launch};
use crate::matcher::Matcher;
use crate::template;

/// How long a `list` command may take.
const TIMEOUT: Duration = Duration::from_secs(5);

/// A `[modes.<name>]` section.
#[derive(Debug, Clone, Default, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Settings {
    items: Option<Vec<Entry>>,
    /// A command that prints the items.
    list: Option<String>,
    prompt: Option<String>,
    /// The tag in a list with several modes.
    label: Option<String>,
    /// For items without one.
    icon: String,
}

impl Settings {
    pub fn check(&self) -> Result<()> {
        if self.items.is_some() == self.list.is_some() {
            bail!("set either `items` or `list`");
        }
        for entry in self.items.iter().flatten() {
            if let Some(exec) = &entry.details().exec {
                template::split(exec)?;
            }
        }
        self.list.as_deref().map_or(Ok(()), |list| template::split(list).map(drop))
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(
    untagged,
    expecting = "expected a title or { title, subtitle, icon, value, exec, terminal }"
)]
enum Entry {
    Title(String),
    Details(Details),
}

/// Also what a line of JSON can contain.
#[derive(Debug, Clone, Default, PartialEq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Details {
    title: String,
    #[serde(default)]
    subtitle: String,
    #[serde(default)]
    icon: String,
    /// What commands get as `{value}`, and what `print` prints. The title if not set.
    value: Option<String>,
    exec: Option<String>,
    #[serde(default)]
    terminal: bool,
}

impl Entry {
    fn details(&self) -> Details {
        match self {
            Self::Title(title) => Details { title: title.clone(), ..Default::default() },
            Self::Details(details) => details.clone(),
        }
    }
}

/// One item per line: a JSON object, or just the title.
fn parse(text: &str) -> Vec<Details> {
    let parse = |line: &str| {
        let details = line.starts_with('{').then(|| serde_json::from_str(line).ok()).flatten();
        details.unwrap_or_else(|| Details { title: line.to_owned(), ..Default::default() })
    };
    text.lines().filter(|line| !line.trim().is_empty()).map(parse).collect()
}

pub struct CustomMode {
    name: String,
    label: String,
    prompt: String,
    icon: String,
    entries: Vec<Details>,
}

impl CustomMode {
    pub fn new(name: &str, settings: &Settings, config: &Config) -> Result<Self> {
        let entries = match (&settings.items, &settings.list) {
            (Some(items), _) => items.iter().map(Entry::details).collect(),
            (None, Some(list)) => parse(&output(list, config)?),
            (None, None) => Vec::new(),
        };
        let label = settings.label.clone().unwrap_or_else(|| name[..1].to_uppercase() + &name[1..]);
        Ok(Self {
            name: name.to_owned(),
            prompt: settings.prompt.clone().unwrap_or_else(|| format!("{label}…")),
            label,
            icon: settings.icon.clone(),
            entries,
        })
    }

    /// Shows lines that were piped into rofinq.
    pub fn stdin(text: &str) -> Self {
        Self {
            name: STDIN.into(),
            label: "Item".into(),
            prompt: "Choose…".into(),
            icon: String::new(),
            entries: parse(text),
        }
    }

    fn entry(&self, id: &str) -> Result<&Details> {
        id.parse().ok().and_then(|i: usize| self.entries.get(i)).context("that item is gone")
    }
}

impl Mode for CustomMode {
    fn name(&self) -> &str {
        &self.name
    }

    fn prompt(&self) -> &str {
        &self.prompt
    }

    fn actions(&self) -> &'static [&'static str] {
        &["run", "run-in-terminal", "print"]
    }

    fn default_keys(&self) -> &'static [(&'static str, &'static str)] {
        if self.name == STDIN { &[("Enter", "print")] } else { &[("Enter", "run")] }
    }

    fn placeholders(&self) -> &'static [&'static str] {
        &["title", "subtitle", "value"]
    }

    fn values(&self, id: &str) -> Result<Vec<String>> {
        let entry = self.entry(id)?;
        let value = entry.value.as_ref().unwrap_or(&entry.title);
        Ok(vec![entry.title.clone(), entry.subtitle.clone(), value.clone()])
    }

    fn search(&self, query: &str) -> Vec<(u32, Item)> {
        let mut matcher = Matcher::new(query);
        let entries: Vec<(usize, &Details)> = self.entries.iter().enumerate().collect();
        let ranked = matcher.rank(&entries, |m, (_, entry)| {
            match (m.fuzzy(&entry.title), m.substring(&entry.subtitle)) {
                (Some(title), other) => Some((title + 20).max(other.unwrap_or(0))),
                (None, other) => other,
            }
        });
        let item = |(score, (id, entry)): (u32, &(usize, &Details))| {
            let icon = if entry.icon.is_empty() { &self.icon } else { &entry.icon };
            let item = Item {
                mode: self.name.clone(),
                label: self.label.clone(),
                id: id.to_string(),
                title: entry.title.clone(),
                subtitle: entry.subtitle.clone(),
                icon: expand_home(icon).to_string_lossy().into_owned(),
            };
            (score, item)
        };
        ranked.into_iter().take(MAX_ITEMS).map(item).collect()
    }

    fn run(&mut self, action: &str, id: &str, config: &Config) -> Result<()> {
        let entry = self.entry(id)?;
        if action == "print" {
            let value = entry.value.as_ref().unwrap_or(&entry.title);
            return Ok(writeln!(std::io::stdout(), "{value}")?);
        }
        let exec = entry.exec.as_ref().with_context(|| {
            let (title, name) = (&entry.title, &self.name);
            format!(
                "{title:?} has no `exec`. Add one, or set a command for the key in [keys.{name}]"
            )
        })?;
        let terminal = entry.terminal || action == "run-in-terminal";
        Launch { id: &self.name, command: template::split(exec)?, terminal, dir: None }
            .start(config)
            .with_context(|| format!("running {}", entry.title))
    }
}

/// What a `list` command prints.
fn output(command: &str, config: &Config) -> Result<String> {
    let arguments = template::split(command)?;
    let search_path = config.search_path();
    let program = launch::find(&arguments[0], &search_path)
        .with_context(|| format!("{} is not installed", arguments[0]))?;
    let home = std::env::var_os("HOME").unwrap_or_else(|| "/".into());
    let mut child = Command::new(program)
        .args(&arguments[1..])
        .env("PATH", search_path)
        .current_dir(Path::new(&home))
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .with_context(|| command.to_owned())?;

    let (sender, receiver) = mpsc::channel();
    let read = |pipe: Option<Box<dyn Read + Send>>, is_output: bool| {
        let sender = sender.clone();
        std::thread::spawn(move || {
            let mut bytes = Vec::new();
            let _ = pipe.map(|mut pipe| pipe.read_to_end(&mut bytes));
            let _ = sender.send((is_output, String::from_utf8_lossy(&bytes).into_owned()));
        });
    };
    read(child.stdout.take().map(|pipe| Box::new(pipe) as _), true);
    read(child.stderr.take().map(|pipe| Box::new(pipe) as _), false);
    let (mut text, mut errors) = (String::new(), String::new());
    for _ in 0..2 {
        let Ok((is_output, part)) = receiver.recv_timeout(TIMEOUT) else {
            let _ = child.kill();
            return Err(anyhow!("{command:?} took more than {} seconds", TIMEOUT.as_secs()));
        };
        *(if is_output { &mut text } else { &mut errors }) = part;
    }
    let status = child.wait()?;
    if !status.success() {
        bail!("{command:?} failed ({status}): {}", errors.trim());
    }
    Ok(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines() {
        let lines = "plain\n\n{\"title\": \"A\", \"value\": \"b\"}\n{not json}\n  indented";
        let parsed = parse(lines);
        let titles: Vec<_> = parsed.iter().map(|d| d.title.as_str()).collect();
        assert_eq!(titles, ["plain", "A", "{not json}", "  indented"]);
        assert_eq!(parsed[1].value.as_deref(), Some("b"));
    }

    #[test]
    fn reads_commands() {
        let config = Config::default();
        assert_eq!(output("printf 'a\\nb'", &config).unwrap(), "a\nb");
        let error = output("sh -c 'echo oops >&2; exit 3'", &config).unwrap_err().to_string();
        assert!(error.contains("oops"), "{error}");
    }
}
