//! Lays out and draws the window from a stylesheet.

use std::time::Instant;

use cosmic_text::Buffer;
use taffy::prelude::*;
use tiny_skia::{
    FillRule, GradientStop, LinearGradient, Paint, Path, PathBuilder, Pixmap, PixmapMut,
    PixmapPaint, Point, Rect, Shader, SpreadMode, Transform,
};

use crate::css::{Background, Color, Element, Font, Length, Shadow, Style, Stylesheet, TextAlign};
use crate::icons::Icons;
use crate::modes::{self, Item};
use crate::text::{self, Fonts};

/// What to draw.
pub struct View<'a> {
    pub mode: &'a str,
    pub prompt: &'a str,
    pub error: Option<&'a str>,
    pub query: &'a str,
    /// Byte offset in `query`.
    pub caret: usize,
    pub items: &'a [Item],
    pub selected: usize,
    /// The first visible item of the last frame.
    pub first: usize,
    /// Keys and what they do with the selected item.
    pub legend: Vec<(String, String)>,
}

/// A drawn window, in physical pixels.
pub struct Frame {
    pub pixmap: Pixmap,
    /// The position of `pixmap` on the screen. The shadow is part of it.
    pub x: i32,
    pub y: i32,
    /// The window without its shadow, on the screen.
    pub window: [i32; 4],
    /// Visible items, on the screen.
    pub rows: Vec<(usize, [i32; 4])>,
    pub first: usize,
    /// How far Page Up and Page Down go.
    pub page: usize,
    pub columns: usize,
}

pub struct Renderer {
    sheet: Stylesheet,
    fonts: Fonts,
    icons: Icons,
}

enum Content {
    /// A box with other boxes in it, or an empty one.
    Box,
    Text {
        text: String,
        wrap: bool,
        shaped: Option<Buffer>,
    },
    /// The text being typed, with a caret at a byte offset.
    Input {
        text: String,
        caret: usize,
    },
    Icon(String),
}

struct Node {
    style: Style,
    content: Content,
    item: Option<usize>,
}

type Tree = TaffyTree<Node>;

impl Renderer {
    pub fn new(sheet: Stylesheet, fonts: Fonts, icon_theme: Option<String>) -> Self {
        Self { sheet, fonts, icons: Icons::new(icon_theme) }
    }

    /// For another theme while the window is open.
    pub fn set_sheet(&mut self, sheet: Stylesheet) {
        self.sheet = sheet;
    }

    /// Draws for a screen of the given physical size.
    pub fn render(&mut self, view: &View, screen: (u32, u32), scale: f32) -> Frame {
        let started = Instant::now();
        let window = [Element { name: "window", class: view.mode, ..Default::default() }];
        let window_style = self.sheet.style(&window, None, scale);
        let list_path = [window[0], Element { name: "list", ..Default::default() }];
        let list_style = self.sheet.style(&list_path, Some(&window_style), scale);
        let columns = list_style.columns;

        // Show fewer rows if the window would not fit on the screen.
        let mut rows = list_style.rows;
        let (tree, root, first, position) = loop {
            let first = scroll(view, rows, columns);
            let shown = first..view.items.len().min(first + rows * columns);
            let (mut tree, root) = self.build(view, shown, &window_style, &list_style, scale);
            self.layout(&mut tree, root, screen);
            let size = tree.layout(root).unwrap().size;
            let position = place(&window_style, size, screen);
            let fits = position.1 >= 0 && position.1 as f32 + size.height <= screen.1 as f32;
            if fits || rows == 1 {
                break (tree, root, first, position);
            }
            rows -= 1;
        };
        let step = crate::timing("frame: layout", started);

        let size = tree.layout(root).unwrap().size;
        // Room for the shadow around the window.
        let margins = window_style.shadow.map_or([0; 4], |s| {
            let reach = s.blur * 1.25 + s.spread;
            [reach - s.x, reach - s.y, reach + s.x, reach + s.y].map(|m| m.max(0.0).ceil() as i32)
        });
        let limit = |length: f32, margins: i32| (length as i32 + margins).clamp(1, 16_384) as u32;
        let mut pixmap = Pixmap::new(
            limit(size.width, margins[0] + margins[2]),
            limit(size.height, margins[1] + margins[3]),
        )
        .expect("the size is not zero");

        let (x, y) = (position.0 - margins[0], position.1 - margins[1]);
        let origin = (margins[0] as f32, margins[1] as f32);
        let mut rows_at = Vec::new();

        let icons: Vec<(&str, u32)> = icons(&tree, root);
        if let Some((_, size)) = icons.first() {
            let names: Vec<&str> = icons.iter().map(|(name, _)| *name).collect();
            self.icons.load(&names, *size);
        }
        let step = crate::timing("frame: icons", step);
        self.paint(&mut pixmap.as_mut(), &tree, root, origin, 1.0, &mut rows_at);
        crate::timing("frame: paint", step);

        for (_, [left, top, right, bottom]) in &mut rows_at {
            (*left, *right, *top, *bottom) = (*left + x, *right + x, *top + y, *bottom + y);
        }
        let window = [
            position.0,
            position.1,
            position.0 + size.width as i32,
            position.1 + size.height as i32,
        ];
        Frame { pixmap, x, y, window, rows: rows_at, first, page: rows * columns, columns }
    }

