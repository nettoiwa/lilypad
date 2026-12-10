use crate::{
    assets,
    document::{Atom, Block, Document, LineBreak, Picture, Selection, BOLD, CELL, ITALIC, STRIKE},
    preferences::{DEFAULT_FONT_SIZE, DocumentLayout, HeadingStyle, default_headings},
    typefaces::TypefaceCatalog,
};
use eframe::egui::{
    self, Color32, FontFamily, FontId, Pos2, Rect, Stroke, TextureHandle, Vec2,
    text::{CCursor, CharIndex, LayoutJob, TextFormat},
    text_edit::TextEditOutput,
};
use std::{cell::RefCell, collections::HashMap, ops::Range, path::Path, sync::Arc};

pub const PAPER: Color32 = Color32::from_rgb(250, 252, 249);
pub const GUTTER: Color32 = Color32::from_rgb(240, 246, 237);
pub const CHROME: Color32 = Color32::from_rgb(237, 243, 233);
pub const BORDER: Color32 = Color32::from_rgb(215, 227, 209);
pub const INK: Color32 = Color32::from_rgb(41, 53, 43);
pub const MUTED: Color32 = Color32::from_rgb(91, 109, 88);
pub const HOVER: Color32 = Color32::from_rgb(222, 234, 215);
pub const ACTIVE: Color32 = Color32::from_rgb(210, 227, 200);
pub const SURFACE: Color32 = Color32::from_rgb(244, 249, 241);
const LINK: Color32 = Color32::from_rgb(55, 101, 46);

const FACE_KEYS: [&str; 4] = ["document-regular", "document-bold", "document-italic", "document-bold-italic"];
const PREVIEW_KEYS: [&str; 4] = ["preview-regular", "preview-bold", "preview-italic", "preview-bold-italic"];

#[derive(Clone, Copy)]
pub struct DocumentFont {
    pub size: f32,
    pub italic_faces: [bool; 2],
    pub headings: [HeadingStyle; 3],
    pub preview: bool,
}

impl Default for DocumentFont {
    fn default() -> Self { Self { size: DEFAULT_FONT_SIZE, italic_faces: [false; 2], headings: default_headings(), preview: false } }
}

pub fn logo_font() -> FontId { FontId::new(38.0, FontFamily::Name("caveat".into())) }

pub fn pixel_size(ctx: &egui::Context) -> f32 { 1.0 / ctx.pixels_per_point() }

pub fn snap_point(ctx: &egui::Context, point: Pos2) -> Pos2 {
    let scale = ctx.pixels_per_point();
    egui::pos2((point.x * scale).round() / scale, (point.y * scale).round() / scale)
}

pub fn surface(ctx: &egui::Context, margin: egui::Margin) -> egui::Frame {
    let _ = ctx;
    egui::Frame::NONE.fill(SURFACE).stroke(Stroke::new(1.0_f32, BORDER)).inner_margin(margin)
}

pub fn setup(ctx: &egui::Context) {
    ctx.set_theme(egui::Theme::Light);
    let mut visuals = egui::Visuals::light();
    visuals.override_text_color = Some(INK);
    visuals.panel_fill = PAPER;
    visuals.window_fill = SURFACE;
    visuals.extreme_bg_color = PAPER;
    visuals.window_stroke = Stroke::new(1.0_f32, BORDER);
    visuals.selection.bg_fill = ACTIVE;
    visuals.selection.stroke.color = INK;
    visuals.window_shadow = egui::epaint::Shadow::NONE;
    visuals.popup_shadow = egui::epaint::Shadow::NONE;
    visuals.window_corner_radius = 0.into();
    visuals.menu_corner_radius = 0.into();
    visuals.window_highlight_topmost = false;
    visuals.text_options.font_hinting = true;
    visuals.text_options.subpixel_binning = false;
    visuals.text_options.color_transfer_function = egui::epaint::FontColorTransferFunction::Off;
    for (widget, fill) in [
        (&mut visuals.widgets.inactive, SURFACE),
        (&mut visuals.widgets.hovered, HOVER),
        (&mut visuals.widgets.active, ACTIVE),
        (&mut visuals.widgets.open, ACTIVE),
    ] {
        widget.bg_fill = fill;
        widget.weak_bg_fill = fill;
        widget.bg_stroke = Stroke::new(1.0_f32, BORDER);
        widget.fg_stroke.color = INK;
        widget.expansion = 0.0;
        widget.corner_radius = 0.into();
    }
    let mut style = (*ctx.global_style()).clone();
    style.visuals = visuals;
    style.spacing.item_spacing = egui::vec2(8.0, 4.0);
    style.spacing.scroll = crate::chrome::scrollbar_style();
    style.spacing.button_padding = egui::vec2(8.0, 3.0);
    style.text_styles.insert(egui::TextStyle::Body, FontId::proportional(13.0));
    style.text_styles.insert(egui::TextStyle::Button, FontId::proportional(13.0));
    style.text_styles.insert(egui::TextStyle::Small, FontId::proportional(12.0));
    style.interaction.selectable_labels = false;
    ctx.set_global_style(style);
    ctx.tessellation_options_mut(|options| options.round_text_to_pixels = true);
}

