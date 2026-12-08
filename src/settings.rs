//! The font and icons that the desktop uses.

use std::path::PathBuf;
use std::process::Command;
use std::sync::OnceLock;

use crate::config::xdg_dir;

pub fn is_desktop(name: &str) -> bool {
    std::env::var("XDG_CURRENT_DESKTOP").is_ok_and(|d| d.split(':').any(|d| d == name))
}

/// A font family.
pub fn font() -> Option<String> {
    // Such as `Noto Sans,10,-1,5,50,0,0,0,0,0`.
    let kde = || Some(kde("General", "font")?.split(',').next()?.to_owned());
    // Such as `Ubuntu Sans 11`.
    let gnome = || {
        let font = gnome("font-name")?;
        Some(font.trim_end_matches(|c: char| c.is_ascii_digit() || c == '.').trim().to_owned())
    };
    if is_desktop("KDE") { kde() } else { gnome().or_else(kde) }
}

pub fn icon_theme() -> Option<String> {
    let kde = || kde("Icons", "Theme");
    if is_desktop("KDE") { kde() } else { gnome("icon-theme").or_else(kde) }
}

/// The first value found in the user's `kdeglobals`, then in Plasma's defaults.
fn kde(group: &str, key: &str) -> Option<String> {
    let home = xdg_dir("XDG_CONFIG_HOME", ".config").ok()?;
    [home.clone(), home.join("kdedefaults"), PathBuf::from("/etc/xdg")].iter().find_map(|dir| {
        let text = std::fs::read_to_string(dir.join("kdeglobals")).ok()?;
        let header = format!("[{group}]");
        text.lines()
            .skip_while(|line| line.trim() != header)
            .skip(1)
            .take_while(|line| !line.starts_with('['))
            .filter_map(|line| line.split_once('='))
            .find(|(name, value)| name.trim() == key && !value.trim().is_empty())
            .map(|(_, value)| value.trim().to_owned())
    })
}

/// GNOME's interface settings. All come from one process, because starting it
/// takes a few milliseconds.
fn gnome(key: &str) -> Option<String> {
    static SETTINGS: OnceLock<String> = OnceLock::new();
    let settings = SETTINGS.get_or_init(|| {
        let mut command = Command::new("gsettings");
        command.args(["list-recursively", "org.gnome.desktop.interface"]);
        let output = command.output().map(|output| output.stdout).unwrap_or_default();
        String::from_utf8_lossy(&output).into_owned()
    });
    let prefix = format!("org.gnome.desktop.interface {key} ");
    let value = settings.lines().find_map(|line| line.strip_prefix(&prefix))?;
    Some(value.trim_matches('\'').to_owned()).filter(|value| !value.is_empty())
}
