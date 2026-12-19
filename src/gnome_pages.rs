//! Finds the pages of GNOME's Settings, and the settings of GNOME Shell extensions.

use std::collections::HashSet;
use std::path::Path;

use anyhow::Result;
use serde::Deserialize;

use crate::desktop;
use crate::modes::pages::Page;

/// Every page that is installed. None on other desktops.
pub fn installed_pages() -> Vec<Page> {
    let panels = desktop::hidden_pages(|id| id.starts_with("gnome-") && id.ends_with("-panel"));
    let mut pages: Vec<Page> = panels.into_iter().map(Page::from).collect();
    if pages.is_empty() {
        return pages;
    }
    pages.extend(extensions());
    pages
}

/// The extensions with settings. Only their descriptions are read.
fn extensions() -> Vec<Page> {
    let mut seen = HashSet::new();
    let mut pages = Vec::new();
    for dir in desktop::data_dirs().unwrap_or_default() {
        let entries = std::fs::read_dir(dir.join("gnome-shell/extensions"));
        for entry in entries.into_iter().flatten().flatten() {
            let Ok(uuid) = entry.file_name().into_string() else { continue };
            // One in the home folder replaces that of the system.
            if !seen.insert(uuid.clone()) || !entry.path().join("prefs.js").is_file() {
                continue;
            }
            match extension(&uuid, &entry.path()) {
                Ok(page) => pages.push(page),
                Err(e) => eprintln!("rofinq: {}: {e:#}", entry.path().display()),
            }
        }
    }
    pages
}

fn extension(uuid: &str, dir: &Path) -> Result<Page> {
    #[derive(Deserialize)]
    struct Metadata {
        name: String,
        #[serde(default)]
        description: String,
    }
    let text = std::fs::read_to_string(dir.join("metadata.json"))?;
    let Metadata { name, description } = serde_json::from_str(&text)?;
    // Some are several paragraphs.
    let description = description.split_whitespace().collect::<Vec<_>>().join(" ");
    Ok(Page {
        id: uuid.to_owned(),
        search_text: format!("{name} {description} {uuid} extension"),
        name,
        description,
        icon: "org.gnome.Shell.Extensions".to_owned(),
        command: ["gnome-extensions", "prefs", "--", uuid].map(str::to_owned).to_vec(),
        label: "Extension",
    })
}