pub fn install_fonts(ctx: &egui::Context, font: &mut DocumentFont, catalog: &TypefaceCatalog,
                     family: &str, preview: Option<&str>) -> [bool; 2] {
    let tune = |mut data: egui::FontData| {
        data.tweak.hinting_target = egui::epaint::text::HintingTarget::Smooth(egui::epaint::text::SmoothHinting {
            light: false,
            symmetric_rendering: false,
            preserve_linear_metrics: false,
        });
        Arc::new(data)
    };
    let mut fonts = egui::FontDefinitions::default();
    let faces = [catalog.face(family, false, false), catalog.face(family, true, false),
        catalog.face(family, false, true), catalog.face(family, true, true)];
    font.italic_faces = [faces[2].is_some(), faces[3].is_some()];
    if let Some(data) = catalog.face(&catalog.default_family(), false, false) {
        fonts.font_data.insert("system-ui".into(), tune(data));
        fonts.families.get_mut(&FontFamily::Proportional).unwrap().insert(0, "system-ui".into());
    }
    let mut bold_ui = fonts.families[&FontFamily::Proportional].clone();
    if let Some(data) = catalog.face(&catalog.default_family(), true, false) {
        fonts.font_data.insert("system-ui-bold".into(), tune(data));
        bold_ui.insert(0, "system-ui-bold".into());
    }
    fonts.families.insert(FontFamily::Name("ui-bold".into()), bold_ui);
    for (index, data) in faces.into_iter().enumerate() {
        let key = FACE_KEYS[index];
        let mut fallback = fonts.families[&FontFamily::Proportional].clone();
        if index != 0 && fonts.font_data.contains_key(FACE_KEYS[0]) { fallback.insert(0, FACE_KEYS[0].into()); }
        if let Some(data) = data {
            fonts.font_data.insert(key.into(), tune(data));
            fallback.insert(0, key.into());
        }
        fonts.families.insert(FontFamily::Name(key.into()), fallback);
    }
    let distinct = preview.filter(|name| *name != family);
    let preview_faces = distinct.map(|name| [catalog.face(name, false, false), catalog.face(name, true, false),
        catalog.face(name, false, true), catalog.face(name, true, true)]);
    let availability = preview_faces.as_ref().map_or(font.italic_faces, |faces| [faces[2].is_some(), faces[3].is_some()]);
    for (index, data) in preview_faces.unwrap_or_default().into_iter().enumerate() {
        let key = PREVIEW_KEYS[index];
        let base = if distinct.is_some() { FontFamily::Proportional } else { FontFamily::Name(FACE_KEYS[index].into()) };
        let mut fallback = fonts.families[&base].clone();
        if index != 0 && fonts.font_data.contains_key(PREVIEW_KEYS[0]) { fallback.insert(0, PREVIEW_KEYS[0].into()); }
        if let Some(data) = data {
            fonts.font_data.insert(key.into(), tune(data));
            fallback.insert(0, key.into());
        }
        fonts.families.insert(FontFamily::Name(key.into()), fallback);
    }
    fonts.font_data.insert("Caveat".into(), egui::FontData::from_static(include_bytes!("../assets/Caveat.ttf")).into());
    fonts.families.insert(FontFamily::Name("caveat".into()), vec!["Caveat".into()]);
    ctx.set_fonts(fonts);
    availability
}