    fn build(
        &self,
        view: &View,
        shown: std::ops::Range<usize>,
        window_style: &Style,
        list_style: &Style,
        scale: f32,
    ) -> (Tree, NodeId) {
        let element = |name| Element { name, ..Default::default() };
        let builder = Builder { sheet: &self.sheet, scale };
        let mut tree = Tree::new();
        let window = [Element { class: view.mode, ..element("window") }];

        let input_path = [window[0], element("input")];
        let input_style = builder.sheet.style(&input_path, Some(window_style), scale);
        let typed = if view.query.is_empty() {
            let path = [window[0], element("input"), element("placeholder")];
            let mut style = builder.sheet.style(&path, Some(&input_style), scale);
            style.layout.flex_grow = 1.0;
            builder.leaf(&mut tree, style, Content::Input { text: view.prompt.into(), caret: 0 })
        } else {
            let mut style = input_style.clone();
            let plain = Style::initial(scale);
            style.layout = plain.layout;
            style.layout.flex_grow = 1.0;
            style.background = plain.background;
            (style.shadow, style.opacity, style.order) = (None, 1.0, 0);
            let content = Content::Input { text: view.query.into(), caret: view.caret };
            builder.leaf(&mut tree, style, content)
        };
        let input = builder.container(&mut tree, &input_path, input_style, vec![typed], None);

        let mut children = vec![input];
        let mut message = |tree: &mut Tree, name, text: &str| {
            let style = builder.sheet.style(&[window[0], element(name)], Some(window_style), scale);
            let content = Content::Text { text: text.into(), wrap: true, shaped: None };
            children.push(builder.leaf(tree, style, content));
        };
        if let Some(error) = view.error {
            message(&mut tree, "error", error);
        }
        if view.items.is_empty() {
            message(&mut tree, "empty", "No matches");
        } else {
            let list_path = [window[0], element("list")];
            let columns = list_style.columns;
            let mut lines = Vec::new();
            let numbers: Vec<usize> = shown.collect();
            for numbers in numbers.chunks(columns) {
                let mut cells: Vec<NodeId> = numbers
                    .iter()
                    .map(|i| {
                        let selected = *i == view.selected;
                        builder.row(
                            &mut tree,
                            &list_path,
                            list_style,
                            &view.items[*i],
                            *i,
                            selected,
                        )
                    })
                    .collect();
                // Empty cells keep the last line aligned with the others.
                while cells.len() < columns {
                    let row_path = [list_path[0], list_path[1], element("row")];
                    let row = builder.sheet.style(&row_path, Some(list_style), scale);
                    let mut style = Style::initial(scale);
                    style.layout = row.layout;
                    style.layout.flex_grow = 1.0;
                    style.layout.flex_basis = Dimension::length(0.0);
                    style.border_color = [Some(Color::TRANSPARENT); 4];
                    cells.push(builder.leaf(&mut tree, style, Content::Box));
                }
                let mut style = Style::initial(scale);
                style.layout.gap = list_style.layout.gap;
                let line = builder.leaf(&mut tree, style, Content::Box);
                tree.set_children(line, &cells).unwrap();
                lines.push(line);
            }
            children.push(builder.container(
                &mut tree,
                &list_path,
                list_style.clone(),
                lines,
                None,
            ));
        }
        if !view.legend.is_empty() {
            children.push(builder.legend(&mut tree, window[0], window_style, &view.legend));
        }
        let root = builder.container(&mut tree, &window, window_style.clone(), children, None);
        (tree, root)
    }

