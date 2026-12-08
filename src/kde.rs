//! Settings from Plasma's `kdeglobals`.

use std::path::PathBuf;

use crate::config::xdg_dir;

/// The first value found in the user's settings, then in Plasma's defaults.
pub fn setting(group: &str, key: &str) -> Option<String> {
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