pub struct LoadedImage {
    original: Vec2,
    texture: TextureHandle,
}

#[derive(Default)]
pub struct Images(HashMap<String, Option<LoadedImage>>);

impl Images {
    pub fn clear(&mut self) { self.0.clear(); }

    pub fn prepare(&mut self, ctx: &egui::Context, doc: &Document, path: Option<&Path>,
                   pending: &HashMap<String, Vec<u8>>) {
        for picture in doc.atoms.iter().filter_map(|atom| atom.picture.as_ref()) {
            self.0.entry(picture.path.clone()).or_insert_with(|| {
                let image = assets::picture_image(picture, path, pending)?;
                let original = egui::vec2(image.width() as f32, image.height() as f32);
                let max = ctx.input(|i| i.max_texture_side).clamp(128, 4096) as u32;
                let image = if image.width() > max || image.height() > max { image.thumbnail(max, max) }
                    else { image }.into_rgba8();
                let pixels = egui::ColorImage::from_rgba_unmultiplied(
                    [image.width() as usize, image.height() as usize], image.as_raw());
                let texture = ctx.load_texture(&picture.path, pixels, egui::TextureOptions::LINEAR);
                Some(LoadedImage { original, texture })
            });
        }
    }

    fn image_size(&self, picture: &Picture, limit: f32, fit_column: bool, preview: Option<f32>) -> Vec2 {
        let original = self.0.get(&picture.path).and_then(Option::as_ref)
            .map_or(egui::vec2(160.0, 36.0), |image| image.original);
        let natural = if fit_column { limit } else { original.x };
        let limit = limit.max(0.01);
        let width = preview.or(picture.width.map(|n| n as f32)).unwrap_or(natural).clamp(1.0_f32.min(limit), limit);
        original * (width / original.x)
    }

    pub fn paint(&self, painter: &egui::Painter, picture: &Picture, rect: Rect, tint: Color32) {
        if let Some(Some(image)) = self.0.get(&picture.path) {
            painter.image(image.texture.id(), rect, Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)), tint);
        } else {
            painter.rect_filled(rect, 0, SURFACE);
            painter.with_clip_rect(painter.clip_rect().intersect(rect)).text(
                rect.left_center() + egui::vec2(5.0, 0.0), egui::Align2::LEFT_CENTER,
                if picture.alt.is_empty() { "[Image unavailable]" } else { &picture.alt }, FontId::proportional(13.0), MUTED);
        }
    }
}

pub struct Buffer<'a, 'doc> {
    document: &'a RefCell<&'doc mut Document>,
    text: String,
    pub before: Option<Document>,
    pub typing_style: Option<u8>,
}

impl<'a, 'doc> Buffer<'a, 'doc> {
    pub fn new(document: &'a RefCell<&'doc mut Document>, typing_style: Option<u8>) -> Self {
        let text = document.borrow().text();
        Self { document, text, before: None, typing_style }
    }
}

impl egui::TextBuffer for Buffer<'_, '_> {
    fn type_id(&self) -> std::any::TypeId { std::any::TypeId::of::<Buffer<'static, 'static>>() }
    fn is_mutable(&self) -> bool { true }
    fn as_str(&self) -> &str { &self.text }

    fn insert_text(&mut self, text: &str, char_index: CharIndex) -> usize {
        let char_index = char_index.0;
        let mut document = self.document.borrow_mut();
        self.before.get_or_insert_with(|| (**document).clone());
        let count = document.replace(char_index..char_index, text, self.typing_style);
        self.text = document.text();
        count
    }

    fn delete_char_range(&mut self, range: Range<CharIndex>) {
        let range = range.start.0..range.end.0;
        let mut document = self.document.borrow_mut();
        if range.is_empty() || range.start >= document.len() { return; }
        self.before.get_or_insert_with(|| (**document).clone());
        document.replace(range, "", None);
        self.text = document.text();
    }
}

fn heading_style(font: DocumentFont, block: Block) -> Option<HeadingStyle> {
    match block { Block::Heading(level @ 1..=3) => Some(font.headings[usize::from(level - 1)]), _ => None }
}

