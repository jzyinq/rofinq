//! Finds icons, following the freedesktop Icon Theme Specification, and draws them.

use std::borrow::Cow;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};

use resvg::usvg;
use tiny_skia::{FilterQuality, Pixmap, PixmapPaint, Transform};

use crate::config::xdg_dir;

/// Shown for windows and applications without an icon, and if one does not exist.
const FALLBACK: &str = "application-x-executable";

pub fn or_fallback(icon: &str) -> String {
    if icon.is_empty() { FALLBACK } else { icon }.to_owned()
}

struct Folder {
    path: PathBuf,
    min: u32,
    max: u32,
    size: u32,
}

pub struct Icon {
    image: Pixmap,
    /// Whether it only has a shape, and takes the color of the text next to it.
    one_color: bool,
}

impl Icon {
    pub fn image(&self, color: tiny_skia::Color) -> Cow<'_, Pixmap> {
        if !self.one_color {
            return Cow::Borrowed(&self.image);
        }
        let mut image = self.image.clone();
        for pixel in image.pixels_mut() {
            let mut color = color;
            color.apply_opacity(f32::from(pixel.alpha()) / 255.0);
            *pixel = color.premultiply().to_color_u8();
        }
        Cow::Owned(image)
    }
}

pub struct Icons {
    theme: Option<String>,
    /// The folders of the theme, then of those it inherits from.
    themes: Option<Vec<Vec<Folder>>>,
    cache: HashMap<(String, u32), Option<Icon>>,
}

impl Icons {
    /// Uses Plasma's icon theme if none is given.
    pub fn new(theme: Option<String>) -> Self {
        Self { theme, themes: None, cache: HashMap::new() }
    }

    /// Reads several icons at once, so that `get` finds them ready.
    pub fn load(&mut self, names: &[&str], size: u32) {
        let mut wanted: Vec<String> = names.iter().map(|n| n.to_string()).collect();
        wanted.sort();
        wanted.dedup();
        wanted.retain(|name| !self.cache.contains_key(&(name.clone(), size)));
        if wanted.is_empty() || size == 0 {
            return;
        }
        let themes: &[Vec<Folder>] = self.themes.get_or_insert_with(|| {
            let theme = self.theme.clone().or_else(crate::settings::icon_theme);
            find_themes(&theme.unwrap_or_else(|| "breeze".into()))
        });
        let images: Vec<Option<Icon>> = std::thread::scope(|scope| {
            let threads: Vec<_> = wanted
                .iter()
                .map(|name| {
                    scope.spawn(move || {
                        let image = find(themes, name, size).and_then(|path| draw(&path, size));
                        let one_color = image.is_some() && name.ends_with("-symbolic");
                        let image = image.or_else(|| draw(&find(themes, FALLBACK, size)?, size))?;
                        Some(Icon { image, one_color })
                    })
                })
                .collect();
            // A panic means a broken image file, which is no reason to stop.
            threads.into_iter().map(|t| t.join().ok().flatten()).collect()
        });
        self.cache.extend(wanted.into_iter().map(|name| (name, size)).zip(images));
    }

    pub fn get(&self, name: &str, size: u32) -> Option<&Icon> {
        self.cache.get(&(name.to_owned(), size))?.as_ref()
    }
}

fn data_dirs() -> Vec<PathBuf> {
    let home = std::env::var_os("HOME").map(|home| PathBuf::from(home).join(".icons"));
    let data = xdg_dir("XDG_DATA_HOME", ".local/share").ok().map(|dir| dir.join("icons"));
    let system = std::env::var("XDG_DATA_DIRS").unwrap_or_default();
    let system = if system.is_empty() { "/usr/local/share:/usr/share" } else { &system };
    let system = system.split(':').filter(|d| !d.is_empty()).map(|d| Path::new(d).join("icons"));
    home.into_iter().chain(data).chain(system).filter(|dir| dir.is_dir()).collect()
}

fn find_themes(name: &str) -> Vec<Vec<Folder>> {
    let dirs = data_dirs();
    let mut themes = Vec::new();
    let mut seen = HashSet::new();
    let mut queue = vec![name.to_owned()];
    while let Some(name) = queue.pop() {
        // Everything inherits from hicolor, which has to come last.
        if name == "hicolor" || !seen.insert(name.clone()) {
            continue;
        }
        let (folders, mut parents) = read_theme(&name, &dirs);
        themes.push(folders);
        parents.reverse();
        queue.append(&mut parents);
    }
    themes.push(read_theme("hicolor", &dirs).0);
    themes
}

