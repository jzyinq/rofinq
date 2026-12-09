//! Lists and controls windows over Sway's socket, see sway-ipc(7).

use std::io::{Read, Write};

use anyhow::{Context, Result, bail};
use serde::Deserialize;

use super::Window;

const MAGIC: &[u8] = b"i3-ipc";
const RUN_COMMAND: u32 = 0;
const GET_TREE: u32 = 4;

/// A screen, workspace, container or window.
#[derive(Deserialize)]
struct Node {
    id: u64,
    name: Option<String>,
    /// Only windows have one.
    pid: Option<u32>,
    app_id: Option<String>,
    /// Only for X11 windows, which have no `app_id`.
    window_properties: Option<Properties>,
    /// Ids of the children, most recently used first.
    #[serde(default)]
    focus: Vec<u64>,
    #[serde(default)]
    nodes: Vec<Node>,
    #[serde(default)]
    floating_nodes: Vec<Node>,
}

#[derive(Deserialize)]
struct Properties {
    class: Option<String>,
}

/// Open windows, the current one first. Sway only remembers the order within
/// each container, so windows on the current workspace come before others.
pub fn list() -> Result<Vec<Window>> {
    let mut windows = Vec::new();
    collect(serde_json::from_str(&send(GET_TREE, "")?).context("Sway's windows")?, &mut windows);
    Ok(windows)
}

fn collect(node: Node, windows: &mut Vec<Window>) {
    if let Some(pid) = node.pid {
        let class = node.window_properties.and_then(|p| p.class);
        windows.push(Window {
            id: node.id.to_string(),
            title: node.name.unwrap_or_default(),
            app_id: node.app_id.or(class).unwrap_or_default(),
            icon: String::new(),
            pid,
        });
        return;
    }
    let mut children = node.nodes;
    children.extend(node.floating_nodes);
    // The scratchpad is not in `focus`, so it comes last.
    let place = |id| node.focus.iter().position(|f| *f == id).unwrap_or(usize::MAX);
    children.sort_by_key(|child| place(child.id));
    for child in children {
        collect(child, windows);
    }
}

pub fn focus(id: &str) -> Result<()> {
    command(id, "focus")
}

pub fn close(id: &str) -> Result<()> {
    command(id, "kill")
}

fn command(id: &str, command: &str) -> Result<()> {
    #[derive(Deserialize)]
    struct Reply {
        success: bool,
    }
    let id: u64 = id.parse().context("not a window id")?;
    let replies: Vec<Reply> =
        serde_json::from_str(&send(RUN_COMMAND, &format!("[con_id={id}] {command}"))?)?;
    if replies.iter().all(|r| r.success) { Ok(()) } else { bail!("that window is gone") }
}

fn send(kind: u32, payload: &str) -> Result<String> {
    let path = std::env::var_os("SWAYSOCK").context("SWAYSOCK is not set")?;
    let mut socket = super::connect(path.as_ref()).context("connecting to Sway")?;
    let length = payload.len() as u32;
    let header = [MAGIC, &length.to_ne_bytes(), &kind.to_ne_bytes()].concat();
    socket.write_all(&[&header, payload.as_bytes()].concat())?;

    let mut header = [0; 14];
    socket.read_exact(&mut header).context("waiting for Sway")?;
    let length = u32::from_ne_bytes([header[6], header[7], header[8], header[9]]);
    let mut reply = Vec::new();
    socket.take(length.into()).read_to_end(&mut reply).context("waiting for Sway")?;
    // Titles of X11 windows can be anything.
    Ok(String::from_utf8_lossy(&reply).into_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lists_by_last_use() {
        let tree = r#"{"id": 1, "name": "root", "focus": [3], "nodes": [
            {"id": 2, "name": "__i3", "focus": [], "floating_nodes": [
                {"id": 7, "name": "Scratch", "pid": 1, "app_id": "a"}]},
            {"id": 3, "name": "DP-1", "focus": [5, 4], "nodes": [
                {"id": 4, "name": "1", "focus": [8], "nodes": [
                    {"id": 8, "name": null, "pid": 2, "app_id": null,
                     "window_properties": {"class": "XTerm"}}]},
                {"id": 5, "name": "2", "focus": [10, 9], "nodes": [
                    {"id": 9, "name": "Tiled", "pid": 3, "app_id": "b"}],
                 "floating_nodes": [{"id": 10, "name": "Floating", "pid": 4, "app_id": "c"}]}]}]}"#;
        let mut windows = Vec::new();
        collect(serde_json::from_str(tree).unwrap(), &mut windows);
        let found: Vec<_> = windows.iter().map(|w| (w.title.as_str(), w.app_id.as_str())).collect();
        assert_eq!(found, [("Floating", "c"), ("Tiled", "b"), ("", "XTerm"), ("Scratch", "a")]);
    }
}