fn body_format(block: Block, style: u8, link: bool, font: DocumentFont) -> TextFormat {
    let heading = heading_style(font, block);
    let size = heading.map_or_else(|| font.size / 15.0 * match block {
        Block::Heading(4) => 18.0,
        Block::Heading(5) => 16.5,
        Block::TableHead | Block::TableRow => 14.0,
        _ => 15.0,
    }, |heading| heading.size);
    let color = if link { LINK } else if block == Block::Quote { MUTED } else { INK };
    let bold = usize::from(style & BOLD != 0 || heading.map_or(matches!(block, Block::Heading(_) | Block::TableHead), |h| h.bold));
    let italic = style & ITALIC != 0 || heading.is_some_and(|h| h.italic);
    let native_italic = italic && font.italic_faces[bold] && block != Block::Literal;
    let keys = if font.preview { PREVIEW_KEYS } else { FACE_KEYS };
    let face = keys[bold + 2 * usize::from(native_italic)];
    let family = if block == Block::Literal { FontFamily::Monospace } else { FontFamily::Name(face.into()) };
    TextFormat {
        font_id: FontId::new(size, family),
        color,
        italics: italic && !native_italic,
        strikethrough: if style & STRIKE != 0 { Stroke::new(1.0_f32, color) } else { Stroke::NONE },
        underline: if link || heading.is_some_and(|h| h.underline) { Stroke::new(1.0_f32, color) } else { Stroke::NONE },
        valign: egui::Align::Center,
        ..Default::default()
    }
}

pub fn editor_font(font: DocumentFont) -> FontId {
    body_format(Block::Paragraph, 0, false, font).font_id
}

fn prefix(block: Block) -> Option<String> {
    match block {
        Block::Bullet => Some("•".into()),
        Block::Number(number) => Some(format!("{number}.")),
        _ => None,
    }
}

fn indent(block: Block) -> f32 {
    if let Some(prefix) = prefix(block) { (prefix.len() as f32 * 8.0 + 13.0).max(23.0) }
    else if block == Block::Quote { 16.0 }
    else if block.table() { 8.0 }
    else { 0.0 }
}

pub const IMAGE_GAP: f32 = 8.0;
const IMAGE_INSET: f32 = 4.0;

#[derive(Clone, Copy, Debug)]
pub struct PictureBox {
    pub index: usize,
    pub row: usize,
    pub offset: Vec2,
    pub size: Vec2,
    pub limit: f32,
}

impl PictureBox {
    pub fn rect(self, output: &TextEditOutput) -> Rect {
        Rect::from_min_size(
            output.galley_pos + output.galley.rows[self.row].pos.to_vec2() + self.offset,
            self.size,
        )
    }
}

#[derive(Clone, Debug)]
pub struct TableCellBox {
    pub line: usize,
    pub column: usize,
    pub row: usize,
    pub last_row: usize,
    pub x: f32,
    pub width: f32,
}

impl TableCellBox {
    pub fn rect(&self, output: &TextEditOutput) -> Rect {
        let top = output.galley.rows[self.row].min_y();
        let bottom = output.galley.rows[self.last_row].max_y();
        Rect::from_min_max(output.galley_pos + egui::vec2(self.x, top),
            output.galley_pos + egui::vec2(self.x + self.width, bottom))
    }
}

#[derive(Default)]
pub struct ImageGeometry {
    pub pictures: Vec<PictureBox>,
    pub cells: Vec<TableCellBox>,
    pub gallery_rows: Vec<usize>,
}

fn gallery_rows(doc: &Document) -> std::collections::BTreeMap<usize, Vec<Range<usize>>> {
    let mut galleries = std::collections::BTreeMap::new();
    let mut start = 0;
    while start < doc.len() {
        let end = doc.end(start);
        if doc.block(start) != Block::TableHead {
            start = end + 1;
            continue;
        }
        let first = start;
        start = end + 1;
        while start < doc.len() && doc.block(start) == Block::TableRow {
            start = doc.end(start) + 1;
        }
        let atoms = &doc.atoms[first..start.min(doc.len())];
        if !atoms.iter().any(|atom| atom.picture.is_some()) ||
            atoms.iter().any(|atom| atom.picture.is_none() && !atom.ch.is_whitespace())
        { continue; }
        let mut line = first;
        while line < start && line < doc.len() {
            let cells = doc.cells(line).collect();
            galleries.insert(line, cells);
            line = doc.end(line) + 1;
        }
    }
    galleries
}