/// The folders of a theme that exist, and the themes it inherits from.
fn read_theme(name: &str, dirs: &[PathBuf]) -> (Vec<Folder>, Vec<String>) {
    let index =
        dirs.iter().find_map(|d| std::fs::read_to_string(d.join(name).join("index.theme")).ok());
    let Some(index) = index else { return (Vec::new(), Vec::new()) };
    let roots: Vec<PathBuf> = dirs.iter().map(|d| d.join(name)).filter(|d| d.is_dir()).collect();
    let (mut folders, mut parents) = (Vec::new(), Vec::new());
    for section in index.split("\n[") {
        let Some((header, body)) = section.split_once(']') else { continue };
        let fields: HashMap<&str, &str> = body.lines().filter_map(|l| l.split_once('=')).collect();
        if header.trim_start_matches('[') == "Icon Theme" {
            let inherits = fields.get("Inherits").copied().unwrap_or_default();
            parents = inherits.split(',').map(|p| p.trim().to_owned()).collect();
            parents.retain(|p| !p.is_empty());
            continue;
        }
        let get = |key: &str| fields.get(key).and_then(|v| v.trim().parse::<u32>().ok());
        let Some(size) = get("Size") else { continue };
        // We ask for physical pixels, so a 32px icon for 2x screens is a 64px icon.
        let scale = get("Scale").unwrap_or(1);
        let (min, max) = match fields.get("Type").map(|t| t.trim()) {
            Some("Scalable") => (get("MinSize").unwrap_or(size), get("MaxSize").unwrap_or(size)),
            Some("Fixed") => (size, size),
            _ => {
                let threshold = get("Threshold").unwrap_or(2);
                (size.saturating_sub(threshold), size + threshold)
            }
        };
        for path in roots.iter().map(|root| root.join(header)).filter(|path| path.is_dir()) {
            folders.push(Folder { path, min: min * scale, max: max * scale, size: size * scale });
        }
    }
    (folders, parents)
}

fn find(themes: &[Vec<Folder>], name: &str, size: u32) -> Option<PathBuf> {
    if name.starts_with('/') {
        return Some(name.into());
    }
    // Some desktop files name a file here, against the specification.
    let name = [".png", ".svg", ".xpm"].iter().find_map(|e| name.strip_suffix(e)).unwrap_or(name);
    for folders in themes {
        // The closest size, and rather too big than too small.
        let distance = |folder: &Folder| {
            if (folder.min..=folder.max).contains(&size) {
                (false, 0)
            } else {
                (folder.max < size, folder.size.abs_diff(size))
            }
        };
        let found = folders.iter().filter_map(|folder| {
            let files = ["svg", "png"].map(|e| folder.path.join(format!("{name}.{e}")));
            Some((distance(folder), files.into_iter().find(|f| f.is_file())?))
        });
        if let Some((_, path)) = found.min_by_key(|(distance, _)| *distance) {
            return Some(path);
        }
    }
    let files = ["svg", "png"].map(|e| Path::new("/usr/share/pixmaps").join(format!("{name}.{e}")));
    files.into_iter().find(|f| f.is_file())
}

/// Draws an image file into a square.
fn draw(path: &Path, size: u32) -> Option<Pixmap> {
    let data = std::fs::read(path).ok()?;
    let mut result = Pixmap::new(size, size)?;
    let fit = |width: f32, height: f32| {
        let scale = (size as f32 / width).min(size as f32 / height);
        let offset = |length: f32| (size as f32 - length * scale) / 2.0;
        Transform::from_row(scale, 0.0, 0.0, scale, offset(width), offset(height))
    };
    if let Ok(image) = Pixmap::decode_png(&data) {
        let transform = fit(image.width() as f32, image.height() as f32);
        // Bilinear filtering skips pixels below half size, so halve first.
        let (mut image, mut transform) = (image, transform);
        while transform.sx < 0.5 && image.width() > 1 && image.height() > 1 {
            image = halve(&image)?;
            transform = fit(image.width() as f32, image.height() as f32);
        }
        let paint = PixmapPaint { quality: FilterQuality::Bilinear, ..Default::default() };
        result.draw_pixmap(0, 0, image.as_ref(), &paint, transform, None);
        return Some(result);
    }
    let tree = usvg::Tree::from_data(&data, &usvg::Options::default(), &usvg::Resolvers::default())
        .ok()?;
    let transform = fit(tree.size().width(), tree.size().height());
    resvg::render(&tree, transform, &mut result.as_mut());
    Some(result)
}

fn halve(image: &Pixmap) -> Option<Pixmap> {
    let mut half = Pixmap::new(image.width() / 2, image.height() / 2)?;
    let (stride, half_width) = (image.width() as usize * 4, half.width() as usize);
    for (i, pixel) in half.data_mut().as_chunks_mut::<4>().0.iter_mut().enumerate() {
        let at = i / half_width * 2 * stride + i % half_width * 8;
        for (c, channel) in pixel.iter_mut().enumerate() {
            let sum: u32 = [at, at + 4, at + stride, at + stride + 4]
                .iter()
                .map(|at| u32::from(image.data()[at + c]))
                .sum();
            *channel = (sum / 4) as u8;
        }
    }
    Some(half)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colors_symbolic_icons() {
        let mut image = Pixmap::new(2, 1).unwrap();
        image.pixels_mut()[0] = tiny_skia::ColorU8::from_rgba(0, 0, 0, 128).premultiply();
        let white = tiny_skia::Color::WHITE;
        let alphas = |one_color| {
            let icon = Icon { image: image.clone(), one_color };
            icon.image(white).pixels().iter().map(|p| (p.red(), p.alpha())).collect::<Vec<_>>()
        };
        assert_eq!(alphas(true), [(128, 128), (0, 0)]);
        assert_eq!(alphas(false), [(0, 128), (0, 0)]);
    }
}
