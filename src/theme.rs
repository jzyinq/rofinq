//! Finds the parts of a look: `themes/base.css`, then a layout, then colors, then
//! your own theme. Each is a stylesheet on top of the ones before.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};
use tiny_skia::{
    Color, GradientStop, LinearGradient, Paint, Pixmap, PixmapPaint, Point, Rect, SpreadMode,
    Transform,
};

use crate::config::{Config, expand_home, xdg_dir};
use crate::css::Stylesheet;
use crate::modes::{self, Item};
use crate::render::{Renderer, View};
use crate::text::Fonts;

const BASE: (&str, &str) = ("base.css", include_str!("../themes/base.css"));

const LAYOUTS: [(&str, &str); 4] = [
    ("classic", include_str!("../themes/layouts/classic.css")),
    ("compact", include_str!("../themes/layouts/compact.css")),
    ("rounded", include_str!("../themes/layouts/rounded.css")),
    ("terminal", include_str!("../themes/layouts/terminal.css")),
];

const COLORS: [(&str, &str); 16] = [
    ("breeze-dark", include_str!("../themes/colors/breeze-dark.css")),
    ("breeze-light", include_str!("../themes/colors/breeze-light.css")),
    ("ubuntu", include_str!("../themes/colors/ubuntu.css")),
    ("dracula", include_str!("../themes/colors/dracula.css")),
    ("catppuccin-mocha", include_str!("../themes/colors/catppuccin-mocha.css")),
    ("catppuccin-latte", include_str!("../themes/colors/catppuccin-latte.css")),
    ("gruvbox", include_str!("../themes/colors/gruvbox.css")),
    ("tokyo-night", include_str!("../themes/colors/tokyo-night.css")),
    ("nord", include_str!("../themes/colors/nord.css")),
    ("solarized-dark", include_str!("../themes/colors/solarized-dark.css")),
    ("one-dark", include_str!("../themes/colors/one-dark.css")),
    ("kanagawa", include_str!("../themes/colors/kanagawa.css")),
    ("rose-pine", include_str!("../themes/colors/rose-pine.css")),
    ("cyberpunk", include_str!("../themes/colors/cyberpunk.css")),
    ("terminal", include_str!("../themes/colors/terminal.css")),
    ("monochrome", include_str!("../themes/colors/monochrome.css")),
];

/// The three parts of a look, in the order they apply.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Layout,
    Colors,
    Theme,
}

impl Kind {
    pub const ALL: [Kind; 3] = [Kind::Layout, Kind::Colors, Kind::Theme];

    /// Its name in the config.
    pub fn setting(self) -> &'static str {
        match self {
            Kind::Layout => "layout",
            Kind::Colors => "colors",
            Kind::Theme => "theme",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Kind::Layout => "Layout",
            Kind::Colors => "Colors",
            Kind::Theme => "Theme",
        }
    }

    /// Where your own are, in `~/.config/rofinq`.
    fn folder(self) -> &'static str {
        match self {
            Kind::Layout => "layouts",
            Kind::Colors => "colors",
            Kind::Theme => "themes",
        }
    }

    /// Only layouts and colors come with rofinq.
    fn built_in(self) -> &'static [(&'static str, &'static str)] {
        match self {
            Kind::Layout => &LAYOUTS,
            Kind::Colors => &COLORS,
            Kind::Theme => &[],
        }
    }
}

/// What a config asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Look {
    pub layout: String,
    pub colors: String,
    pub theme: Option<String>,
}

impl Default for Look {
    fn default() -> Self {
        Self { layout: LAYOUTS[0].0.into(), colors: COLORS[0].0.into(), theme: None }
    }
}

impl Look {
    /// What it has of each kind, in the order they apply.
    fn parts(&self) -> Vec<(Kind, &str)> {
        Kind::ALL.into_iter().filter_map(|kind| Some((kind, self.get(kind)?))).collect()
    }

    pub fn get(&self, kind: Kind) -> Option<&str> {
        match kind {
            Kind::Layout => Some(&self.layout),
            Kind::Colors => Some(&self.colors),
            Kind::Theme => self.theme.as_deref(),
        }
    }