fn heading_capital(ch: char) -> char {
    if ch == 'ß' { return 'ẞ'; }
    let mut uppercase = ch.to_uppercase();
    let first = uppercase.next().unwrap_or(ch);
    // TextEdit indexes the galley by document character, including while selecting and wrapping.
    if uppercase.next().is_none() { first } else { ch }
}

fn text_galley(fonts: &mut egui::epaint::text::FontsView<'_>, doc: &Document, range: Range<usize>,
               width: f32, font: DocumentFont, settings: DocumentLayout, scale: f32) -> Arc<egui::Galley> {
    let mut job = LayoutJob::default();
    job.wrap.max_width = width;
    let mut line_start = true;
    let mut column = 0;
    let mut column_width = 0.0;
    let mut x = 0.0;
    let mut run = String::new();
    let mut run_indent = 0.0;
    let mut previous = body_format(Block::Paragraph, 0, false, font);
    for index in range.clone() {
        let atom = &doc.atoms[index];
        let block = atom.block;
        if line_start {
            x = indent(block);
            column = 0;
            if block.table() {
                let cells = doc.atoms[doc.start(index)..doc.end(index)].iter().filter(|atom| atom.ch == CELL).count() + 1;
                column_width = width / cells as f32;
            }
        }
        let mut format = body_format(block, atom.style, atom.link.is_some(), font);
        let height = fonts.row_height(&format.font_id) * settings.line_spacing + if block.table() { 8.0 } else { 0.0 };
        format.line_height = Some((height * scale).round() / scale);
        let mut leading = if line_start { x } else { 0.0 };
        let visible = if heading_style(font, block).is_some_and(|heading| heading.caps) {
            heading_capital(atom.ch)
        } else { atom.ch };
        let advance = fonts.glyph_width(&format.font_id, visible);
        if block.table() && atom.ch == CELL {
            format.color = Color32::TRANSPARENT;
            column += 1;
            leading = (column_width * column as f32 + 8.0 - x - advance).max(0.0);
        } else if block == Block::Rule {
            format.color = Color32::TRANSPARENT;
        }
        if leading != 0.0 || format != previous {
            if !run.is_empty() { job.append(&run, run_indent, previous); run.clear(); }
            previous = format;
            run_indent = leading;
        }
        run.push(visible);
        if !line_start { x += leading; }
        x += advance;
        line_start = atom.ch == '\n';
    }
    if !run.is_empty() { job.append(&run, run_indent, previous); }
    if range.is_empty() || line_start {
        let block = doc.block(range.end);
        let mut tail = body_format(block, 0, false, font);
        tail.line_height = Some((fonts.row_height(&tail.font_id) * settings.line_spacing * scale).round() / scale);
        job.append("", indent(block), tail);
    }
    fonts.layout_job(job)
}

fn object_row(fonts: &mut egui::epaint::text::FontsView<'_>, atoms: &[Atom],
              slots: &[(f32, f32)], width: f32, height: f32, newline: bool) -> egui::epaint::text::PlacedRow {
    // Shaping a plain space per atom gives the editor its usual cursor slots,
    // with an advance supplied by the actual image or cell geometry.
    let job = LayoutJob::simple(" ".repeat(atoms.len()), FontId::proportional(1.0), Color32::TRANSPARENT, f32::INFINITY);
    let mut row = fonts.layout_job(job).rows[0].clone();
    row.ends_with_newline = newline;
    let inner = Arc::make_mut(&mut row.row);
    inner.size = egui::vec2(width, height);
    for ((glyph, atom), &(x, advance)) in inner.glyphs.iter_mut().zip(atoms).zip(slots) {
        glyph.chr = atom.ch;
        glyph.pos = egui::pos2(x, 0.0);
        glyph.advance_width = advance;
    }
    row
}

struct ObjectLayout<'a> {
    doc: &'a Document,
    images: &'a Images,
    width: f32,
    scale: f32,
    preview: Option<(usize, f32)>,
    geometry: ImageGeometry,
    rows: Vec<egui::epaint::text::PlacedRow>,
}

