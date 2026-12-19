//! Reads desktop files, following the XDG Desktop Entry Specification.

use std::cell::OnceCell;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::path::{Path, PathBuf};

use anyhow::{Result, bail};

use crate::config::xdg_dir;
use crate::launch::is_executable;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct App {
    /// Desktop file id without `.desktop`, such as `org.kde.dolphin`.
    pub id: String,
    /// The desktop file itself.
    pub path: PathBuf,
    pub name: String,
    pub description: String,
    pub icon: String,
    /// Other text to find the app by: untranslated name, keywords, command.
    pub search_text: String,
    /// Empty if the app can only be started over D-Bus.
    pub command: Vec<String>,
    pub working_dir: Option<PathBuf>,
    pub terminal: bool,
    /// Not for menus, such as a page of the system settings.
    pub no_display: bool,
}

/// Every application that belongs in a menu on this desktop.
pub fn installed_apps() -> Result<Vec<App>> {
    Ok(read_apps(|_| true)?.into_iter().filter(|app| !app.no_display).collect())
}

/// Pages of the system settings, by their id. Their desktop files are hidden from menus.
pub fn hidden_pages(wanted: impl Fn(&str) -> bool) -> Vec<App> {
    let apps = read_apps(wanted).unwrap_or_default();
    apps.into_iter().filter(|app| !app.command.is_empty()).collect()
}

fn read_apps(wanted: impl Fn(&str) -> bool) -> Result<Vec<App>> {
    let locales = locales();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let mut apps = Vec::new();
    for (id, path) in desktop_files()?.into_iter().filter(|(id, _)| wanted(id)) {
        let Ok(text) = std::fs::read(&path) else { continue };
        apps.extend(parse(&id, &path, &String::from_utf8_lossy(&text), &locales, &desktop));
    }
    Ok(apps)
}

/// The icons of windows, by their app id or X11 class.
pub fn window_icons<'a>(app_ids: impl Iterator<Item = &'a str>) -> HashMap<String, String> {
    let app_ids: HashSet<&str> = app_ids.filter(|id| !id.is_empty()).collect();
    let files = desktop_files().unwrap_or_default();
    find_icons(&app_ids, &files, |path| {
        std::fs::read(path).map(|t| String::from_utf8_lossy(&t).into_owned()).unwrap_or_default()
    })
}

fn find_icons(
    app_ids: &HashSet<&str>,
    files: &[(String, PathBuf)],
    read: impl Fn(&Path) -> String,
) -> HashMap<String, String> {
    let value = |text: &str, key: &str| fields(text).get(key).map(|v| unescape(v));
    // Reading all files takes a few milliseconds, and most apps do not need it.
    let classes: OnceCell<Vec<(String, String)>> = OnceCell::new();
    let by_class = |app_id: &str| {
        let classes = classes.get_or_init(|| {
            let texts = files.iter().map(|(_, path)| read(path));
            texts.filter_map(|t| Some((value(&t, "StartupWMClass")?, value(&t, "Icon")?))).collect()
        });
        classes.iter().find(|(class, _)| class.eq_ignore_ascii_case(app_id)).map(|c| c.1.clone())
    };
    let by_name = |matches: &dyn Fn(&str) -> bool| {
        let (_, path) = files.iter().find(|(id, _)| matches(id))?;
        value(&read(path), "Icon")
    };
    let find = |app_id: &str| {
        by_name(&|id| id == app_id)
            .or_else(|| by_name(&|id| id.eq_ignore_ascii_case(app_id)))
            .or_else(|| by_class(app_id))
            // Such as `dolphin` for `org.kde.dolphin`.
            .or_else(|| {
                by_name(&|id| id.rsplit('.').next().is_some_and(|n| n.eq_ignore_ascii_case(app_id)))
            })
            // Often there is an icon with the same name. Windows must not pick files.
            .or_else(|| Some(app_id.to_owned()).filter(|id| !id.contains('/')))
    };
    app_ids.iter().filter_map(|id| Some(((*id).to_owned(), find(id)?))).collect()
}

/// Ids and paths of all desktop files. The first file with an id wins, even when
/// it only hides the others.
/// Where programs keep their data, with the user's own folder first.
pub fn data_dirs() -> Result<Vec<PathBuf>> {
    let mut dirs = vec![xdg_dir("XDG_DATA_HOME", ".local/share")?];
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let system = if system.is_empty() { "/usr/local/share:/usr/share" } else { &system };
    dirs.extend(system.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));
    Ok(dirs)
}

