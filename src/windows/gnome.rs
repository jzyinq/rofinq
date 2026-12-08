//! Talks to our GNOME Shell extension, because GNOME has no way for programs to
//! see other windows.

use std::process::Command;

use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde::de::DeserializeOwned;

use super::Window;
use crate::config::xdg_dir;

const UUID: &str = "rofinq@jzyinq.github.io";
const FILES: [(&str, &str); 2] = [
    ("metadata.json", include_str!("../../gnome-extension/metadata.json")),
    ("extension.js", include_str!("../../gnome-extension/extension.js")),
];

pub fn list() -> Result<Vec<Window>> {
    let json: String = send(&["List"])?;
    serde_json::from_str(&json).context("the GNOME extension sent something unexpected")
}

pub fn call(method: &str, id: &str) -> Result<()> {
    if send(&[method, "s", id])? { Ok(()) } else { bail!("that window is gone") }
}

fn send<T: DeserializeOwned>(request: &[&str]) -> Result<T> {
    #[derive(Deserialize)]
    struct Reply<T> {
        data: (T,),
    }
    let output = Command::new("busctl")
        .args(["--user", "--json=short", "--timeout=2", "call", "org.gnome.Shell"])
        .args(["/io/github/jzyinq/rofinq", "io.github.jzyinq.rofinq.Windows"])
        .args(request)
        .output()
        .context("running busctl")?;
    if !output.status.success() {
        bail!(
            "run `rofinq install-gnome-extension`, then log out and in again. \
             GNOME only shows windows to extensions."
        );
    }
    let reply: Reply<T> = serde_json::from_slice(&output.stdout)?;
    Ok(reply.data.0)
}

/// Copies the extension to where GNOME looks for it, and turns it on.
pub fn install_extension() -> Result<()> {
    let dir = xdg_dir("XDG_DATA_HOME", ".local/share")?.join("gnome-shell/extensions").join(UUID);
    std::fs::create_dir_all(&dir)?;
    for (name, text) in FILES {
        let path = dir.join(name);
        std::fs::write(&path, text).with_context(|| path.display().to_string())?;
    }

    // `gnome-extensions enable` does not know new extensions until the next login.
    let gsettings = |arguments: &[&str]| -> Result<String> {
        let output = Command::new("gsettings").args(arguments).output().context("gsettings")?;
        if !output.status.success() {
            bail!("gsettings: {}", String::from_utf8_lossy(&output.stderr).trim());
        }
        Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    };
    let key = ["org.gnome.shell", "enabled-extensions"];
    let enabled = gsettings(&["get", key[0], key[1]])?;
    if !enabled.contains(UUID) {
        // Either `@as []` or `['a', 'b']`.
        let list = enabled.trim_start_matches("@as ").trim_end_matches(']');
        let comma = if list.ends_with('[') { "" } else { ", " };
        gsettings(&["set", key[0], key[1], &format!("{list}{comma}'{UUID}']")])?;
    }
    println!("Installed {}\nLog out and in again to start using it.", dir.display());
    Ok(())
}
