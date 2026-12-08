//! Lists and controls windows, in the way that the desktop offers.

mod gnome;
mod kwin;

use anyhow::Result;
use serde::Deserialize;

pub use gnome::install_extension;

#[derive(Debug, Default, Deserialize)]
pub struct Window {
    pub id: String,
    pub title: String,
    pub app_id: String,
    pub icon: String,
    pub pid: u32,
}

/// Open windows, the current one first, then roughly by most recent use.
pub fn list() -> Result<Vec<Window>> {
    if is_gnome() { gnome::list() } else { kwin::list() }
}

pub fn focus(id: &str) -> Result<()> {
    if is_gnome() { gnome::call("Focus", id) } else { kwin::focus(id) }
}

pub fn close(id: &str) -> Result<()> {
    if is_gnome() { gnome::call("Close", id) } else { kwin::close(id) }
}

fn is_gnome() -> bool {
    crate::settings::is_desktop("GNOME")
}