impl ObjectLayout<'_> {
    fn size(&self, index: usize, limit: f32, fit_column: bool) -> Vec2 {
        let picture = self.doc.atoms[index].picture.as_ref().unwrap();
        let preview = self.preview.filter(|(at, _)| *at == index).map(|(_, width)| width);
        self.images.image_size(picture, limit, fit_column, preview)
    }

    fn gallery(&mut self, fonts: &mut egui::epaint::text::FontsView<'_>, line: usize, end: usize,
               cells: &[Range<usize>]) {
        let row = self.rows.len();
        let scale = self.scale;
        let gutter = IMAGE_GAP.min(self.width / (cells.len() * 2) as f32);
        let column_width = (self.width - gutter * cells.len().saturating_sub(1) as f32) / cells.len() as f32;
        let mut height = IMAGE_INSET;
        let mut slots = vec![(0.0, 0.0); end - line];
        for (column, cell) in cells.iter().enumerate() {
            let x = column as f32 * (column_width + gutter);
            let x = if column_width >= 4.0 { (x * scale).round() / scale } else { x };
            let limit = column_width.min(self.width - x);
            let mut y = IMAGE_INSET;
            self.geometry.cells.push(TableCellBox { line, column, row, last_row: row, x, width: limit });
            for index in cell.clone() {
                let is_image = self.doc.atoms[index].picture.is_some();
                let size = if is_image { self.size(index, limit, true) } else { Vec2::ZERO };
                slots[index - line] = if is_image { (x, size.x) } else if index == cell.start { (x, 0.0) }
                    else { (x + limit, 0.0) };
                if is_image {
                    self.geometry.pictures.push(PictureBox { index, row, offset: egui::vec2(x, y), size, limit });
                    y += size.y + IMAGE_GAP;
                }
            }
            if cell.end < end {
                slots[cell.end - line] = (x + limit, gutter);
            }
            height = height.max(y - IMAGE_INSET);
        }
        self.geometry.gallery_rows.push(line);
        self.rows.push(object_row(fonts, &self.doc.atoms[line..end], &slots, self.width,
            (height.max(22.0) * scale).ceil() / scale, end < self.doc.len()));
    }

    fn picture(&mut self, fonts: &mut egui::epaint::text::FontsView<'_>, line: usize, end: usize, index: usize, newline: bool) {
        let scale = self.scale;
        let block = self.doc.block(line);
        let (x, limit) = if block.table() {
            let columns = self.doc.atoms[line..end].iter().filter(|a| a.ch == CELL).count() + 1;
            let column = self.doc.atoms[line..index].iter().filter(|a| a.ch == CELL).count();
            let cell_width = self.width / columns as f32;
            let inset = IMAGE_INSET.min(cell_width * 0.2);
            (cell_width * column as f32 + inset, cell_width - 2.0 * inset)
        } else {
            let x = indent(block).min(self.width * 0.25);
            (x, self.width - x)
        };
        let x = (x * scale).round() / scale;
        let limit = limit.min(self.width - x).max(1.0);
        let size = self.size(index, limit, false);
        self.geometry.pictures.push(PictureBox { index, row: self.rows.len(), offset: egui::vec2(x, IMAGE_INSET), size, limit });
        self.rows.push(object_row(fonts, &self.doc.atoms[index..index + 1], &[(x, size.x)], x + size.x,
            ((size.y + IMAGE_INSET * 2.0) * scale).ceil() / scale, newline));
    }
}

fn position_rows(galley: &mut egui::Galley, doc: &Document, font: DocumentFont, settings: DocumentLayout) {
    let scale = galley.pixels_per_point;
    let snap = |value: f32| (value * scale).round() / scale;
    let mut y = 0.0;
    let mut index = 0;
    let mut first = true;
    let mut heading = None;
    let total = galley.rows.len();
    let mut width: f32 = 0.0;
    let mut mesh_bounds = Rect::NOTHING;
    for (number, row) in galley.rows.iter_mut().enumerate() {
        if first {
            heading = heading_style(font, doc.block(index));
            y += heading.map_or(0.0, |h| snap(h.before));
        }
        row.pos.y = snap(y);
        width = width.max(row.rect().right());
        mesh_bounds = mesh_bounds.union(row.visuals.mesh_bounds.translate(row.pos.to_vec2()));
        y = row.rect().bottom();
        index += row.char_count_excluding_newline().0;
        first = row.ends_with_newline;
        if first || number + 1 == total {
            y += heading.map_or(0.0, |h| snap(h.after));
        }
        if first {
            if doc.atoms.get(index).is_some_and(|atom| atom.line_break == LineBreak::Paragraph) {
                y += snap(settings.paragraph);
            }
            index += 1;
        }
    }
    galley.rect.max = egui::pos2(width, y);
    galley.mesh_bounds = mesh_bounds;
}