fn desktop_files() -> Result<Vec<(String, PathBuf)>> {
    let mut seen = HashSet::new();
    let mut all = Vec::new();
    for dir in data_dirs()? {
        let mut files = BTreeMap::new();
        find_files(&dir.join("applications"), "", 0, &mut files);
        all.extend(files.into_iter().filter(|(id, _)| seen.insert(id.clone())));
    }
    Ok(all)
}

fn find_files(dir: &Path, prefix: &str, depth: usize, files: &mut BTreeMap<String, PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.flatten() {
        let (path, name) = (entry.path(), entry.file_name().to_string_lossy().into_owned());
        if let Some(stem) = name.strip_suffix(".desktop") {
            files.insert(format!("{prefix}{stem}"), path);
        } else if depth < 5 && path.is_dir() {
            find_files(&path, &format!("{prefix}{name}-"), depth + 1, files);
        }
    }
}

/// Suffixes of translated keys, best first: `pl_PL.UTF-8` -> `pl_PL`, `pl`.
pub fn locales() -> Vec<String> {
    let locale = ["LC_ALL", "LC_MESSAGES", "LANG"]
        .iter()
        .find_map(|name| std::env::var(name).ok().filter(|v| !v.is_empty()))
        .unwrap_or_default();
    let (base, modifier) = match locale.split_once('@') {
        Some((base, modifier)) => (base, Some(modifier)),
        None => (locale.as_str(), None),
    };
    let base = base.split('.').next().unwrap_or_default();
    let language = base.split('_').next().unwrap_or_default();
    let with_modifier =
        modifier.into_iter().flat_map(|m| [format!("{base}@{m}"), format!("{language}@{m}")]);
    with_modifier.chain([base.to_owned(), language.to_owned()]).collect()
}

fn fields(text: &str) -> HashMap<&str, &str> {
    text.lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect()
}

fn parse(id: &str, path: &Path, text: &str, locales: &[String], desktop: &str) -> Option<App> {
    let fields = fields(text);
    let get = |key: &str| fields.get(key).map(|v| unescape(v)).unwrap_or_default();
    let translated = |key: &str| {
        let found = locales.iter().find_map(|l| fields.get(format!("{key}[{l}]").as_str()));
        found.map_or_else(|| get(key), |v| unescape(v))
    };
    let is_true = |key: &str| fields.get(key) == Some(&"true");
    let lists_desktop = |key: &str| {
        let list = fields.get(key)?;
        Some(list.split(';').any(|d| !d.is_empty() && desktop.split(':').any(|c| c == d)))
    };

    if get("Type") != "Application"
        || is_true("Hidden")
        || lists_desktop("OnlyShowIn") == Some(false)
        || lists_desktop("NotShowIn") == Some(true)
        || fields.get("TryExec").is_some_and(|v| !v.is_empty() && !is_executable(&unescape(v)))
    {
        return None;
    }

    let name = translated("Name");
    let icon = get("Icon");
    let command = match parse_exec(&get("Exec"), &name, &icon, path) {
        Ok(command) => command,
        Err(e) => {
            eprintln!("rofinq: skipping {}: {e}", path.display());
            return None;
        }
    };
    if name.is_empty() || (command.is_empty() && !is_true("DBusActivatable")) {
        return None;
    }
    let description = [translated("GenericName"), translated("Comment")]
        .into_iter()
        .find(|text| !text.is_empty() && *text != name)
        .unwrap_or_default();
    let program = command.first().and_then(|c| c.rsplit('/').next()).unwrap_or_default();
    let search_text = [
        name.clone(),
        get("Name"),
        translated("GenericName"),
        translated("Keywords").replace(';', " "),
        program.to_owned(),
    ]
    .join(" ");
    Some(App {
        id: id.to_owned(),
        path: path.to_owned(),
        name,
        description,
        icon,
        search_text,
        command,
        working_dir: Some(get("Path")).filter(|p| !p.is_empty()).map(PathBuf::from),
        terminal: is_true("Terminal"),
        no_display: is_true("NoDisplay"),
    })
}

