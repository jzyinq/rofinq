//! Lists and controls windows over Hyprland's socket, like `hyprctl` does.

use std::io::{Read, Write};
use std::path::Path;

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use super::Window;

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Client {
    address: String,
    mapped: bool,
    class: String,
    title: String,
    /// -1 if unknown.
    pid: i64,
    /// 0 is the current window. -1 if it never had the focus.
    #[serde(rename = "focusHistoryID")]
    focus_history_id: i64,
}

/// Open windows, by most recent use.
pub fn list() -> Result<Vec<Window>> {
    parse(&send("j/clients")?)
}

fn parse(json: &str) -> Result<Vec<Window>> {
    let mut clients: Vec<Client> = serde_json::from_str(json).context("Hyprland's windows")?;
    clients.retain(|c| c.mapped);
    clients.sort_by_key(|c| u64::try_from(c.focus_history_id).unwrap_or(u64::MAX));
    let window = |c: Client| Window {
        id: c.address,
        title: c.title,
        app_id: c.class,
        icon: String::new(),
        pid: c.pid.try_into().unwrap_or_default(),
    };
    Ok(clients.into_iter().map(window).collect())
}

pub fn focus(id: &str) -> Result<()> {
    dispatch(id, "focus", "focuswindow")
}

pub fn close(id: &str) -> Result<()> {
    dispatch(id, "window.close", "closewindow")
}

/// Newer versions expect Lua, such as 0.57, and older ones plain words, such as 0.54.
/// Both refuse the other without doing anything.
fn dispatch(id: &str, lua: &str, plain: &str) -> Result<()> {
    if !id.strip_prefix("0x").is_some_and(|id| id.bytes().all(|b| b.is_ascii_hexdigit())) {
        bail!("not a window id");
    }
    let reply = send(&format!("dispatch hl.dsp.{lua}({{ window = \"address:{id}\" }})"))?;
    if reply.trim() == "ok" {
        return Ok(());
    }
    if reply.contains("window not found") {
        bail!("that window is gone");
    }
    match send(&format!("dispatch {plain} address:{id}"))?.trim() {
        "ok" => Ok(()),
        "No such window found" => bail!("that window is gone"),
        reply => bail!("Hyprland says: {reply}"),
    }
}

fn send(request: &str) -> Result<String> {
    let runtime = std::env::var_os("XDG_RUNTIME_DIR").context("XDG_RUNTIME_DIR is not set")?;
    let instance = std::env::var_os("HYPRLAND_INSTANCE_SIGNATURE")
        .context("HYPRLAND_INSTANCE_SIGNATURE is not set")?;
    let path = Path::new(&runtime).join("hypr").join(instance).join(".socket.sock");
    let mut socket = super::connect(&path).context("connecting to Hyprland")?;
    socket.write_all(request.as_bytes())?;
    let mut reply = Vec::new();
    socket.read_to_end(&mut reply).context("waiting for Hyprland")?;
    // Titles of X11 windows can be anything.
    Ok(String::from_utf8_lossy(&reply).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_by_last_use() {
        let client = |title: &str, mapped: bool, order: i32| {
            format!(
                r#"{{"address": "0x1", "mapped": {mapped}, "class": "a", "title": "{title}",
                    "pid": -1, "focusHistoryID": {order}}}"#
            )
        };
        let clients = [
            client("Never", true, -1),
            client("Previous", true, 1),
            client("Closed", false, 2),
            client("Current", true, 0),
        ];
        let windows = parse(&format!("[{}]", clients.join(","))).unwrap();
        let titles: Vec<_> = windows.iter().map(|w| w.title.as_str()).collect();
        assert_eq!(titles, ["Current", "Previous", "Never"]);
    }

    #[test]
    fn refuses_other_ids() {
        assert!(dispatch("0x1\" })", "focus", "focuswindow").is_err());
    }
}
