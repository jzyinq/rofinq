mod config;
mod css;
mod desktop;
mod history;
mod icons;
mod instance;
mod kde;
mod launch;
mod matcher;
mod modes;
mod overlay;
mod render;
mod session;
mod template;
mod text;
mod theme;
mod windows;

use std::process::Command;
use std::time::Instant;

use anyhow::{Context, Result, anyhow, bail};
use wayland_client::Connection;

use config::Config;
use session::Session;

const USAGE: &str = "usage: rofinq [window] [drun] [run]    several modes share one list
       rofinq theme preview <name or file.css> [output.png] [mode] [scale]
       rofinq windows";

/// Set for the copy of rofinq that systemd starts.
const RELAUNCHED: &str = "ROFINQ_RELAUNCHED";

/// Prints how long something took if `ROFINQ_TIMING` is set.
pub fn timing(what: &str, since: Instant) {
    if std::env::var_os("ROFINQ_TIMING").is_some() {
        eprintln!("{:6.1} ms  {what}", since.elapsed().as_secs_f64() * 1000.0);
    }
}

fn main() -> Result<()> {
    let started = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["theme", "preview", theme, ref rest @ ..] if rest.len() <= 3 => {
            let mode = rest.get(1).copied().unwrap_or("drun");
            if !modes::CLASSES.contains(&mode) {
                bail!("unknown mode {mode:?}, use one of {:?}", modes::CLASSES);
            }
            let scale = rest.get(2).map_or(Ok(1.0), |s| s.parse()).context("scale")?;
            if !(0.5..=4.0).contains(&scale) {
                bail!("the scale can be from 0.5 to 4");
            }
            let output = rest.first().copied().unwrap_or("preview.png");
            theme::preview(theme, output.as_ref(), mode, scale)
        }
        ["windows"] => {
            for w in windows::list()? {
                println!("{}\t{}\t{}", w.id, w.app_id, w.title);
            }
            Ok(())
        }
        ["theme" | "windows", ..] => bail!(USAGE),
        ref names => open(&modes::parse(names).context(USAGE)?, started),
    }
}

fn open(modes: &[&'static str], started: Instant) -> Result<()> {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os(RELAUNCHED).is_none() {
        return relaunch(modes);
    }
    show(modes, started).inspect_err(|e| notify(&format!("{e:#}")))
}

/// From SSH or a TTY there is no display. systemd knows the desktop's
/// environment, so let it start rofinq, and wait to see errors.
fn relaunch(modes: &[&str]) -> Result<()> {
    let mut systemd = Command::new("systemd-run");
    systemd.args(["--user", "--quiet", "--collect", "--wait", "--pipe"]);
    systemd.arg(format!("--setenv={RELAUNCHED}=1"));
    for name in ["ROFINQ_TIMING", "ROFINQ_SOCKET"] {
        if std::env::var_os(name).is_some() {
            systemd.arg(format!("--setenv={name}"));
        }
    }
    let status = systemd.arg("--").arg(std::env::current_exe()?).args(modes).status();
    let status = status.context("there is no Wayland display, and no systemd to find one")?;
    std::process::exit(status.code().unwrap_or(1));
}

/// Usually nobody sees what rofinq prints.
fn notify(error: &str) {
    let _ = Command::new("notify-send").args(["--app-name=rofinq", "--", "rofinq", error]).spawn();
}

fn show(modes: &[&'static str], started: Instant) -> Result<()> {
    let Some((instance, listener)) = instance::claim(modes)? else { return Ok(()) };
    let connection = Connection::connect_to_env().context("connecting to Wayland")?;

    // Reading items, fonts and the theme goes on while the compositor answers.
    let modes = modes.to_vec();
    let items = std::thread::spawn(move || {
        let loaded = load(&modes);
        timing("items ready", started);
        loaded
    });
    let fonts = std::thread::spawn(move || {
        let mut fonts = text::Fonts::new();
        fonts.family(&css::Style::initial(1.0).font);
        timing("fonts ready", started);
        fonts
    });
    let prepare = || {
        let loaded = items.join().map_err(|_| anyhow!("reading items failed"))?;
        let (session, sheet, icon_theme) = loaded?;
        let fonts = fonts.join().map_err(|_| anyhow!("reading fonts failed"))?;
        Ok((render::Renderer::new(sheet, fonts, icon_theme), session))
    };
    let switch = |modes: &[&str]| Ok(load(modes)?.0);
    let (mut session, key) =
        overlay::run(connection, listener, prepare, Box::new(switch), started)?;
    // From here on, starting rofinq again opens a new overlay.
    drop(instance);
    key.map_or(Ok(()), |key| session.run(&key))
}

/// Reads the config and what it refers to. Mistakes in it end up in the session.
fn load(modes: &[&str]) -> Result<(Session, css::Stylesheet, Option<String>)> {
    let config = Config::load();
    let usable = config.as_ref().ok().cloned().unwrap_or_default();
    let (sheet, theme_error) = theme::load_or_default(&usable.theme);
    Ok((Session::open(modes, &config, theme_error)?, sheet, usable.icon_theme))
}