    /// Without a name, a layout or colors are the default ones again.
    pub fn set(&mut self, kind: Kind, name: Option<&str>) {
        let default = Look::default();
        match kind {
            Kind::Layout => self.layout = name.unwrap_or(&default.layout).to_owned(),
            Kind::Colors => self.colors = name.unwrap_or(&default.colors).to_owned(),
            Kind::Theme => self.theme = name.map(str::to_owned),
        }
    }

    pub fn from(config: &Config) -> Self {
        let mut look = Look { theme: config.theme.clone(), ..Look::default() };
        look.set(Kind::Layout, config.layout.as_deref());
        look.set(Kind::Colors, config.colors.as_deref());
        // Before rofinq 0.4, `theme` also named the built-in themes, which are layouts
        // and colors now. A file of that name still wins.
        let Some(name) = config.theme.as_deref() else { return look };
        if path(Kind::Theme, name).is_ok_and(|p| p.exists()) {
            return look;
        }
        let names = match name {
            "breeze-compact" => "compact",
            "ubuntu" => "rounded+ubuntu",
            "ubuntu-compact" => "compact+ubuntu",
            "monochrome" => "terminal+monochrome",
            "catppuccin-mocha" | "catppuccin-latte" | "rose-pine" => &format!("rounded+{name}"),
            name => name,
        };
        let mut found = false;
        for name in names.split('+') {
            for (kind, set) in [(Kind::Layout, &config.layout), (Kind::Colors, &config.colors)] {
                if kind.built_in().iter().any(|(built_in, _)| *built_in == name) {
                    found = true;
                    if set.is_none() {
                        look.set(kind, Some(name));
                    }
                }
            }
        }
        if found {
            look.theme = None;
        }
        look
    }

    /// Names joined with `+`, such as `compact+nord`, on top of the default look. A
    /// name of both a layout and colors, such as `terminal`, sets what no other name
    /// sets. A path is a theme.
    pub fn parse(names: &str) -> Result<Self> {
        let parts = list(&Kind::ALL);
        let mut found = Vec::new();
        for name in names.split('+') {
            if name.contains('/') || name.ends_with(".css") {
                found.push(vec![Kind::Theme]);
                continue;
            }
            let kinds: Vec<Kind> =
                parts.iter().filter(|part| part.name == name).map(|part| part.kind).collect();
            if kinds.is_empty() {
                bail!(
                    "there is no layout, colors or theme {name:?}. Layouts: {:?}, colors: {:?}",
                    LAYOUTS.map(|p| p.0),
                    COLORS.map(|p| p.0)
                );
            }
            found.push(kinds);
        }
        let mut look = Look::default();
        let mut set = Vec::new();
        for (name, kinds) in names.split('+').zip(&found) {
            let alone = |kind: &Kind| found.iter().all(|other| other == kinds || other != &[*kind]);
            for &kind in kinds.iter().filter(|kind| kinds.len() == 1 || alone(kind)) {
                if set.contains(&kind) {
                    bail!("{names:?} sets the {} twice", kind.setting());
                }
                set.push(kind);
                look.set(kind, Some(name));
            }
        }
        Ok(look)
    }
}

/// A layout, colors or theme to choose from.
#[derive(Debug, Clone)]
pub struct Part {
    pub kind: Kind,
    /// What the config says.
    pub name: String,
    /// The first comment of the file.
    pub description: String,
    /// Empty for a built-in one.
    pub path: String,
}

