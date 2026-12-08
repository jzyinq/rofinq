//! Finds fonts, and measures and draws text.
//!
//! Reading every installed font would take longer than everything else
//! together, so fontconfig picks the few files that are needed.

use std::collections::{HashMap, HashSet};
use std::ffi::{CStr, CString};
use std::path::PathBuf;
use std::ptr::null_mut;

use cosmic_text::fontdb::{Database, Source};
use cosmic_text::{
    Attrs, Buffer, Cursor, Ellipsize, EllipsizeHeightLimit, Fallback, Family, FontSystem, Metrics,
    Shaping, Style, SwashCache, SwashContent, Weight, Wrap,
};
use fontconfig_sys as fc;
use tiny_skia::PixmapMut;
use unicode_script::Script;

use crate::css::{Color, Font};

/// Other fonts are only loaded for characters that they have, so their order
/// does not matter. But many have black and white emoji.
struct ColorEmojiFirst;

impl Fallback for ColorEmojiFirst {
    fn common_fallback(&self) -> &[&'static str] {
        &["Noto Color Emoji", "Twemoji", "JoyPixels"]
    }

    fn forbidden_fallback(&self) -> &[&'static str] {
        &[]
    }

    fn script_fallback(&self, _: Script, _: &str) -> &[&'static str] {
        &[]
    }
}

pub struct Fonts {
    system: FontSystem,
    glyphs: SwashCache,
    /// The family that fontconfig chose for a family list, weight and slant.
    families: HashMap<(String, u16, bool), String>,
    loaded: HashSet<(PathBuf, i32)>,
    /// Characters that had no glyph, and for which a font was looked up.
    looked_up: HashSet<char>,
}

impl Fonts {
    pub fn new() -> Self {
        Self {
            system: FontSystem::new_with_locale_and_db_and_fallback(
                "en-US".into(),
                Database::new(),
                ColorEmojiFirst,
            ),
            glyphs: SwashCache::new(),
            families: HashMap::new(),
            loaded: HashSet::new(),
            looked_up: HashSet::new(),
        }
    }

    /// The name of the family that stands in for `font.family`. Loads it if needed.
    pub fn family(&mut self, font: &Font) -> String {
        let key = (font.family.clone(), font.weight, font.italic);
        if let Some(family) = self.families.get(&key) {
            return family.clone();
        }
        let family = self.load(font, None).unwrap_or_else(|| "sans-serif".into());
        self.families.insert(key, family.clone());
        family
    }

    /// Loads the best font, or the best one that has a character.
    fn load(&mut self, font: &Font, character: Option<char>) -> Option<String> {
        let (path, index, family) = find_font(font, character)?;
        if self.loaded.insert((path.clone(), index)) {
            // SAFETY: the file is mapped, and system fonts are replaced rather
            // than changed in place.
            let data = unsafe { memmap2::Mmap::map(&std::fs::File::open(path).ok()?).ok()? };
            self.system.db_mut().load_font_source(Source::Binary(std::sync::Arc::new(data)));
        }
        Some(family)
    }

    /// Lays text out. With a width, it either wraps or ends in an ellipsis.
    pub fn shape(&mut self, text: &str, font: &Font, width: Option<f32>, wrap: bool) -> Buffer {
        let mut buffer = self.shape_once(text, font, width, wrap);
        let mut missing = HashSet::new();
        for run in buffer.layout_runs() {
            for glyph in run.glyphs.iter().filter(|g| g.glyph_id == 0) {
                missing.extend(run.text.get(glyph.start..glyph.end).unwrap_or_default().chars());
            }
        }
        missing.retain(|c| !c.is_whitespace() && self.looked_up.insert(*c));
        if !missing.is_empty() {
            for character in missing {
                self.load(font, Some(character));
            }
            buffer = self.shape_once(text, font, width, wrap);
        }
        buffer
    }

    fn shape_once(&mut self, text: &str, font: &Font, width: Option<f32>, wrap: bool) -> Buffer {
        let family = self.family(font);
        let attrs = Attrs::new()
            .family(Family::Name(&family))
            .weight(Weight(font.weight))
            .style(if font.italic { Style::Italic } else { Style::Normal });
        let metrics = Metrics::new(font.size, (font.size * font.line_height).round().max(1.0));
        let mut buffer = Buffer::new_empty(metrics);
        if wrap {
            buffer.set_wrap(Wrap::WordOrGlyph);
        } else {
            buffer.set_wrap(Wrap::None);
            if width.is_some() {
                buffer.set_ellipsize(Ellipsize::End(EllipsizeHeightLimit::Lines(1)));
            }
        }
        buffer.set_size(width, None);
        // Titles can contain line breaks, but a row has only one line.
        let text: String = text.chars().map(|c| if c.is_control() { ' ' } else { c }).collect();
        buffer.set_text(&text, &attrs, Shaping::Advanced, None);
        buffer.shape_until_scroll(&mut self.system, false);
        buffer
    }

