#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod assets;
mod canvas;
mod chrome;
mod document;
mod markdown;
mod picture_ui;
mod platform;
mod preferences;
mod typefaces;
mod window_state;
#[cfg(all(test, windows))]
mod desktop_qa;

use document::{Atom, Block, Document, History, Link, Selection, BOLD, CELL, ITALIC, LINE_SEPARATOR, PARAGRAPH_SEPARATOR, RULE, STRIKE};
use eframe::egui::{self, Key, Modifiers, ViewportCommand};
use preferences::{DEFAULT_FONT_SIZE, DocumentLayout, HeadingStyle, RecentChange, Settings, clean_headings, default_headings};
use typefaces::TypefaceCatalog;
use std::{cell::RefCell, collections::HashMap, fs, path::{Path, PathBuf}, process::Command, sync::Arc};

const MARKDOWN: &str = "Markdown";

fn main() -> eframe::Result {
    let path = std::env::args_os().nth(1).map(PathBuf::from);
    let preferences = platform::preferences();
    let settings = preferences.as_deref().map_or_else(Settings::default, preferences::read_settings);
    let icon = image::load_from_memory_with_format(
        include_bytes!("../assets/lilypad.ico"), image::ImageFormat::Ico)
        .expect("bundled icon").into_rgba8();
    let caption_icon = image::imageops::resize(&icon, 36, 36, image::imageops::FilterType::Lanczos3);
    let icon = egui::IconData { width: icon.width(), height: icon.height(), rgba: icon.into_raw() };
    let options = eframe::NativeOptions {
        viewport: egui::ViewportBuilder::default().with_inner_size([780.0, 740.0])
            .with_min_inner_size([365.0, 270.0]).with_decorations(settings.native_decoration)
            .with_icon(icon).with_drag_and_drop(true),
        renderer: eframe::Renderer::Glow,
        ..Default::default()
    };
    eframe::run_native("lilypad", options, Box::new(move |cc| {
        canvas::setup(&cc.egui_ctx);
        let window_state = preferences.map(|root| {
            window_state::WindowState::open(root.join("window.json"), cc.winit_window().map(Arc::as_ref))
        });
        let caption_icon = cc.egui_ctx.load_texture("lilypad-caption-icon",
            egui::ColorImage::from_rgba_unmultiplied([36, 36], caption_icon.as_raw()), egui::TextureOptions::LINEAR);
        let mut editor = Editor { window_state, caption_icon: Some(caption_icon),
            catalog: Some(TypefaceCatalog::load()), ..Default::default() };
        editor.apply_preferences(settings);
        editor.apply_typefaces(&cc.egui_ctx, None);
        if let Some(path) = path {
            if let Err(error) = editor.open(path) { editor.dialog = Some(Dialog::Error(error)); }
        }
        Ok(Box::new(editor))
    }))
}

#[derive(Clone, Copy)]
enum Action {
    New, Open, Save, SaveAs, Close,
    Undo, Redo, Cut, Copy, Paste, SelectAll, Find, FindNext,
    Style(u8), Block(Block), Link, AddTable, AddImage, ResizeImage, InsertCurrentDate,
    Font, Layout, ToggleTools, ToggleScrollbar, ToggleStructure, ToggleDecoration, Zoom(f32), About, Recent(usize), ClearRecent, DeleteImage,
}

enum Dialog {
    Find { query: String, matches: bool },
    Link { label: String, target: String },
    Table { columns: String, rows: String },
    Image { index: usize, width: String },
    Font(FontDialog),
    Layout,
    Close,
    About,
    Error(String),
}

struct FontDialog {
    family: String,
    size: String,
    query: String,
    dropdown: Option<FontDropdown>,
    search_focus: bool,
    highlight: Option<usize>,
    headings: [HeadingStyle; 3],
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum FontDropdown { Family, Size }

#[derive(Default)]
struct Editor {
    window_state: Option<window_state::WindowState>,
    window_chrome: platform::WindowChrome,
    borderless: bool,
    caption_icon: Option<egui::TextureHandle>,
    caption_maximize: Option<egui::Rect>,
    doc: Document,
    saved: Document,
    source: String,
    path: Option<PathBuf>,
    images: canvas::Images,
    picture_ui: picture_ui::PictureUi,
    image_clipboard: Option<arboard::Clipboard>,
    pending: HashMap<String, Vec<u8>>,
    history: History,
    selection: Selection,
    typing_style: Option<u8>,
    select: Option<Selection>,
    drop_index: Option<usize>,
    dialog: Option<Dialog>,
    dialog_focus: bool,
    last_query: String,
    accepted_close: bool,
    title: String,
    font: canvas::DocumentFont,
    font_family: String,
    preview_italics: [bool; 2],
    catalog: Option<TypefaceCatalog>,
    layout: DocumentLayout,
    hide_tools: bool,
    hide_scrollbar: bool,
    hide_structure: bool,
    open_menu: Option<Menu>,
    context_at: Option<egui::Pos2>,
    headings_open: bool,
    recent_open: bool,
    recent: Vec<PathBuf>,
    toolbar_headings: bool,
    bar_bottom: f32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Menu { File, Edit, Format, View, Help }

impl Editor {
    fn dirty(&self) -> bool { self.doc != self.saved }

    fn display_filename(&self) -> String {
        let name = self.path.as_deref().and_then(Path::file_name)
            .map_or_else(|| "Untitled".into(), |name| name.to_string_lossy());
        let star = if self.dirty() { " *" } else { "" };
        format!("{name}{star}")
    }

    fn id() -> egui::Id { egui::Id::new("document") }

    fn apply_preferences(&mut self, settings: Settings) {
        if let Some(catalog) = &self.catalog {
            self.font_family = catalog.names.iter().find(|name| **name == settings.family)
                .cloned().unwrap_or_else(|| catalog.default_family());
        }
        self.font.size = settings.size.filter(|v| (9.0..=96.0).contains(v)).unwrap_or(DEFAULT_FONT_SIZE);
        self.font.headings = settings.headings;
        clean_headings(&mut self.font.headings);
        self.hide_tools = settings.hide_tools;
        self.hide_scrollbar = settings.hide_scrollbar;
        self.hide_structure = settings.hide_structure;
        self.borderless = !settings.native_decoration;
        self.layout = settings.layout.clean();
    }

    fn save_preferences(&self) {
        if let Some(root) = platform::preferences() {
            let _ = preferences::save_settings(&root, &Settings { family: self.font_family.clone(),
                size: Some(self.font.size), hide_tools: self.hide_tools, native_decoration: !self.borderless,
                hide_scrollbar: self.hide_scrollbar, hide_structure: self.hide_structure,
                layout: self.layout, headings: self.font.headings });
        }
    }

    fn apply_typefaces(&mut self, ctx: &egui::Context, preview: Option<&str>) {
        if let Some(catalog) = &self.catalog {
            self.preview_italics = canvas::install_fonts(ctx, &mut self.font, catalog, &self.font_family, preview);
            ctx.request_repaint();
        }
    }

    fn note_document(&self) {
        if let (Some(root), Some(path)) = (platform::preferences(), self.path.as_deref()) {
            let _ = preferences::change_recent(&root, RecentChange::Remember(path));
        }
    }

    fn open(&mut self, path: PathBuf) -> Result<(), String> {
        let path = if path.is_absolute() { path } else {
            std::env::current_dir().map_err(|error| error.to_string())?.join(path)
        };
        let source = fs::read_to_string(&path)
            .map_err(|error| format!("Could not open {}: {error}", path.display()))?;
        self.doc = markdown::parse(&source);
        self.saved = self.doc.clone();
        self.source = source;
        self.path = Some(path);
        self.images.clear();
        self.picture_ui.invalidate();
        self.pending.clear();
        self.history = History::default();
        self.typing_style = None;
        self.set_selection(Selection::default());
        self.note_document();
        Ok(())
    }

    fn set_selection(&mut self, selection: Selection) {
        self.selection = selection;
        self.select = Some(selection);
    }

    fn show(&mut self, dialog: Dialog) {
        self.dialog_focus = true;
        self.dialog = Some(dialog);
    }

    fn save(&mut self, save_as: bool) -> Result<bool, String> {
        let path = if save_as || self.path.is_none() {
            let Some(path) = platform::file_dialog(true, self.path.as_deref(), false)? else { return Ok(false); };
            path
        } else { self.path.clone().unwrap() };
        let outgoing = if self.dirty() { markdown::write(&self.doc) } else { self.source.clone() };
        let outgoing = if self.source.starts_with('\u{feff}') && !outgoing.starts_with('\u{feff}') {
            format!("\u{feff}{outgoing}")
        } else { outgoing };
        let outgoing = if self.source.contains("\r\n") && !outgoing.contains("\r\n") {
            outgoing.replace('\n', "\r\n")
        } else { outgoing };
        assets::save(&path, &outgoing, self.path.as_deref(), &self.pending)
            .map_err(|error| format!("Could not save {}: {error}", path.display()))?;
        if self.path.as_ref() != Some(&path) { self.images.clear(); }
        self.path = Some(path);
        self.source = outgoing;
        self.saved = self.doc.clone();
        self.pending.clear();
        self.note_document();
        Ok(true)
    }

    fn spawn(path: Option<&Path>) -> Result<(), String> {
        let result = (|| {
            let mut command = Command::new(std::env::current_exe()?);
            if let Some(path) = path { command.arg(path); }
            command.spawn()
        })();
        result.map(|_| ()).map_err(|error| format!("Could not open another window: {error}"))
    }

    fn open_in_window(&mut self, path: PathBuf) -> Result<(), String> {
        if self.path.is_none() && !self.dirty() {
            self.open(path)
        } else if self.path.as_deref() == Some(path.as_path()) {
            self.note_document();
            Ok(())
        } else {
            Self::spawn(Some(&path))
        }
    }

    fn record(&mut self, previous: Document, selection: Selection) {
        if self.doc != previous { self.history.record(previous, selection); }
    }

    fn edit(&mut self, change: impl FnOnce(&mut Document, Selection) -> Selection) {
        let previous = self.doc.clone();
        let selection = self.selection;
        let after = change(&mut self.doc, selection);
        self.record(previous, selection);
        self.set_selection(after);
    }

    fn paste_text(&mut self, text: &str) {
        if text.is_empty() { return; }
        let text = text.replace(['\0', document::IMAGE], "");
        if text.is_empty() { return; }
        let fragment = markdown::parse(&text);
        let formatted = fragment.tail != Block::Paragraph || fragment.atoms.iter().any(|atom| {
            atom.block != Block::Paragraph || atom.style != 0 || atom.link.is_some() || atom.picture.is_some() ||
                atom.line_break != document::LineBreak::Soft
        }) || fragment.text() != text.replace("\r\n", "\n").replace('\r', "\n");
        let style = self.typing_style;
        self.edit(|doc, selection| {
            let range = selection.range();
            let block = doc.block(range.start);
            let structural = fragment.atoms.iter().any(|atom| atom.block != Block::Paragraph || atom.ch == '\n');
            let after = if formatted && !matches!(block, Block::Literal | Block::Rule) && (!block.table() || !structural) {
                doc.insert_fragment(range, fragment)
            } else {
                let plain = if block.table() && doc.start(range.start) == doc.start(range.end) {
                    text.replace("\r\n", " ").replace(['\r', '\n', '\t'], " ")
                } else { text };
                let start = range.start;
                start + doc.replace(range, &plain, style)
            };
            Selection::caret(after)
        });
    }

    fn clipboard_text() -> Option<String> {
        arboard::Clipboard::new().and_then(|mut clipboard| clipboard.get_text()).ok()
            .filter(|text| !text.is_empty())
    }

    fn paste_content(&mut self, image: Option<image::DynamicImage>, text: Option<&str>) -> Result<(), String> {
        if let Some(image) = image { self.insert_image(image, String::new())?; }
        else if let Some(text) = text { self.paste_text(text); }
        Ok(())
    }

    fn image_at_selection(&self) -> Option<usize> {
        let range = self.selection.range();
        (range.start..range.end).chain([range.start]).chain(range.start.checked_sub(1))
            .find(|&index| self.doc.atoms.get(index).is_some_and(|atom| atom.picture.is_some()))
    }

    fn selected_picture(&self) -> Option<usize> {
        let range = self.selection.range();
        (range.len() == 1 && self.doc.atoms.get(range.start).is_some_and(|atom| atom.picture.is_some()))
            .then_some(range.start)
    }

    fn select_picture(&mut self, index: usize) {
        self.set_selection(Selection { anchor: index, head: index + 1 });
    }

    fn copy_picture(&mut self, index: usize) -> Result<(), String> {
        let picture = self.doc.atoms[index].picture.as_ref().unwrap();
        let image = assets::picture_image(picture, self.path.as_deref(), &self.pending)
            .ok_or_else(|| format!("Image unavailable: {}", picture.path))?
            .into_rgba8();
        let (width, height) = image.dimensions();
        if self.image_clipboard.is_none() {
            self.image_clipboard = Some(arboard::Clipboard::new().map_err(|error| error.to_string())?);
        }
        self.image_clipboard.as_mut().unwrap().set_image(arboard::ImageData {
            width: width as usize, height: height as usize, bytes: image.into_raw().into(),
        }).map_err(|error| error.to_string())
    }

    fn delete_picture(&mut self, index: usize) {
        self.edit(|doc, _| Selection::caret(doc.remove_picture(index)));
    }

    fn insert_image(&mut self, image: image::DynamicImage, alt: String) -> Result<(), String> {
        let picture = assets::store(image, alt, self.path.as_deref(), &mut self.pending)?;
        self.edit(|doc, selection| {
            let end = doc.insert_picture(selection.range(), picture);
            let index = if doc.atoms[end - 1].picture.is_some() { end - 1 } else { end - 2 };
            Selection { anchor: index, head: index + 1 }
        });
        Ok(())
    }

    fn find(&mut self) -> bool {
        if self.last_query.is_empty() { return false; }
        let query = self.last_query.to_lowercase().chars().collect::<Vec<_>>();
        let text = self.doc.atoms.iter().flat_map(|atom| atom.ch.to_lowercase()).collect::<Vec<_>>();
        let positions = self.doc.atoms.iter().enumerate().flat_map(|(i, atom)| atom.ch.to_lowercase().map(move |_| i))
            .collect::<Vec<_>>();
        let begin = self.selection.range().end;
        let choices = text.windows(query.len()).enumerate().filter(|(_, s)| *s == query);
        let found = choices.clone().find(|(i, _)| positions[*i] >= begin).or_else(|| choices.into_iter().next());
        if let Some((index, _)) = found {
            self.set_selection(Selection { anchor: positions[index], head: positions[index + query.len() - 1] + 1 });
        }
        found.is_some()
    }

