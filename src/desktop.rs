//! Reads desktop files, following the XDG Desktop Entry Specification.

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
}

/// Every application that belongs in a menu on this desktop.
pub fn installed_apps() -> Result<Vec<App>> {
    let mut dirs = vec![xdg_dir("XDG_DATA_HOME", ".local/share")?];
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let system = if system.is_empty() { "/usr/local/share:/usr/share" } else { &system };
    dirs.extend(system.split(':').filter(|d| !d.is_empty()).map(PathBuf::from));

    let locales = locales();
    let desktop = std::env::var("XDG_CURRENT_DESKTOP").unwrap_or_default();
    let mut seen = HashSet::new();
    let mut apps = Vec::new();
    for dir in dirs {
        let mut files = BTreeMap::new();
        find_files(&dir.join("applications"), "", 0, &mut files);
        for (id, path) in files {
            // The first file with an id wins, even when it only hides the others.
            if !seen.insert(id.clone()) {
                continue;
            }
            let Ok(text) = std::fs::read(&path) else { continue };
            apps.extend(parse(&id, &path, &String::from_utf8_lossy(&text), &locales, &desktop));
        }
    }
    Ok(apps)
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
fn locales() -> Vec<String> {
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

fn parse(id: &str, path: &Path, text: &str, locales: &[String], desktop: &str) -> Option<App> {
    let fields: HashMap<&str, &str> = text
        .lines()
        .skip_while(|line| line.trim() != "[Desktop Entry]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .filter(|line| !line.starts_with('#'))
        .filter_map(|line| line.split_once('='))
        .map(|(key, value)| (key.trim(), value.trim()))
        .collect();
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
        || is_true("NoDisplay")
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
        assert!(parse("OnlyShowIn=GNOME;KDE;\n").is_some());
        for hidden in [
            "NoDisplay=true",
            "Hidden=true",
            "OnlyShowIn=GNOME;",
            "NotShowIn=KDE;",
            "TryExec=/nope",
        ] {
            assert!(parse(hidden).is_none(), "{hidden}");
        }
    }
}
