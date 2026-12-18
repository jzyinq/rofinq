//! Finds the pages of KDE's System Settings and Info Center, which are Qt plugins.
//!
//! Each plugin describes itself in a section of its file. Only that is read, and no
//! plugin is ever loaded or run.

use std::collections::{HashMap, HashSet};
use std::fs::File;
use std::os::unix::fs::FileExt;
use std::path::{Path, PathBuf};

use anyhow::{Context, Result, bail};

use crate::desktop;

/// Where distributions keep the plugins of Qt 6.
const PLUGIN_DIRS: [&str; 6] = [
    "/usr/lib/qt6/plugins",
    "/usr/lib64/qt6/plugins",
    "/usr/lib/x86_64-linux-gnu/qt6/plugins",
    "/usr/lib/aarch64-linux-gnu/qt6/plugins",
    "/usr/local/lib/qt6/plugins",
    "/run/current-system/sw/lib/qt-6/plugins",
];

/// The folders with pages, in a plugin folder. `KCMS` has more folders in it.
const KCMS: &str = "plasma/kcms";
const SETTINGS: &str = "plasma/kcms/systemsettings";
const WIDGETS: &str = "plasma/kcms/systemsettings_qwidgets";
const INFO_CENTER: &str = "plasma/kcms/kinfocenter";
const DECORATIONS: &str = "org.kde.kdecoration3.kcm";

/// Far more than any plugin has. It keeps broken files from using up the memory.
const MAX_SECTION: u64 = 4 << 20;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Page {
    /// Such as `kcm_nightlight`.
    pub id: String,
    pub name: String,
    pub description: String,
    pub icon: String,
    /// Other text to find the page by: untranslated name, description, keywords.
    pub search_text: String,
    pub command: Vec<String>,
    pub info_center: bool,
    /// Whether only `kcmshell6` can open it.
    own_window: bool,
}

/// Every page that is installed.
pub fn installed_pages() -> Vec<Page> {
    let locales = desktop::locales();
    // Most pages have one, with only a name, an icon and the command.
    let mut entries: HashMap<_, _> =
        desktop::settings_pages().into_iter().map(|app| (app.id.clone(), app)).collect();
    let mut seen = HashSet::new();
    let mut pages = Vec::new();
    let own = std::env::var_os("QT_PLUGIN_PATH").unwrap_or_default();
    let own = std::env::split_paths(&own).filter(|dir| dir.is_absolute());
    for dir in own.chain(PLUGIN_DIRS.map(PathBuf::from)) {
        for (path, folder) in plugins(&dir) {
            let Some(id) = path.file_stem().and_then(|stem| stem.to_str()) else { continue };
            if seen.contains(id) {
                continue;
            }
            match metadata(&path).and_then(|data| page(id, &folder, &data, &locales)) {
                Ok(mut page) => {
                    seen.insert(id.to_owned());
                    let entry = entries.remove(id).filter(|app| !app.command.is_empty());
                    // It knows which pages System Settings hides, except for these.
                    if let Some(app) = entry.filter(|_| !page.own_window) {
                        page.command = app.command;
                    }
                    pages.push(page);
                }
                Err(e) => eprintln!("rofinq: {}: {e:#}", path.display()),
            }
        }
    }
    // A plugin may be elsewhere, or Qt may change how plugins describe themselves.
    let others = entries.into_values();
    pages.extend(others.map(|app| Page {
        id: app.id,
        name: app.name,
        description: app.description,
        icon: app.icon,
        search_text: app.search_text,
        command: app.command,
        ..Page::default()
    }));
    pages
}

/// The plugins with pages, each with its folder in `dir`.
fn plugins(dir: &Path) -> Vec<(PathBuf, String)> {
    let entries = |folder: &str| {
        let entries = std::fs::read_dir(dir.join(folder)).into_iter().flatten().flatten();
        entries.filter_map(|entry| entry.file_name().into_string().ok()).collect::<Vec<_>>()
    };
    let mut folders = vec![String::new(), DECORATIONS.to_owned(), KCMS.to_owned()];
    let inner = entries(KCMS).into_iter().filter(|name| !name.ends_with(".so"));
    folders.extend(inner.map(|name| format!("{KCMS}/{name}")));
    let mut all = Vec::new();
    for folder in folders {
        // Plugins for anything else can be next to them.
        let names = entries(&folder).into_iter();
        let names = names.filter(|name| name.starts_with("kcm_") && name.ends_with(".so"));
        all.extend(names.map(|name| (dir.join(&folder).join(name), folder.clone())));
    }
    all
}