    fn close(&mut self, ctx: &egui::Context) {
        if self.dirty() { self.show(Dialog::Close); }
        else { self.finish_close(ctx); }
    }

    fn finish_close(&mut self, ctx: &egui::Context) {
        self.accepted_close = true;
        ctx.send_viewport_cmd(ViewportCommand::Close);
    }

    fn action(&mut self, ctx: &egui::Context, action: Action) -> Result<(), String> {
        let range = self.selection.range();
        match action {
            Action::New => Self::spawn(None)?,
            Action::Open => {
                if let Some(path) = platform::file_dialog(false, self.path.as_deref(), false)? {
                    self.open_in_window(path)?;
                }
            }
            Action::Recent(index) => {
                if let Some(path) = self.recent.get(index).cloned() {
                    if let Err(error) = fs::metadata(&path) && error.kind() == std::io::ErrorKind::NotFound {
                        if let Some(root) = platform::preferences() {
                            let _ = preferences::change_recent(&root, RecentChange::Remove(&path));
                        }
                        return Err(format!("This file is no longer available and was removed from Open Recent.\n{}", path.display()));
                    }
                    self.open_in_window(path)?;
                }
            }
            Action::ClearRecent => {
                if let Some(root) = platform::preferences() {
                    preferences::change_recent(&root, RecentChange::Clear).map_err(|error| error.to_string())?;
                }
                self.recent.clear();
            }
            Action::Save | Action::SaveAs => { self.save(matches!(action, Action::SaveAs))?; }
            Action::Close => self.close(ctx),
            Action::Undo | Action::Redo => {
                self.picture_ui.cancel();
                if let Some(selection) = self.history.step(&mut self.doc, self.selection, matches!(action, Action::Redo)) {
                    self.typing_style = None;
                    self.set_selection(selection);
                }
            }
            Action::Cut | Action::Copy => {
                if let Some(index) = self.selected_picture() {
                    self.copy_picture(index)?;
                    if matches!(action, Action::Cut) { self.delete_picture(index); }
                    return Ok(());
                }
                if !range.is_empty() {
                    let text: String = self.doc.atoms[range.clone()].iter().map(|atom| {
                        atom.picture.as_ref().map_or_else(|| atom.ch.to_string(), |p| p.alt.clone())
                    }).collect();
                    ctx.copy_text(text);
                    if matches!(action, Action::Cut) {
                        self.edit(|doc, selection| {
                            let range = selection.range();
                            doc.replace(range.clone(), "", None);
                            Selection::caret(range.start)
                        });
                    }
                }
            }
            Action::DeleteImage => {
                if let Some(index) = self.selected_picture() { self.delete_picture(index); }
            }
            Action::Paste => {
                let image = assets::clipboard();
                let text = if image.is_none() { Self::clipboard_text() } else { None };
                self.paste_content(image, text.as_deref())?;
            }
            Action::SelectAll => self.set_selection(Selection { anchor: 0, head: self.doc.len() }),
            Action::Find => self.show(Dialog::Find { query: self.last_query.clone(), matches: true }),
            Action::FindNext => { self.find(); }
            Action::Style(bit) => {
                if range.is_empty() {
                    self.typing_style = Some(self.typing_style.unwrap_or_else(|| self.doc.style(range.start)) ^ bit);
                    self.set_selection(self.selection);
                } else {
                    self.edit(|doc, selection| {
                        let atoms = &mut doc.atoms[selection.range()];
                        let remove = atoms.iter().filter(|atom| !atom.ch.is_whitespace()).all(|atom| atom.style & bit != 0);
                        for atom in atoms {
                            if remove { atom.style &= !bit; } else { atom.style |= bit; }
                        }
                        selection
                    });
                }
            }
            Action::Block(Block::Rule) => {
                self.edit(|doc, selection| {
                    let index = doc.end(selection.head);
                    let existing_break = doc.atoms.get(index).is_some_and(|atom| atom.ch == '\n');
                    let mut at = index + usize::from(existing_break);
                    if !existing_break && index != doc.start(index) {
                        doc.atoms.insert(at, Atom::new('\n', doc.block(index)));
                        at += 1;
                    }
                    doc.atoms.splice(at..at, [Atom::new(RULE, Block::Rule), Atom::new('\n', Block::Rule)]);
                    if at + 2 == doc.len() { doc.tail = Block::Paragraph; }
                    Selection::caret(at + 2)
                });
            }
            Action::Block(block) => self.edit(|doc, selection| {
                doc.set_block(selection.range(), block);
                selection
            }),
            Action::Link => {
                if range.is_empty() {
                    let link = self.doc.atoms.get(range.start).and_then(|atom| atom.link.clone())
                        .or_else(|| range.start.checked_sub(1).and_then(|i| self.doc.atoms[i].link.clone()));
                    if let Some(link) = link {
                        let mut start = range.start;
                        let mut end = range.start;
                        while start > 0 && self.doc.atoms[start - 1].link.as_ref() == Some(&link) { start -= 1; }
                        while end < self.doc.len() && self.doc.atoms[end].link.as_ref() == Some(&link) { end += 1; }
                        self.selection = Selection { anchor: start, head: end };
                    }
                }
                let atoms = &self.doc.atoms[self.selection.range()];
                let label = atoms.iter().filter(|atom| !matches!(atom.ch, '\n' | document::IMAGE)).map(|atom| atom.ch).collect();
                let target = atoms.first().and_then(|atom| atom.link.as_ref()).map_or(String::new(), |link| link.target.clone());
                self.show(Dialog::Link { label, target });
            }
            Action::InsertCurrentDate => {
                let date = platform::current_date().ok_or("Could not read the local date and time.")?;
                let style = self.typing_style;
                self.edit(|doc, selection| {
                    let range = selection.range();
                    let start = range.start;
                    Selection::caret(start + doc.replace(range, &date, style))
                });
            }
            Action::AddTable => self.show(Dialog::Table { columns: "2".into(), rows: "2".into() }),
            Action::AddImage => {
                if let Some(path) = platform::file_dialog(false, self.path.as_deref(), true)? {
                    self.import_image(&path)?;
                }
            }
            Action::ResizeImage => {
                if let Some(index) = self.image_at_selection() {
                    let picture = self.doc.atoms[index].picture.as_ref().unwrap();
                    let width = picture.width.map_or(String::new(), |width| width.to_string());
                    self.show(Dialog::Image { index, width });
                }
            }
            Action::Font => self.show(Dialog::Font(FontDialog { family: self.font_family.clone(),
                size: format!("{}", self.font.size), query: String::new(), dropdown: None, search_focus: false,
                highlight: None, headings: self.font.headings })),
            Action::Layout => self.show(Dialog::Layout),
            Action::ToggleTools => {
                self.hide_tools = !self.hide_tools;
                self.save_preferences();
            }
            Action::ToggleDecoration => {
                self.borderless = !self.borderless;
                self.save_preferences();
                ctx.request_repaint();
            }
            Action::ToggleScrollbar => {
                self.hide_scrollbar = !self.hide_scrollbar;
                self.save_preferences();
            }
            Action::ToggleStructure => {
                self.hide_structure = !self.hide_structure;
                self.save_preferences();
            }
            Action::Zoom(delta) => {
                ctx.set_zoom_factor(if delta == 0.0 { 1.0 } else { (ctx.zoom_factor() + delta).clamp(0.65, 2.0) });
            }
            Action::About => self.show(Dialog::About),
        }
        Ok(())
    }

    fn safe_action(&mut self, ctx: &egui::Context, action: Action) {
        if let Err(error) = self.action(ctx, action) { self.show(Dialog::Error(error)); }
    }

    fn convert_prefix(&mut self) {
        let index = self.selection.head;
        if self.selection.head != self.selection.anchor || self.doc.block(index) != Block::Paragraph { return; }
        let start = self.doc.start(index);
        let len = index - start;
        if !(2..=10).contains(&len) { return; }
        let line: String = self.doc.atoms[start..index].iter().map(|atom| atom.ch).collect();
        if !line.ends_with(' ') { return; }
        let (block, rest) = markdown::block_prefix(&line);
        if !rest.is_empty() || block == Block::Rule { return; }
        self.doc.replace(start..index, "", None);
        self.doc.set_block(start..start, block);
        self.set_selection(Selection::caret(start));
    }

    fn table_insert(&mut self, columns: usize, rows: usize) -> Result<(), document::TableSizeError> {
        let previous = self.doc.clone();
        let selection = self.selection;
        let start = self.doc.insert_table(selection.head, columns, rows)?;
        self.record(previous, selection);
        self.set_selection(Selection::caret(start));
        Ok(())
    }