pub fn layout(ui: &egui::Ui, doc: &Document, width: f32, font: DocumentFont,
              settings: DocumentLayout) -> Arc<egui::Galley> {
    layout_images(ui, doc, &Images::default(), width, font, settings, None).0
}

pub fn layout_images(ui: &egui::Ui, doc: &Document, images: &Images, width: f32, font: DocumentFont,
                     settings: DocumentLayout, preview: Option<(usize, f32)>) -> (Arc<egui::Galley>, ImageGeometry) {
    let scale = ui.ctx().pixels_per_point();
    ui.fonts_mut(|fonts| {
        if !doc.atoms.iter().any(|atom| atom.picture.is_some()) {
            let mut galley = text_galley(fonts, doc, 0..doc.len(), width, font, settings, scale);
            if settings.paragraph != 0.0 || font.headings.iter().any(|h| h.before != 0.0 || h.after != 0.0) {
                position_rows(Arc::make_mut(&mut galley), doc, font, settings);
            }
            let mut geometry = ImageGeometry::default();
            add_text_table_cells(doc, &galley, width, &mut geometry);
            return (galley, geometry);
        }
        let galleries = gallery_rows(doc);
        let mut objects = ObjectLayout { doc, images, width, scale, preview, geometry: ImageGeometry::default(), rows: Vec::new() };
        let mut next = 0;
        while next < doc.len() {
            let end = doc.end(next);
            if let Some(cells) = galleries.get(&next) {
                objects.gallery(fonts, next, end, cells);
            } else {
                let mut from = next;
                for (offset, _) in doc.atoms[next..end].iter().enumerate().filter(|(_, atom)| atom.picture.is_some()) {
                    let index = next + offset;
                    if from < index {
                        objects.rows.extend(text_galley(fonts, doc, from..index, width, font, settings, scale).rows.iter().cloned());
                    }
                    objects.picture(fonts, next, end, index, index + 1 == end && end < doc.len());
                    from = index + 1;
                }
                if from < end || from == next {
                    let mut text = text_galley(fonts, doc, from..end, width, font, settings, scale);
                    if let Some(last) = Arc::make_mut(&mut text).rows.last_mut() {
                        last.ends_with_newline = end < doc.len();
                    }
                    objects.rows.extend(text.rows.iter().cloned());
                }
            }
            next = end + 1;
        }
        let mut galley = text_galley(fonts, doc, doc.len()..doc.len(), width, font, settings, scale);
        let composed = Arc::make_mut(&mut galley);
        if doc.atoms.last().is_some_and(|atom| atom.ch == '\n') {
            objects.rows.extend(composed.rows.iter().cloned());
        }
        composed.rows = objects.rows;
        Arc::make_mut(&mut composed.job).text = doc.text();
        composed.num_vertices = composed.rows.iter().map(|row| row.visuals.mesh.vertices.len()).sum();
        composed.num_indices = composed.rows.iter().map(|row| row.visuals.mesh.indices.len()).sum();
        position_rows(composed, doc, font, settings);
        add_text_table_cells(doc, composed, width, &mut objects.geometry);
        (galley, objects.geometry)
    })
}

fn add_text_table_cells(doc: &Document, galley: &egui::Galley, width: f32, geometry: &mut ImageGeometry) {
    let mut line = 0;
    while line < doc.len() {
        let end = doc.end(line);
        if doc.block(line).table() && geometry.gallery_rows.binary_search(&line).is_err() {
            let columns = doc.cells(line).count();
            let row = galley.layout_from_cursor(CCursor { index: CharIndex(line), prefer_next_row: true }).row;
            let last_row = galley.layout_from_cursor(CCursor { index: CharIndex(end), prefer_next_row: false }).row.max(row);
            let cell_width = width / columns as f32;
            geometry.cells.extend((0..columns).map(|column| TableCellBox {
                line, column, row, last_row, x: column as f32 * cell_width, width: cell_width,
            }));
        }
        line = end + 1;
    }
    geometry.cells.sort_unstable_by_key(|cell| (cell.line, cell.column));
}

