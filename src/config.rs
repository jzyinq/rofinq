//! `~/.config/rofinq/config.toml`, re-read every time the overlay opens.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::path::PathBuf;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use crate::modes::custom::Settings;
use crate::modes::{self, Mode};
use crate::template;

/// Names with another meaning on the command line or in themes.
// `layout` and `colors` follow `theme` on the command line.
const RESERVED: [&str; 5] =
    [modes::COMBI, "windows", "install-gnome-extension", "layout", "colors"];

#[derive(Debug, Clone, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct Config {
    /// A built-in layout, the name of a file in `~/.config/rofinq/layouts`, or a path.
    pub layout: Option<String>,
    /// The same for colors, in `~/.config/rofinq/colors`.
    pub colors: Option<String>,
    /// Your own CSS on top of both, in `~/.config/rofinq/themes`, or a path.
    pub theme: Option<String>,
    /// Plasma's icon theme if not set.
    pub icon_theme: Option<String>,
    /// The screen height that sizes are made for. Everything grows on taller screens.
    scale_from_height: Option<u32>,
    /// Command that runs its arguments in a terminal, such as `["konsole", "-e"]`.
    pub terminal: Option<Vec<String>>,
    /// Directories to search for programs, besides the session's `$PATH`.
    extra_path: Vec<String>,
    /// The user's own modes.
    pub modes: BTreeMap<String, Settings>,
    /// Mode name -> key -> action.
    keys: BTreeMap<String, BTreeMap<String, KeySetting>>,
}

impl Default for Config {
    fn default() -> Self {
        Self {
            layout: None,
            colors: None,
            theme: None,
            icon_theme: None,
            scale_from_height: None,
            terminal: None,
            extra_path: vec!["~/.local/bin".into()],
            modes: BTreeMap::new(),
            keys: BTreeMap::new(),
        }
    }
}

#[derive(Debug, Clone, Deserialize)]
#[serde(untagged, expecting = "expected an action name or { exec = \"command\" }")]
enum KeySetting {
    Action(String),
    Custom(Custom),
}

#[derive(Debug, Clone, Deserialize)]
#[serde(deny_unknown_fields)]
struct Custom {
    exec: String,
    /// Shown in the legend. The name of the program if not set.
    label: Option<String>,
}

/// What a key does.
#[derive(Debug, Clone, PartialEq)]
pub enum Action {
    /// One of the mode's own actions.
    Mode(String),
    /// A custom command. Its arguments can contain placeholders.
    Exec { command: Vec<String>, label: String },
}

pub type Keys = BTreeMap<String, Action>;

impl Config {
    pub fn load() -> Result<Self> {
        let path = path()?;
        match std::fs::read_to_string(&path) {
            Ok(text) => Self::parse(&text).with_context(|| path.display().to_string()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Self::default()),
            Err(e) => Err(e).with_context(|| path.display().to_string()),
        }
    }

    fn parse(text: &str) -> Result<Self> {
        let config: Self = toml::from_str(text)?;
        if config.terminal.as_ref().is_some_and(Vec::is_empty) {
            bail!("`terminal` is empty");
        }
        if config.scale_from_height == Some(0) {
            bail!("`scale_from_height` is 0, use the height of a screen, such as 1080");
        }
        for (name, settings) in &config.modes {
            let is_plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-';
            if !name.starts_with(|c: char| c.is_ascii_lowercase()) || !name.chars().all(is_plain) {
                bail!("[modes.{name}]: names consist of a-z, 0-9 and -, and start with a letter");
            }
            if modes::NAMES.contains(&name.as_str()) || RESERVED.contains(&name.as_str()) {
                bail!("[modes.{name}]: rofinq uses this name itself, choose another one");
            }
            settings.check().with_context(|| format!("[modes.{name}]"))?;
        }
        if let Some(mode) = config.keys.keys().find(|mode| !config.modes().contains(&mode.as_str()))
        {
            bail!("[keys.{mode}]: unknown mode, use one of {:?}", config.modes());
        }
        Ok(config)
    }