    /// Draws with the top left corner at `x`, `y`, only inside `clip`
    /// (left, top, right, bottom).
    pub fn draw(
        &mut self,
        pixmap: &mut PixmapMut,
        buffer: &Buffer,
        (x, y): (f32, f32),
        clip: [i32; 4],
        color: Color,
    ) {
        let (width, height) = (pixmap.width() as i32, pixmap.height() as i32);
        let [left, top, right, bottom] = clip;
        let (left, top) = (left.max(0), top.max(0));
        let (right, bottom) = (right.min(width), bottom.min(height));
        let data = pixmap.data_mut();
        for run in buffer.layout_runs() {
            for glyph in run.glyphs {
                let glyph = glyph.physical((x, y + run.line_y), 1.0);
                let Some(image) = self.glyphs.get_image(&mut self.system, glyph.cache_key) else {
                    continue;
                };
                let place = image.placement;
                let is_color = image.content == SwashContent::Color;
                let bytes = if is_color { 4 } else { 1 };
                for row in 0..place.height as i32 {
                    let py = glyph.y - place.top + row;
                    if py < top || py >= bottom {
                        continue;
                    }
                    for column in 0..place.width as i32 {
                        let px = glyph.x + place.left + column;
                        if px < left || px >= right {
                            continue;
                        }
                        let at = (row * place.width as i32 + column) as usize * bytes;
                        let source = if is_color {
                            let pixel = &image.data[at..at + 4];
                            let alpha = f32::from(pixel[3]) / 255.0 * color.0[3];
                            let channel = |i: usize| f32::from(pixel[i]) / 255.0 * alpha;
                            [channel(0), channel(1), channel(2), alpha]
                        } else {
                            let alpha = f32::from(image.data[at]) / 255.0 * color.0[3];
                            [color.0[0] * alpha, color.0[1] * alpha, color.0[2] * alpha, alpha]
                        };
                        if source[3] > 0.0 {
                            let at = (py * width + px) as usize * 4;
                            blend(&mut data[at..at + 4], source);
                        }
                    }
                }
            }
        }
    }
}

/// Puts a premultiplied color over a premultiplied pixel.
pub fn blend(pixel: &mut [u8], source: [f32; 4]) {
    let behind = 1.0 - source[3];
    for (channel, source) in pixel.iter_mut().zip(source) {
        *channel = (source * 255.0 + f32::from(*channel) * behind + 0.5) as u8;
    }
}

pub fn width(buffer: &Buffer) -> f32 {
    buffer.layout_runs().map(|run| run.line_w).fold(0.0, f32::max)
}

pub fn height(buffer: &Buffer) -> f32 {
    buffer.layout_runs().map(|run| run.line_top + run.line_height).fold(0.0, f32::max)
}

/// The distance from the start of the text to the caret at a byte offset.
pub fn caret(buffer: &Buffer, offset: usize) -> f32 {
    buffer.cursor_position(&Cursor::new(0, offset)).map_or(0.0, |(x, _)| x)
}

fn find_font(font: &Font, character: Option<char>) -> Option<(PathBuf, i32, String)> {
    let system = || {
        let font = crate::kde::setting("General", "font").unwrap_or_default();
        font.split(',').next().filter(|f| !f.is_empty()).unwrap_or("Noto Sans").to_owned()
    };
    let families: Vec<CString> = font
        .family
        .split(',')
        .map(|f| f.trim().trim_matches(['"', '\'']))
        .map(|f| if f == "system-ui" { system() } else { f.to_owned() })
        .filter_map(|f| CString::new(f).ok())
        .collect();
    let weight = match font.weight {
        0..350 => fc::constants::FC_WEIGHT_LIGHT,
        350..450 => fc::constants::FC_WEIGHT_REGULAR,
        450..550 => fc::constants::FC_WEIGHT_MEDIUM,
        550..650 => fc::constants::FC_WEIGHT_DEMIBOLD,
        650..750 => fc::constants::FC_WEIGHT_BOLD,
        _ => fc::constants::FC_WEIGHT_BLACK,
    };

    // SAFETY: every object is created, used and destroyed here, strings are
    // copied, and a null configuration means the default one.
    unsafe {
        let pattern = fc::FcPatternCreate();
        // Otherwise a black and white font with a few symbols often wins.
        if character.is_some_and(|c| c as u32 >= 0x1f000) {
            fc::FcPatternAddString(pattern, c"family".as_ptr(), c"emoji".as_ptr().cast());
        }
        for family in &families {
            fc::FcPatternAddString(pattern, c"family".as_ptr(), family.as_ptr().cast());
        }
        fc::FcPatternAddInteger(pattern, c"weight".as_ptr(), weight);
        let slant = if font.italic { fc::constants::FC_SLANT_ITALIC } else { 0 };
        fc::FcPatternAddInteger(pattern, c"slant".as_ptr(), slant);
        if let Some(character) = character {
            let characters = fc::FcCharSetCreate();
            fc::FcCharSetAddChar(characters, character as u32);
            fc::FcPatternAddCharSet(pattern, c"charset".as_ptr(), characters);
            fc::FcCharSetDestroy(characters);
        }
        fc::FcConfigSubstitute(null_mut(), pattern, fc::FcMatchPattern);
        fc::FcDefaultSubstitute(pattern);
        let mut result = fc::FcResultNoMatch;
        let found = fc::FcFontMatch(null_mut(), pattern, &mut result);
        fc::FcPatternDestroy(pattern);
        if found.is_null() {
            return None;
        }
        let string = |name: &CStr| {
            let mut value = null_mut();
            let result = fc::FcPatternGetString(found, name.as_ptr(), 0, &mut value);
            (result == fc::FcResultMatch)
                .then(|| CStr::from_ptr(value.cast()).to_string_lossy().into_owned())
        };
        let (path, family) = (string(c"file"), string(c"family"));
        let mut index = 0;
        fc::FcPatternGetInteger(found, c"index".as_ptr(), 0, &mut index);
        fc::FcPatternDestroy(found);
        Some((path?.into(), index, family?))
    }
}