/// Reads the note in which Qt describes a plugin. All files are 64-bit little-endian, like
/// the systems rofinq runs on.
fn metadata(path: &Path) -> Result<Vec<u8>> {
    let file = File::open(path)?;
    let read = |offset: u64, size: u64| -> Result<Vec<u8>> {
        if size > MAX_SECTION {
            bail!("a section is too large");
        }
        let mut data = vec![0; size as usize];
        file.read_exact_at(&mut data, offset)?;
        Ok(data)
    };
    let header = read(0, 64)?;
    if !header.starts_with(b"\x7fELF\x02\x01") {
        bail!("not a 64-bit plugin");
    }
    let entry_size = number(&header, 58, 2)?;
    let sections = read(number(&header, 40, 8)?, entry_size * number(&header, 60, 2)?)?;
    let section = |index: u64| -> Result<(u64, u64, u64)> {
        let at = (index * entry_size) as usize;
        Ok((
            number(&sections, at, 4)?,
            number(&sections, at + 24, 8)?,
            number(&sections, at + 32, 8)?,
        ))
    };
    let (_, offset, size) = section(number(&header, 62, 2)?)?;
    let names = read(offset, size)?;
    for index in 0..number(&header, 60, 2)? {
        let (name, offset, size) = section(index)?;
        let name = names.get(name as usize..).unwrap_or_default();
        if name.starts_with(b".note.qt.metadata\0") {
            return read(offset, size);
        }
    }
    bail!("has no description")
}

fn number(data: &[u8], at: usize, size: usize) -> Result<u64> {
    let bytes = data.get(at..at + size).context("the file is cut off")?;
    Ok(bytes.iter().rev().fold(0, |number, byte| number << 8 | u64::from(*byte)))
}

fn page(id: &str, folder: &str, note: &[u8], locales: &[String]) -> Result<Page> {
    // Three lengths, the name of the note, and four bytes with versions and flags.
    if note.get(12..24) != Some(b"qt-project!\0") {
        bail!("has an unknown kind of description");
    }
    let mut data = note.get(28..).unwrap_or_default();
    let root = Value::read(&mut data, 0)?;
    // Qt numbers its own fields. 4 is what the author of the plugin wrote.
    let Value::Map(fields) = root else { bail!("the description is not a map") };
    let about = fields.into_iter().find(|(key, _)| *key == Value::Number(4));
    let (_, about) = about.context("has no metadata")?;
    let plugin = about.get("KPlugin").context("has no KPlugin")?;

    let translated = |map: &Value, key: &str| {
        let found = locales.iter().find_map(|l| map.text(&format!("{key}[{l}]")));
        found.or_else(|| map.text(key)).unwrap_or_default().to_owned()
    };
    let name = translated(plugin, "Name");
    if name.is_empty() {
        bail!("has no name");
    }
    let description = Some(translated(plugin, "Description")).filter(|text| *text != name);
    let description = description.unwrap_or_default();
    // System Settings does not know pages for phones, and would show its first page.
    let for_desktop = match plugin.get("FormFactors") {
        Some(Value::List(list)) => list.is_empty() || list.contains(&Value::Text("desktop")),
        _ => true,
    };
    let (program, own_window) = match folder {
        INFO_CENTER => ("kinfocenter", false),
        KCMS | SETTINGS | WIDGETS if for_desktop => ("systemsettings", false),
        _ => ("kcmshell6", true),
    };
    let page = match folder {
        "" | KCMS | SETTINGS | WIDGETS | INFO_CENTER => id.to_owned(),
        // `kcmshell6` finds the pages in other folders only by their path.
        _ => format!("{folder}/{id}"),
    };
    let search_text = [
        name.as_str(),
        plugin.text("Name").unwrap_or_default(),
        &description,
        &translated(&about, "X-KDE-Keywords").replace([',', ';'], " "),
        about.text("X-KDE-Keywords").unwrap_or_default(),
        id,
    ]
    .join(" ");
    Ok(Page {
        id: id.to_owned(),
        icon: plugin.text("Icon").unwrap_or_default().to_owned(),
        command: vec![program.to_owned(), page],
        info_center: folder == INFO_CENTER,
        own_window,
        name,
        description,
        search_text,
    })
}