    /// The names of all modes.
    pub fn modes(&self) -> Vec<&str> {
        modes::NAMES.into_iter().chain(self.modes.keys().map(String::as_str)).collect()
    }

    /// The classes that themes can use.
    pub fn classes(&self) -> Vec<&str> {
        let mut classes = self.modes();
        classes.push(modes::COMBI);
        classes
    }

    /// The default keys of a mode, overridden by the configured ones.
    pub fn keys(&self, mode: &dyn Mode) -> Result<Keys> {
        let defaults = mode.default_keys().iter();
        let mut keys: Keys = defaults
            .map(|(key, action)| (key.to_string(), Action::Mode(action.to_string())))
            .collect();
        for (key, setting) in self.keys.get(mode.name()).into_iter().flatten() {
            let context = || format!("[keys.{}] {key}", mode.name());
            let normalized = normalize_key(key).with_context(context)?;
            match Action::new(setting, mode).with_context(context)? {
                Some(action) => keys.insert(normalized, action),
                None => keys.remove(&normalized),
            };
        }
        Ok(keys)
    }

    /// How much larger to draw on a screen of this logical size.
    pub fn zoom(&self, (width, height): (u32, u32)) -> f32 {
        // The shorter side, so that the window still fits on an upright screen.
        self.scale_from_height
            .map_or(1.0, |from| (width.min(height) as f32 / from as f32).clamp(1.0, 4.0))
    }

    /// `$PATH` followed by the configured extra directories.
    pub fn search_path(&self) -> OsString {
        let path = std::env::var_os("PATH").unwrap_or_default();
        let mut dirs: Vec<PathBuf> = std::env::split_paths(&path).collect();
        for dir in self.extra_path.iter().map(|dir| expand_home(dir)) {
            if !dirs.contains(&dir) {
                dirs.push(dir);
            }
        }
        std::env::join_paths(dirs).unwrap_or(path)
    }
}

impl Action {
    /// What the legend calls it: `launch-in-terminal` -> `Launch in terminal`.
    pub fn label(&self) -> String {
        match self {
            Self::Mode(name) => {
                let name = if name == "focus" { "switch" } else { name };
                name[..1].to_uppercase() + &name[1..].replace('-', " ")
            }
            Self::Exec { label, .. } => label.clone(),
        }
    }

    /// `None` means that the key is turned off.
    fn new(setting: &KeySetting, mode: &dyn Mode) -> Result<Option<Self>> {
        match setting {
            KeySetting::Action(name) if name == "none" => Ok(None),
            KeySetting::Action(name) if mode.actions().contains(&name.as_str()) => {
                Ok(Some(Self::Mode(name.clone())))
            }
            KeySetting::Action(name) => {
                bail!("unknown action {name:?}, use one of {:?}", mode.actions())
            }
            KeySetting::Custom(Custom { exec, label }) => {
                let command = template::split(exec)?;
                let known = mode.placeholders();
                for argument in &command {
                    template::fill(argument, |name| known.contains(&name).then(String::new))
                        .with_context(|| format!("placeholders here are {known:?}"))?;
                }
                let program = command[0].rsplit('/').next().unwrap_or_default();
                let label = label.clone().unwrap_or_else(|| program.to_owned());
                Ok(Some(Self::Exec { command, label }))
            }
        }
    }
}

fn path() -> Result<PathBuf> {
    Ok(xdg_dir("XDG_CONFIG_HOME", ".config")?.join("rofinq/config.toml"))
}

