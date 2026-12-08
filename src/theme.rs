//! Finds themes. Each one is a stylesheet on top of `themes/breeze-dark.css`.

use std::path::{Path, PathBuf};

use anyhow::{Context, Result};
use tiny_skia::{
    Color, GradientStop, LinearGradient, Paint, Pixmap, PixmapPaint, Point, Rect, SpreadMode,
    Transform,
};

use crate::config::{Config, expand_home, xdg_dir};
use crate::css::Stylesheet;
use crate::modes::{self, Item};
use crate::render::{Renderer, View};
use crate::text::Fonts;

pub const DEFAULT: &str = "breeze-dark";

const BUILT_IN: [(&str, &str); 3] = [
    (DEFAULT, include_str!("../themes/breeze-dark.css")),
    ("breeze-light", include_str!("../themes/breeze-light.css")),
    ("terminal", include_str!("../themes/terminal.css")),
];

/// Loads a theme by name or, if it contains a `/` or ends in `.css`, by path.
pub fn load(theme: &str) -> Result<Stylesheet> {
    let base = ("breeze-dark.css", BUILT_IN[0].1);
    let path = path(theme)?;
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(e) => match BUILT_IN.iter().find(|(name, _)| *name == theme) {
            Some((DEFAULT, _)) => return Stylesheet::parse(&[base], &modes::CLASSES),
            Some((_, text)) => text.to_string(),
            None => {
                let names = BUILT_IN.map(|(name, _)| name);
                return Err(e).with_context(|| {
                    format!("{} (the built-in themes are {names:?})", path.display())
                });
            }
        },
    };
    Stylesheet::parse(&[base, (&path.display().to_string(), &text)], &modes::CLASSES)
}

fn path(theme: &str) -> Result<PathBuf> {
    if theme.contains('/') || theme.ends_with(".css") {
        return Ok(expand_home(theme));
    }
    let dir = xdg_dir("XDG_CONFIG_HOME", ".config")?.join("rofinq/themes");
    Ok(dir.join(format!("{theme}.css")))
}

/// A theme, or the default one and what is wrong.
pub fn load_or_default(theme: &str) -> (Stylesheet, Option<String>) {
    match load(theme) {
        Ok(sheet) => (sheet, None),
        Err(e) => {
            let base = [("breeze-dark.css", BUILT_IN[0].1)];
            let default = Stylesheet::parse(&base, &modes::CLASSES).expect("there is a test");
            (default, Some(format!("The theme does not load, so this is the default one. {e:#}")))
        }
    }
}

/// Draws a theme with sample items to a PNG, without needing a desktop.
pub fn preview(theme: &str, output: &Path, mode: &str, scale: f32) -> Result<()> {
    let icon_theme = Config::load().ok().and_then(|config| config.icon_theme);
    let mut renderer = Renderer::new(load(theme)?, Fonts::new(), icon_theme);
    let items = sample(mode);
    let unusual = unusual(items[0].mode);
    // Like the real legend, with a custom command for applications.
    let hints: &[(&str, &str)] = match items[1].mode {
        "window" => &[("Enter", "Switch"), ("Shift+Delete", "Close")],
        "drun" => &[("Enter", "Launch"), ("Shift+Enter", "Launch in terminal"), ("Ctrl+E", "Edit")],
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

fn item(mode: &'static str, title: &str, subtitle: &str, icon: &str) -> Item {
    let [id, title, subtitle, icon] = [title, title, subtitle, icon].map(str::to_owned);
    Item { mode, id, title, subtitle, icon }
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
    let programs = ["htop", "ls", "cargo build --release", "ssh server", "vim", "git", "make"];
    let windows = windows.map(|(title, app, icon)| item("window", title, app, icon)).into_iter();
    let apps = apps.map(|(title, about, icon)| item("drun", title, about, icon)).into_iter();
    match mode {
        "window" => windows.collect(),
        "drun" => apps.collect(),
        "run" => programs
            .map(|program| item("run", program, "Run command", "utilities-terminal"))
            .into_iter()
            .collect(),
        _ => windows.chain(apps).collect(),
    }
}

/// What a theme also has to cope with.
fn unusual(mode: &'static str) -> Vec<Item> {
    vec![
        item(mode, "No subtitle", "", "kate"),
        item(mode, "No icon", "Falls back to a generic one", ""),
        item(mode, &"A long title ".repeat(12), &"and a long subtitle ".repeat(12), "kwrite"),
        item(mode, "Zażółć 日本語 😀 العربية", "Other scripts", "preferences-desktop-locale"),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn themes_load() {
        for (name, _) in BUILT_IN {
            load(name).unwrap();
        }
        load(concat!(env!("CARGO_MANIFEST_DIR"), "/docs/examples/grid.css")).unwrap();
    }
}