/// The parts of CBOR, a binary form of JSON, that Qt uses here.
#[derive(Debug, PartialEq)]
enum Value<'a> {
    Number(u64),
    Text(&'a str),
    List(Vec<Value<'a>>),
    Map(Vec<(Value<'a>, Value<'a>)>),
    Other,
}

impl<'a> Value<'a> {
    /// Takes one value from the start of `data`.
    fn read(data: &mut &'a [u8], depth: usize) -> Result<Self> {
        if depth > 16 {
            bail!("the description is nested too deeply");
        }
        let first = take(data, 1)?[0];
        let (kind, short) = (first >> 5, first & 31);
        let length = match short {
            0..=23 => Some(u64::from(short)),
            24..=27 => {
                let bytes = take(data, 1 << (short - 24))?;
                Some(bytes.iter().fold(0, |number, byte| number << 8 | u64::from(*byte)))
            }
            // Lists and maps can also go on until an end mark.
            31 if kind == 4 || kind == 5 => None,
            _ => bail!("the description has an unknown value"),
        };
        let mut left = length;
        let mut more = |data: &mut &'a [u8]| match &mut left {
            Some(0) => false,
            Some(left) => {
                *left -= 1;
                true
            }
            None if data.first() == Some(&0xff) => {
                *data = &data[1..];
                false
            }
            None => true,
        };
        Ok(match kind {
            0 => Self::Number(length.unwrap_or_default()),
            2 | 3 => {
                let bytes = take(data, length.unwrap_or_default())?;
                if kind == 3 { Self::Text(std::str::from_utf8(bytes)?) } else { Self::Other }
            }
            4 => {
                let mut list = Vec::new();
                while more(data) {
                    list.push(Self::read(data, depth + 1)?);
                }
                Self::List(list)
            }
            5 => {
                let mut map = Vec::new();
                while more(data) {
                    map.push((Self::read(data, depth + 1)?, Self::read(data, depth + 1)?));
                }
                Self::Map(map)
            }
            // A tag, which only says more about the value after it.
            6 => Self::read(data, depth + 1)?,
            _ => Self::Other,
        })
    }

    fn get(&self, key: &str) -> Option<&Self> {
        let Self::Map(map) = self else { return None };
        map.iter().find(|(k, _)| matches!(k, Self::Text(k) if *k == key)).map(|(_, value)| value)
    }

    fn text(&self, key: &str) -> Option<&'a str> {
        match self.get(key) {
            Some(Self::Text(text)) => Some(text),
            _ => None,
        }
    }
}

fn take<'a>(data: &mut &'a [u8], size: u64) -> Result<&'a [u8]> {
    let size = usize::try_from(size)?;
    let (taken, rest) = data.split_at_checked(size).context("the description is cut off")?;
    *data = rest;
    Ok(taken)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(text: &str) -> Vec<u8> {
        [&[0x78, text.len() as u8], text.as_bytes()].concat()
    }

    /// A map without a length, as Qt writes it.
    fn map(fields: &[(&str, Vec<u8>)]) -> Vec<u8> {
        let fields = fields.iter().flat_map(|(key, value)| [text(key), value.clone()].concat());
        [0xbf].into_iter().chain(fields).chain([0xff]).collect()
    }

    fn note(form_factor: &str) -> Vec<u8> {
        let plugin = map(&[
            ("Name", text("Night Light")),
            ("Name[pl]", text("Nocne światło")),
            ("Description", text("Adjust colors")),
            ("Icon", text("moon")),
            ("FormFactors", [vec![0x81], text(form_factor)].concat()),
        ]);
        let about = map(&[("KPlugin", plugin), ("X-KDE-Keywords", text("redshift,eyes"))]);
        let start = [&[0; 12], &b"qt-project!\0"[..], &[1, 6, 12, 4]].concat();
        // Field 2 is the interface, and field 4 the metadata.
        [start, vec![0xbf, 2], text("org.kde"), vec![4], about, vec![0xff]].concat()
    }

    #[test]
    fn reads_descriptions() {
        let read = |folder, form_factor| {
            page("kcm_x", folder, &note(form_factor), &["pl_PL".into(), "pl".into()]).unwrap()
        };
        let night = read(SETTINGS, "desktop");
        assert_eq!((&*night.name, &*night.description), ("Nocne światło", "Adjust colors"));
        assert_eq!((&*night.icon, night.info_center), ("moon", false));
        assert!(night.search_text.contains("Night Light"));
        assert!(night.search_text.contains("redshift eyes"));
        assert_eq!(night.command, ["systemsettings", "kcm_x"]);
        assert_eq!(read(SETTINGS, "handset").command, ["kcmshell6", "kcm_x"]);
        assert_eq!(read(INFO_CENTER, "desktop").command[0], "kinfocenter");
        assert_eq!(read(DECORATIONS, "desktop").command[1], "org.kde.kdecoration3.kcm/kcm_x");
    }

    #[test]
    fn survives_broken_descriptions() {
        let note = note("desktop");
        for end in 0..note.len() {
            assert!(page("kcm_x", "", &note[..end], &[]).is_err(), "{end}");
        }
        let nested = [&note[..28], &[0x81; 1000]].concat();
        assert!(page("kcm_x", "", &nested, &[]).is_err());
        let endless = [&note[..28], &[0x7b], &[0xff; 8]].concat();
        assert!(page("kcm_x", "", &endless, &[]).is_err());
    }
}
