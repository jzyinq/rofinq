use std::ffi::OsStr;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{SystemTime, UNIX_EPOCH};

use anyhow::{Context, Result, bail};

use crate::config::{Config, expand_home};

/// Used when the config names no terminal.
const TERMINALS: [&[&str]; 7] = [
    &["xdg-terminal-exec"],
    &["konsole", "-e"],
    &["alacritty", "-e"],
    &["kitty"],
    &["foot"],
    &["ghostty", "-e"],
    &["xterm", "-e"],
];

/// Plasma, GNOME and Hyprland tell systemd about these, but Sway only does if its
/// config says so. Without them, programs do not find the screen.
const SESSION: [&str; 7] = [
    "WAYLAND_DISPLAY",
    "DISPLAY",
    "XAUTHORITY",
    "XDG_CURRENT_DESKTOP",
    "XDG_SESSION_TYPE",
    "SWAYSOCK",
    "HYPRLAND_INSTANCE_SIGNATURE",
];

/// A program to start on its own, independent of rofinq.
pub struct Launch<'a> {
    /// Names the systemd unit.
    pub id: &'a str,
    pub command: Vec<String>,
    pub terminal: bool,
    pub dir: Option<&'a Path>,
}

impl Launch<'_> {
    pub fn start(self, config: &Config) -> Result<()> {
        let search_path = config.search_path();
        let resolve = |program: &str| {
            find(program, &search_path).with_context(|| format!("{program} is not installed"))
        };
        let mut arguments = self.command;
        let mut program = resolve(&arguments.remove(0))?;
        if self.terminal {
            let mut terminal: Vec<String> = match &config.terminal {
                Some(terminal) => terminal.clone(),
                None => {
                    let found = TERMINALS.iter().find(|t| find(t[0], &search_path).is_some());
                    let found =
                        found.context("no terminal found, set `terminal` in config.toml")?;
                    found.iter().map(|s| s.to_string()).collect()
                }
            };
            let in_terminal = std::mem::replace(&mut program, resolve(&terminal.remove(0))?);
            terminal.push(in_terminal.to_str().context("unsupported file name")?.to_owned());
            terminal.append(&mut arguments);
            arguments = terminal;
        }

        // A unit of its own keeps the app alive whatever started rofinq, such as a terminal.
        // `ExitType=cgroup` does the same for apps whose first process forks and exits.
        let mut systemd = Command::new("systemd-run");
        systemd
            .args(["--user", "--quiet", "--collect", "--slice=app.slice"])
            .args(["--expand-environment=no", "--property=ExitType=cgroup", "--setenv=PATH"])
            .arg(format!("--unit={}", unit_name(self.id)))
            .env("PATH", &search_path);
        let session = SESSION.iter().filter(|name| std::env::var_os(name).is_some());
        systemd.args(session.map(|name| format!("--setenv={name}")));
        if let Some(dir) = self.dir {
            systemd.arg(format!("--working-directory={}", dir.display()));
        }
        match systemd.arg("--").arg(&program).args(&arguments).stdin(Stdio::null()).output() {
            Ok(output) if output.status.success() => return Ok(()),
            Ok(output) => bail!("{}", String::from_utf8_lossy(&output.stderr).trim()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => return Err(e).context("running systemd-run"),
        }

        let mut direct = Command::new(&program);
        direct.args(&arguments).env("PATH", &search_path);
        direct.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
        if let Some(dir) = self.dir {
            direct.current_dir(dir);
        }
        direct.spawn()?;
        Ok(())
    }
}

/// `app-<launcher>-<app id>@<unique>.service`, the name desktops expect.
fn unit_name(id: &str) -> String {
    let mut escaped = String::new();
    for byte in id.bytes() {
        match byte {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' => escaped.push(byte as char),
            _ => escaped.push_str(&format!("\\x{byte:02x}")),
        }
    }
    let unique = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_nanos());
    format!("app-rofinq-{escaped}@{unique:x}.service")
}

pub fn is_executable_file(path: &Path) -> bool {
    path.metadata().is_ok_and(|m| m.is_file() && m.permissions().mode() & 0o111 != 0)
}

/// Looks a program up by path, or by name in the directories of `search_path`.
pub fn find(program: &str, search_path: &OsStr) -> Option<PathBuf> {
    if program.contains('/') {
        return Some(expand_home(program)).filter(|path| is_executable_file(path));
    }
    std::env::split_paths(search_path).map(|d| d.join(program)).find(|p| is_executable_file(p))
}

/// Whether a program exists, by path or in `$PATH`.
pub fn is_executable(program: &str) -> bool {
    find(program, &std::env::var_os("PATH").unwrap_or_default()).is_some()
}