    fn shortcuts(&mut self, ctx: &egui::Context) {
        if self.picture_ui.active() {
            if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape)) { self.picture_ui.cancel(); }
            return;
        }
        let actions = [
            (Key::S, Modifiers::COMMAND | Modifiers::SHIFT, Action::SaveAs),
            (Key::Z, Modifiers::COMMAND | Modifiers::SHIFT, Action::Redo),
            (Key::N, Modifiers::COMMAND, Action::New), (Key::O, Modifiers::COMMAND, Action::Open),
            (Key::S, Modifiers::COMMAND, Action::Save), (Key::W, Modifiers::COMMAND, Action::Close),
            (Key::Z, Modifiers::COMMAND, Action::Undo), (Key::Y, Modifiers::COMMAND, Action::Redo),
            (Key::F, Modifiers::COMMAND, Action::Find), (Key::F3, Modifiers::NONE, Action::FindNext),
            (Key::B, Modifiers::COMMAND, Action::Style(BOLD)), (Key::I, Modifiers::COMMAND, Action::Style(ITALIC)),
            (Key::K, Modifiers::COMMAND, Action::Link),
            (Key::Plus, Modifiers::COMMAND, Action::Zoom(0.1)), (Key::Minus, Modifiers::COMMAND, Action::Zoom(-0.1)),
            (Key::Num0, Modifiers::COMMAND, Action::Zoom(0.0)),
        ];
        for (key, modifiers, action) in actions {
            if ctx.input_mut(|input| input.consume_key(modifiers, key)) {
                self.safe_action(ctx, action);
            }
        }
        if self.dialog.is_some() { return; }
        if self.selected_picture().is_some() && ctx.memory(|memory| memory.has_focus(Self::id())) {
            let clipboard_action = ctx.input_mut(|input| {
                let mut action = None;
                input.events.retain(|event| {
                    let command = match event {
                        egui::Event::Copy => Action::Copy,
                        egui::Event::Cut => Action::Cut,
                        _ => return true,
                    };
                    action = Some(command);
                    false
                });
                if action.is_none() && (input.consume_key(Modifiers::NONE, Key::Delete) ||
                    input.consume_key(Modifiers::NONE, Key::Backspace)) { action = Some(Action::DeleteImage); }
                action
            });
            if let Some(action) = clipboard_action {
                self.safe_action(ctx, action);
                return;
            }
        }
        self.paste_shortcut(ctx, assets::clipboard);
        if self.doc.block(self.selection.head).table() && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Tab)) {
            let start = self.selection.head;
            let next = self.doc.atoms[start..].iter().position(|atom| atom.ch == CELL || atom.ch == '\n')
                .map_or(self.doc.len(), |index| start + index + 1);
            self.set_selection(Selection::caret(next));
        }
    }

    fn paste_shortcut(&mut self, ctx: &egui::Context, read_image: impl Fn() -> Option<image::DynamicImage>) {
        if self.open_menu.is_none() && self.context_at.is_none() {
            let mut pastes = Vec::new();
            let released = ctx.input_mut(|input| {
                input.events.retain_mut(|event| {
                    if let egui::Event::Paste(text) = event {
                        pastes.push(std::mem::take(text));
                        false
                    } else { true }
                });
                input.events.iter().any(|event| match event {
                    egui::Event::Key { key, modifiers, pressed: false, .. } =>
                        (*key == Key::V && modifiers.command) || *key == Key::Paste ||
                        (cfg!(windows) && *key == Key::Insert && modifiers.shift),
                    _ => false,
                })
            });
            for text in &pastes {
                if let Err(error) = self.paste_content(read_image(), Some(text)) {
                    self.show(Dialog::Error(error));
                    return;
                }
            }
            // egui-winit emits Paste on key-down only when the clipboard has text.
            if released && pastes.is_empty() && Self::clipboard_text().is_none() &&
                let Err(error) = self.paste_content(read_image(), None)
            {
                self.show(Dialog::Error(error));
            }
        }
    }

    fn menu(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let open = self.open_menu;
        let mut buttons = Vec::new();
        let height = if self.borderless { chrome::CAPTION_HEIGHT } else { 25.0 };
        let mut caption_close = false;
        let filename = self.borderless.then(|| self.display_filename());
        self.caption_maximize = None;
        let bar = egui::Panel::top("menus").exact_size(height).resizable(false).show_separator_line(false)
            .frame(egui::Frame::NONE.fill(canvas::CHROME)).show(root, |ui| {
                let bar = ui.max_rect();
                let padding = if self.borderless { 10.0 } else { 16.0 };
                let mut brand = egui::Rect::NOTHING;
                ui.add_enabled_ui(self.dialog.is_none(), |ui| ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    if self.borderless { brand = chrome::caption_brand(ui, self.caption_icon.as_ref()); }
                    for (menu, label) in [(Menu::File, "File"), (Menu::Edit, "Edit"),
                        (Menu::Format, "Format"), (Menu::View, "View"), (Menu::Help, "Help")] {
                        buttons.push((menu, chrome::tab(ui, label, open == Some(menu), height, padding)));
                    }
                }));
                if let Some(filename) = &filename {
                    let menu_right = buttons.last().map_or(bar.left(), |(_, response)| response.rect.right());
                    (caption_close, self.caption_maximize) = chrome::caption(ui, bar, brand, menu_right, filename,
                        self.dialog.is_none(), self.window_chrome.maximize_hovered());
                }
                let line = canvas::snap_point(ctx, ui.max_rect().left_bottom());
                ui.painter().hline(line.x..=ui.max_rect().right(), line.y - canvas::pixel_size(ctx) * 0.5,
                    egui::Stroke::new(canvas::pixel_size(ctx), canvas::BORDER));
            });
        self.bar_bottom = canvas::snap_point(ctx, bar.response.rect.left_bottom()).y;
        if caption_close {
            self.close_menus();
            self.safe_action(ctx, Action::Close);
            return;
        }
        if self.dialog.is_some() {
            self.close_menus();
            return;
        }
        for (menu, button) in &buttons {
            if button.clicked() {
                self.open_menu = (self.open_menu != Some(*menu)).then_some(*menu);
                self.context_at = None;
                self.headings_open = false;
                self.recent_open = false;
                if *menu == Menu::File {
                    self.recent = platform::preferences().map_or_else(Vec::new, |root| preferences::recent(&root));
                }
                break;
            }
            if self.open_menu.is_some() && self.open_menu != Some(*menu) && button.hovered() {
                self.open_menu = Some(*menu);
                self.headings_open = false;
                self.recent_open = false;
                if *menu == Menu::File {
                    self.recent = platform::preferences().map_or_else(Vec::new, |root| preferences::recent(&root));
                }
                break;
            }
        }
        let escape = (self.open_menu.is_some() || self.context_at.is_some()) &&
            ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        if escape { self.close_menus(); return; }

        let mut action = None;
        let mut submenu = None;
        let mut menu_rect = None;
        if let Some((menu, button)) = buttons.iter().find(|(menu, _)| Some(*menu) == self.open_menu) {
            let at = egui::pos2(canvas::snap_point(ctx, button.rect.min).x, self.bar_bottom);
            let width: f32 = match menu { Menu::Help => 146.0, Menu::View => 203.0, _ => 193.0 };
            let width = width.min((ctx.content_rect().right() - at.x - 6.0).max(28.0));
            let height = match menu {
                Menu::File => 6.0 * 22.0 + 14.0, Menu::Edit => 8.0 * 22.0 + 14.0,
                Menu::Format => 15.0 * 22.0 + 21.0, Menu::View => 8.0 * 22.0 + 7.0,
                Menu::Help => 22.0,
            };
            let popup = chrome::popup(ctx, "main-menu", at, width, height, |ui| {
                match menu {
                    Menu::File => {
                        menu_item(ui, "New", "Ctrl+N", Action::New, &mut action);
                        menu_item(ui, "Open…", "Ctrl+O", Action::Open, &mut action);
                        let recent = chrome::item(ui, "Open Recent", "›", self.recent_open);
                        if recent.hovered() || recent.clicked() { self.recent_open = true; }
                        submenu = Some(recent.rect);
                        chrome::divider(ui, 4.0);
                        menu_item(ui, "Save", "Ctrl+S", Action::Save, &mut action);
                        menu_item(ui, "Save As…", "Ctrl+Shift+S", Action::SaveAs, &mut action);
                        chrome::divider(ui, 4.0);
                        menu_item(ui, "Close", "Ctrl+W", Action::Close, &mut action);
                    }
                    Menu::Edit => {
                        menu_item(ui, "Undo", "Ctrl+Z", Action::Undo, &mut action);
                        menu_item(ui, "Redo", "Ctrl+Y", Action::Redo, &mut action);
                        chrome::divider(ui, 4.0);
                        Self::clipboard_menu(ui, &mut action);
                        menu_item(ui, "Select All", "Ctrl+A", Action::SelectAll, &mut action);
                        chrome::divider(ui, 4.0);
                        menu_item(ui, "Find…", "Ctrl+F", Action::Find, &mut action);
                        menu_item(ui, "Find Next", "F3", Action::FindNext, &mut action);
                    }
                    Menu::Format => {
                        menu_item(ui, "Font…", "", Action::Font, &mut action);
                        chrome::divider(ui, 4.0);
                        self.inline_menu(ui, &mut action);
                        chrome::divider(ui, 4.0);
                        menu_item(ui, "Paragraph", "", Action::Block(Block::Paragraph), &mut action);
                        let heading = chrome::item(ui, "Heading", "›", self.headings_open);
                        if heading.hovered() || heading.clicked() { self.headings_open = true; }
                        submenu = Some(heading.rect);
                        menu_item(ui, "Quote", "", Action::Block(Block::Quote), &mut action);
                        menu_item(ui, "Bulleted List", "", Action::Block(Block::Bullet), &mut action);
                        menu_item(ui, "Numbered List", "", Action::Block(Block::Number(1)), &mut action);
                        menu_item(ui, "Horizontal Rule", "", Action::Block(Block::Rule), &mut action);
                        chrome::divider(ui, 4.0);
                        menu_item(ui, "Image…", "", Action::AddImage, &mut action);
                        ui.add_enabled_ui(self.image_at_selection().is_some(), |ui| {
                            menu_item(ui, "Image Size…", "", Action::ResizeImage, &mut action);
                        });
                        menu_item(ui, "Table…", "", Action::AddTable, &mut action);
                        menu_item(ui, "Link…", "Ctrl+K", Action::Link, &mut action);
                        menu_item(ui, "Insert Current Date", "", Action::InsertCurrentDate, &mut action);
                    }
                    Menu::View => {
                        menu_item(ui, "Document Layout…", "", Action::Layout, &mut action);
                        let label = if self.hide_tools { "Show Formatting Toolbar" } else { "Hide Formatting Toolbar" };
                        menu_item(ui, label, "", Action::ToggleTools, &mut action);
                        for (label, shown, command) in [
                            ("Show Scrollbar", !self.hide_scrollbar, Action::ToggleScrollbar),
                            ("Structure Panel", !self.hide_structure, Action::ToggleStructure),
                        ] {
                            if chrome::item(ui, label, if shown { "✓" } else { "" }, false).clicked() {
                                action = Some(command);
                            }
                        }
                        if chrome::item(ui, "Native Decoration", if self.borderless { "" } else { "✓" }, false).clicked() {
                            action = Some(Action::ToggleDecoration);
                        }
                        chrome::divider(ui, 4.0);
                        menu_item(ui, "Zoom In", "Ctrl++", Action::Zoom(0.1), &mut action);
                        menu_item(ui, "Zoom Out", "Ctrl+-", Action::Zoom(-0.1), &mut action);
                        menu_item(ui, "Actual Size", "Ctrl+0", Action::Zoom(0.0), &mut action);
                    }
                    Menu::Help => menu_item(ui, "About lilypad", "", Action::About, &mut action),
                }
            });
            menu_rect = Some(popup.response.rect);
        } else if let Some(point) = self.context_at {
            let screen = ctx.content_rect();
            let at = egui::pos2(point.x.min(screen.right() - 179.0), point.y.min(screen.bottom() - 184.0));
            let height = 6.0 * 22.0 + 7.0 + if self.image_at_selection().is_some() { 29.0 } else { 0.0 }
                + if self.selected_picture().is_some() { 22.0 } else { 0.0 };
            let popup = chrome::popup(ctx, "context-menu", at, 173.0, height, |ui| {
                Self::clipboard_menu(ui, &mut action);
                chrome::divider(ui, 4.0);
                self.inline_menu(ui, &mut action);
                if self.image_at_selection().is_some() {
                    chrome::divider(ui, 4.0);
                    menu_item(ui, "Image Size…", "", Action::ResizeImage, &mut action);
                }
                if self.selected_picture().is_some() {
                    menu_item(ui, "Delete Image", "Del", Action::DeleteImage, &mut action);
                }
            });
            menu_rect = Some(popup.response.rect);
        }
        if self.headings_open && let (Some(row), Some(panel)) = (submenu, menu_rect) {
            let x = if panel.right() + 105.0 <= ctx.content_rect().right() {
                panel.right()
            } else { panel.left() - 104.0 };
            let popup = chrome::popup(ctx, "heading-menu", egui::pos2(x.max(0.0), row.top() - 2.0), 100.0, 132.0, |ui| {
                for level in 1..=6 {
                    menu_item(ui, &format!("Heading {level}"), "", Action::Block(Block::Heading(level)), &mut action);
                }
            });
            menu_rect = Some(panel.union(popup.response.rect));
            if let Some(pointer) = ctx.input(|input| input.pointer.hover_pos()) &&
                panel.contains(pointer) && !row.expand2(egui::vec2(2.0, 0.0)).contains(pointer)
            { self.headings_open = false; }
        }
        if self.recent_open && let (Some(row), Some(panel)) = (submenu, menu_rect) {
            let screen = ctx.content_rect();
            let width = (screen.right() - panel.right() - 4.0).clamp(115.0, 252.0);
            let height = if self.recent.is_empty() { 51.0 } else { (self.recent.len() + 1) as f32 * 22.0 + 7.0 };
            let x = panel.right().min(screen.right() - width - 4.0);
            let y = (row.top() - 2.0).min(screen.bottom() - height - 4.0).max(self.bar_bottom);
            let popup = chrome::popup(ctx, "recent-menu", egui::pos2(x, y), width, height, |ui| {
                if self.recent.is_empty() {
                    ui.add_enabled_ui(false, |ui| { chrome::item(ui, "No recent files", "", false); });
                }
                for (index, path) in self.recent.iter().enumerate() {
                    let name = path.file_name().unwrap_or(path.as_os_str()).to_string_lossy();
                    if chrome::item(ui, &name, "", false).on_hover_text(path.display().to_string()).clicked() {
                        action = Some(Action::Recent(index));
                    }
                }
                chrome::divider(ui, 4.0);
                ui.add_enabled_ui(!self.recent.is_empty(), |ui| {
                    menu_item(ui, "Clear Recent Files", "", Action::ClearRecent, &mut action);
                });
            });
            menu_rect = Some(panel.union(popup.response.rect));
            if let Some(pointer) = ctx.input(|input| input.pointer.hover_pos()) &&
                panel.contains(pointer) && !popup.response.rect.contains(pointer) && !row.expand2(egui::vec2(2.0, 0.0)).contains(pointer)
            { self.recent_open = false; }
        }
        if let Some(action) = action {
            self.close_menus();
            self.safe_action(ctx, action);
        } else if let Some(rect) = menu_rect &&
            ctx.input(|input| input.pointer.any_pressed() && input.pointer.interact_pos()
                .is_some_and(|p| !rect.contains(p) && !bar.response.rect.contains(p)))
        { self.close_menus(); }
    }

    fn close_menus(&mut self) {
        self.open_menu = None;
        self.context_at = None;
        self.headings_open = false;
        self.recent_open = false;
    }

    fn clipboard_menu(ui: &mut egui::Ui, action: &mut Option<Action>) {
        menu_item(ui, "Cut", "Ctrl+X", Action::Cut, action);
        menu_item(ui, "Copy", "Ctrl+C", Action::Copy, action);
        menu_item(ui, "Paste", "Ctrl+V", Action::Paste, action);
    }

    fn style_active(&self, style: u8) -> bool {
        let range = self.selection.range();
        if range.is_empty() {
            return self.typing_style.unwrap_or_else(|| self.doc.style(range.start)) & style != 0;
        }
        let mut content = self.doc.atoms[range].iter().filter(|atom| !atom.ch.is_whitespace());
        content.next().is_some_and(|first| first.style & style != 0) &&
            content.all(|atom| atom.style & style != 0)
    }

    fn block_active(&self, block: Block) -> bool {
        let range = self.selection.range();
        let first = self.doc.start(range.start);
        let last = self.doc.start(range.end.saturating_sub(usize::from(!range.is_empty())));
        let mut line = first;
        while line <= last {
            let current = self.doc.block(line);
            if current != block && !matches!((current, block), (Block::Number(_), Block::Number(_))) {
                return false;
            }
            line = self.doc.end(line) + 1;
        }
        true
    }

    fn inline_menu(&self, ui: &mut egui::Ui, action: &mut Option<Action>) {
        for (label, key, bit) in [("Bold", "Ctrl+B", BOLD), ("Italic", "Ctrl+I", ITALIC), ("Strikethrough", "", STRIKE)] {
            if chrome::item(ui, label, key, self.style_active(bit)).clicked() {
                *action = Some(Action::Style(bit));
            }
        }
    }

    fn toolbar(&mut self, ctx: &egui::Context) {
        if self.dialog.is_some() || self.hide_tools {
            self.toolbar_headings = false;
            return;
        }
        use chrome::Icon;
        let mut action = None;
        let mut more = None;
        let top = self.bar_bottom + 20.0;
        let height = (ctx.content_rect().bottom() - top - 12.0).max(0.0);
        let toolbar = egui::Area::new(egui::Id::new("formatting-tools")).order(egui::Order::Middle)
            .anchor(egui::Align2::RIGHT_TOP, [-14.0, top]).default_width(37.0).fade_in(false)
            .show(ctx, |ui| {
                canvas::surface(ctx, egui::Margin::same(4)).show(ui, |ui| {
                    chrome::scrollbar().max_height(height - 8.0).show(ui, |ui| {
                        ui.set_width(25.0);
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        let mut tool = |ui: &mut egui::Ui, icon, label, command: Action| {
                            let active = match command {
                                Action::Style(bit) => self.style_active(bit),
                                Action::Block(block) => self.block_active(block),
                                Action::AddImage => self.image_at_selection().is_some(),
                                Action::AddTable => self.doc.block(self.selection.head).table(),
                                _ => false,
                            };
                            if chrome::tool(ui, icon, label, active).clicked() { action = Some(command); }
                        };
                        tool(ui, Icon::Heading(1), "Heading 1", Action::Block(Block::Heading(1)));
                        tool(ui, Icon::Heading(2), "Heading 2", Action::Block(Block::Heading(2)));
                        let heading = (3..=6).find(|&level| self.block_active(Block::Heading(level)));
                        more = Some(chrome::tool(ui, Icon::MoreHeadings(heading), "Headings 3–6", heading.is_some() || self.toolbar_headings));
                        chrome::divider(ui, 2.0);
                        tool(ui, Icon::Bold, "Bold (Ctrl+B)", Action::Style(BOLD));
                        tool(ui, Icon::Italic, "Italic (Ctrl+I)", Action::Style(ITALIC));
                        tool(ui, Icon::Strike, "Strikethrough", Action::Style(STRIKE));
                        chrome::divider(ui, 2.0);
                        tool(ui, Icon::Bullet, "Bulleted list", Action::Block(Block::Bullet));
                        tool(ui, Icon::Number, "Numbered list", Action::Block(Block::Number(1)));
                        tool(ui, Icon::Quote, "Quote", Action::Block(Block::Quote));
                        chrome::divider(ui, 2.0);
                        tool(ui, Icon::Image, "Insert image…", Action::AddImage);
                        tool(ui, Icon::Table, "Insert table…", Action::AddTable);
                    });
                });
            });
        if self.open_menu.is_some() || self.context_at.is_some() { self.toolbar_headings = false; }
        if let Some(button) = more {
            if button.clicked() { self.toolbar_headings = !self.toolbar_headings; }
            if self.toolbar_headings {
                let at = egui::pos2(toolbar.response.rect.left() - 104.0, button.rect.top());
                let popup = chrome::popup(ctx, "toolbar-heading-menu", at, 100.0, 88.0, |ui| {
                    for level in 3..=6 {
                        let block = Block::Heading(level);
                        if chrome::item(ui, &format!("Heading {level}"), "", self.block_active(block)).clicked() {
                            action = Some(Action::Block(block));
                        }
                    }
                });
                if ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape) ||
                    input.pointer.any_pressed() && input.pointer.interact_pos()
                        .is_some_and(|p| !button.rect.contains(p) && !popup.response.rect.contains(p)))
                { self.toolbar_headings = false; }
            }
        }
        if let Some(action) = action {
            self.toolbar_headings = false;
            self.safe_action(ctx, action);
        }
    }

    fn structure_panel(&mut self, ctx: &egui::Context) {
        if self.hide_structure || self.dialog.is_some() { return; }
        let mut start = 0;
        let mut headings = Vec::new();
        for line in self.doc.atoms.split_inclusive(|atom| atom.ch == '\n') {
            if let Some(Atom { block: Block::Heading(level @ 1..=6), .. }) = line.first() {
                let title: String = line.iter().filter(|atom| atom.ch != '\n').map(|atom| atom.ch).collect();
                if !title.trim().is_empty() { headings.push((start, *level, title)); }
            }
            start += line.len();
        }
        if headings.is_empty() { return; }
        let width = (ctx.content_rect().width() * 0.3).clamp(105.0, 205.0);
        let top = self.bar_bottom + 20.0;
        let height = (ctx.content_rect().bottom() - top - 12.0).clamp(chrome::ROW_HEIGHT, 320.0);
        let current = headings.iter().rfind(|(index, _, _)| *index <= self.selection.head).map(|(index, _, _)| *index);
        let mut jump = None;
        egui::Area::new(egui::Id::new("document-structure")).order(egui::Order::Middle)
            .anchor(egui::Align2::LEFT_TOP, [14.0, top]).default_width(width).fade_in(false)
            .show(ctx, |ui| {
                canvas::surface(ctx, egui::Margin::same(4)).show(ui, |ui| {
                    ui.set_width(width);
                    chrome::scrollbar().max_height(height).show(ui, |ui| {
                        ui.set_width(width);
                        ui.spacing_mut().item_spacing = egui::Vec2::ZERO;
                        for (index, level, title) in &headings {
                            ui.horizontal(|ui| {
                                ui.add_space(f32::from(*level - 1) * 7.0);
                                if chrome::item(ui, title, "", current == Some(*index)).on_hover_text(title.as_str()).clicked() {
                                    jump = Some(*index);
                                }
                            });
                        }
                    });
                });
            });
        if let Some(index) = jump {
            self.close_menus();
            self.set_selection(Selection::caret(index));
            ctx.request_repaint();
        }
    }

    fn document(&mut self, root: &mut egui::Ui) {
        let ctx = &root.ctx().clone();
        let picture_command = self.picture_ui.begin_frame(ctx, self.selection, self.dialog.is_none() &&
            self.open_menu.is_none() && self.context_at.is_none() && !self.toolbar_headings);
        let picture_context = matches!(picture_command, Some(picture_ui::Command::Context(_, _)));
        match picture_command {
            Some(picture_ui::Command::Select(index)) => self.select_picture(index),
            Some(picture_ui::Command::Context(index, point)) => {
                self.select_picture(index);
                self.close_menus();
                self.context_at = Some(point);
                ctx.request_repaint();
            }
            _ => {}
        }
        let before_selection = self.selection;
        let moved = self.select.take();
        let is_find = matches!(self.dialog, Some(Dialog::Find { .. }));
        if let Some(selection) = moved { canvas::set_selection(ctx, Self::id(), selection, !is_find); }
        if self.dialog.is_none() && !self.picture_ui.active() && self.open_menu.is_none() && self.context_at.is_none() &&
            !self.toolbar_headings && ctx.memory(|memory| memory.has_focus(Self::id()))
        {
            ctx.input_mut(|input| {
                for event in &mut input.events {
                    if let egui::Event::Key { key: Key::Enter, pressed: true, modifiers, .. } = event &&
                        !modifiers.ctrl && !modifiers.alt && !modifiers.command && !modifiers.mac_cmd
                    {
                        let separator = if modifiers.shift { LINE_SEPARATOR } else { PARAGRAPH_SEPARATOR };
                        *event = egui::Event::Text(separator.to_string());
                    }
                }
            });
        }
        self.images.prepare(ctx, &self.doc, self.path.as_deref(), &self.pending);
        let settings = self.layout;
        let mut picture_command = None;
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(canvas::GUTTER)).show(root, |ui| {
            let viewport_height = ui.available_height();
            let source = if self.dialog.is_some() || self.picture_ui.active() { egui::scroll_area::ScrollSource::NONE }
                else { egui::scroll_area::ScrollSource::default() };
            let visibility = if self.hide_scrollbar { egui::scroll_area::ScrollBarVisibility::AlwaysHidden }
                else { egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded };
            ui.spacing_mut().scroll = chrome::document_scrollbar_style();
            chrome::scrollbar().scroll_source(source).scroll_bar_visibility(visibility)
                .wheel_scroll_multiplier(egui::vec2(1.0, settings.scroll_speed)).auto_shrink([false, false]).show(ui, |ui| {
                let (offset, paper_width, padding) = settings.bounds(ui.available_width());
                ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 0.0;
                ui.add_space(offset);
                let outside_x = (padding - 120.0).max(0.0);
                let outside_y = (settings.vertical - 120.0).max(0.0);
                egui::Frame::NONE.fill(canvas::PAPER).inner_margin(egui::Margin::symmetric(outside_x as i8, outside_y as i8))
                    .show(ui, |ui| egui::Frame::NONE
                    .inner_margin(egui::Margin::symmetric((padding - outside_x).round() as i8, (settings.vertical - outside_y).round() as i8))
                    .show(ui, |ui| ui.with_layout(egui::Layout::top_down(egui::Align::Min), |ui| {
                    let width = (paper_width - 2.0 * padding).max(1.0);
                    ui.set_width(width);
                    let paper_bottom = ui.cursor().top() + (viewport_height - 2.0 * settings.vertical).max(0.0);
                    let enabled = self.dialog.is_none() && !self.picture_ui.active() && !picture_context;
                    let preview = self.picture_ui.preview();
                    let (output, prior, geometry) = {
                        let document = RefCell::new(&mut self.doc);
                        let mut buffer = canvas::Buffer::new(&document, self.typing_style);
                        let mut geometry = canvas::ImageGeometry::default();
                        let mut layouter = |ui: &egui::Ui, _: &dyn egui::TextBuffer, wrap| {
                            let (galley, objects) = canvas::layout_images(ui, &document.borrow(), &self.images, wrap, self.font, settings, preview);
                            geometry = objects;
                            galley
                        };
                        let mut widget = egui::TextEdit::multiline(&mut buffer).id(Self::id()).desired_width(width)
                            .desired_rows(1).font(canvas::editor_font(self.font)).frame(egui::Frame::NONE)
                            .margin(egui::Margin::ZERO).return_key(None).layouter(&mut layouter);
                        if !enabled { widget = widget.interactive(false); }
                        let origin = canvas::snap_point(ctx, ui.cursor().min);
                        let rect = egui::Rect::from_min_max(origin, ui.max_rect().max.max(origin));
                        let output = ui.scope_builder(egui::UiBuilder::new().max_rect(rect), |ui| widget.show(ui)).inner;
                        (output, buffer.before, geometry)
                    };
                    if enabled && let Some(cursor) = output.state.cursor.char_range() {
                        self.selection = canvas::selection(cursor);
                    }
                    if let Some(prior) = prior {
                        self.convert_prefix();
                        self.record(prior, before_selection);
                        let mut state = output.state.clone();
                        state.clear_undoer();
                        state.store(ctx, Self::id());
                    } else if before_selection != self.selection {
                        self.typing_style = None;
                    }
                    // The prefix input rule updates the buffer after the widget lays it out.
                    // Paint the new structure on the following frame.
                    if output.galley.job.text.chars().count() == self.doc.len() {
                        canvas::decorate(ui, &self.doc, &output, &geometry, width);
                        picture_command = self.picture_ui.show(ui, &self.doc, &self.images, &geometry, &output, width,
                            self.selection, self.dialog.is_none() && self.open_menu.is_none() && self.context_at.is_none());
                        if let Some(Dialog::Find { matches: true, .. }) = &self.dialog {
                            canvas::highlight_match(ui, &output, self.selection.range());
                        }
                    } else { ctx.request_repaint(); }
                    if moved.is_some() && !self.picture_ui.active() {
                        ui.scroll_to_rect(canvas::char_rect(&output, self.selection.head), None);
                    }
                    if enabled && picture_command.is_none() && let Some(pos) = ui.input(|input| input.pointer.hover_pos()) &&
                        output.response.rect.contains(pos)
                    {
                        let at = canvas::index_at(&output, pos).min(self.doc.len());
                        self.drop_index = Some(at);
                        if output.response.secondary_clicked() {
                            if !self.selection.range().contains(&at) {
                                self.set_selection(Selection::caret(at));
                            }
                            self.close_menus();
                            self.context_at = Some(pos);
                            ctx.request_repaint();
                        }
                        if output.response.clicked() && ui.input(|input| input.modifiers.command) &&
                            let Some(link) = self.doc.atoms.get(at).and_then(|atom| atom.link.as_ref()) &&
                            (link.target.starts_with("https://") || link.target.starts_with("http://") || link.target.starts_with("mailto:"))
                        { ctx.open_url(egui::OpenUrl::new_tab(&link.target)); }
                    }
                    let blank = (paper_bottom - ui.cursor().top()).max(0.0) + settings.bottom_space;
                    if blank > 0.0 && ui.allocate_response(egui::vec2(width, blank), egui::Sense::click()).clicked() &&
                        enabled && picture_command.is_none()
                    {
                        self.set_selection(Selection::caret(self.doc.len()));
                    }
                })));
                });
            });
        });
        if let Some(command) = picture_command {
            match command {
                picture_ui::Command::Select(index) => self.select_picture(index),
                picture_ui::Command::Context(index, point) => {
                    self.select_picture(index);
                    self.close_menus();
                    self.context_at = Some(point);
                    ctx.request_repaint();
                }
                picture_ui::Command::Move(index, target) => self.edit(|doc, _| {
                    let index = doc.move_picture(index, target);
                    Selection { anchor: index, head: index + 1 }
                }),
                picture_ui::Command::Resize(index, width) => self.edit(|doc, selection| {
                    if let Some(picture) = doc.atoms.get_mut(index).and_then(|atom| atom.picture.as_mut()) {
                        Arc::make_mut(picture).width = Some(width.max(1));
                    }
                    selection
                }),
            }
        }
    }

    fn dropped_files(&mut self, ctx: &egui::Context) {
        let files = ctx.input(|input| input.raw.dropped_files.clone());
        if files.is_empty() { return; }
        if let Some(index) = self.drop_index.take() { self.set_selection(Selection::caret(index)); }
        for path in files.iter().map(|file| file.path()) {
            if let Err(error) = self.import_image(path) { self.show(Dialog::Error(error)); }
        }
    }

    fn import_image(&mut self, path: &Path) -> Result<(), String> {
        let alt = path.file_stem().and_then(|s| s.to_str()).unwrap_or("Image").to_owned();
        let image = assets::load(path).map_err(|error| format!("Could not open {}: {error}", path.display()))?;
        self.insert_image(image, alt)
    }

    fn dialog(&mut self, ctx: &egui::Context) {
        let Some(mut dialog) = self.dialog.take() else { return; };
        let title = match dialog {
            Dialog::Find { .. } => "Find", Dialog::Link { .. } => "Link", Dialog::Table { .. } => "Insert Table",
            Dialog::Image { .. } => "Image Size", Dialog::Font(_) => "Document Font",
            Dialog::Layout => "Document Layout",
            Dialog::Close => "Save changes?", Dialog::About => "About lilypad",
            Dialog::Error(_) => "lilypad",
        };
        let enter = ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Enter));
        let mut escape = ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Escape));
        let previous_layout = self.layout;
        let find = matches!(dialog, Dialog::Find { .. });
        let mut open = true;
        let mut accepted = enter && !matches!(&dialog, Dialog::Font(state) if state.dropdown.is_some());
        let mut discard = false;
        let mut cancel = false;
        let mut font_anchors = None;
        let mut reset_fonts = false;
        let preview_italics = self.preview_italics;
        let default_family = self.catalog.as_ref().map(TypefaceCatalog::default_family);
        if escape && let Dialog::Font(state) = &mut dialog && state.dropdown.take().is_some() {
            escape = false;
        }
        let form_width = if matches!(dialog, Dialog::Font(_)) { 336.0 } else { chrome::FORM_WIDTH };
        chrome::dialog(ctx, title, form_width, |ui, stays_open| {
            open = stays_open;
            let body = |ui: &mut egui::Ui| {
                let mut field = |ui: &mut egui::Ui, text: &mut String, label: &str, first: bool| {
                    ui.label(label);
                    let response = chrome::text_input(ui, text, ui.available_width(), "");
                    if first && self.dialog_focus { response.request_focus(); self.dialog_focus = false; }
                };
                match &mut dialog {
                    Dialog::Find { query, matches } => {
                        field(ui, query, "Find in document", true);
                        if !*matches { ui.label("No matches"); }
                    }
                    Dialog::Link { label, target } => {
                        field(ui, label, "Text", false);
                        field(ui, target, "Address", true);
                    }
                    Dialog::Table { columns, rows } => {
                        field(ui, columns, "Columns", true);
                        field(ui, rows, "Rows (including the header)", false);
                        if [columns.as_str(), rows.as_str()].iter()
                            .any(|value| !matches!(value.trim().parse::<usize>(), Ok(1..)))
                        {
                            ui.colored_label(canvas::MUTED, "Enter positive whole numbers.");
                        }
                    }
                    Dialog::Image { width, .. } => field(ui, width, "Width in pixels (blank for original)", true),
                    Dialog::Font(font) => {
                        let (anchors, reset) = Self::font_fields(ui, font, preview_italics);
                        font_anchors = Some(anchors);
                        if reset {
                            font.family = default_family.clone().unwrap_or_default();
                            font.size = DEFAULT_FONT_SIZE.to_string();
                            font.headings = default_headings();
                            font.dropdown = None;
                            reset_fonts = true;
                        }
                    }
                    Dialog::Layout => Self::layout_fields(ui, &mut self.layout),
                    Dialog::Close => { ui.label("Save your changes before closing this document?"); }
                    Dialog::About => {
                        ui.label(egui::RichText::new("lilypad").font(canvas::logo_font()));
                        ui.label(format!("{MARKDOWN} editor  ·  {}", env!("CARGO_PKG_VERSION")));
                    }
                    Dialog::Error(error) => { ui.label(error.as_str()); }
                }
            };
            chrome::scrollbar().auto_shrink([false, true])
                .max_height((ctx.content_rect().height() - 115.0).max(70.0)).show(ui, body);
            ui.add_space(7.0);
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                if !matches!(dialog, Dialog::Error(_) | Dialog::About | Dialog::Layout) {
                    cancel = chrome::button(ui, if find { "Done" } else { "Cancel" }, false).clicked();
                }
                if matches!(dialog, Dialog::Close) { discard = chrome::button(ui, "Don't Save", false).clicked(); }
                let button = if find { "Find Next" } else if matches!(dialog, Dialog::Close) { "Save" } else { "OK" };
                accepted |= chrome::button(ui, button, true).clicked();
            });
        });
        if self.layout != previous_layout {
            self.layout = self.layout.clean();
            self.save_preferences();
            ctx.request_repaint();
        }
        if let (Dialog::Font(font), Some(anchors)) = (&mut dialog, font_anchors) {
            if reset_fonts { self.apply_typefaces(ctx, Some(&font.family)); }
            self.font_popup(ctx, font, anchors, enter);
        }
        // The window's close button and Escape both dismiss the transient dialog.
        if !open || escape || cancel {
            if matches!(dialog, Dialog::Font(_)) { self.apply_typefaces(ctx, None); }
            self.set_selection(self.selection);
            return;
        }
        if discard {
            if matches!(dialog, Dialog::Close) { self.finish_close(ctx); }
            else { self.set_selection(self.selection); }
            return;
        }
        if !accepted {
            self.dialog = Some(dialog);
            return;
        }
        match dialog {
            Dialog::Find { query, .. } => {
                self.last_query = query.clone();
                let matches = self.find();
                self.dialog = Some(Dialog::Find { query, matches });
                self.dialog_focus = true;
            }
            Dialog::Close => match self.save(false) {
                Ok(true) => self.finish_close(ctx),
                Ok(false) => self.show(Dialog::Close),
                Err(error) => self.show(Dialog::Error(error)),
            },
            Dialog::Link { label, target } => {
                if !label.trim().is_empty() {
                    self.edit(|doc, selection| {
                        let range = selection.range();
                        let len = doc.replace(range.clone(), &label, None);
                        let link = (!target.trim().is_empty()).then(|| Arc::new(Link { target, title: None }));
                        for atom in &mut doc.atoms[range.start..range.start + len] { atom.link = link.clone(); }
                        Selection { anchor: range.start, head: range.start + len }
                    });
                }
            }
            Dialog::Image { index, width } => {
                if let Ok(size) = width.parse::<u32>().or_else(|error| if width.is_empty() { Ok(0) } else { Err(error) }) &&
                    size <= 8192
                {
                    self.edit(|doc, selection| {
                        if let Some(picture) = doc.atoms.get_mut(index).and_then(|atom| atom.picture.as_mut()) {
                            Arc::make_mut(picture).width = (size > 0).then_some(size);
                        }
                        selection
                    });
                } else { self.show(Dialog::Image { index, width }); }
            }
            Dialog::Table { columns, rows } => {
                let size = (columns.trim().parse::<usize>(), rows.trim().parse::<usize>());
                match size {
                    (Ok(c @ 1..), Ok(r @ 1..)) => {
                        if self.table_insert(c, r).is_err() {
                            self.show(Dialog::Error("This table is too large to fit in memory.".into()));
                        }
                    }
                    _ => self.show(Dialog::Table { columns, rows }),
                }
            }
            Dialog::Font(font) => {
                let Some(size) = Self::font_size(&font.size) else {
                    self.dialog = Some(Dialog::Font(font));
                    return;
                };
                self.font_family = font.family;
                self.font.size = size;
                self.font.headings = font.headings;
                clean_headings(&mut self.font.headings);
                self.apply_typefaces(ctx, None);
                self.save_preferences();
                self.set_selection(self.selection);
            }
            Dialog::About | Dialog::Error(_) | Dialog::Layout => self.set_selection(self.selection),
        }
    }

    fn font_size(text: &str) -> Option<f32> {
        text.trim().trim_end_matches("px").trim().parse::<f32>().ok().filter(|v| (9.0..=96.0).contains(v))
    }

    fn font_fields(ui: &mut egui::Ui, font: &mut FontDialog, italics: [bool; 2]) -> ((egui::Rect, egui::Rect), bool) {
        let width = ui.available_width();
        ui.label("Font family");
        let name = if font.family.is_empty() { "Default" } else { &font.family };
        let family = chrome::combo_box(ui, name, width, font.dropdown == Some(FontDropdown::Family));
        let open_family = font.dropdown.is_none() && family.has_focus() &&
            ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::ArrowDown));
        if family.clicked() || open_family {
            font.dropdown = (font.dropdown != Some(FontDropdown::Family)).then_some(FontDropdown::Family);
            font.query.clear();
            font.search_focus = true;
            font.highlight = None;
        }
        ui.add_space(5.0);
        ui.label("Size");
        let size = ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            let entry = chrome::text_input(ui, &mut font.size, 64.0, "");
            let arrow = chrome::combo_arrow(ui);
            if arrow.clicked() {
                font.dropdown = (font.dropdown != Some(FontDropdown::Size)).then_some(FontDropdown::Size);
                font.highlight = None;
            }
            ui.add_space(7.0);
            ui.label("px");
            entry.rect.union(arrow.rect)
        }).inner;
        if Self::font_size(&font.size).is_none() {
            ui.colored_label(canvas::MUTED, "Enter a size from 9 to 96 px.");
        }
        ui.add_space(5.0);
        ui.label("Headings");
        let gap = 5.0;
        let level = 23.0;
        let option = 28.0;
        let caps = 40.0;
        // Grid rounds the cells individually. Leave room for the accumulated rounding at fractional DPI.
        let number = ((width - level - 3.0 * option - caps - 8.0 * gap) / 3.0).floor();
        egui::Grid::new("heading-style-fields").min_col_width(0.0).spacing([gap, 3.0]).show(ui, |ui| {
            for (label, width) in [("", level), ("Size", number), ("B", option), ("I", option),
                ("U", option), ("CAPS", caps), ("Before", number), ("After", number)]
            {
                ui.add_sized([width, 16.0], egui::Label::new(label).truncate());
            }
            ui.end_row();
            for (index, heading) in font.headings.iter_mut().enumerate() {
                ui.label(format!("H{}", index + 1));
                chrome::numeric_input_width(ui, &mut heading.size, 9.0..=96.0, 0, "", number)
                    .on_hover_text("Font size (px)");
                chrome::checkbox(ui, &mut heading.bold, "").on_hover_text("Bold");
                chrome::checkbox(ui, &mut heading.italic, "").on_hover_text("Italic");
                chrome::checkbox(ui, &mut heading.underline, "").on_hover_text("Underline");
                chrome::checkbox(ui, &mut heading.caps, "").on_hover_text("Uppercase (CAPS)");
                chrome::numeric_input_width(ui, &mut heading.before, 0.0..=100.0, 0, "", number)
                    .on_hover_text("Space before (px)");
                chrome::numeric_input_width(ui, &mut heading.after, 0.0..=100.0, 0, "", number)
                    .on_hover_text("Space after (px)");
                ui.end_row();
            }
        });
        ui.add_space(4.0);
        let reset = ui.horizontal(|ui| {
            ui.label("Preview");
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                chrome::button(ui, "Reset", false).on_hover_text("Reset typography to defaults").clicked()
            }).inner
        }).inner;
        let points = Self::font_size(&font.size).unwrap_or(DEFAULT_FONT_SIZE);
        let preview = canvas::DocumentFont { size: points, italic_faces: italics, headings: font.headings, preview: true };
        canvas::surface(ui.ctx(), egui::Margin::same(10)).fill(canvas::PAPER).show(ui, |ui| {
            ui.set_width((width - 22.0).max(1.0));
            chrome::scrollbar().auto_shrink([false, true]).max_height(177.0).show(ui, |ui| {
                let doc = markdown::parse("# Заголовок H1\n## Заголовок H2\n### Заголовок H3\nAa Bb Cc — 123\nСъешь ещё этих мягких французских булок.");
                let galley = canvas::layout(ui, &doc, ui.available_width(), preview, DocumentLayout::default());
                let (rect, _) = ui.allocate_exact_size(galley.size(), egui::Sense::hover());
                ui.painter().galley(canvas::snap_point(ui.ctx(), rect.min), galley, canvas::INK);
            });
        });
        ((family.rect, size), reset)
    }

    fn font_popup(&mut self, ctx: &egui::Context, font: &mut FontDialog,
                  (family, size): (egui::Rect, egui::Rect), enter: bool) {
        const SIZES: [u8; 17] = [9, 10, 11, 12, 14, 15, 16, 18, 20, 24, 28, 32, 36, 48, 64, 72, 96];
        let Some(dropdown) = font.dropdown else { return; };
        let is_family = dropdown == FontDropdown::Family;
        let field = if is_family { family } else { size };
        let screen = ctx.content_rect();
        let above = field.top() - screen.top();
        let below = screen.bottom() - field.bottom();
        let max_height = 230.0_f32.min(above.max(below) - 8.0).max(28.0);
        let y = if below < max_height + 8.0 && above > below {
            field.top() - max_height - 8.0
        } else { field.bottom() };
        let movement = ctx.input_mut(|input| {
            let up = input.count_and_consume_key(Modifiers::NONE, Key::ArrowUp) as isize;
            let down = input.count_and_consume_key(Modifiers::NONE, Key::ArrowDown) as isize;
            down - up
        });
        let mut candidate = None;
        let id = if is_family { "font-family-options" } else { "font-size-options" };
        let popup = chrome::options(ctx, id, egui::pos2(field.left(), y), field.width() - 8.0, |ui| {
            let mut list_height = max_height;
            let mut reveal = font.highlight.is_none() || movement != 0;
            if is_family {
                let search = chrome::dropdown_search(ui, &mut font.query);
                if font.search_focus {
                    search.request_focus();
                    font.search_focus = false;
                }
                if search.changed() {
                    font.highlight = None;
                    reveal = true;
                }
                ui.add_space(3.0);
                chrome::divider(ui, 0.0);
                list_height = (list_height - 38.0).max(chrome::ROW_HEIGHT);
            }
            let labels: Vec<_> = if is_family {
                let query = font.query.to_lowercase();
                self.catalog.iter().flat_map(|catalog| &catalog.names)
                    .filter(|name| name.to_lowercase().contains(&query)).cloned().collect()
            } else {
                SIZES.iter().map(|size| format!("{size} px")).collect()
            };
            if labels.is_empty() {
                font.highlight = None;
                ui.label("No matching fonts");
                return;
            }
            let selected = if is_family {
                labels.iter().position(|name| *name == font.family)
            } else {
                SIZES.iter().position(|&size| Some(size as f32) == Self::font_size(&font.size))
            };
            let index = font.highlight.or(selected).unwrap_or(0).saturating_add_signed(movement).min(labels.len() - 1);
            font.highlight = Some(index);
            if enter { candidate = Some(labels[index].clone()); }
            let mut scroll = chrome::scrollbar().max_height(list_height);
            if reveal {
                let offset = index as f32 * chrome::ROW_HEIGHT - (list_height - chrome::ROW_HEIGHT) / 2.0;
                scroll = scroll.vertical_scroll_offset(offset.max(0.0));
            }
            scroll.show_rows(ui, chrome::ROW_HEIGHT, labels.len(), |ui, range| {
                for row_index in range {
                    let label = &labels[row_index];
                    if chrome::item(ui, label, "", row_index == index).clicked() {
                        candidate = Some(label.clone());
                    }
                }
            });
        });
        if let Some(value) = candidate {
            font.dropdown = None;
            if is_family {
                font.family = value;
                self.apply_typefaces(ctx, Some(&font.family));
            } else {
                font.size = value.trim_end_matches(" px").to_owned();
            }
        } else if ctx.input(|input| input.pointer.any_pressed() && input.pointer.interact_pos()
            .is_some_and(|point| !field.contains(point) && !popup.response.rect.contains(point)))
        { font.dropdown = None; }
    }

    fn layout_fields(ui: &mut egui::Ui, layout: &mut DocumentLayout) {
        chrome::checkbox(ui, &mut layout.fill, "Use full window width");
        ui.add_enabled_ui(!layout.fill, |ui| {
            chrome::checkbox(ui, &mut layout.centered, "Center canvas");
        });
        egui::Grid::new("document-layout-fields").spacing([14.0, 7.0]).show(ui, |ui| {
            ui.label("Maximum width");
            ui.add_enabled_ui(!layout.fill, |ui| chrome::numeric_input(ui, &mut layout.width, 240.0..=2400.0, 0, " px"));
            ui.end_row();
            for (label, value, max) in [
                ("Horizontal padding", &mut layout.horizontal, 240.0),
                ("Vertical padding", &mut layout.vertical, 240.0),
                ("Paragraph spacing", &mut layout.paragraph, 100.0),
                ("Bottom Space Scroll", &mut layout.bottom_space, 2400.0),
            ] {
                ui.label(label);
                chrome::numeric_input(ui, value, 0.0..=max, 0, " px");
                ui.end_row();
            }
            ui.label("Line spacing");
            chrome::numeric_input(ui, &mut layout.line_spacing, 1.0..=3.0, 2, "×");
            ui.end_row();
            ui.label("Scrolling Speed");
            chrome::numeric_input(ui, &mut layout.scroll_speed, 0.25..=4.0, 2, "×");
            ui.end_row();
        });
    }
}

