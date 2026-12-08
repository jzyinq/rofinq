//! The part of CSS that themes can use. docs/theming.md documents it.
//!
//! Everything is checked when a stylesheet is loaded, so that a mistake is
//! reported with its line instead of silently doing nothing.

use std::collections::BTreeMap;

use anyhow::{Context, Result, bail};
use taffy::prelude::*;

pub const ELEMENTS: [&str; 16] = [
    "window",
    "input",
    "placeholder",
    "error",
    "empty",
    "list",
    "row",
    "icon",
    "text",
    "title",
    "subtitle",
    "mode",
    "legend",
    "hint",
    "key",
    "label",
];

/// Red, green, blue and alpha from 0 to 1, not premultiplied.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Color(pub [f32; 4]);

impl Color {
    pub const TRANSPARENT: Self = Self([0.0; 4]);

    pub fn faded(self, opacity: f32) -> Self {
        let [r, g, b, a] = self.0;
        Self([r, g, b, a * opacity])
    }
}

#[derive(Debug, Clone, PartialEq)]
pub enum Background {
    Color(Color),
    /// Degrees, clockwise from upwards, and stops from 0 to 1.
    Gradient(f32, Vec<(f32, Color)>),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shadow {
    pub x: f32,
    pub y: f32,
    pub blur: f32,
    pub spread: f32,
    pub color: Color,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Font {
    pub family: String,
    pub size: f32,
    pub weight: u16,
    pub italic: bool,
    /// Relative to `size`.
    pub line_height: f32,
}

/// The final values for one element. Lengths are in physical pixels.
#[derive(Debug, Clone)]
pub struct Style {
    // Inherited
    pub color: Color,
    pub caret: Option<Color>,
    pub font: Font,
    pub text_align: TextAlign,

    pub layout: taffy::Style,
    pub order: i32,
    pub background: Background,
    /// Top, right, bottom, left. `None` is the text color.
    pub border_color: [Option<Color>; 4],
    pub radius: f32,
    pub shadow: Option<Shadow>,
    pub opacity: f32,
    /// Top, right, bottom, left. Only used for the window.
    pub inset: [Option<Length>; 4],
    pub rows: usize,
    pub columns: usize,
    pub content: Option<String>,
}

impl Style {
    pub fn initial(scale: f32) -> Self {
        Self {
            color: Color([1.0; 4]),
            caret: None,
            font: Font {
                family: "system-ui".into(),
                size: 14.0 * scale,
                weight: 400,
                italic: false,
                line_height: 1.35,
            },
            text_align: TextAlign::Left,
            layout: taffy::Style { display: Display::Flex, ..Default::default() },
            order: 0,
            background: Background::Color(Color::TRANSPARENT),
            border_color: [None; 4],
            radius: 0.0,
            shadow: None,
            opacity: 1.0,
            inset: [None; 4],
            rows: 9,
            columns: 1,
            content: None,
        }
    }

    fn inherit(&self) -> Self {
        Self {
            color: self.color,
            caret: self.caret,
            font: self.font.clone(),
            text_align: self.text_align,
            ..Self::initial(1.0)
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Length {
    Px(f32),
    /// From 0 to 1.
    Percent(f32),
}

/// One element on the way from the window to the one being styled.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Element<'a> {
    pub name: &'a str,
    /// The mode, as a class. Only set on the window and on rows.
    pub class: &'a str,
    pub selected: bool,
    /// `before`, `after` or empty.
    pub pseudo: &'a str,
}

#[derive(Debug, Default, PartialEq)]
struct Compound {
    name: String,
    class: String,
    selected: bool,
    pseudo: String,
}

impl Compound {
    fn matches(&self, element: &Element) -> bool {
        (self.name.is_empty() || self.name == element.name)
            && (self.class.is_empty() || self.class == element.class)
            && (!self.selected || element.selected)
            && self.pseudo == element.pseudo
    }
}

struct Rule {
    selector: Vec<Compound>,
    /// Names and values, with variables filled in.
    declarations: Vec<(String, String)>,
}

impl Rule {
    fn specificity(&self) -> (usize, usize) {
        let count = |f: fn(&Compound) -> usize| self.selector.iter().map(f).sum();
        (
            count(|c| usize::from(!c.class.is_empty()) + usize::from(c.selected)),
            count(|c| usize::from(!c.name.is_empty()) + usize::from(!c.pseudo.is_empty())),
        )
    }

    fn matches(&self, path: &[Element]) -> bool {
        let Some(((last, ancestors), (element, parents))) =
            self.selector.split_last().zip(path.split_last())
        else {
            return false;
        };
        let mut parents = parents.iter().rev();
        last.matches(element) && ancestors.iter().rev().all(|a| parents.any(|p| a.matches(p)))
    }
}

pub struct Stylesheet {
    /// Least specific first.
    rules: Vec<Rule>,
}

impl Stylesheet {
    /// Reads stylesheets given as name and text. Later ones override earlier ones.
    pub fn parse(sources: &[(&str, &str)], classes: &[&str]) -> Result<Self> {
        let mut variables = BTreeMap::new();
        let mut blocks = Vec::new();
        for (source, text) in sources {
            for block in parse_blocks(text).with_context(|| source.to_string())? {
                if block.selector == ":root" {
                    for d in block.declarations {
                        if !d.name.starts_with("--") {
                            bail!("{source}:{}: only --variables belong in :root", d.line);
                        }
                        variables.insert(d.name, d.value);
                    }
                } else {
                    blocks.push((source, block));
                }
            }
        }

        let mut rules = Vec::new();
        for (source, block) in blocks {
            let mut declarations = Vec::new();
            for Declaration { name, value, line } in block.declarations {
                let check = || {
                    let value = substitute(&value, &variables, 0)?;
                    set(&mut Style::initial(1.0), &name, &value, 1.0)
                        .with_context(|| format!("{name}: {value}"))?;
                    Ok::<_, anyhow::Error>(value)
                };
                let value = check().with_context(|| format!("{source}:{line}"))?;
                declarations.push((name, value));
            }
            for selector in block.selector.split(',') {
                let selector = parse_selector(selector, classes)
                    .with_context(|| format!("{source}:{}", block.line))?;
                rules.push(Rule { selector, declarations: declarations.clone() });
            }
        }
        rules.sort_by_key(Rule::specificity);
        Ok(Self { rules })
    }

    /// The style of the last element in `path`, which starts at the window.
    pub fn style(&self, path: &[Element], parent: Option<&Style>, scale: f32) -> Style {
        let mut style = parent.map_or_else(|| Style::initial(scale), Style::inherit);
        for rule in self.rules.iter().filter(|rule| rule.matches(path)) {
            for (name, value) in &rule.declarations {
                // Already checked in `parse`.
                let _ = set(&mut style, name, value, scale);
            }
        }
        style
    }
}

struct Declaration {
    name: String,
    value: String,
    line: usize,
}

struct Block {
    selector: String,
    declarations: Vec<Declaration>,
    line: usize,
}

/// Blanks out comments, keeping line breaks so that line numbers stay right.
fn strip_comments(text: &str) -> Result<String> {
    let mut result = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find("/*") {
        result.push_str(&rest[..start]);
        let line = result.matches('\n').count() + 1;
        let length =
            rest[start..].find("*/").with_context(|| format!("line {line}: unclosed comment"))?;
        result.extend(rest[start..start + length].chars().filter(|c| *c == '\n'));
        rest = &rest[start + length + 2..];
    }
    Ok(result + rest)
}

fn parse_blocks(text: &str) -> Result<Vec<Block>> {
    let text = strip_comments(text)?;
    let line_at = |offset: usize| text[..offset].matches('\n').count() + 1;
    // Where the first character that is not whitespace is.
    let start_of = |from: usize, part: &str| line_at(from + part.len() - part.trim_start().len());
    let mut blocks = Vec::new();
    let mut at = 0;
    while !text[at..].trim().is_empty() {
        let open = find(&text[at..], '{').map(|i| at + i);
        let line = start_of(at, &text[at..]);
        let open = open.with_context(|| format!("line {line}: expected a {{ block"))?;
        let close = find(&text[open + 1..], '}').map(|i| open + 1 + i);
        let close = close.with_context(|| format!("line {line}: this block has no closing }}"))?;
        let selector = text[at..open].trim().to_owned();
        if selector.starts_with('@') {
            bail!("line {line}: @ rules are not supported");
        }
        let mut declarations = Vec::new();
        let mut from = open + 1;
        for part in split(&text[open + 1..close], |c| c == ';') {
            let line = start_of(from, part);
            from += part.len() + 1;
            if part.trim().is_empty() {
                continue;
            }
            let (name, value) = part
                .split_once(':')
                .with_context(|| format!("line {line}: expected name: value;"))?;
            if find(part, '{').is_some() {
                bail!("line {line}: nested rules are not supported, or a }} is missing");
            }
            if value.contains('\n') && split(value, |c| c == ':').len() > 1 {
                bail!("line {line}: a ; is missing");
            }
            let name = name.trim();
            let name =
                if name.starts_with("--") { name.to_owned() } else { name.to_ascii_lowercase() };
            declarations.push(Declaration { name, value: value.trim().to_owned(), line });
        }
        blocks.push(Block { selector, declarations, line });
        at = close + 1;
    }
    Ok(blocks)
}

/// Splits at characters that are not inside quotes or parentheses.
fn split(text: &str, separator: impl Fn(char) -> bool) -> Vec<&str> {
    let (mut parts, mut start, mut depth, mut quote) = (Vec::new(), 0, 0, None);
    for (i, c) in text.char_indices() {
        match (quote, c) {
            (Some(q), _) => quote = (q != c).then_some(q),
            (None, '"' | '\'') => quote = Some(c),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            (None, _) if depth <= 0 && separator(c) => {
                parts.push(&text[start..i]);
                start = i + c.len_utf8();
            }
            _ => {}
        }
    }
    parts.push(&text[start..]);
    parts
}

fn find(text: &str, wanted: char) -> Option<usize> {
    let first = split(text, |c| c == wanted)[0].len();
    (first < text.len()).then_some(first)
}

fn words(text: &str) -> Vec<&str> {
    split(text, char::is_whitespace).into_iter().filter(|w| !w.is_empty()).collect()
}

fn substitute(value: &str, variables: &BTreeMap<String, String>, depth: usize) -> Result<String> {
    let Some(start) = value.find("var(") else { return Ok(value.to_owned()) };
    let length = value[start..].find(')').context("var( without a )")?;
    let name = value[start + 4..start + length].trim();
    let replacement = variables.get(name).with_context(|| format!("{name} is not set in :root"))?;
    if depth > 50 {
        bail!("{name} refers to itself");
    }
    let value = format!("{}{replacement}{}", &value[..start], &value[start + length + 1..]);
    substitute(&value, variables, depth + 1)
}

fn parse_selector(text: &str, classes: &[&str]) -> Result<Vec<Compound>> {
    let text = text.trim();
    let mut selector = Vec::new();
    for part in text.split_whitespace() {
        let mut compound = Compound::default();
        let end = part.find(['.', ':']).unwrap_or(part.len());
        let (name, mut rest) = part.split_at(end);
        if !name.is_empty() && name != "*" {
            if !ELEMENTS.contains(&name) {
                bail!("unknown element {name:?} in {text:?}, use one of {ELEMENTS:?}");
            }
            compound.name = name.to_owned();
        }
        while !rest.is_empty() {
            let marker = if rest.starts_with("::") { 2 } else { 1 };
            let end = rest[marker..].find(['.', ':']).map_or(rest.len(), |i| i + marker);
            let name = &rest[marker..end];
            match &rest[..end] {
                ":selected" => compound.selected = true,
                "::before" | "::after" | ":before" | ":after" => compound.pseudo = name.to_owned(),
                class if class.starts_with('.') && classes.contains(&name) => {
                    compound.class = name.to_owned();
                }
                other => bail!(
                    "unknown {other:?} in {text:?}, use :selected, ::before, ::after or a mode {classes:?} as a class"
                ),
            }
            rest = &rest[end..];
        }
        selector.push(compound);
    }
    if selector.is_empty() {
        bail!("a selector is missing");
    }
    Ok(selector)
}

fn number(text: &str) -> Result<f32> {
    let number: f32 = text.trim().parse().with_context(|| format!("{text:?} is not a number"))?;
    if !number.is_finite() || number.abs() > 100_000.0 {
        bail!("{text} is out of range");
    }
    Ok(number)
}

fn length(text: &str, scale: f32) -> Result<Length> {
    let text = text.trim();
    if let Some(n) = text.strip_suffix('%') {
        Ok(Length::Percent(number(n)? / 100.0))
    } else if let Some(n) = text.strip_suffix("px") {
        Ok(Length::Px(number(n)? * scale))
    } else if let Some(n) = text.strip_suffix("pt") {
        Ok(Length::Px(number(n)? * scale * 4.0 / 3.0))
    } else if number(text).is_ok_and(|n| n == 0.0) {
        Ok(Length::Px(0.0))
    } else {
        bail!("{text:?} is not a length, use px, pt or %")
    }
}

fn pixels(text: &str, scale: f32) -> Result<f32> {
    match length(text, scale)? {
        Length::Px(n) => Ok(n),
        Length::Percent(_) => bail!("% does not work here, use px or pt"),
    }
}

/// Like `pixels`, for properties where a negative value makes no sense.
fn positive(text: &str, scale: f32) -> Result<f32> {
    let n = pixels(text, scale)?;
    if n < 0.0 { bail!("{text} is negative") } else { Ok(n) }
}

/// Between 0 and 1, also written as a percentage.
fn fraction(text: &str) -> Result<f32> {
    let n = match text.trim().strip_suffix('%') {
        Some(n) => number(n)? / 100.0,
        None => number(text)?,
    };
    Ok(n.clamp(0.0, 1.0))
}

fn color(text: &str, current: Color) -> Result<Color> {
    let text = text.trim().to_ascii_lowercase();
    if let Some(hex) = text.strip_prefix('#') {
        let digits: Option<Vec<u32>> = hex.chars().map(|c| c.to_digit(16)).collect();
        let digits = digits.with_context(|| format!("{text:?} is not a color"))?;
        let mut channels: Vec<f32> = match digits.len() {
            3 | 4 => digits.iter().map(|d| (d * 17) as f32 / 255.0).collect(),
            6 | 8 => digits.chunks(2).map(|d| (d[0] * 16 + d[1]) as f32 / 255.0).collect(),
            _ => bail!("{text:?} is not a color, use #rgb, #rgba, #rrggbb or #rrggbbaa"),
        };
        channels.resize(4, 1.0);
        return Ok(Color([channels[0], channels[1], channels[2], channels[3]]));
    }
    if let Some((name, arguments)) = text.strip_suffix(')').and_then(|t| t.split_once('(')) {
        match name {
            "rgb" | "rgba" => {
                let parts: Vec<&str> =
                    arguments.split([',', '/', ' ']).filter(|p| !p.is_empty()).collect();
                if !(3..=4).contains(&parts.len()) {
                    bail!("{text:?}: expected 3 or 4 values");
                }
                let mut result = [1.0; 4];
                for (i, part) in parts.iter().enumerate() {
                    let is_byte = i < 3 && !part.ends_with('%');
                    result[i] = if is_byte {
                        (number(part)? / 255.0).clamp(0.0, 1.0)
                    } else {
                        fraction(part)?
                    };
                }
                return Ok(Color(result));
            }
            "color-mix" => return color_mix(arguments, current),
            _ => bail!("{name}() is not supported, use rgb(), rgba() or color-mix()"),
        }
    }
    let rgb = match text.as_str() {
        "transparent" => return Ok(Color::TRANSPARENT),
        "currentcolor" => return Ok(current),
        "black" => [0, 0, 0],
        "white" => [255, 255, 255],
        "red" => [255, 0, 0],
        "green" => [0, 128, 0],
        "blue" => [0, 0, 255],
        "yellow" => [255, 255, 0],
        "orange" => [255, 165, 0],
        "gray" | "grey" => [128, 128, 128],
        _ => bail!("{text:?} is not a color, use #rrggbb or rgb()"),
    };
    let [r, g, b] = rgb.map(|c| c as f32 / 255.0);
    Ok(Color([r, g, b, 1.0]))
}

/// `color-mix(in srgb, <color> [percent], <color> [percent])`
fn color_mix(arguments: &str, current: Color) -> Result<Color> {
    let [space, a, b] = split(arguments, |c| c == ',')[..] else {
        bail!("expected color-mix(in srgb, color 30%, color)");
    };
    if words(space) != ["in", "srgb"] {
        bail!("color-mix only works \"in srgb\"");
    }
    let part = |text: &str| -> Result<(Color, Option<f32>)> {
        let words = words(text);
        match words[..] {
            [c] => Ok((color(c, current)?, None)),
            [c, p] if p.ends_with('%') => Ok((color(c, current)?, Some(fraction(p)?))),
            _ => bail!("{text:?}: expected a color and a percentage"),
        }
    };
    let ((a, share_a), (b, share_b)) = (part(a)?, part(b)?);
    let (share_a, share_b) = match (share_a, share_b) {
        (None, None) => (0.5, 0.5),
        (Some(a), None) => (a, 1.0 - a),
        (None, Some(b)) => (1.0 - b, b),
        (Some(a), Some(b)) => (a, b),
    };
    let total = share_a + share_b;
    if total <= 0.0 {
        bail!("the percentages add up to 0");
    }
    let (weight_a, weight_b) = (share_a / total * a.0[3], share_b / total * b.0[3]);
    let alpha = weight_a + weight_b;
    if alpha == 0.0 {
        return Ok(Color::TRANSPARENT);
    }
    let mix = |i: usize| (a.0[i] * weight_a + b.0[i] * weight_b) / alpha;
    Ok(Color([mix(0), mix(1), mix(2), alpha * total.min(1.0)]))
}

fn background(text: &str, current: Color) -> Result<Background> {
    if text == "none" {
        return Ok(Background::Color(Color::TRANSPARENT));
    }
    let Some(arguments) = text.strip_prefix("linear-gradient(").and_then(|t| t.strip_suffix(')'))
    else {
        return Ok(Background::Color(color(text, current)?));
    };
    let mut parts = split(arguments, |c| c == ',');
    let angle = match parts[0].trim() {
        "to top" => Some(0.0),
        "to right" => Some(90.0),
        "to bottom" => Some(180.0),
        "to left" => Some(270.0),
        other => other.strip_suffix("deg").map(number).transpose()?,
    };
    if angle.is_some() {
        parts.remove(0);
    }
    if parts.len() < 2 {
        bail!("a gradient needs at least two colors");
    }
    let last = (parts.len() - 1) as f32;
    let stop = |(i, text): (usize, &&str)| match words(text)[..] {
        [c] => Ok((i as f32 / last, color(c, current)?)),
        [c, at] if at.ends_with('%') => Ok((fraction(at)?, color(c, current)?)),
        _ => bail!("{text:?}: expected a color and an optional percentage"),
    };
    let stops = parts.iter().enumerate().map(stop).collect::<Result<_>>()?;
    Ok(Background::Gradient(angle.unwrap_or(180.0), stops))
}

fn shadow(text: &str, scale: f32, current: Color) -> Result<Option<Shadow>> {
    if text == "none" {
        return Ok(None);
    }
    if split(text, |c| c == ',').len() > 1 {
        bail!("only one shadow is supported");
    }
    let (mut lengths, mut tint) = (Vec::new(), current);
    for word in words(text) {
        match word {
            "inset" => bail!("inset shadows are not supported"),
            _ if word.starts_with(|c: char| c.is_ascii_digit() || "-.+".contains(c)) => {
                lengths.push(pixels(word, scale)?);
            }
            _ => tint = color(word, current)?,
        }
    }
    if !(2..=4).contains(&lengths.len()) {
        bail!("expected x, y, blur, spread and a color");
    }
    lengths.resize(4, 0.0);
    // Big shadows cost time and memory, and no screen needs more.
    if lengths.iter().any(|n| n.abs() > 200.0 * scale) || lengths[2] < 0.0 {
        bail!("shadow lengths can be up to 200px, and the blur cannot be negative");
    }
    let [x, y, blur, spread] = [lengths[0], lengths[1], lengths[2], lengths[3]];
    Ok(Some(Shadow { x, y, blur, spread, color: tint }))
}

/// One to four values in CSS order, as top, right, bottom, left.
fn sides<T: Copy>(text: &str, parse: impl Fn(&str) -> Result<T>) -> Result<[T; 4]> {
    let values = words(text).into_iter().map(parse).collect::<Result<Vec<T>>>()?;
    match values[..] {
        [a] => Ok([a; 4]),
        [a, b] => Ok([a, b, a, b]),
        [a, b, c] => Ok([a, b, c, b]),
        [a, b, c, d] => Ok([a, b, c, d]),
        _ => bail!("expected one to four values"),
    }
}

fn side_mut<T>(rect: &mut taffy::Rect<T>, side: usize) -> &mut T {
    [&mut rect.top, &mut rect.right, &mut rect.bottom, &mut rect.left]
        .into_iter()
        .nth(side)
        .unwrap()
}

fn unquote(text: &str) -> &str {
    let text = text.trim();
    let inner = |q| text.strip_prefix(q).and_then(|t: &str| t.strip_suffix(q));
    inner('"').or_else(|| inner('\'')).unwrap_or(text)
}

fn count(text: &str) -> Result<usize> {
    match text.parse() {
        Ok(n) if (1..=100).contains(&n) => Ok(n),
        _ => bail!("expected a whole number from 1 to 100"),
    }
}

fn choose<T: Copy>(text: &str, options: &[(&str, T)]) -> Result<T> {
    let found = options.iter().find(|(name, _)| *name == text).map(|(_, value)| *value);
    found.with_context(|| {
        format!("use one of {:?}", options.iter().map(|o| o.0).collect::<Vec<_>>())
    })
}

fn set(style: &mut Style, name: &str, value: &str, scale: f32) -> Result<()> {
    const SIDES: [&str; 4] = ["top", "right", "bottom", "left"];
    let current = style.color;
    let layout = &mut style.layout;
    let padding = |v: &str| {
        Ok(match length(v, scale)? {
            Length::Px(n) if n >= 0.0 => LengthPercentage::length(n),
            Length::Percent(n) if n >= 0.0 => LengthPercentage::percent(n),
            _ => bail!("{v} is negative"),
        })
    };
    let margin = |v: &str| {
        Ok(match v {
            "auto" => LengthPercentageAuto::auto(),
            _ => match length(v, scale)? {
                Length::Px(n) => LengthPercentageAuto::length(n),
                Length::Percent(n) => LengthPercentageAuto::percent(n),
            },
        })
    };
    let size = |v: &str| -> Result<Dimension> {
        match v {
            "auto" | "none" => Ok(Dimension::auto()),
            _ => Ok(match length(v, scale)? {
                Length::Px(n) => Dimension::length(n.max(0.0)),
                Length::Percent(n) => Dimension::percent(n.max(0.0)),
            }),
        }
    };
    let limit = |v: &str| margin(if v == "none" { "auto" } else { v });
    // A border never disappears or blurs because of the display scale.
    let border_width = |v: &str| {
        let n = positive(v, scale)?;
        Ok(if n > 0.0 { n.round().max(1.0) } else { 0.0 })
    };
    let side = |prefix: &str, suffix: &str| {
        let side = name.strip_prefix(prefix)?.strip_suffix(suffix)?;
        SIDES.iter().position(|s| *s == side)
    };

    match name {
        "color" => style.color = color(value, current)?,
        "caret-color" => style.caret = Some(color(value, current)?),
        "background" | "background-color" => style.background = background(value, current)?,
        "opacity" => style.opacity = fraction(value)?,
        "box-shadow" => style.shadow = shadow(value, scale, current)?,

        "font-family" => style.font.family = value.to_owned(),
        "font-size" => {
            style.font.size = positive(value, scale)?.clamp(scale, 200.0 * scale);
        }
        "font-weight" => {
            style.font.weight = match value {
                "normal" => 400,
                "bold" => 700,
                _ => (number(value)? as u16).clamp(1, 1000),
            }
        }
        "font-style" => style.font.italic = choose(value, &[("normal", false), ("italic", true)])?,
        "line-height" => {
            style.font.line_height =
                number(value).context("use a number without a unit, like 1.4")?.clamp(0.5, 10.0);
        }
        "text-align" => {
            let options = [
                ("left", TextAlign::Left),
                ("center", TextAlign::Center),
                ("right", TextAlign::Right),
            ];
            style.text_align = choose(value, &options)?;
        }
        "content" => style.content = (value != "none").then(|| unquote(value).to_owned()),

        "border-radius" => style.radius = positive(value, scale)?,
        "border-width" => {
            for (i, width) in sides(value, border_width)?.into_iter().enumerate() {
                *side_mut(&mut layout.border, i) = LengthPercentage::length(width);
            }
        }
        "border-color" => style.border_color = sides(value, |v| color(v, current))?.map(Some),
        "border" | "border-top" | "border-right" | "border-bottom" | "border-left" => {
            let (mut width, mut tint) = (0.0, None);
            for word in words(value) {
                match word {
                    "none" | "solid" => {}
                    _ if word.starts_with(|c: char| c.is_ascii_digit()) => {
                        width = border_width(word)?
                    }
                    _ => tint = Some(color(word, current)?),
                }
            }
            for i in (0..4).filter(|i| name == "border" || side("border-", "") == Some(*i)) {
                *side_mut(&mut layout.border, i) = LengthPercentage::length(width);
                style.border_color[i] = tint;
            }
        }

        "padding" => {
            for (i, v) in sides(value, padding)?.into_iter().enumerate() {
                *side_mut(&mut layout.padding, i) = v;
            }
        }
        "margin" => {
            for (i, v) in sides(value, margin)?.into_iter().enumerate() {
                *side_mut(&mut layout.margin, i) = v;
            }
        }
        _ if side("padding-", "").is_some() => {
            *side_mut(&mut layout.padding, side("padding-", "").unwrap()) = padding(value)?;
        }
        _ if side("margin-", "").is_some() => {
            *side_mut(&mut layout.margin, side("margin-", "").unwrap()) = margin(value)?;
        }
        _ if side("", "").is_some() => {
            style.inset[side("", "").unwrap()] =
                if value == "auto" { None } else { Some(length(value, scale)?) };
        }
        "gap" => {
            let gaps = words(value).into_iter().map(padding).collect::<Result<Vec<_>>>()?;
            layout.gap = match gaps[..] {
                [gap] => Size { width: gap, height: gap },
                [rows, columns] => Size { width: columns, height: rows },
                _ => bail!("expected one or two values"),
            };
        }

        "width" => layout.size.width = size(value)?,
        "height" => layout.size.height = size(value)?,
        "min-width" => layout.min_size.width = limit(value)?,
        "min-height" => layout.min_size.height = limit(value)?,
        "max-width" => layout.max_size.width = limit(value)?,
        "max-height" => layout.max_size.height = limit(value)?,

        "display" => {
            layout.display = choose(value, &[("flex", Display::Flex), ("none", Display::None)])?;
        }
        "flex-direction" => {
            let options = [
                ("row", FlexDirection::Row),
                ("column", FlexDirection::Column),
                ("row-reverse", FlexDirection::RowReverse),
                ("column-reverse", FlexDirection::ColumnReverse),
            ];
            layout.flex_direction = choose(value, &options)?;
        }
        "flex-wrap" => {
            layout.flex_wrap =
                choose(value, &[("nowrap", FlexWrap::NoWrap), ("wrap", FlexWrap::Wrap)])?;
        }
        "flex-grow" => layout.flex_grow = number(value)?.max(0.0),
        "flex-shrink" => layout.flex_shrink = number(value)?.max(0.0),
        "flex-basis" => layout.flex_basis = size(value)?,
        "align-items" | "align-self" => {
            let options = [
                ("stretch", AlignItems::STRETCH),
                ("center", AlignItems::CENTER),
                ("flex-start", AlignItems::FLEX_START),
                ("start", AlignItems::FLEX_START),
                ("flex-end", AlignItems::FLEX_END),
                ("end", AlignItems::FLEX_END),
                ("baseline", AlignItems::BASELINE),
            ];
            let align = choose(value, &options)?;
            if name == "align-items" {
                layout.align_items = align;
            } else {
                layout.align_self = Some(align);
            }
        }
        "justify-content" => {
            let options = [
                ("flex-start", JustifyContent::FLEX_START),
                ("start", JustifyContent::FLEX_START),
                ("center", JustifyContent::CENTER),
                ("flex-end", JustifyContent::FLEX_END),
                ("end", JustifyContent::FLEX_END),
                ("space-between", JustifyContent::SPACE_BETWEEN),
                ("space-around", JustifyContent::SPACE_AROUND),
                ("space-evenly", JustifyContent::SPACE_EVENLY),
            ];
            layout.justify_content = choose(value, &options)?;
        }
        "order" => style.order = number(value)? as i32,
        "rows" => style.rows = count(value)?,
        "columns" => style.columns = count(value)?,
        _ if name.starts_with("--") => bail!("variables belong in :root {{ }}"),
        _ => bail!("{name} is not supported, see docs/theming.md for the properties that are"),
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Stylesheet> {
        Stylesheet::parse(&[("t.css", text)], &["drun"])
    }

    fn error(text: &str) -> String {
        format!("{:#}", parse(text).err().expect(text))
    }

    #[test]
    fn cascade() {
        let css = ":root { --a: #f00; --b: var(--a); }
            row:selected title { color: var(--b); }
            title { color: blue; font-size: 10px }
            window.drun title { font-weight: bold; }
            row { color: white }";
        let sheet = parse(css).unwrap();
        let style = |class, selected| {
            let row = Element { name: "row", selected, ..Default::default() };
            let window = Element { name: "window", class, ..Default::default() };
            let path = [window, row, Element { name: "title", ..Default::default() }];
            sheet.style(&path, None, 2.0)
        };
        assert_eq!(style("run", true).color, Color([1.0, 0.0, 0.0, 1.0]));
        assert_eq!(style("run", false).color, Color([0.0, 0.0, 1.0, 1.0]));
        assert_eq!((style("run", false).font.weight, style("drun", false).font.weight), (400, 700));
        assert_eq!(style("run", false).font.size, 20.0);
    }

    #[test]
    fn values() {
        let mixed = color("color-mix(in srgb, #ff0000 30%, transparent)", Color::TRANSPARENT);
        assert_eq!(mixed.unwrap(), Color([1.0, 0.0, 0.0, 0.3]));
        let black = Color([0.0, 0.0, 0.0, 1.0]);
        assert_eq!(color("rgb(0 0 0 / 50%)", black).unwrap(), black.faded(0.5));
        assert_eq!(sides("1 2 3", number).unwrap(), [1.0, 2.0, 3.0, 2.0]);
        let shadow = shadow("0 6px 32px rgba(0, 0, 0, 0.6)", 1.0, black).unwrap().unwrap();
        assert_eq!((shadow.y, shadow.blur, shadow.color), (6.0, 32.0, black.faded(0.6)));
        parse("row::before { content: \"a;}b:\"; } /* { */ row { }").unwrap();
    }

    #[test]
    fn errors_name_the_line() {
        for (css, expected) in [
            ("row {\n\n  colour: red;\n}", "t.css:3: colour: red: colour is not supported"),
            ("row {\n color: #12;\n}", "t.css:2"),
            ("/* a\n b */\nbutton { }", "t.css:3: unknown element \"button\""),
            ("row { color: var(--x); }", "--x is not set"),
            (":root { --x: var(--x); } row { color: var(--x); }", "refers to itself"),
            ("row {\n color: red\n width: 5px;\n}", "line 2: a ; is missing"),
            ("row { color: red;\ntitle { color: red; }", "line 2: nested"),
            ("row { color: red;", "no closing }"),
            ("row.nope { }", "unknown \".nope\""),
            ("row { width: 5; }", "is not a length"),
        ] {
            let error = error(css);
            assert!(error.contains(expected), "{css:?} gave {error:?}");
        }
    }
}