    fn layout(&mut self, tree: &mut Tree, root: NodeId, screen: (u32, u32)) {
        let fonts = &mut self.fonts;
        let available = Size {
            width: AvailableSpace::Definite(screen.0 as f32),
            height: AvailableSpace::Definite(screen.1 as f32),
        };
        tree.compute_layout_with_measure(root, available, |inputs, _, node, style| {
            taffy::compute_leaf_layout(
                inputs,
                style,
                |_, _| 0.0,
                |known, available| match node {
                    Some(node) => measure(fonts, node, known, available),
                    None => Size::ZERO,
                },
            )
        })
        .expect("the tree is complete");
    }

    fn paint(
        &mut self,
        pixmap: &mut PixmapMut,
        tree: &Tree,
        id: NodeId,
        parent: (f32, f32),
        opacity: f32,
        rows: &mut Vec<(usize, [i32; 4])>,
    ) {
        let (layout, node) = (tree.layout(id).unwrap(), tree.get_node_context(id).unwrap());
        let style = &node.style;
        if style.layout.display == Display::None {
            return;
        }
        let opacity = opacity * style.opacity;
        let (x, y) = (parent.0 + layout.location.x, parent.1 + layout.location.y);
        let (width, height) = (layout.size.width, layout.size.height);
        if let Some(item) = node.item {
            rows.push((item, [x, y, x + width, y + height].map(|n| n as i32)));
        }
        let area = Area { x, y, width, height };
        if let Some(shadow) = &style.shadow {
            paint_shadow(pixmap, &area, style.radius, shadow, opacity);
        }
        paint_box(pixmap, &area, style, &layout.border, opacity);

        let inner = Area {
            x: x + layout.border.left + layout.padding.left,
            y: y + layout.border.top + layout.padding.top,
            width: layout.content_box_width(),
            height: layout.content_box_height(),
        };
        let color = style.color.faded(opacity);
        match &node.content {
            Content::Box => {
                for child in tree.children(id).unwrap() {
                    self.paint(pixmap, tree, child, (x, y), opacity, rows);
                }
            }
            Content::Icon(name) => {
                let size = inner.width.min(inner.height) as u32;
                let Some(icon) = self.icons.get(name, size) else { return };
                let paint = PixmapPaint { opacity, ..Default::default() };
                let (x, y) = (inner.x as i32, inner.y as i32);
                let image = icon.image(skia(style.color));
                pixmap.draw_pixmap(
                    x,
                    y,
                    image.as_ref().as_ref(),
                    &paint,
                    Transform::identity(),
                    None,
                );
            }
            Content::Text { text, wrap, shaped } => {
                let fits = shaped.as_ref().filter(|b| text::width(b) <= inner.width);
                let fitted;
                let buffer = match fits {
                    Some(buffer) => buffer,
                    None => {
                        fitted = self.fonts.shape(text, &style.font, Some(inner.width), *wrap);
                        &fitted
                    }
                };
                let spare = (inner.width - text::width(buffer)).max(0.0);
                let x = inner.x
                    + match style.text_align {
                        TextAlign::Left => 0.0,
                        TextAlign::Center => (spare / 2.0).round(),
                        TextAlign::Right => spare.floor(),
                    };
                // Text is centered in a box that is higher than it.
                let y = inner.y + ((inner.height - text::height(buffer)) / 2.0).max(0.0).floor();
                let clip = [x, y, inner.x + inner.width + 1.0, f32::MAX].map(|n| n as i32);
                let clip = [clip[0] - 2, clip[1] - 2, clip[2], clip[3]];
                self.fonts.draw(pixmap, buffer, (x, y), clip, color);
            }
            Content::Input { text, caret } => {
                let buffer = self.fonts.shape(text, &style.font, None, false);
                let caret_width = (style.font.size / 14.0).round().max(1.0);
                let caret = text::caret(&buffer, *caret).round();
                // Long text scrolls so that the caret stays visible.
                let scrolled = (caret + caret_width - inner.width).max(0.0);
                let line = text::height(&buffer);
                let y = inner.y + ((inner.height - line) / 2.0).floor();
                let clip = [inner.x - 1.0, inner.y, inner.x + inner.width, inner.y + inner.height];
                let clip = clip.map(|n| n as i32);
                self.fonts.draw(pixmap, &buffer, (inner.x - scrolled, y), clip, color);
                let area =
                    Area { x: inner.x + caret - scrolled, y, width: caret_width, height: line };
                let tint = style.caret.unwrap_or(style.color).faded(opacity);
                fill(pixmap, area.path(0.0), solid(tint), FillRule::Winding);
            }
        }
    }
}