/// Sets or, without a value, removes a setting such as `layout` in config.toml, and
/// leaves the rest of the file as it is.
pub fn save(key: &str, value: Option<&str>) -> Result<()> {
    let path = path()?;
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(e).with_context(|| path.display().to_string()),
    };
    let text = with_setting(&text, key, value).with_context(|| path.display().to_string())?;
    // If the config is a link, such as into a dotfiles repository, change what it points to.
    let target = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
    let write = || {
        if let Some(dir) = target.parent() {
            std::fs::create_dir_all(dir)?;
        }
        // Renamed in place, so that it is never half written, and as private as before.
        let new = target.with_extension("toml.new");
        std::fs::write(&new, text)?;
        if let Ok(old) = std::fs::metadata(&target) {
            std::fs::set_permissions(&new, old.permissions())?;
        }
        std::fs::rename(&new, &target)
    };
    write().with_context(|| format!("saving {}", target.display()))
}

/// The config with another value for a setting. Only its line changes, is added at
/// the top, below a comment about the file, or, without a value, is removed.
fn with_setting(text: &str, key: &str, value: Option<&str>) -> Result<String> {
    let mut before: toml::Table =
        text.parse().context("this is not valid TOML, so rofinq does not change it")?;
    let line = match value {
        Some(value) => format!("{key} = {}\n", toml::Value::String(value.to_owned())),
        None => String::new(),
    };
    let mut changed = String::new();
    let (mut found, mut settings) = (false, true);
    for current in text.split_inclusive('\n') {
        let trimmed = current.trim_start();
        // Settings come before the first [section].
        settings &= !trimmed.starts_with('[');
        let is_key = trimmed.strip_prefix(key).is_some_and(|r| r.trim_start().starts_with('='));
        if settings && is_key && !found {
            changed.push_str(&line);
            found = true;
        } else {
            changed.push_str(current);
        }
    }
    if !found {
        changed.insert_str(top(&changed), &line);
    }
    // Anything unusual, such as a quoted key, would end up different.
    let Ok(mut after) = changed.parse::<toml::Table>() else {
        bail!("rofinq could not change `{key}`. Change it yourself");
    };
    let now = after.remove(key);
    let set = now.as_ref().and_then(|v| v.as_str()) == value;
    before.remove(key);
    if !set || after != before {
        match value {
            Some(value) => bail!("rofinq could not change it. Set `{key} = {value:?}` yourself"),
            None => bail!("rofinq could not change it. Remove `{key}` yourself"),
        }
    }
    Ok(changed)
}

/// Where a new setting goes: after the comments at the top, if a blank line ends
/// them, because they are about the file.
fn top(text: &str) -> usize {
    let mut at = 0;
    for line in text.split_inclusive('\n') {
        match line.trim() {
            "" => return at + line.len(),
            comment if comment.starts_with('#') => at += line.len(),
            _ => return 0,
        }
    }
    0
}

/// Replaces a leading `~/`.
pub fn expand_home(path: &str) -> PathBuf {
    match (path.strip_prefix("~/"), std::env::var_os("HOME")) {
        (Some(rest), Some(home)) => PathBuf::from(home).join(rest),
        _ => path.into(),
    }
}

/// Puts modifiers in the order that `key_name` in overlay.rs uses: `shift+ctrl+x` -> `Ctrl+Shift+X`.
fn normalize_key(key: &str) -> Result<String> {
    const MODIFIERS: [&str; 4] = ["Ctrl", "Alt", "Shift", "Meta"];
    const NAMED: [&str; 12] = [
        "Enter",
        "Tab",
        "Space",
        "Delete",
        "Backspace",
        "Insert",
        "Home",
        "End",
        "PageUp",
        "PageDown",
        "Left",
        "Right",
    ];
    let mut parts: Vec<&str> = key.split('+').map(str::trim).collect();
    let name = parts.pop().unwrap_or_default();
    if let Some(bad) = parts.iter().find(|p| !MODIFIERS.iter().any(|m| m.eq_ignore_ascii_case(p))) {
        bail!("{key:?}: unknown modifier {bad:?}, use one of {MODIFIERS:?}");
    }
    let function_key = || {
        let number: u8 = name.strip_prefix(['F', 'f'])?.parse().ok()?;
        (1..=12).contains(&number).then(|| format!("F{number}"))
    };
    let name = if let Some(named) = NAMED.iter().find(|n| n.eq_ignore_ascii_case(name)) {
        named.to_string()
    } else if name.len() == 1 && name.as_bytes()[0].is_ascii_alphanumeric() {
        if !parts.iter().any(|p| !p.eq_ignore_ascii_case("Shift")) {
            bail!("{key:?}: letters and digits need Ctrl, Alt or Meta, or you could not type them");
        }
        name.to_ascii_uppercase()
    } else if let Some(name) = function_key() {
        name
    } else {
        bail!("{key:?}: unknown key, use a letter, a digit, F1-F12 or one of {NAMED:?}");
    };
    let mut normalized: Vec<&str> =
        MODIFIERS.into_iter().filter(|m| parts.iter().any(|p| m.eq_ignore_ascii_case(p))).collect();
    normalized.push(&name);
    Ok(normalized.join("+"))
}

