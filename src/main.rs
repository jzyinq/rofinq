mod config;
mod css;
mod desktop;
mod gnome_pages;
mod history;
mod icons;
mod instance;
mod kcm;
mod launch;
mod matcher;
mod modes;
mod overlay;
mod render;
mod session;
mod settings;
mod template;
mod text;
mod theme;
mod windows;

use std::io::{IsTerminal, Read};
use std::process::Command;
use std::sync::OnceLock;
use std::time::{Duration, Instant};

use anyhow::{Context, Result, anyhow, bail};
use wayland_client::Connection;

use config::Config;
use modes::Request;
use session::Session;

const USAGE: &str = "\
usage: rofinq [--prompt <text>] [mode]...
       rofinq theme [layout | colors]
       rofinq theme preview <layout+colors or file.css> [output.png] [mode] [scale]
       rofinq windows
       rofinq install-gnome-extension

Modes: window, drun, run, kde, gnome, stdin, theme, and your own from
config.toml.
Several modes share one list. Without a mode, it is window and drun.";

/// Set for the copy of rofinq that systemd starts.
const RELAUNCHED: &str = "ROFINQ_RELAUNCHED";

static STARTED: OnceLock<Instant> = OnceLock::new();

/// If `ROFINQ_TIMING` is set, prints when a step ended, counted from the start
/// of rofinq, and how long it took since `step`. Returns the time now, for the
/// next step.
pub fn timing(what: &str, step: Instant) -> Instant {
    let now = Instant::now();
    if std::env::var_os("ROFINQ_TIMING").is_some() {
        let ms = |since: Instant| (now - since).as_secs_f64() * 1000.0;
        let started = *STARTED.get_or_init(|| step);
        eprintln!("{:7.1} ms {:>+7.1} ms  {what}", ms(started), ms(step));
    }
    now
}

fn main() -> Result<()> {
    let started = *STARTED.get_or_init(Instant::now);
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.iter().map(String::as_str).collect::<Vec<_>>()[..] {
        ["theme", "preview", look, ref rest @ ..] if rest.len() <= 3 => {
            let mode = rest.get(1).copied().unwrap_or("drun");
            let scale = rest.get(2).map_or(Ok(1.0), |s| s.parse()).context("scale")?;
            if !(0.5..=4.0).contains(&scale) {
                bail!("the scale can be from 0.5 to 4");
            }
            let output = rest.first().copied().unwrap_or("preview.png");
            theme::preview(look, output.as_ref(), mode, scale)
        }
        ["windows"] => {
            for w in windows::list()? {
                println!("{}\t{}\t{}", w.id, w.app_id, w.title);
            }
            Ok(())
        }
        ["--help" | "-h"] => {
            println!("{USAGE}");
            Ok(())
        }
        ["--version" | "-V"] => {
            println!("rofinq {}", env!("CARGO_PKG_VERSION"));
            Ok(())
        }
        ["install-gnome-extension"] => windows::install_extension(),
        ["theme", "preview", ..] | ["windows", ..] => bail!(USAGE),
        ref arguments => open(arguments, started),
    }
}

fn open(arguments: &[&str], started: Instant) -> Result<()> {
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os(RELAUNCHED).is_none() {
        return relaunch(arguments);
    }
    let config = Config::load();
    let step = timing("config loaded", started);
    let request = Request::parse(arguments, config.as_ref().unwrap_or(&Config::default()));
    // An unknown mode may be one from a config that does not load.
    let request = match (request, &config) {
        (Err(_), Err(e)) => Err(anyhow!("{e:#}")),
        (request, _) => request,
    };
    let chosen = request.and_then(|request| {
        let reads_stdin = request.reads_stdin();
        Ok(show(request, config, step)? || !reads_stdin)
    });
    match chosen.inspect_err(|e| notify(&format!("{e:#}"))) {
        Ok(true) => Ok(()),
        // Scripts need to know that there is no answer.
        Ok(false) => std::process::exit(1),
        Err(e) => Err(e),
    }
}

/// From SSH or a TTY there is no display. systemd knows the desktop's
/// environment, so let it start rofinq, and wait to see errors.
fn relaunch(arguments: &[&str]) -> Result<()> {
    let mut systemd = Command::new("systemd-run");
    systemd.args(["--user", "--quiet", "--collect", "--wait", "--pipe"]);
    systemd.arg(format!("--setenv={RELAUNCHED}=1"));
    for name in ["ROFINQ_TIMING", "ROFINQ_SOCKET"] {
        if std::env::var_os(name).is_some() {
            systemd.arg(format!("--setenv={name}"));
        }
    }
    let status = systemd.arg("--").arg(std::env::current_exe()?).args(arguments).status();
    let status = status.context("there is no Wayland display, and no systemd to find one")?;
    std::process::exit(status.code().unwrap_or(1));
}

/// Usually nobody sees what rofinq prints.
fn notify(error: &str) {
    let mut command = Command::new("notify-send");
    let Ok(mut child) = command.args(["--app-name=rofinq", "--", "rofinq", error]).spawn() else {
        return;
    };
    // systemd may stop it together with rofinq, so give it time to finish. But
    // without a notification service it would take very long.
    for _ in 0..50 {
        if child.try_wait().is_ok_and(|status| status.is_some()) {
            return;
        }
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Returns whether the user chose something.
fn show(mut request: Request, config: Result<Config>, step: Instant) -> Result<bool> {
    let mut step = step;
    if request.reads_stdin() {
        if std::io::stdin().is_terminal() {
            bail!("stdin shows what you pipe into it, such as `ls | rofinq stdin`");
        }
        // Until all of it is there, whatever is open can stay open.
        let mut input = Vec::new();
        std::io::stdin().read_to_end(&mut input)?;
        request.input = String::from_utf8_lossy(&input).into_owned();
        step = timing("stdin read", step);
    }
    let shows = format!("{:?} {:?} {:?}", request.modes, request.theme_kind, request.prompt);
    let claimed = instance::claim(&shows)?;
    let step = timing("waited for an open rofinq to close", step);
    let Some((instance, listener)) = claimed else { return Ok(false) };
    let connection = Connection::connect_to_env().context("connecting to Wayland")?;
    let step = timing("connected to Wayland", step);

    // Reading items, fonts and the theme goes on while the compositor answers.
    let items = std::thread::spawn(move || {
        let usable = config.as_ref().ok().cloned().unwrap_or_default();
        let (sheet, theme_error) = theme::load_or_default(&theme::Look::from(&usable), &usable);
        let themed = timing("theme loaded", step);
        let session = Session::open(&request, &config, theme_error);
        timing("items ready", themed);
        Ok::<_, anyhow::Error>((session?, sheet, usable.icon_theme))
    });
    let fonts = std::thread::spawn(move || {
        let mut fonts = text::Fonts::new();
        fonts.family(&css::Style::initial(1.0).font);
        timing("fonts ready", step);
        fonts
    });
    let prepare = || {
        let loaded = items.join().map_err(|_| anyhow!("reading items failed"))?;
        let (session, sheet, icon_theme) = loaded?;
        let fonts = fonts.join().map_err(|_| anyhow!("reading fonts failed"))?;
        Ok((render::Renderer::new(sheet, fonts, icon_theme), session))
    };
    let (mut session, key) = overlay::run(connection, listener, shows, prepare, step)?;
    // From here on, starting rofinq again opens a new overlay.
    drop(instance);
    let step = Instant::now();
    let chosen = match key {
        _ if session.finished => Ok(true),
        Some(key) => session.run(&key).map(|()| true),
        None => Ok(false),
    };
    timing("action started", step);
    chosen
}