pub fn selection(cursor: egui::text::CCursorRange) -> Selection {
    Selection { head: cursor.primary.index.0, anchor: cursor.secondary.index.0 }
}

pub fn set_selection(ctx: &egui::Context, id: egui::Id, selection: Selection, focus: bool) {
    let mut state = egui::TextEdit::load_state(ctx, id).unwrap_or_default();
    state.cursor.set_char_range(Some(egui::text::CCursorRange {
        primary: CCursor::new(CharIndex(selection.head)), secondary: CCursor::new(CharIndex(selection.anchor)), h_pos: None,
    }));
    state.clear_undoer();
    state.store(ctx, id);
    if focus {
        ctx.memory_mut(|mem| mem.request_focus(id));
    }
}

pub fn char_rect(output: &TextEditOutput, index: usize) -> Rect {
    output.galley.pos_from_cursor(CCursor { index: CharIndex(index), prefer_next_row: true })
        .translate(output.galley_pos.to_vec2())
}

pub fn index_at(output: &TextEditOutput, point: Pos2) -> usize {
    output.galley.cursor_from_pos(point - output.galley_pos).index.0
}

pub fn highlight_match(ui: &egui::Ui, output: &TextEditOutput, range: Range<usize>) {
    let painter = ui.painter_at(output.text_clip_rect);
    for index in range {
        let from = char_rect(output, index);
        let to = char_rect(output, index + 1);
        let end = if to.top() == from.top() { to.left() } else { from.left() + 8.0 };
        painter.rect_filled(
            Rect::from_min_max(from.left_top(), egui::pos2(end, from.bottom())),
            0.0,
            Color32::from_rgba_unmultiplied(134, 170, 121, 82),
        );
    }
}

pub fn decorate(ui: &egui::Ui, doc: &Document, output: &TextEditOutput, geometry: &ImageGeometry, width: f32) {
    let painter = ui.painter_at(output.text_clip_rect);
    let left = output.galley_pos.x;
    let right = left + width;
    for (index, atom) in doc.atoms.iter().enumerate() {
        let starts = index == 0 || doc.atoms[index - 1].ch == '\n';
        if !starts { continue; }
        let row = char_rect(output, index);
        if row.bottom() < painter.clip_rect().top() && !atom.block.table() { continue; }
        if row.top() > painter.clip_rect().bottom() { break; }
        let y = row.center().y;
        if starts {
            match atom.block {
                Block::Quote => {
                    let end = char_rect(output, doc.end(index));
                    painter.line_segment([egui::pos2(left + 3.0, row.top() + 2.0), egui::pos2(left + 3.0, end.bottom() - 2.0)],
                        Stroke::new(2.0_f32, BORDER));
                }
                Block::Bullet | Block::Number(_) if index == 0 || doc.atoms[index - 1].line_break != LineBreak::Hard => {
                    painter.text(egui::pos2(row.left() - 8.0, y), egui::Align2::RIGHT_CENTER,
                        prefix(atom.block).unwrap(), FontId::proportional(14.0), MUTED);
                }
                Block::Rule => {
                    painter.line_segment([egui::pos2(left, y), egui::pos2(right, y)], Stroke::new(1.0_f32, BORDER));
                }
                Block::TableHead | Block::TableRow if geometry.gallery_rows.binary_search(&index).is_err() => {
                    let end = doc.end(index);
                    let bottom = char_rect(output, end).bottom();
                    let outer = Rect::from_min_max(egui::pos2(left, row.top()), egui::pos2(right, bottom));
                    painter.rect_stroke(outer, 0, Stroke::new(1.0_f32, BORDER), egui::StrokeKind::Inside);
                    let first_cell = geometry.cells.partition_point(|cell| cell.line < index);
                    for cell in geometry.cells[first_cell..].iter().take_while(|cell| cell.line == index).skip(1) {
                        let x = left + cell.x;
                        painter.line_segment([egui::pos2(x, row.top()), egui::pos2(x, bottom)], Stroke::new(1.0_f32, BORDER));
                    }
                }
                _ => {}
            }
        }
    }
}