fn menu_item(ui: &mut egui::Ui, label: &str, shortcut: &str, action: Action, clicked: &mut Option<Action>) {
    if chrome::item(ui, label, shortcut, false).clicked() {
        *clicked = Some(action);
    }
}

impl eframe::App for Editor {
    fn ui(&mut self, root: &mut egui::Ui, frame: &mut eframe::Frame) {
        if let (Some(state), Some(window)) = (&mut self.window_state, frame.winit_window()) {
            state.capture(window);
        }
        let ctx = &root.ctx().clone();
        if ctx.input(|input| input.viewport().close_requested()) && !self.accepted_close && (self.dirty() || self.dialog.is_some()) {
            ctx.send_viewport_cmd(ViewportCommand::CancelClose);
            if self.dialog.is_none() { self.show(Dialog::Close); }
        }
        if self.title.is_empty() { self.set_selection(Selection::default()); }
        let paste_requests = self.window_chrome.take_paste_requests();
        if self.dialog.is_none() {
            for _ in 0..paste_requests {
                self.safe_action(ctx, Action::Paste);
                if self.dialog.is_some() { break; }
            }
        }
        if self.dialog.is_none() { self.shortcuts(ctx); }
        self.menu(root);
        if let Some(window) = frame.winit_window() {
            self.window_chrome.sync(window, ctx, !self.borderless);
            if self.borderless { self.window_chrome.update_caption(ctx, self.caption_maximize); }
        }
        self.document(root);
        self.structure_panel(ctx);
        self.toolbar(ctx);
        if self.dialog.is_none() { self.dropped_files(ctx); }
        self.dialog(ctx);
        self.window_chrome.enable_document_paste(self.dialog.is_none() && self.open_menu.is_none() &&
            self.context_at.is_none() && !self.picture_ui.active());
        if self.borderless { chrome::window_outline(ctx); }
        let title = format!("{} — lilypad", self.display_filename());
        if title != self.title {
            ctx.send_viewport_cmd(ViewportCommand::Title(title.clone()));
            self.title = title;
        }
    }