struct Builder<'a> {
    sheet: &'a Stylesheet,
    scale: f32,
}

impl Builder<'_> {
    fn leaf(&self, tree: &mut Tree, style: Style, content: Content) -> NodeId {
        let layout = style.layout.clone();
        tree.new_leaf_with_context(layout, Node { style, content, item: None }).unwrap()
    }

    /// Adds `::before` and `::after`, and sorts the children by `order`.
    fn container(
        &self,
        tree: &mut Tree,
        path: &[Element],
        style: Style,
        mut children: Vec<NodeId>,
        item: Option<usize>,
    ) -> NodeId {
        for pseudo in ["before", "after"] {
            let mut path = path.to_vec();
            path.last_mut().unwrap().pseudo = pseudo;
            let own = self.sheet.style(&path, Some(&style), self.scale);
            let Some(text) = own.content.clone() else { continue };
            let leaf = self.leaf(tree, own, Content::Text { text, wrap: false, shaped: None });
            children.insert(if pseudo == "before" { 0 } else { children.len() }, leaf);
        }
        children.sort_by_key(|child| tree.get_node_context(*child).unwrap().style.order);
        let id = self.leaf(tree, style, Content::Box);
        tree.get_node_context_mut(id).unwrap().item = item;
        tree.set_children(id, &children).unwrap();
        id
    }

    fn legend(
        &self,
        tree: &mut Tree,
        window: Element,
        window_style: &Style,
        legend: &[(String, String)],
    ) -> NodeId {
        let element = |name| Element { name, ..Default::default() };
        let path = [window, element("legend")];
        let style = self.sheet.style(&path, Some(window_style), self.scale);
        let mut hints = Vec::new();
        for (key, label) in legend {
            let path = [path[0], path[1], element("hint")];
            let hint_style = self.sheet.style(&path, Some(&style), self.scale);
            let parts = [("key", key), ("label", label)].map(|(name, text)| {
                let path = [path[0], path[1], path[2], element(name)];
                let style = self.sheet.style(&path, Some(&hint_style), self.scale);
                let content = Content::Text { text: text.clone(), wrap: false, shaped: None };
                self.leaf(tree, style, content)
            });
            hints.push(self.container(tree, &path, hint_style, parts.to_vec(), None));
        }
        self.container(tree, &path, style, hints, None)
    }

    fn row(
        &self,
        tree: &mut Tree,
        list: &[Element; 2],
        list_style: &Style,
        item: &Item,
        number: usize,
        selected: bool,
    ) -> NodeId {
        let element = |name| Element { name, ..Default::default() };
        let row_path =
            [list[0], list[1], Element { selected, class: &item.mode, ..element("row") }];
        let mut row_style = self.sheet.style(&row_path, Some(list_style), self.scale);
        row_style.layout.flex_grow = 1.0;
        row_style.layout.flex_basis = Dimension::length(0.0);

        let icon_path = [row_path[0], row_path[1], row_path[2], element("icon")];
        let icon_style = self.sheet.style(&icon_path, Some(&row_style), self.scale);
        let icon = self.leaf(tree, icon_style, Content::Icon(item.icon.clone()));

        let text_path = [row_path[0], row_path[1], row_path[2], element("text")];
        let text_style = self.sheet.style(&text_path, Some(&row_style), self.scale);
        let mut lines = Vec::new();
        for (name, text) in [("title", &item.title), ("subtitle", &item.subtitle)] {
            if text.is_empty() {
                continue;
            }
            let path = [text_path[0], text_path[1], text_path[2], text_path[3], element(name)];
            let style = self.sheet.style(&path, Some(&text_style), self.scale);
            let content = Content::Text { text: text.clone(), wrap: false, shaped: None };
            lines.push(self.leaf(tree, style, content));
        }
        let text = self.container(tree, &text_path, text_style, lines, None);
        let mut children = if item.icon.is_empty() { vec![text] } else { vec![icon, text] };
        if list[0].class == modes::COMBI {
            let path = [row_path[0], row_path[1], row_path[2], element("mode")];
            let style = self.sheet.style(&path, Some(&row_style), self.scale);
            let text = item.label.clone();
            children.push(self.leaf(
                tree,
                style,
                Content::Text { text, wrap: false, shaped: None },
            ));
        }
        self.container(tree, &row_path, row_style, children, Some(number))
    }
}