/// Undoes the escapes that apply to every string value.
fn unescape(value: &str) -> String {
    let mut result = String::with_capacity(value.len());
    let mut chars = value.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            result.push(c);
            continue;
        }
        match chars.next() {
            Some('s') => result.push(' '),
            Some('n') => result.push('\n'),
            Some('t') => result.push('\t'),
            Some('r') => result.push('\r'),
            Some('\\') => result.push('\\'),
            Some(other) => result.extend(['\\', other]),
            None => result.push('\\'),
        }
    }
    result
}

/// Splits an `Exec` value into arguments and fills in its field codes.
fn parse_exec(exec: &str, name: &str, icon: &str, path: &Path) -> Result<Vec<String>> {
    let mut command = Vec::new();
    let mut chars = exec.chars().peekable();
    loop {
        while chars.next_if(|c| c.is_whitespace()).is_some() {}
        if chars.peek().is_none() {
            return Ok(command);
        }
        let mut argument = String::new();
        let (mut in_quotes, mut keep_if_empty) = (false, false);
        while let Some(c) = chars.next_if(|c| in_quotes || !c.is_whitespace()) {
            match c {
                '"' => {
                    in_quotes = !in_quotes;
                    keep_if_empty = true;
                }
                '\\' => argument.extend(chars.next()),
                '%' => match chars.next() {
                    Some('%') => argument.push('%'),
                    Some('c') => argument.push_str(name),
                    Some('k') => argument.push_str(&path.to_string_lossy()),
                    Some('i') if !icon.is_empty() => {
                        command.push("--icon".to_owned());
                        argument.push_str(icon);
                    }
                    // We never open files, and the other codes are deprecated.
                    Some(_) => {}
                    None => bail!("Exec ends with a lone %"),
                },
                c => argument.push(c),
            }
        }
        if in_quotes {
            bail!("Exec has an unclosed quote");
        }
        if keep_if_empty || !argument.is_empty() {
            command.push(argument);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exec(value: &str) -> Vec<String> {
        parse_exec(&unescape(value), "My App", "icon", Path::new("/a.desktop")).unwrap()
    }

    #[test]
    fn parses_exec() {
        assert_eq!(exec("firefox %u"), ["firefox"]);
        assert_eq!(exec(r#"sh -c "echo \\$HOME \\"hi\\"" %F"#), ["sh", "-c", r#"echo $HOME "hi""#]);
        assert_eq!(
            exec(r#"a "" 50%% %i -n %c"#),
            ["a", "", "50%", "--icon", "icon", "-n", "My App"]
        );
        assert!(parse_exec("a \"b", "", "", Path::new("")).is_err());
    }

    #[test]
    fn parses_entries() {
        let entry =
            "# hi\n[Desktop Entry]\nType=Application\nName=Files\nName[pl]=Pliki\nExec=files %U\n";
        let parse = |extra: &str| {
            parse(
                "x",
                Path::new("/x"),
                &format!("{entry}{extra}"),
                &["pl_PL".into(), "pl".into()],
                "KDE",
            )
        };
        let app = parse("[Desktop Action new]\nName=Wrong\nExec=wrong\n").unwrap();
        assert_eq!((app.name.as_str(), &app.command[..]), ("Pliki", &["files".to_owned()][..]));
        assert!(app.search_text.contains("Files"));
        assert!(parse("OnlyShowIn=GNOME;KDE;\n").is_some_and(|app| !app.no_display));
        assert!(parse("NoDisplay=true\n").is_some_and(|app| app.no_display));
        for hidden in ["Hidden=true", "OnlyShowIn=GNOME;", "NotShowIn=KDE;", "TryExec=/nope"] {
            assert!(parse(hidden).is_none(), "{hidden}");
        }
    }

    #[test]
    fn finds_window_icons() {
        let files = ["foot", "org.kde.dolphin", "code-oss"].map(|id| (id.into(), id.into()));
        let read = |path: &Path| {
            let class = if path == Path::new("code-oss") { "StartupWMClass=Code\n" } else { "" };
            format!("[Desktop Entry]\n{class}Icon={}-icon\n", path.display())
        };
        let ids = ["Foot", "dolphin", "code", "other", "/etc/x.png"];
        let icons = find_icons(&ids.into(), &files, read);
        let found = ids.map(|id| icons.get(id).map(String::as_str));
        let expected = ["foot-icon", "org.kde.dolphin-icon", "code-oss-icon", "other"];
        assert_eq!(found[..4], expected.map(Some));
        assert_eq!(found[4], None);
    }
}