/// The built-in parts of these kinds, then those in your folders. A file replaces a
/// built-in part of the same name, as in `load`.
pub fn list(kinds: &[Kind]) -> Vec<Part> {
    let mut parts = Vec::new();
    for &kind in kinds {
        let part = |name: &str, text: &str, path: String| Part {
            kind,
            name: name.to_owned(),
            description: description(text),
            path,
        };
        let first = parts.len();
        parts.extend(kind.built_in().iter().map(|(name, text)| part(name, text, String::new())));
        let Ok(dir) = folder(kind) else { continue };
        let mut files: Vec<PathBuf> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .filter_map(|entry| Some(entry.ok()?.path()))
            .filter(|path| path.extension().is_some_and(|e| e == "css"))
            .collect();
        files.sort();
        for path in files {
            let Some(name) = path.file_stem().and_then(|s| s.to_str()) else { continue };
            // A broken file still shows up, so that choosing it shows the error.
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let found = part(name, &text, path.display().to_string());
            match parts[first..].iter_mut().find(|p| p.name == name) {
                Some(built_in) => *built_in = found,
                None => parts.push(found),
            }
        }
    }
    parts
}

/// The text of the first comment, if the file starts with one.
fn description(css: &str) -> String {
    let Some(comment) = css.trim_start().strip_prefix("/*") else { return String::new() };
    let comment = comment.split_once("*/").map_or("", |(comment, _)| comment);
    comment.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn folder(kind: Kind) -> Result<PathBuf> {
    Ok(xdg_dir("XDG_CONFIG_HOME", ".config")?.join("rofinq").join(kind.folder()))
}

/// A name, or a path if it contains a `/` or ends in `.css`.
pub fn path(kind: Kind, name: &str) -> Result<PathBuf> {
    if name.contains('/') || name.ends_with(".css") {
        return Ok(expand_home(name));
    }
    Ok(folder(kind)?.join(format!("{name}.css")))
}

/// Where a part comes from, and its text. A file replaces a built-in one, also when
/// it cannot be read.
fn read(kind: Kind, name: &str) -> Result<(String, String)> {
    let path = path(kind, name)?;
    let built_in = kind.built_in().iter().find(|(built_in, _)| *built_in == name);
    match std::fs::read_to_string(&path) {
        Ok(text) => Ok((path.display().to_string(), text)),
        Err(e) => match built_in {
            Some((_, text)) if e.kind() == std::io::ErrorKind::NotFound => {
                Ok((format!("{}/{name}.css", kind.folder()), text.to_string()))
            }
            Some(_) => Err(e).context(path.display().to_string()),
            None if kind == Kind::Theme => Err(e).context(path.display().to_string()),
            None => {
                let names: Vec<&str> = kind.built_in().iter().map(|(name, _)| *name).collect();
                Err(e).with_context(|| {
                    format!("{} (the built-in {} are {names:?})", path.display(), kind.folder())
                })
            }
        },
    }
}

/// The stylesheet of a look. The config defines which classes exist.
pub fn load(look: &Look, config: &Config) -> Result<Stylesheet> {
    stylesheet(&look.parts(), config)
}

/// Whether one part loads on its own, whatever the others are.
pub fn check(kind: Kind, name: &str, config: &Config) -> Result<()> {
    stylesheet(&[(kind, name)], config).map(drop)
}

fn stylesheet(parts: &[(Kind, &str)], config: &Config) -> Result<Stylesheet> {
    let texts = parts.iter().map(|&(kind, name)| read(kind, name)).collect::<Result<Vec<_>>>()?;
    let mut sources = vec![BASE];
    sources.extend(texts.iter().map(|(name, text)| (name.as_str(), text.as_str())));
    Stylesheet::parse(&sources, &config.classes())
}

/// A look, with what does not load left out, and what is wrong with it.
pub fn load_or_default(look: &Look, config: &Config) -> (Stylesheet, Option<String>) {
    let error = match load(look, config) {
        Ok(sheet) => return (sheet, None),
        Err(e) => e,
    };
    // Add one part after the other, and keep those that work. Without a layout or
    // colors, `base.css` looks like the default ones.
    let mut kept = Vec::new();
    let mut left_out = Vec::new();
    for (kind, name) in look.parts() {
        kept.push((kind, name));
        if let Err(e) = stylesheet(&kept, config) {
            kept.pop();
            left_out.push(format!("{} {name:?}: {e:#}", kind.setting()));
        }
    }
    if left_out.is_empty() {
        left_out.push(format!("{error:#}"));
    }
    let sheet = stylesheet(&kept, config)
        .or_else(|_| Stylesheet::parse(&[BASE], &config.classes()))
        .expect("there is a test");
    let message = format!("rofinq leaves out what does not load. {}", left_out.join(" "));
    (sheet, Some(message))
}

/// Draws a theme with sample items to a PNG, without needing a desktop.
pub fn preview(look: &str, output: &Path, mode: &str, scale: f32) -> Result<()> {
    let config = Config::load()?;
    if !config.classes().contains(&mode) {
        bail!("unknown mode {mode:?}, use one of {:?}", config.classes());
    }
    let look = Look::parse(look)?;
    let mut renderer = Renderer::new(load(&look, &config)?, Fonts::new(), config.icon_theme);
    let items = sample(mode);
    let unusual = unusual(&items[0]);
    // Like the real legend, with a custom command for applications.
    let hints: &[(&str, &str)] = match items[1].mode.as_str() {
        "window" => &[("Enter", "Switch"), ("Shift+Delete", "Close")],
        "drun" => &[("Enter", "Launch"), ("Shift+Enter", "Launch in terminal"), ("Ctrl+E", "Edit")],
        modes::THEME => &[("Enter", "Apply")],
        modes::KDE | modes::GNOME => &[("Enter", "Open")],
        _ => &[("Enter", "Run"), ("Shift+Enter", "Run in terminal")],
    };
    let view = |query, error, items, selected| View {
        mode,
        prompt: "Type to search…",
        error,
        query,
        caret: str::len(query),
        items,
        selected,
        first: 0,
        legend: hints.iter().map(|(key, label)| (key.to_string(), label.to_string())).collect(),
    };
    let nothing = "nothing like this";
    // Every part of a theme is in one of these.
    let views = [
        view("", None, &items, 1),
        view("unusual items", None, &unusual, 0),
        View { legend: vec![], ..view(nothing, Some("This is how a problem looks."), &[], 0) },
    ];
    let size = |n: f32| (n * scale) as u32;
    let screen = (size(1280.0), size(800.0));
    let mut image = Pixmap::new(screen.0, screen.1 * 2).context("bad size")?;
    let (top, bottom) = (Color::from_rgba8(122, 143, 166, 255), Color::from_rgba8(57, 70, 90, 255));
    let (width, height) = (image.width() as f32, image.height() as f32);
    let wallpaper = LinearGradient::new(
        Point::from_xy(0.0, 0.0),
        Point::from_xy(0.0, height),
        vec![GradientStop::new(0.0, top), GradientStop::new(1.0, bottom)],
        SpreadMode::Pad,
        Transform::identity(),
    );
    let paint = Paint { shader: wallpaper.context("bad gradient")?, ..Default::default() };
    let all = Rect::from_xywh(0.0, 0.0, width, height).context("bad size")?;
    image.fill_rect(all, &paint, Transform::identity(), None);

    let mut y = 0;
    for (i, view) in views.iter().enumerate() {
        let frame = renderer.render(view, screen, scale);
        // The first one is where it would be on a screen, the others are below.
        let at = if i == 0 { frame.y } else { y };
        y = at + frame.pixmap.height() as i32 + if i == 0 { size(10.0) as i32 } else { 0 };
        let paint = PixmapPaint::default();
        image.draw_pixmap(frame.x, at, frame.pixmap.as_ref(), &paint, Transform::identity(), None);
    }
    let used = (y + size(20.0) as i32).clamp(screen.1 as i32, image.height() as i32) as u32;
    let area = tiny_skia::IntRect::from_xywh(0, 0, screen.0, used).context("bad size")?;
    let image = image.clone_rect(area).context("bad size")?;
    image.save_png(output).with_context(|| output.display().to_string())?;
    println!("{}", output.display());
    Ok(())
}

fn item([mode, label]: [&str; 2], title: &str, subtitle: &str, icon: &str) -> Item {
    let [mode, label, id] = [mode, label, title].map(str::to_owned);
    let [title, subtitle, icon] = [title, subtitle, icon].map(str::to_owned);
    Item { mode, label, id, title, subtitle, icon }
}

/// A desktop like many others. The pictures in the documentation show it.
fn sample(mode: &str) -> Vec<Item> {
    let windows = [
        ("Weekend trip — Kate", "org.kde.kate", "kate"),
        ("Wikipedia, the free encyclopedia — Mozilla Firefox", "firefox", "firefox"),
        ("Downloads — Dolphin", "org.kde.dolphin", "system-file-manager"),
        ("~ : zsh — Konsole", "org.kde.konsole", "utilities-terminal"),
    ];
    let apps = [
        ("Firefox", "Web Browser", "firefox"),
        ("Dolphin", "File Manager", "system-file-manager"),
        ("Konsole", "Terminal", "utilities-terminal"),
        ("Kate", "Advanced Text Editor", "kate"),
        ("Okular", "Document Viewer", "okular"),
        ("Gwenview", "Image Viewer", "gwenview"),
        ("System Settings", "Configuration tools for your computer", "systemsettings"),
        ("Discover", "Software Center", "plasmadiscover"),
        ("Ark", "Archiving Tool", "ark"),
        ("KCalc", "Scientific Calculator", "accessories-calculator"),
        ("Spectacle", "Screenshot Capture Utility", "spectacle"),
        ("Elisa", "Music Player", "elisa"),
        ("System Monitor", "Monitor system resources", "utilities-system-monitor"),
        ("KWrite", "Text Editor", "kwrite"),
        ("Kontact", "Personal Information Manager", "kontact"),
        ("Help", "Help Center", "help-browser"),
    ];
    let pages = [
        ("Bluetooth", "Manage Bluetooth devices", "preferences-system-bluetooth"),
        ("Night Light", "Adjust screen color temperature based on time", "redshift-status-on"),
        ("Shortcuts", "Configure Keyboard Shortcuts", "preferences-desktop-keyboard-shortcut"),
        ("Colors", "Choose color scheme", "preferences-desktop-color"),
        ("Screen Edges", "Configure active screen corners and edges", "preferences-desktop"),
        ("Fonts", "Configure user interface fonts", "preferences-desktop-font"),
        ("Display Configuration", "Manage and configure monitors and displays", "video-display"),
        ("Printers", "Configure your printers", "printer"),
        ("Memory", "Memory Information", "memory"),
    ];
    let programs = [
        "htop",
        "ls",
        "cargo build --release",
        "ssh server",
        "vim",
        "git",
        "make",
        "nmtui",
        "man bash",
    ];
    let gnome_pages = [
        (
            "Appearance",
            "Change your background image or the UI colors",
            "preferences-desktop-wallpaper",
        ),
        (
            "Bluetooth",
            "Turn Bluetooth on and off and connect your devices",
            "preferences-system-bluetooth",
        ),
        ("Sound", "Change sound levels, inputs, outputs, and alert sounds", "audio-volume-high"),
        (
            "Keyboard",
            "Change keyboard shortcuts and typing preferences",
            "preferences-desktop-keyboard",
        ),
        ("Power", "View battery status and change power saving settings", "battery"),
        ("Printers", "Add printers, view printer jobs and decide how you want to print", "printer"),
        ("Displays", "Choose how to use connected monitors and projectors", "video-display"),
        (
            "Notifications",
            "Control which notifications are displayed and what they show",
            "preferences-desktop-notification",
        ),
        ("Ubuntu Dock", "A dock for the GNOME Shell", "preferences-desktop"),
    ];
    let windows =
        windows.map(|(title, app, icon)| item(["window", "Window"], title, app, icon)).into_iter();
    let apps =
        apps.map(|(title, about, icon)| item(["drun", "App"], title, about, icon)).into_iter();
    match mode {
        "window" => windows.collect(),
        "drun" => apps.collect(),
        "run" => programs
            .map(|program| item(["run", "Command"], program, "Run command", "utilities-terminal"))
            .into_iter()
            .collect(),
        modes::KDE => pages
            .map(|(title, about, icon)| item([modes::KDE, "Settings"], title, about, icon))
            .into_iter()
            .collect(),
        modes::GNOME => gnome_pages
            .map(|(title, about, icon)| item([modes::GNOME, "Settings"], title, about, icon))
            .into_iter()
            .collect(),
        // As in `rofinq theme colors`, with the one in use first.
        modes::THEME => COLORS
            .iter()
            .enumerate()
            .map(|(i, (name, text))| {
                let about = modes::theme::subtitle(&description(text), i == 0);
                item(
                    [modes::THEME, Kind::Colors.label()],
                    name,
                    &about,
                    "preferences-desktop-theme",
                )
            })
            .collect(),
        modes::COMBI => windows.chain(apps).collect(),
        own => apps.map(|app| Item { mode: own.to_owned(), ..app }).collect(),
    }
}

/// What a theme also has to cope with.
fn unusual(like: &Item) -> Vec<Item> {
    let mode = [like.mode.as_str(), like.label.as_str()];
    vec![
        item(mode, "No subtitle", "", "kate"),
        item(mode, "No icon", "Such as a line from a script", ""),
        item(mode, &"A long title ".repeat(12), &"and a long subtitle ".repeat(12), "kwrite"),
        item(mode, "Zażółć 日本語 😀 العربية", "Other scripts", "preferences-desktop-locale"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_load() {
        let config = Config::default();
        load(&Look::default(), &config).unwrap();
        for kind in [Kind::Layout, Kind::Colors] {
            for (name, text) in kind.built_in() {
                let mut look = Look::default();
                look.set(kind, Some(name));
                load(&look, &config).unwrap();
                assert!(!description(text).is_empty(), "{name} needs a comment at the top");
            }
        }
        // Colors only set variables, so that they work with every layout.
        for (name, text) in COLORS {
            let rules = text.split("*/").last().unwrap_or_default();
            let rules = rules.trim().strip_prefix(":root {").unwrap_or("x");
            assert!(!rules.contains('{'), "{name} has more than :root");
        }
    }

    #[test]
    fn understands_old_themes() {
        let old = |theme: &str, colors: Option<&str>| {
            let mut config = Config::default();
            config.theme = Some(theme.to_owned());
            config.colors = colors.map(str::to_owned);
            let look = Look::from(&config);
            (look.layout, look.colors, look.theme)
        };
        let both = |layout: &str, colors: &str| (layout.to_owned(), colors.to_owned(), None);
        assert_eq!(old("breeze-light", None), both("classic", "breeze-light"));
        assert_eq!(old("terminal", None), both("terminal", "terminal"));
        assert_eq!(old("ubuntu-compact", None), both("compact", "ubuntu"));
        assert_eq!(old("terminal", Some("nord")), both("terminal", "nord"));
        let own = ("classic".to_owned(), "breeze-dark".to_owned(), Some("x/mine.css".to_owned()));
        assert_eq!(old("x/mine.css", None), own);
    }

    #[test]
    fn parses_looks() {
        let look = Look::parse("compact+nord").unwrap();
        assert_eq!((look.layout.as_str(), look.colors.as_str()), ("compact", "nord"));
        let look = Look::parse("terminal").unwrap();
        assert_eq!((look.layout.as_str(), look.colors.as_str()), ("terminal", "terminal"));
        let look = Look::parse("classic+terminal").unwrap();
        assert_eq!((look.layout.as_str(), look.colors.as_str()), ("classic", "terminal"));
        let look = Look::parse("terminal+nord").unwrap();
        assert_eq!((look.layout.as_str(), look.colors.as_str()), ("terminal", "nord"));
        assert_eq!(Look::parse("~/a.css").unwrap().theme.as_deref(), Some("~/a.css"));
        assert!(Look::parse("nothing").is_err());
        assert!(Look::parse("nord+dracula").is_err());
        assert!(Look::parse("compact+rounded").is_err());
    }

    #[test]
    fn describes_themes() {
        assert_eq!(description("\n/* One\n   line. */\n/* Not this */"), "One line.");
        assert_eq!(description("window {}\n/* Too late */"), "");
        assert_eq!(description("/* Unclosed"), "");
    }
}