/// The first item to show so that the selected one is visible.
fn scroll(view: &View, rows: usize, columns: usize) -> usize {
    let lines = view.items.len().div_ceil(columns);
    let selected = view.selected / columns;
    let first = (view.first / columns).min(lines.saturating_sub(rows));
    first.clamp((selected + 1).saturating_sub(rows), selected) * columns
}

/// Centers the window, except where `top`, `right`, `bottom` or `left` is set.
fn place(style: &Style, size: Size<f32>, screen: (u32, u32)) -> (i32, i32) {
    let along = |start: Option<Length>, end: Option<Length>, size: f32, screen: u32| {
        let screen = screen as f32;
        let resolve = |length| match length {
            Length::Px(n) => n,
            Length::Percent(n) => n * screen,
        };
        match (start, end) {
            (Some(start), _) => resolve(start),
            (None, Some(end)) => screen - size - resolve(end),
            (None, None) => (screen - size) / 2.0,
        }
        .round() as i32
    };
    let [top, right, bottom, left] = style.inset;
    (along(left, right, size.width, screen.0), along(top, bottom, size.height, screen.1))
}

fn measure(
    fonts: &mut Fonts,
    node: &mut Node,
    known: Size<Option<f32>>,
    available: Size<AvailableSpace>,
) -> Size<f32> {
    let font: &Font = &node.style.font;
    let (width, height) = match &mut node.content {
        Content::Box | Content::Icon(_) => (0.0, 0.0),
        Content::Input { .. } => (0.0, (font.size * font.line_height).round()),
        Content::Text { text, wrap, shaped } => {
            let buffer = shaped.get_or_insert_with(|| fonts.shape(text, font, None, false));
            let width = text::width(buffer).ceil();
            let limit = known.width.or(match available.width {
                AvailableSpace::Definite(width) => Some(width),
                _ => None,
            });
            match limit {
                Some(limit) if width > limit && *wrap => {
                    let wrapped = fonts.shape(text, font, Some(limit), true);
                    (limit, text::height(&wrapped))
                }
                Some(limit) => (width.min(limit), text::height(buffer)),
                None => (width, text::height(buffer)),
            }
        }
    };
    Size { width: known.width.unwrap_or(width), height: known.height.unwrap_or(height) }
}