    fn on_exit(&mut self, _: Option<&eframe::glow::Context>) {
        if let Some(state) = &self.window_state { state.save(); }
    }
}

#[cfg(test)]
mod interface_tests {
    use super::*;
    use egui::{Color32, Context, RawInput, Rect, Shape, Vec2, ViewportId};

    #[test]
    fn clipboard_image_takes_priority_and_is_saved_next_to_the_markdown() {
        let ctx = Context::default();
        let root = std::env::temp_dir().join(format!("lilypad-clipboard-{}", std::process::id()));
        fs::create_dir_all(&root).unwrap();
        let pixels = image::RgbaImage::from_pixel(13, 9, image::Rgba([20, 45, 70, 180]));
        for already_saved in [false, true] {
            let path = root.join(if already_saved { "existing.md" } else { "new.md" });
            let mut editor = Editor { path: already_saved.then(|| path.clone()), ..Default::default() };
            let input = RawInput { events: vec![egui::Event::Paste("https://example.com/image.png".into())], ..Default::default() };
            ctx.run_ui(input, |ui| editor.paste_shortcut(ui.ctx(), || Some(pixels.clone().into())))
                .textures_delta.clear();
            let picture = editor.doc.atoms.iter().find_map(|atom| atom.picture.as_ref()).unwrap();
            let asset = picture.local_path(&root).unwrap();
            assert!(asset.starts_with(root.join("_assets")));
            assert_eq!(asset.exists(), already_saved);
            let markdown = markdown::write(&editor.doc);
            assert!(markdown.contains("![](<_assets/image-"));
            assert!(!markdown.contains("example.com"));

            if !already_saved { editor.path = Some(path.clone()); }
            assert!(editor.save(false).unwrap());
            assert_eq!(assets::load(&asset).unwrap().to_rgba8(), pixels);
            let mut reopened = Editor::default();
            reopened.open(path).unwrap();
            assert_eq!(reopened.doc, editor.doc);
        }
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn clipboard_markdown_preserves_structure_selection_and_history() {
        let ctx = Context::default();
        let mut editor = Editor::default();
        editor.doc = markdown::parse("До старого текста после.");
        editor.set_selection(Selection { anchor: 3, head: 17 });
        let prior = editor.doc.clone();
        let input = RawInput { events: vec![egui::Event::Paste("**жирный** и _курсив_".into())], ..Default::default() };
        ctx.memory_mut(|memory| memory.request_focus(Editor::id()));
        ctx.run_ui(input, |ui| editor.paste_shortcut(ui.ctx(), || None)).textures_delta.clear();
        assert_eq!(markdown::write(&editor.doc), "До **жирный** и _курсив_ после.");
        assert_eq!(editor.selection.head, 3 + "жирный и курсив".chars().count());
        editor.safe_action(&ctx, Action::Undo);
        assert_eq!(editor.doc, prior);
        editor.safe_action(&ctx, Action::Redo);
        assert!(editor.doc.atoms.iter().any(|atom| atom.style == BOLD));

        editor.doc = Document::default();
        editor.set_selection(Selection::default());
        editor.paste_text("# Сцена\r\n\r\n> Реплика\r\n\r\n| Кадр | Звук |\r\n| --- | --- |\r\n| [ссылка](https://example.com) | тишина |");
        assert_eq!(editor.doc.block(0), Block::Heading(1));
        assert!(editor.doc.atoms.iter().any(|atom| atom.block == Block::Quote));
        assert!(editor.doc.atoms.iter().any(|atom| atom.block == Block::TableRow));
        assert!(editor.doc.atoms.iter().any(|atom| atom.link.is_some()));
        assert_eq!(markdown::parse(&markdown::write(&editor.doc)), editor.doc);

        editor.doc = markdown::parse("НачалоКонец");
        editor.set_selection(Selection::caret(6));
        editor.paste_text("## Сцена");
        assert_eq!(markdown::write(&editor.doc), "Начало\n\n## Сцена\n\nКонец");
    }

    fn frame(ctx: &Context, scale: f32, draw: impl FnMut(&mut egui::Ui)) -> egui::FullOutput {
        let mut input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(780.0, 740.0))),
            ..Default::default() };
        input.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point = Some(scale);
        ctx.run_ui(input, draw)
    }

    fn frame_with_help(ctx: &Context, editor: &mut Editor, scale: f32) -> egui::FullOutput {
        let _ = frame(ctx, scale, |ui| editor.menu(ui));
        frame(ctx, scale, |ui| editor.menu(ui))
    }

    #[test]
    fn borderless_caption_keeps_menus_stable_and_uses_the_available_space() {
        let ctx = Context::default();
        canvas::setup(&ctx);
        let catalog = TypefaceCatalog::load();
        let filename = "example.md".to_owned();
        let mut editor = Editor { borderless: true, path: Some(filename.clone().into()), ..Default::default() };
        canvas::install_fonts(&ctx, &mut editor.font, &catalog, &catalog.default_family(), None);
        for scale in [1.0, 1.25, 1.5, 1.0] {
            let mut out = frame(&ctx, scale, |ui| editor.menu(ui));
            out.textures_delta.clear();
            let title = out.shapes.iter().find_map(|clipped| match &clipped.shape {
                Shape::Text(shape) if shape.galley.job.text == filename => Some(shape),
                _ => None,
            }).unwrap();
            assert!(!title.galley.elided);
            assert_eq!(title.galley.rows.len(), 1);
            assert!((title.pos.x + title.galley.size().x * 0.5 - 390.0).abs() <= 1.0);
            assert!(title.pos.x + title.galley.size().x <= editor.caption_maximize.unwrap().left());
            assert!((editor.bar_bottom - chrome::CAPTION_HEIGHT).abs() <= 1.0);
        }

        let mut positions = None;
        for width in [501.0, 499.0, 470.0, 365.0] {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 740.0))),
                ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| editor.menu(ui));
            out.textures_delta.clear();
            let menu_positions: Vec<_> = out.shapes.iter().filter_map(|clipped| match &clipped.shape {
                Shape::Text(shape) if matches!(shape.galley.job.text.as_str(), "File" | "Edit" | "Format" | "View" | "Help") => Some(shape.pos.x),
                _ => None,
            }).collect();
            assert_eq!(menu_positions.len(), 5);
            if let Some(previous) = &positions { assert_eq!(previous, &menu_positions); }
            else { positions = Some(menu_positions); }
            let title = out.shapes.iter().find_map(|clipped| match &clipped.shape {
                Shape::Text(shape) if shape.galley.job.text == filename => Some(shape),
                _ => None,
            });
            if width > 365.0 {
                let title = title.unwrap();
                assert!(!title.galley.elided);
                assert!(title.pos.x >= *positions.as_ref().unwrap().last().unwrap());
            } else { assert!(title.is_none()); }
        }

        let point = egui::pos2(590.0, 15.0);
        let mut now = 0.0;
        let mut commands = Vec::new();
        for pressed in [true, false, true, false] {
            now += 0.05;
            let event = egui::Event::PointerButton { pos: point, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
            let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(780.0, 740.0))),
                events: vec![egui::Event::PointerMoved(point), event], time: Some(now), ..Default::default() };
            let mut out = ctx.run_ui(input, |ui| editor.menu(ui));
            commands.extend(std::mem::take(&mut out.viewport_output.get_mut(&ViewportId::ROOT).unwrap().commands));
            out.textures_delta.clear();
        }
        assert!(commands.iter().any(|cmd| matches!(cmd, ViewportCommand::Maximized(true))));
    }

    #[test]
    fn menu_borders_align_and_document_is_rasterized_at_native_dpi() {
        for scale in [1.0, 1.25, 1.5] {
            let ctx = Context::default();
            canvas::setup(&ctx);
            let mut editor = Editor { open_menu: Some(Menu::Help), ..Default::default() };
            let catalog = TypefaceCatalog::load();
            canvas::install_fonts(&ctx, &mut editor.font, &catalog, &catalog.default_family(), None);
            let output = frame_with_help(&ctx, &mut editor, scale);
            let rect = |fill: Color32| output.shapes.iter().find_map(|clipped| match &clipped.shape {
                Shape::Rect(shape) if shape.fill == fill => Some(shape.rect),
                _ => None,
            }).unwrap();
            let root = rect(canvas::ACTIVE);
            let menu = rect(canvas::SURFACE);
            let pixel = |point: f32| (point * scale).round();
            assert_eq!(pixel(root.left()), pixel(menu.left()), "Help x at {scale}");
            assert_eq!(pixel(root.bottom()), pixel(menu.top()), "Help y at {scale}");

            editor.close_menus();
            editor.doc = markdown::parse("Текст с _курсивом_ и **жирным**.");
            let document = editor.doc.text();
            let mut width_with_toolbar = None;
            for hidden in [false, true] {
                editor.hide_tools = hidden;
                let mut draw = |ui: &mut egui::Ui| {
                    editor.menu(ui);
                    editor.document(ui);
                    editor.toolbar(ui.ctx());
                };
                let _ = frame(&ctx, scale, &mut draw);
                let output = frame(&ctx, scale, draw);
                let text = output.shapes.iter().find_map(|clipped| match &clipped.shape {
                    Shape::Text(shape) if shape.galley.job.text == document => Some(shape),
                    _ => None,
                }).unwrap();
                assert_eq!(text.galley.pixels_per_point, scale);
                let toolbar_drawn = output.shapes.iter().any(|clipped| matches!(&clipped.shape,
                    Shape::Text(shape) if shape.galley.job.text == "H1"));
                assert_eq!(toolbar_drawn, !hidden);
                if let Some(width) = width_with_toolbar {
                    assert_eq!(text.galley.job.wrap.max_width, width);
                } else {
                    width_with_toolbar = Some(text.galley.job.wrap.max_width);
                }
                assert!(text.galley.job.sections.iter().all(|section| section.format.font_id.size == DEFAULT_FONT_SIZE));
                assert!(text.galley.rows.iter().all(|row| {
                    let y = row.pos.y * scale;
                    (y - y.round()).abs() < 0.0001
                }));
                let meshes = ctx.tessellate(output.shapes, scale);
                assert!(!meshes.is_empty());
            }
        }
    }

    #[test]
    fn canvas_centers_and_shrinks_without_editing_the_document() {
        let ctx = Context::default();
        canvas::setup(&ctx);
        let catalog = TypefaceCatalog::load();
        let mut editor = Editor::default();
        canvas::install_fonts(&ctx, &mut editor.font, &catalog, &catalog.default_family(), None);
        let source = "# Заголовок\n\nТекст\n\nИ ещё текст";
        editor.doc = markdown::parse(source);
        let text = editor.doc.text().replacen("Заголовок", "ЗАГОЛОВОК", 1);
        let before = editor.doc.clone();
        for (window, expected_x, expected_width) in [(1100.0, 198.0, 704.0), (420.0, 48.0, 324.0)] {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(window, 740.0))),
                ..Default::default() };
            let out = ctx.run_ui(input, |ui| {
                editor.menu(ui);
                editor.document(ui);
            });
            let shape = out.shapes.iter().find_map(|clipped| match &clipped.shape {
                Shape::Text(shape) if shape.galley.job.text == text => Some(shape),
                _ => None,
            }).unwrap();
            assert!((shape.pos.x - expected_x).abs() < 1.0, "x={}", shape.pos.x);
            assert!((shape.galley.job.wrap.max_width - expected_width).abs() < 1.0);
        }
        assert_eq!(editor.doc, before);
        assert!(!ctx.global_style().interaction.selectable_labels);
    }

    #[test]
    fn current_date_replaces_selection_and_can_be_undone() {
        let ctx = Context::default();
        let mut editor = Editor::default();
        editor.doc = markdown::parse("Before xxx after");
        editor.set_selection(Selection { anchor: 7, head: 10 });
        editor.action(&ctx, Action::InsertCurrentDate).unwrap();
        let text = editor.doc.text();
        let date = text.strip_prefix("Before ").unwrap().strip_suffix(" after").unwrap();
        assert_eq!(date.len(), 14);
        for (byte, format) in date.bytes().zip(b"00.00.00 00:00") {
            assert!(if *format == b'0' { byte.is_ascii_digit() } else { byte == *format });
        }
        assert_eq!(editor.selection.head, 21);
        editor.action(&ctx, Action::Undo).unwrap();
        assert_eq!(editor.doc.text(), "Before xxx after");
    }

    #[test]
    fn format_menu_fits_or_scrolls_to_the_last_command() {
        let ctx = Context::default();
        canvas::setup(&ctx);
        let mut editor = Editor { open_menu: Some(Menu::Format), ..Default::default() };
        let mut draw = |height, events| {
            let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(480.0, height))),
                events, ..Default::default() };
            ctx.run_ui(input, |ui| editor.menu(ui))
        };
        let _ = draw(600.0, Vec::new());
        let full = draw(600.0, Vec::new());
        let surface = |out: &egui::FullOutput| out.shapes.iter().find_map(|clipped| match &clipped.shape {
            Shape::Rect(shape) if shape.fill == canvas::SURFACE => Some(shape.rect),
            _ => None,
        }).unwrap();
        assert_eq!(surface(&full).height(), 357.0);
        let compact = draw(270.0, Vec::new());
        assert!(surface(&compact).bottom() <= 270.0);
        let hovered = vec![egui::Event::PointerMoved(egui::pos2(150.0, 170.0)),
            egui::Event::MouseWheel { unit: egui::MouseWheelUnit::Point, delta: egui::vec2(0.0, -600.0),
                modifiers: Modifiers::NONE, phase: egui::TouchPhase::Move }];
        let _ = draw(270.0, hovered);
        let after = draw(270.0, Vec::new());
        assert!(after.shapes.iter().any(|clipped| matches!(&clipped.shape,
            Shape::Text(text) if text.galley.job.text == "Insert Current Date" && text.pos.y < clipped.clip_rect.bottom())));
    }

    #[test]
    fn font_search_selects_an_installed_face_for_preview() {
        let ctx = Context::default();
        canvas::setup(&ctx);
        let catalog = TypefaceCatalog::load();
        let Some(candidate) = catalog.names.last().cloned() else { return; };
        let mut editor = Editor { font_family: catalog.default_family(), catalog: Some(catalog), ..Default::default() };
        editor.apply_typefaces(&ctx, None);
        let mut form = FontDialog { family: editor.font_family.clone(), size: "18".into(),
            query: candidate.clone(), dropdown: Some(FontDropdown::Family), search_focus: false, highlight: None, headings: default_headings() };
        let field = Rect::from_min_size(egui::pos2(55.0, 60.0), egui::vec2(254.0, 29.0));
        let _ = frame(&ctx, 1.0, |ui| editor.font_popup(ui.ctx(), &mut form, (field, field), true));
        assert_eq!(form.family, candidate);
        assert!(form.dropdown.is_none());
        assert!(editor.catalog.as_ref().unwrap().face(&form.family, false, false).is_some());
        assert_eq!(Editor::font_size(&form.size), Some(18.0));
        assert_eq!(Editor::font_size("0"), None);
    }

    #[test]
    fn modal_font_options_are_above_the_backdrop_with_a_fixed_search_header() {
        let ctx = Context::default();
        canvas::setup(&ctx);
        let catalog = TypefaceCatalog::load();
        let Some(family) = catalog.names.last().cloned() else { return; };
        let mut editor = Editor { font_family: family.clone(), catalog: Some(catalog), ..Default::default() };
        editor.apply_typefaces(&ctx, None);
        editor.show(Dialog::Font(FontDialog {
            family: family.clone(), size: "15".into(), query: String::new(),
            dropdown: Some(FontDropdown::Family), search_focus: true, highlight: None, headings: default_headings(),
        }));
        let mut out = None;
        for _ in 0..3 {
            out = Some(frame(&ctx, 1.0, |ui| editor.dialog(ui.ctx())));
        }
        let shapes = out.unwrap().shapes;
        let dim = shapes.iter().position(|clipped| matches!(&clipped.shape,
            Shape::Rect(shape) if shape.fill == chrome::BACKDROP)).unwrap();
        let search = shapes.iter().position(|clipped| matches!(&clipped.shape,
            Shape::Text(shape) if shape.galley.job.text == "Search fonts")).unwrap();
        let row = shapes.iter().enumerate().find(|(index, clipped)| *index > search &&
            matches!(&clipped.shape, Shape::Text(shape) if shape.galley.job.text == family)
        ).expect("the selected face must already be in the scroll viewport");
        assert!(search > dim);
        assert!(row.1.clip_rect.top() >= shapes[search].clip_rect.bottom() - 0.1);
        assert!(!ctx.memory(|memory| memory.is_above_modal_layer(egui::LayerId::background())));
        let key = |key| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Modifiers::NONE };
        let input = |event| RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(780.0, 740.0))),
            events: vec![event], ..Default::default() };
        let _ = ctx.run_ui(input(key(Key::ArrowUp)), |ui| editor.dialog(ui.ctx()));
        let _ = ctx.run_ui(input(key(Key::Enter)), |ui| editor.dialog(ui.ctx()));
        assert!(matches!(&editor.dialog, Some(Dialog::Font(form)) if form.dropdown.is_none() && form.family != family));
        let _ = ctx.run_ui(input(key(Key::Escape)), |ui| editor.dialog(ui.ctx()));
        assert!(editor.dialog.is_none());
    }

    #[test]
    fn font_dialog_uses_one_width_at_the_minimum_window_size() {
        for scale in [1.0, 1.25, 1.5] {
            let ctx = Context::default();
            canvas::setup(&ctx);
            let catalog = TypefaceCatalog::load();
            let family = catalog.default_family();
            let mut editor = Editor { font_family: family.clone(), catalog: Some(catalog), ..Default::default() };
            editor.apply_typefaces(&ctx, None);
            editor.show(Dialog::Font(FontDialog {
                family, size: "16".into(), query: String::new(), dropdown: None,
                search_focus: false, highlight: None, headings: default_headings(),
            }));
            let render = |editor: &mut Editor, width| {
                let mut input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(width, 620.0))),
                    ..Default::default() };
                input.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point = Some(scale);
                let mut output = ctx.run_ui(input, |ui| editor.dialog(ui.ctx()));
                output.textures_delta.clear();
                output.shapes
            };
            for width in [460.0, 365.0] {
                render(&mut editor, width);
                let shapes = render(&mut editor, width);
                let rects = |fill| shapes.iter().filter_map(move |clipped| match &clipped.shape {
                    Shape::Rect(shape) if shape.fill == fill => Some(shape.rect),
                    _ => None,
                });
                let modal = rects(canvas::SURFACE).max_by(|a, b| a.width().total_cmp(&b.width())).unwrap();
                let header = rects(canvas::CHROME).next().unwrap();
                let mut panels = rects(canvas::PAPER).filter(|rect| rect.width() > 200.0);
                let family = panels.next().unwrap();
                let preview = panels.next().unwrap();
                assert!(modal.right() <= width && modal.left() >= 0.0, "{scale}: {modal:?}");
                assert!((header.left() - modal.left() - 2.0).abs() <= 1.0, "{scale}: {header:?} {modal:?}");
                assert!((modal.right() - header.right() - 2.0).abs() <= 1.0, "{scale}: {header:?} {modal:?}");
                assert!((family.right() - preview.right()).abs() <= 1.0, "{scale}: {family:?} {preview:?}");
                assert!((modal.right() - family.right() - 13.0).abs() <= 2.0, "{scale}: {family:?} {modal:?}");
            }
        }
    }

    #[test]
    fn regular_segoe_glyphs_map_atlas_texels_to_physical_pixels() {
        let catalog = TypefaceCatalog::load();
        let family = catalog.default_family();
        let text = "Segoe UI — Съешь ещё этих мягких французских булок. Aa Bb Cc 123";
        for dpi in [96, 120, 144] {
            let scale = dpi as f32 / 96.0;
            let ctx = Context::default();
            canvas::setup(&ctx);
            let font_options = ctx.global_style().visuals.text_options;
            assert!(font_options.font_hinting);
            assert!(!font_options.subpixel_binning);
            assert_eq!(font_options.color_transfer_function, egui::epaint::FontColorTransferFunction::Off);
            let mut font = canvas::DocumentFont::default();
            canvas::install_fonts(&ctx, &mut font, &catalog, &family, None);
            let doc = markdown::parse(text);
            let out = frame(&ctx, scale, |ui| {
                let galley = canvas::layout(ui, &doc, 760.0, font, DocumentLayout::default());
                assert_eq!(galley.job.sections[0].format.font_id.size, DEFAULT_FONT_SIZE);
                assert_eq!(galley.pixels_per_point, scale);
                ui.painter().galley(egui::pos2(12.0 / scale, 12.0 / scale), galley, canvas::INK);
            });
            let delta = out.textures_delta.set.get(&egui::TextureId::default()).unwrap()
                .iter().find(|delta| delta.pos.is_none()).unwrap();
            let egui::ImageData::Color(atlas) = &delta.image;
            let output = ctx.tessellate(out.shapes, scale);
            let mut quads = 0;
            let mut raster = image::RgbImage::from_pixel((620.0 * scale) as u32, (55.0 * scale) as u32,
                image::Rgb([250, 252, 249]));
            for primitive in output {
                let egui::epaint::Primitive::Mesh(mesh) = primitive.primitive else { continue; };
                for quad in mesh.vertices.chunks_exact(4) {
                    let start = quad[0];
                    let end = quad[3];
                    let span = |a: f32, b: f32, extent: usize| (b - a) * extent as f32;
                    let w = span(start.uv.x, end.uv.x, atlas.width());
                    let h = span(start.uv.y, end.uv.y, atlas.height());
                    if w <= 0.0 || h <= 0.0 { continue; }
                    let x = start.pos.x * scale;
                    let y = start.pos.y * scale;
                    assert!((x - x.round()).abs() < 0.005 && (y - y.round()).abs() < 0.005);
                    assert!(((end.pos.x - start.pos.x) * scale - w).abs() < 0.005);
                    assert!(((end.pos.y - start.pos.y) * scale - h).abs() < 0.005);
                    quads += 1;
                    let u = (start.uv.x * atlas.width() as f32).round() as usize;
                    let v = (start.uv.y * atlas.height() as f32).round() as usize;
                    for j in 0..h.round() as usize {
                        for i in 0..w.round() as usize {
                            let alpha = atlas[(u + i, v + j)].a() as u16;
                            let px = x.round() as i32 + i as i32;
                            let py = y.round() as i32 + j as i32;
                            if px < 0 || py < 0 { continue; }
                            if let Some(pixel) = raster.get_pixel_mut_checked(px as u32, py as u32) {
                                for (dst, ink) in pixel.0.iter_mut().zip([41u8, 53, 43]) {
                                    *dst = ((u16::from(ink) * alpha + u16::from(*dst) * (255 - alpha)) / 255) as u8;
                                }
                            }
                        }
                    }
                }
            }
            assert!(quads > 40);
            if let Some(path) = std::env::var_os("LILYPAD_DIAGNOSTIC_DIR") {
                raster.save(PathBuf::from(path).join(format!("segoe-lilypad-{dpi}.png"))).unwrap();
            }
        }
    }

    #[test]
    fn enter_before_a_heading_or_image_table_preserves_the_original_block() {
        let ctx = Context::default();
        canvas::setup(&ctx);
        let catalog = TypefaceCatalog::load();
        let mut editor = Editor { font_family: catalog.default_family(), catalog: Some(catalog), ..Default::default() };
        editor.apply_typefaces(&ctx, None);
        let mut now = 0.0;
        let mut draw = |editor: &mut Editor, key: Option<Key>| {
            now += 0.2;
            let events = key.into_iter().map(|key| egui::Event::Key { key, physical_key: None,
                pressed: true, repeat: false, modifiers: Modifiers::NONE }).collect();
            let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(700.0, 620.0))),
                events, time: Some(now), ..Default::default() };
            ctx.run_ui(input, |ui| editor.document(ui)).textures_delta.clear();
        };
        for (markdown, block) in [
            ("# **Сцена**", Block::Heading(1)),
            ("## _Кадр_", Block::Heading(2)),
            ("| ![A](a.png) | ![B](b.png) |\n| --- | --- |\n| ![C](c.png) | |", Block::TableHead),
        ] {
            editor.doc = markdown::parse(&format!("Перед блоком\n\n{markdown}"));
            let original = editor.doc.clone();
            let start = original.atoms.iter().position(|atom| atom.block == block).unwrap();
            editor.set_selection(Selection::caret(start));
            draw(&mut editor, None::<Key>);
            draw(&mut editor, Some(Key::Enter));
            assert_eq!(editor.selection.head, start + 1);
            assert_eq!(editor.doc.atoms[start], Atom::newline(Block::Paragraph, Default::default()));
            assert_eq!(editor.doc.atoms[start + 1..], original.atoms[start..]);
            assert_eq!(markdown::parse(&markdown::write(&editor.doc)), editor.doc);
            draw(&mut editor, Some(Key::Backspace));
            assert_eq!(editor.doc, original);
        }
    }

    #[test]
    fn document_widget_inserts_one_break_and_keeps_caret_on_the_insert_position() {
        let ctx = Context::default();
        canvas::setup(&ctx);
        let catalog = TypefaceCatalog::load();
        let mut editor = Editor { font_family: catalog.default_family(), catalog: Some(catalog), ..Default::default() };
        editor.apply_typefaces(&ctx, None);
        editor.doc = markdown::parse("**Син** _Джей_ 🌿");
        let length = editor.doc.len();
        editor.set_selection(Selection::caret(length));
        let _ = frame(&ctx, 1.25, |ui| editor.document(ui));
        let key = |key, modifiers| egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers };
        fn draw(editor: &mut Editor, ctx: &Context, events: Vec<egui::Event>, time: f64) -> egui::FullOutput {
            let mut input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(515.0, 620.0))),
                events, time: Some(time), ..Default::default() };
            input.viewports.get_mut(&ViewportId::ROOT).unwrap().native_pixels_per_point = Some(1.25);
            ctx.run_ui(input, |ui| editor.document(ui))
        }
        let enter = draw(&mut editor, &ctx, vec![key(Key::Enter, Modifiers::NONE), egui::Event::Text("\n".into())], 1.0);
        assert_eq!(editor.doc.len(), length + 1);
        assert_eq!(editor.selection.head, length + 1);
        assert_eq!(editor.doc.atoms[length].line_break, document::LineBreak::Paragraph);
        let soft = draw(&mut editor, &ctx, vec![key(Key::Enter, Modifiers::SHIFT)], 2.0);
        assert_eq!(editor.doc.len(), length + 2);
        assert_eq!(editor.selection.head, length + 2);
        assert_eq!(editor.doc.atoms[length + 1].line_break, document::LineBreak::Hard);
        let text_shape = |out: &egui::FullOutput| out.shapes.iter().find_map(|clipped| match &clipped.shape {
            Shape::Text(shape) => Some((shape.pos, shape.galley.clone())),
            _ => None,
        }).unwrap();
        let (_, enter_galley) = text_shape(&enter);
        assert_eq!(enter_galley.rows.len(), 2);
        let (_, soft_galley) = text_shape(&soft);
        assert_eq!(soft_galley.rows.len(), 3);
        let paragraph_gap = soft_galley.rows[1].rect().top() - soft_galley.rows[0].rect().bottom();
        let line_gap = soft_galley.rows[2].rect().top() - soft_galley.rows[1].rect().bottom();
        assert!(paragraph_gap.abs() < 0.9 && line_gap.abs() < 0.9);
        editor.layout.paragraph = 12.0;
        let (_, with_spacing) = text_shape(&draw(&mut editor, &ctx, vec![], 2.5));
        let gap = with_spacing.rows[1].rect().top() - with_spacing.rows[0].rect().bottom();
        assert!((gap - 12.0).abs() < 0.9);
        editor.layout.paragraph = 0.0;
        let _ = draw(&mut editor, &ctx, vec![key(Key::ArrowUp, Modifiers::NONE)], 3.0);
        assert_eq!(editor.selection.head, length + 1);
        let _ = draw(&mut editor, &ctx, vec![key(Key::ArrowDown, Modifiers::NONE)], 4.0);
        assert_eq!(editor.selection.head, length + 2);
        let _ = draw(&mut editor, &ctx, vec![key(Key::Backspace, Modifiers::NONE)], 5.0);
        let _ = draw(&mut editor, &ctx, vec![key(Key::Backspace, Modifiers::NONE)], 6.0);
        assert_eq!(editor.doc.len(), length);
        assert_eq!(editor.selection.head, length);
        editor.font.size = 23.0;
        editor.layout.line_spacing = 1.65;
        let output = draw(&mut editor, &ctx, vec![], 7.0);
        let (origin, galley) = text_shape(&output);
        let point = origin + galley.pos_from_cursor(egui::text::CCursor::new(egui::text::CharIndex(5))).center().to_vec2();
        let mouse = |pressed| egui::Event::PointerButton {
            pos: point, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
        };
        let _ = draw(&mut editor, &ctx, vec![egui::Event::PointerMoved(point), mouse(true)], 8.0);
        let _ = draw(&mut editor, &ctx, vec![mouse(false), egui::Event::Text("Я".into())], 8.1);
        assert_eq!(editor.doc.atoms[5].ch, 'Я');
        assert_ne!(editor.doc.atoms[5].style & ITALIC, 0);
    }

    #[test]
    fn image_rows_fit_the_canvas_and_gallery_cells_follow_its_width() {
        let ctx = Context::default();
        canvas::setup(&ctx);
        let catalog = TypefaceCatalog::load();
        let mut font = canvas::DocumentFont::default();
        canvas::install_fonts(&ctx, &mut font, &catalog, &catalog.default_family(), None);
        let doc = markdown::parse(concat!(
            "До ![Встроенное](inline.png) после\n\n",
            "| ![Широкое](wide.png) | ![Высокое](tall.png) |\n| --- | --- |\n| | |\n\n",
            "| Столбец | Второй |\n| --- | --- |\n| ![В таблице](inline.png) | Текст |\n",
        ));
        let mut pending = HashMap::new();
        for (name, dimensions) in [("wide.png", (600, 300)), ("tall.png", (300, 600)), ("inline.png", (640, 320))] {
            let mut buffer = std::io::Cursor::new(Vec::new());
            image::DynamicImage::new_rgba8(dimensions.0, dimensions.1)
                .write_to(&mut buffer, image::ImageFormat::Png).unwrap();
            pending.insert(name.to_string(), buffer.into_inner());
        }
        let mut images = canvas::Images::default();
        for width in [340.0, 172.0] {
            let _ = frame(&ctx, 1.0, |ui| {
                images.prepare(&ctx, &doc, None, &pending);
                let (galley, geometry) = canvas::layout_images(ui, &doc, &images, width, font, DocumentLayout::default(), None);
                assert_eq!(galley.rows.iter().map(|row| row.char_count_including_newline().0).sum::<usize>(), doc.len());
                assert_eq!(galley.text(), doc.text());
                assert_eq!(geometry.gallery_rows.len(), 2);
                assert_eq!(geometry.cells.iter().filter(|cell| geometry.gallery_rows.contains(&cell.line)).count(), 4);
                assert!(geometry.cells.iter().any(|cell| !geometry.gallery_rows.contains(&cell.line)));
                let picture = |path: &str| geometry.pictures.iter().find(|object| {
                    doc.atoms[object.index].picture.as_ref().unwrap().path == path
                }).unwrap();
                let wide = picture("wide.png");
                let tall = picture("tall.png");
                assert_eq!(wide.row, tall.row);
                assert!((wide.size.x - (width - 8.0) / 2.0).abs() < 0.1);
                assert!((wide.size.x - tall.size.x).abs() < 0.1);
                assert!((tall.offset.x - wide.size.x - 8.0).abs() < 0.1);
                assert!((wide.size.x / wide.size.y - 2.0).abs() < 0.01);
                assert!((tall.size.x / tall.size.y - 0.5).abs() < 0.01);
                for object in &geometry.pictures {
                    assert!(object.offset.x + object.size.x <= width + 0.01);
                    assert!(object.offset.y + object.size.y <= galley.rows[object.row].size.y);
                    assert!(galley.rows[object.row].visuals.mesh.vertices.is_empty());
                }
                assert!(picture("inline.png").row > 0);
                assert!(galley.rows[0].glyphs.iter().map(|glyph| glyph.chr).collect::<String>().contains("До"));
            });
        }
    }

    #[test]
    fn tables_keep_positive_dimensions_and_the_separator_is_not_a_data_row() {
        for (columns, rows) in [(1, 1), (2, 1), (1, 2), (13, 51)] {
            let mut doc = Document::default();
            let first = doc.insert_table(0, columns, rows).unwrap_or_else(|_| panic!("table did not fit"));
            assert_eq!(doc.cells(first).count(), columns);
            let text = markdown::write(&doc);
            assert_eq!(text.lines().count(), rows + 1);
            assert_eq!(text.lines().nth(1).unwrap().matches("---").count(), columns);
            let reopened = markdown::parse(&text);
            assert_eq!(reopened, doc);
            assert_eq!(reopened.atoms.iter().filter(|atom| atom.ch == '\n' && atom.block.table()).count(), rows);
        }
        assert!(Document::default().insert_table(0, 0, 1).is_err());
        assert!(Document::default().insert_table(0, usize::MAX, 2).is_err());
        let mut doc = markdown::parse("|  |\n| --- |");
        assert_eq!(doc.cells(0).count(), 1);
        assert_eq!(markdown::write(&doc).trim_end(), "|  |\n| --- |");

        doc = markdown::parse("|  |\n| --- |\n\n![A](a.png)");
        let index = doc.len() - 1;
        let moved = doc.move_picture(index, document::PictureDestination::Boundary(0));
        assert!(doc.atoms[moved].picture.is_some());
        assert_eq!(doc.cells(doc.start(moved + 2)).count(), 1);
    }

    #[test]
    fn resize_move_between_cells_undo_redo_and_reopen_keep_the_assets_intact() {
        use document::PictureDestination;
        let temp = std::env::temp_dir().join(format!("lilypad-pictures-{}", std::process::id()));
        fs::create_dir_all(temp.join("_assets")).unwrap();
        let path = temp.join("pictures.md");
        let original = concat!("Начало\n\n| ![A](_assets/a.png) | ![B](_assets/b.png) |\n",
            "| --- | --- |\n| | |\n\nКонец");
        let a = temp.join("_assets/a.png");
        let b = temp.join("_assets/b.png");
        image::DynamicImage::new_rgb8(640, 320).save(&a).unwrap();
        image::DynamicImage::new_rgb8(480, 640).save(&b).unwrap();
        let bytes = fs::read(&a).unwrap();
        let mut doc = markdown::parse(original);
        let pick = |doc: &Document, name: &str| doc.atoms.iter().position(|atom| {
            atom.picture.as_ref().is_some_and(|picture| picture.alt == name)
        }).unwrap();
        let index = pick(&doc, "A");
        let mut history = History::default();
        history.record(doc.clone(), Selection::caret(index));
        let row = doc.start(index);
        let to = doc.move_picture(index, PictureDestination::Cell { row, column: 1 });
        assert_eq!(to, pick(&doc, "A"));
        assert_eq!(index, pick(&doc, "B"));
        let resized_before = doc.clone();
        history.record(resized_before.clone(), Selection::caret(to));
        Arc::make_mut(doc.atoms[to].picture.as_mut().unwrap()).width = Some(120);
        let resized = doc.clone();
        history.step(&mut doc, Selection::caret(to), false).unwrap();
        assert_eq!(doc, resized_before);
        history.step(&mut doc, Selection::caret(to), false).unwrap();
        assert_eq!(doc, markdown::parse(original));
        history.step(&mut doc, Selection::caret(index), true).unwrap();
        history.step(&mut doc, Selection::caret(to), true).unwrap();
        assert_eq!(doc, resized);
        let empty_row = doc.end(to) + 1;
        let to = doc.move_picture(to, PictureDestination::Cell { row: empty_row, column: 1 });
        assert_eq!(doc.block(to), Block::TableRow);
        assert_eq!(doc.atoms[to].picture.as_ref().unwrap().width, Some(120));
        let stored = markdown::write(&doc);
        assert!(stored.contains("| --- | --- |"));
        assets::save(&path, &stored, None, &HashMap::new()).unwrap();
        assert_eq!(markdown::parse(&fs::read_to_string(path).unwrap()), doc);
        assert_eq!(fs::read(a).unwrap(), bytes);
        let outside = doc.move_picture(to, PictureDestination::Boundary(0));
        assert_eq!(outside, 0);
        assert!(doc.atoms[0].picture.is_some());
        assert_eq!(doc.remove_picture(0), 0);
        assert!(doc.text().starts_with("Начало"));
        fs::remove_dir_all(&temp).unwrap();
    }

    #[test]
    fn heading_typography_changes_glyph_format_and_caret_geometry_only() {
        let ctx = Context::default();
        canvas::setup(&ctx);
        let catalog = TypefaceCatalog::load();
        let mut font = canvas::DocumentFont::default();
        canvas::install_fonts(&ctx, &mut font, &catalog, &catalog.default_family(), None);
        let doc = markdown::parse("# Первый ß\n## Второй\n### Третий\nТекст и **слово**");
        let original = markdown::write(&doc);
        font.headings[0] = HeadingStyle { size: 37.0, bold: false, italic: true, underline: true, caps: true, before: 12.0, after: 9.0 };
        font.headings[1].size = 19.0;
        font.headings[1].caps = false;
        font.headings[2].size = 16.0;
        let _ = frame(&ctx, 1.0, |ui| {
            let galley = canvas::layout(ui, &doc, 250.0, font, DocumentLayout::default());
            assert_eq!(galley.job.text, "ПЕРВЫЙ ẞ\nВторой\nТретий\nТекст и слово");
            assert_eq!(galley.job.text.chars().count(), doc.len());
            assert_eq!(galley.rows[0].rect().top(), 12.0);
            assert_eq!(galley.rows[1].rect().top() - galley.rows[0].rect().bottom(), 9.0);
            assert_eq!(galley.job.sections[0].format.font_id.size, 37.0);
            assert_eq!(galley.job.sections[0].format.underline.width, 1.0);
            assert!(galley.job.sections.iter().any(|section| section.format.font_id.size == 19.0));
            assert!(galley.job.sections.iter().any(|section| section.format.font_id.size == 16.0));
            let end = galley.pos_from_cursor(egui::text::CCursor::new(egui::text::CharIndex(doc.len())));
            assert_eq!(galley.cursor_from_pos(end.center().to_vec2()).index.0, doc.len());
        });
        assert_eq!(markdown::write(&doc), original);
    }

    #[test]
    fn image_handle_drag_changes_width_once_and_image_body_drag_moves_the_object() {
        let ctx = Context::default();
        canvas::setup(&ctx);
        let catalog = TypefaceCatalog::load();
        let mut editor = Editor { font_family: catalog.default_family(), catalog: Some(catalog), ..Default::default() };
        editor.apply_typefaces(&ctx, None);
        editor.doc = markdown::parse("![A](a.png \"lilypad-width=160\")\n\nТекст");
        let mut now = 0.0;
        let mut render = |events: Vec<egui::Event>, editor: &mut Editor| {
            now += 0.3;
            let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(700.0, 620.0))),
                events, time: Some(now), ..Default::default() };
            ctx.run_ui(input, |ui| editor.document(ui)).textures_delta.clear();
        };
        let pointer = |pos, pressed| egui::Event::PointerButton {
            pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
        };
        let _ = render(Vec::new(), &mut editor);
        let _ = render(Vec::new(), &mut editor);
        let center = editor.picture_ui.picture_rect(0).unwrap().center();
        let _ = render(vec![egui::Event::PointerMoved(center)], &mut editor);
        let _ = render(vec![pointer(center, true)], &mut editor);
        let _ = render(vec![pointer(center, false)], &mut editor);
        assert_eq!(editor.selected_picture(), Some(0));
        let _ = render(Vec::new(), &mut editor);
        assert_eq!(editor.selected_picture(), Some(0));
        let handle = editor.picture_ui.picture_rect(0).unwrap().right_bottom() - egui::vec2(5.0, 5.0);
        let destination = handle + egui::vec2(55.0, 14.0);
        let _ = render(vec![egui::Event::PointerMoved(handle)], &mut editor);
        let _ = render(vec![pointer(handle, true)], &mut editor);
        assert!(editor.picture_ui.resizing(), "handle at {handle:?}, image {:?}", editor.picture_ui.picture_rect(0));
        let _ = render(vec![egui::Event::PointerMoved(destination)], &mut editor);
        assert!(editor.picture_ui.active());
        let _ = render(vec![pointer(destination, false)], &mut editor);
        assert!(editor.doc.atoms[0].picture.as_ref().unwrap().width.unwrap() > 200);
        editor.safe_action(&ctx, Action::Undo);
        assert_eq!(editor.doc.atoms[0].picture.as_ref().unwrap().width, Some(160));
        let _ = render(Vec::new(), &mut editor);
        let center = editor.picture_ui.picture_rect(0).unwrap().center();
        let target = egui::pos2(85.0, 160.0);
        let _ = render(vec![egui::Event::PointerMoved(center)], &mut editor);
        let _ = render(vec![pointer(center, true)], &mut editor);
        let _ = render(vec![egui::Event::PointerMoved(target)], &mut editor);
        assert!(editor.picture_ui.active());
        let _ = render(vec![pointer(target, false)], &mut editor);
        assert!(editor.doc.text().starts_with("Текст\n"));
        assert!(editor.selected_picture().is_some());
        editor.safe_action(&ctx, Action::Undo);
        assert!(editor.doc.atoms[0].picture.is_some());
    }

    #[test]
    fn image_drag_scrolls_when_the_pointer_stays_at_the_viewport_edge() {
        let ctx = Context::default();
        canvas::setup(&ctx);
        let catalog = TypefaceCatalog::load();
        let mut editor = Editor { font_family: catalog.default_family(), catalog: Some(catalog), ..Default::default() };
        editor.apply_typefaces(&ctx, None);
        let paragraphs = (1..=90).map(|row| format!("Абзац {row}")).collect::<Vec<_>>().join("\n\n");
        editor.doc = markdown::parse(&format!("![A](a.png \"lilypad-width=160\")\n\n{paragraphs}"));
        let mut now = 0.0;
        let mut draw = |editor: &mut Editor, events| {
            now += 1.0 / 30.0;
            let input = RawInput { screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, Vec2::new(700.0, 620.0))),
                events, time: Some(now), ..Default::default() };
            ctx.run_ui(input, |ui| editor.document(ui)).textures_delta.clear();
        };
        draw(&mut editor, Vec::new());
        draw(&mut editor, Vec::new());
        let start = editor.picture_ui.picture_rect(0).unwrap().center();
        let button = |pos, pressed| egui::Event::PointerButton {
            pos, button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE,
        };
        let edge = egui::pos2(start.x, 612.0);
        draw(&mut editor, vec![button(start, true)]);
        draw(&mut editor, vec![egui::Event::PointerMoved(edge)]);
        for _ in 0..15 { draw(&mut editor, Vec::new()); }
        assert!(editor.picture_ui.active());
        assert!(editor.picture_ui.picture_rect(0).is_none());
        draw(&mut editor, vec![button(edge, false)]);
        assert!(editor.selected_picture().unwrap() > 200);
    }
}
