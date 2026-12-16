//! Lists and controls windows, in the way that the desktop offers.

mod gnome;
mod hyprland;
mod kwin;
mod sway;

use std::os::unix::net::UnixStream;
use std::path::Path;
use std::time::Duration;

use anyhow::Result;
use serde::Deserialize;

use crate::desktop;
use crate::settings::is_desktop;

pub use gnome::install_extension;

#[derive(Debug, Default, Deserialize)]
pub struct Window {
    pub id: String,
    pub title: String,
    pub app_id: String,
    pub icon: String,
    pub pid: u32,
}

enum Backend {
    Gnome,
    Hyprland,
    Kwin,
    Sway,
}

/// Open windows, the current one first, then roughly by most recent use.
pub fn list() -> Result<Vec<Window>> {
    match backend() {
        Backend::Gnome => gnome::list(),
        Backend::Hyprland => hyprland::list().map(with_icons),
        Backend::Kwin => kwin::list().map(with_icons),
        Backend::Sway => sway::list().map(with_icons),
    }
}

pub fn focus(id: &str) -> Result<()> {
    match backend() {
        Backend::Gnome => gnome::call("Focus", id),
        Backend::Hyprland => hyprland::focus(id),
        Backend::Kwin => kwin::focus(id),
        Backend::Sway => sway::focus(id),
    }
}

pub fn close(id: &str) -> Result<()> {
    match backend() {
        Backend::Gnome => gnome::call("Close", id),
        Backend::Hyprland => hyprland::close(id),
        Backend::Kwin => kwin::close(id),
        Backend::Sway => sway::close(id),
    }
}

/// Sway does not set `XDG_CURRENT_DESKTOP`, so it is known by its socket. The
/// desktop's name goes first, because systemd can keep the variables of an
/// earlier session.
fn backend() -> Backend {
    let has = |name| std::env::var_os(name).is_some_and(|value| !value.is_empty());
    if is_desktop("GNOME") {
        Backend::Gnome
    } else if is_desktop("KDE") {
        Backend::Kwin
    } else if is_desktop("sway") {
        Backend::Sway
    } else if is_desktop("Hyprland") || has("HYPRLAND_INSTANCE_SIGNATURE") {
        Backend::Hyprland
    } else if has("SWAYSOCK") {
        Backend::Sway
    } else {
        Backend::Kwin
    }
}

/// Icons from desktop files, for windows without one. Sway and Hyprland do not know
/// the icons of windows. KWin only knows names from the icon theme, and not the
/// pictures that X11 programs and some others send themselves.
fn with_icons(mut windows: Vec<Window>) -> Vec<Window> {
    let missing = windows.iter().filter(|w| w.icon.is_empty()).map(|w| w.app_id.as_str());
    let missing: Vec<&str> = missing.collect();
    if missing.is_empty() {
        return windows;
    }
    let icons = desktop::window_icons(missing.into_iter());
    for window in windows.iter_mut().filter(|w| w.icon.is_empty()) {
        window.icon = icons.get(&window.app_id).cloned().unwrap_or_default();
    }
    windows
}

/// A compositor that hangs must not keep rofinq waiting forever.
fn connect(path: &Path) -> Result<UnixStream> {
    let socket = UnixStream::connect(path)?;
    socket.set_read_timeout(Some(Duration::from_secs(2)))?;
    socket.set_write_timeout(Some(Duration::from_secs(2)))?;
    Ok(socket)
}