/// The names and sizes of all visible icons.
fn icons(tree: &Tree, id: NodeId) -> Vec<(&str, u32)> {
    let (layout, node) = (tree.layout(id).unwrap(), tree.get_node_context(id).unwrap());
    if node.style.layout.display == Display::None {
        return Vec::new();
    }
    if let Content::Icon(name) = &node.content {
        let (width, height) = (layout.content_box_width(), layout.content_box_height());
        return vec![(name, width.min(height) as u32)];
    }
    tree.children(id).unwrap().into_iter().flat_map(|child| icons(tree, child)).collect()
}

#[derive(Clone, Copy)]
struct Area {
    x: f32,
    y: f32,
    width: f32,
    height: f32,
}

impl Area {
    fn path(&self, radius: f32) -> Option<Path> {
        let rect = Rect::from_xywh(self.x, self.y, self.width, self.height)?;
        let mut path = PathBuilder::new();
        add_rounded(&mut path, rect, radius);
        path.finish()
    }

    fn shrink(&self, border: &taffy::Rect<f32>) -> Self {
        Self {
            x: self.x + border.left,
            y: self.y + border.top,
            width: self.width - border.left - border.right,
            height: self.height - border.top - border.bottom,
        }
    }

    /// The distance of a point to the edge of this box, negative inside.
    fn distance(&self, x: f32, y: f32, radius: f32) -> f32 {
        let (half_width, half_height) = (self.width / 2.0, self.height / 2.0);
        let radius = radius.min(half_width).min(half_height).max(0.0);
        let dx = (x - self.x - half_width).abs() - half_width + radius;
        let dy = (y - self.y - half_height).abs() - half_height + radius;
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - radius
    }
}

fn add_rounded(path: &mut PathBuilder, rect: Rect, radius: f32) {
    let radius = radius.min(rect.width() / 2.0).min(rect.height() / 2.0);
    if radius <= 0.0 {
        path.push_rect(rect);
        return;
    }
    let (l, t, r, b) = (rect.left(), rect.top(), rect.right(), rect.bottom());
    // Where the control points of a curve have to be to look like an arc.
    let k = radius * (1.0 - 0.552_285);
    path.move_to(l + radius, t);
    path.line_to(r - radius, t);
    path.cubic_to(r - k, t, r, t + k, r, t + radius);
    path.line_to(r, b - radius);
    path.cubic_to(r, b - k, r - k, b, r - radius, b);
    path.line_to(l + radius, b);
    path.cubic_to(l + k, b, l, b - k, l, b - radius);
    path.line_to(l, t + radius);
    path.cubic_to(l, t + k, l + k, t, l + radius, t);
    path.close();
}

fn skia(color: Color) -> tiny_skia::Color {
    let [r, g, b, a] = color.0.map(|c| c.clamp(0.0, 1.0));
    tiny_skia::Color::from_rgba(r, g, b, a).expect("clamped")
}

fn solid(color: Color) -> Shader<'static> {
    Shader::SolidColor(skia(color))
}

fn fill(pixmap: &mut PixmapMut, path: Option<Path>, shader: Shader, rule: FillRule) {
    let Some(path) = path else { return };
    let paint = Paint { shader, anti_alias: true, ..Default::default() };
    pixmap.fill_path(&path, &paint, rule, Transform::identity(), None);
}