/// An XDG base directory, or its default below `$HOME`.
pub fn xdg_dir(variable: &str, default: &str) -> Result<PathBuf> {
    match std::env::var_os(variable).filter(|v| !v.is_empty()) {
        Some(dir) => Ok(dir.into()),
        None => {
            Ok(PathBuf::from(std::env::var_os("HOME").context("HOME is not set")?).join(default))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_keys() {
        assert_eq!(normalize_key("shift+ctrl+x").unwrap(), "Ctrl+Shift+X");
        assert_eq!(normalize_key("Shift + enter").unwrap(), "Shift+Enter");
        assert_eq!(normalize_key("f5").unwrap(), "F5");
        for bad in ["x", "Shift+x", "Hyper+Enter", "F13", "", "Ctrl+"] {
            assert!(normalize_key(bad).is_err(), "{bad:?}");
        }
    }

    #[test]
    fn zooms_on_taller_screens() {
        let config = Config::parse("scale_from_height = 960").unwrap();
        assert_eq!(config.zoom((3440, 1440)), 1.5);
        assert_eq!(config.zoom((1440, 3440)), 1.5);
        assert_eq!(config.zoom((1536, 960)), 1.0);
        assert_eq!(config.zoom((1280, 720)), 1.0);
        assert_eq!(Config::default().zoom((3440, 1440)), 1.0);
        for bad in ["0", "-1", "\"960\""] {
            assert!(Config::parse(&format!("scale_from_height = {bad}")).is_err(), "{bad}");
        }
    }

    #[test]
    fn changes_a_setting() {
        let theme = |text: &str, value| with_setting(text, "theme", Some(value));
        assert_eq!(theme("", "compact").unwrap(), "theme = \"compact\"\n");
        let text = "# Mine\n  theme = 'old'\nicon_theme = \"x\"\n\n[modes.a]\ntheme = 1\n";
        let expected = "# Mine\ntheme = \"new\"\nicon_theme = \"x\"\n\n[modes.a]\ntheme = 1\n";
        assert_eq!(theme(text, "new").unwrap(), expected);
        let added = theme("[keys.window]\nEnter = \"close\"", "~/a \"b\".css").unwrap();
        assert_eq!(added, "theme = '~/a \"b\".css'\n[keys.window]\nEnter = \"close\"");
        assert!(theme("theme = ", "compact").is_err());
        assert!(theme("\"theme\" = \"old\"", "compact").is_err());
        let removed = with_setting("layout = \"compact\"\ntheme = \"x\"\n", "theme", None).unwrap();
        assert_eq!(removed, "layout = \"compact\"\n");
        assert_eq!(with_setting("a = 1\n", "theme", None).unwrap(), "a = 1\n");
        let below = theme("# About it\n\n# a\na = 1\n", "new").unwrap();
        assert_eq!(below, "# About it\n\ntheme = \"new\"\n# a\na = 1\n");
        assert!(with_setting("theme = \"\"\"\nx\n\"\"\"\n", "theme", None).is_err());
    }
}