fn paint_box(
    pixmap: &mut PixmapMut,
    area: &Area,
    style: &Style,
    border: &taffy::Rect<f32>,
    opacity: f32,
) {
    let background = match &style.background {
        Background::Color(color) if color.0[3] == 0.0 => None,
        Background::Color(color) => Some(solid(color.faded(opacity))),
        Background::Gradient(angle, stops) => {
            let (sin, cos) = angle.to_radians().sin_cos();
            let reach = ((area.width * sin).abs() + (area.height * cos).abs()) / 2.0;
            let (x, y) = (area.x + area.width / 2.0, area.y + area.height / 2.0);
            let stops = stops
                .iter()
                .map(|(at, c)| GradientStop::new(*at, skia(c.faded(opacity))))
                .collect();
            LinearGradient::new(
                Point::from_xy(x - sin * reach, y + cos * reach),
                Point::from_xy(x + sin * reach, y - cos * reach),
                stops,
                SpreadMode::Pad,
                Transform::identity(),
            )
        }
    };
    if let Some(shader) = background {
        fill(pixmap, area.path(style.radius), shader, FillRule::Winding);
    }

    let widths = [border.top, border.right, border.bottom, border.left];
    if widths == [0.0; 4] {
        return;
    }
    let colors = style.border_color.map(|c| c.unwrap_or(style.color).faded(opacity));
    let inner = area.shrink(border);
    if widths.iter().all(|w| *w == widths[0]) && colors.iter().all(|c| *c == colors[0]) {
        // The space between two rounded boxes.
        let mut path = PathBuilder::new();
        if let Some(rect) = Rect::from_xywh(area.x, area.y, area.width, area.height) {
            add_rounded(&mut path, rect, style.radius);
        }
        if let Some(rect) = Rect::from_xywh(inner.x, inner.y, inner.width, inner.height) {
            add_rounded(&mut path, rect, style.radius - widths[0]);
        }
        fill(pixmap, path.finish(), solid(colors[0]), FillRule::EvenOdd);
        return;
    }
    let bottom = inner.y + inner.height;
    let right = inner.x + inner.width;
    let strips = [
        Area { height: widths[0], ..*area },
        Area { x: right, y: inner.y, width: widths[1], height: inner.height },
        Area { y: bottom, height: widths[2], ..*area },
        Area { x: area.x, y: inner.y, width: widths[3], height: inner.height },
    ];
    for (i, strip) in strips.iter().enumerate().filter(|(i, _)| widths[*i] > 0.0) {
        fill(pixmap, strip.path(0.0), solid(colors[i]), FillRule::Winding);
    }
}

fn paint_shadow(pixmap: &mut PixmapMut, area: &Area, radius: f32, shadow: &Shadow, opacity: f32) {
    let shape = Area {
        x: area.x + shadow.x - shadow.spread,
        y: area.y + shadow.y - shadow.spread,
        width: area.width + 2.0 * shadow.spread,
        height: area.height + 2.0 * shadow.spread,
    };
    // Blurring softens corners, which a bigger radius imitates.
    let shape_radius = (radius + shadow.spread).max(0.0) + shadow.blur / 2.0;
    let reach = shadow.blur * 1.25 + 1.0;
    let color = shadow.color.faded(opacity);
    let columns = (shape.x - reach).max(0.0) as u32
        ..((shape.x + shape.width + reach).max(0.0) as u32).min(pixmap.width());
    let rows = (shape.y - reach).max(0.0) as u32
        ..((shape.y + shape.height + reach).max(0.0) as u32).min(pixmap.height());
    let stride = pixmap.width() as usize * 4;
    let data = pixmap.data_mut();
    for row in rows {
        let y = row as f32 + 0.5;
        // The shadow is not drawn under the box itself. Skip that part quickly.
        let inside = y > area.y + radius && y < area.y + area.height - radius;
        let skip = if inside { area.x..area.x + area.width } else { 0.0..0.0 };
        for column in columns.clone() {
            let x = column as f32 + 0.5;
            if skip.contains(&x) {
                continue;
            }
            let outside = (area.distance(x, y, radius) + 0.5).clamp(0.0, 1.0);
            if outside == 0.0 {
                continue;
            }
            // Close to the blurred edge that browsers draw.
            let distance = shape.distance(x, y, shape_radius);
            let strength = if shadow.blur > 0.5 {
                let t = (0.5 - distance / (2.5 * shadow.blur)).clamp(0.0, 1.0);
                let t = t * t * (3.0 - 2.0 * t);
                t * t * (3.0 - 2.0 * t)
            } else {
                (0.5 - distance).clamp(0.0, 1.0)
            };
            let alpha = color.0[3] * strength * outside;
            if alpha > 0.0 {
                let at = row as usize * stride + column as usize * 4;
                let [r, g, b, _] = color.0;
                text::blend(&mut data[at..at + 4], [r * alpha, g * alpha, b * alpha, alpha]);
            }
        }
    }
}
