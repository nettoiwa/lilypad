use crate::{
    canvas::{self, ImageGeometry, Images, ACTIVE, PAPER},
    document::{Block, Document, PictureDestination, Selection},
};
use eframe::egui::{self, Color32, CursorIcon, Pos2, Rect, Stroke, Vec2, text_edit::TextEditOutput};

const OUTLINE: Color32 = Color32::from_rgb(74, 120, 65);
const MIN_WIDTH: f32 = 12.0;

pub enum Command {
    Select(usize),
    Context(usize, Pos2),
    Move(usize, PictureDestination),
    Resize(usize, u32),
}

const CORNERS: [(f32, f32); 4] = [(-1.0, -1.0), (1.0, -1.0), (-1.0, 1.0), (1.0, 1.0)];

#[derive(Clone, Copy)]
struct Hit {
    index: usize,
    rect: Rect,
    size: Vec2,
    limit: f32,
}

impl Hit {
    fn handle(self, corner: usize) -> Rect {
        let (x, y) = CORNERS[corner];
        let inset = self.rect.size() * 0.5 - Vec2::splat(5.0);
        let center = self.rect.center() + inset.max(Vec2::ZERO) * egui::vec2(x, y);
        Rect::from_center_size(center, Vec2::splat(7.0))
    }
}

struct Capture {
    hit: Hit,
    origin: Pos2,
    position: Pos2,
    corner: Option<usize>,
    dragging: bool,
    released: bool,
}

impl Capture {
    fn resize_width(&self) -> Option<f32> {
        let (x, y) = CORNERS[self.corner?];
        let axis = self.hit.size * egui::vec2(x, y);
        let factor = 1.0 + (self.position - self.origin).dot(axis) / axis.length_sq().max(1.0);
        Some((self.hit.size.x * factor).clamp(MIN_WIDTH.min(self.hit.limit), self.hit.limit.min(8192.0)))
    }
}

#[derive(Default)]
pub struct PictureUi {
    visible: Vec<Hit>,
    clip: Option<Rect>,
    capture: Option<Capture>,
    #[cfg(all(test, windows))]
    cells: Vec<(usize, usize, Rect)>,
}

impl PictureUi {
    pub fn active(&self) -> bool { self.capture.is_some() }
    #[cfg(test)]
    pub fn resizing(&self) -> bool { self.capture.as_ref().is_some_and(|capture| capture.corner.is_some()) }
    #[cfg(test)]
    pub fn picture_rect(&self, index: usize) -> Option<Rect> {
        self.visible.iter().find(|hit| hit.index == index).map(|hit| hit.rect)
    }

    #[cfg(all(test, windows))]
    pub fn cell_rect(&self, line: usize, column: usize) -> Option<Rect> {
        self.cells.iter().find(|&&(row, col, _)| row == line && col == column).map(|&(_, _, rect)| rect)
    }
    pub fn cancel(&mut self) { self.capture = None; }
    pub fn invalidate(&mut self) {
        self.cancel();
        self.visible.clear();
        self.clip = None;
    }

    pub fn begin_frame(&mut self, ctx: &egui::Context, selection: Selection, enabled: bool) -> Option<Command> {
        if !enabled {
            self.invalidate();
            return None;
        }
        let (events, pointer) = ctx.input(|input| {
            let events = input.events.iter().filter(|event| matches!(event,
                egui::Event::PointerButton { .. } | egui::Event::PointerMoved(_) | egui::Event::WindowFocused(false)))
                .cloned().collect::<Vec<_>>();
            (events, input.pointer.interact_pos())
        });
        let mut command = None;
        for event in events {
            match event {
                egui::Event::PointerButton { pos, button: egui::PointerButton::Primary, pressed, .. } => {
                    if pressed {
                        let over_canvas = ctx.layer_id_at(pos).is_none_or(|layer| layer.order == egui::Order::Background);
                        let hit = over_canvas.then(|| self.hit_at(pos, selection)).flatten();
                        if let Some((hit, corner)) = hit {
                            self.capture = Some(Capture { hit, origin: pos, position: pos,
                                corner, dragging: false, released: false });
                            command = Some(Command::Select(hit.index));
                        }
                    } else if let Some(capture) = &mut self.capture {
                        capture.position = pos;
                        capture.dragging |= pos.distance(capture.origin) >= 4.0;
                        capture.released = true;
                    }
                }
                egui::Event::PointerButton { pos, button: egui::PointerButton::Secondary, pressed: false, .. }
                    if self.capture.is_none() && ctx.layer_id_at(pos).is_none_or(|layer| layer.order == egui::Order::Background) =>
                {
                    if let Some((hit, _)) = self.hit_at(pos, selection) {
                        command = Some(Command::Context(hit.index, pos));
                    }
                }
                egui::Event::PointerMoved(pos) => {
                    if let Some(capture) = &mut self.capture {
                        capture.position = pos;
                        capture.dragging |= pos.distance(capture.origin) >= 4.0;
                    }
                }
                egui::Event::WindowFocused(false) => self.cancel(),
                _ => {}
            }
        }
        if let Some(capture) = &mut self.capture && !capture.released && let Some(pos) = pointer {
            capture.position = pos;
            capture.dragging |= pos.distance(capture.origin) >= 4.0;
        }
        command
    }

    fn hit_at(&self, point: Pos2, selection: Selection) -> Option<(Hit, Option<usize>)> {
        let clip = self.clip?;
        if !clip.expand2(egui::vec2(5.0, 0.0)).contains(point) { return None; }
        let chosen = selection.range();
        for hit in self.visible.iter().rev().copied().filter(|hit| chosen.contains(&hit.index)) {
            if let Some(corner) = (0..4).find(|&corner| hit.handle(corner).expand(2.0).contains(point)) {
                return Some((hit, Some(corner)));
            }
        }
        self.visible.iter().rev().copied().find(|hit| hit.rect.intersect(clip).contains(point)).map(|hit| (hit, None))
    }

    pub fn preview(&self) -> Option<(usize, f32)> {
        let capture = self.capture.as_ref().filter(|capture| capture.dragging)?;
        Some((capture.hit.index, capture.resize_width()?))
    }

    pub fn show(&mut self, ui: &mut egui::Ui, doc: &Document, images: &Images, geometry: &ImageGeometry,
                output: &TextEditOutput, canvas_width: f32, selection: Selection, enabled: bool) -> Option<Command> {
        let viewport = ui.clip_rect();
        let left = output.galley_pos.x;
        let canvas = viewport.intersect(Rect::from_min_max(
            egui::pos2(left, viewport.top()), egui::pos2(left + canvas_width, viewport.bottom())));
        self.clip = Some(canvas);
        self.visible.clear();
        #[cfg(all(test, windows))]
        {
            self.cells = geometry.cells.iter().map(|cell| (cell.line, cell.column, cell.rect(output))).collect();
        }
        let painter = ui.painter_at(canvas);
        let chosen = selection.range();
        for object in &geometry.pictures {
            let rect = object.rect(output);
            if !rect.intersects(canvas) { continue; }
            let Some(picture) = &doc.atoms[object.index].picture else { continue; };
            let moving = self.capture.as_ref().is_some_and(|capture| {
                capture.hit.index == object.index && capture.dragging && capture.corner.is_none()
            });
            images.paint(&painter, picture, rect, if moving { Color32::WHITE.gamma_multiply(0.55) } else { Color32::WHITE });
            let hit = Hit { index: object.index, rect, size: object.size, limit: object.limit };
            self.visible.push(hit);
            if chosen.contains(&hit.index) {
                painter.rect_stroke(rect, 0, Stroke::new(1.0_f32, OUTLINE), egui::StrokeKind::Inside);
                for corner in 0..4 {
                    let handle = hit.handle(corner);
                    if canvas.expand(1.0).contains(handle.center()) {
                        painter.rect(handle, 0, PAPER, Stroke::new(1.0_f32, OUTLINE), egui::StrokeKind::Inside);
                    }
                }
            }
        }
        if !enabled { return None; }
        let cursor = |corner| match corner {
            Some(0 | 3) => CursorIcon::ResizeNwSe,
            Some(_) => CursorIcon::ResizeNeSw,
            None => CursorIcon::Grab,
        };
        let Some(capture) = self.capture.as_ref() else {
            if let Some(point) = ui.input(|input| input.pointer.hover_pos()) &&
                ui.ctx().layer_id_at(point).is_none_or(|layer| layer.order == egui::Order::Background) &&
                let Some((_, corner)) = self.hit_at(point, selection)
            {
                ui.ctx().set_cursor_icon(cursor(corner));
            }
            return None;
        };
        ui.ctx().set_cursor_icon(if capture.corner.is_none() && capture.dragging {
            CursorIcon::Grabbing
        } else { cursor(capture.corner) });

        let point = capture.position;
        let mut command = None;
        if capture.dragging && capture.corner.is_none() && viewport.contains(point) {
            let point = canvas.clamp(point);
            let destination = drop_indicator(doc, geometry, output, canvas, point, &painter);
            if capture.released {
                command = Some(Command::Move(capture.hit.index, destination));
            } else {
                let edge = 36.0;
                let distance = (viewport.top() + edge - point.y).max(0.0) - (point.y - viewport.bottom() + edge).max(0.0);
                if distance != 0.0 {
                    let seconds = ui.input(|input| input.stable_dt).clamp(1.0 / 120.0, 1.0 / 20.0);
                    ui.scroll_with_delta(egui::vec2(0.0, distance * 27.0 * seconds));
                    ui.ctx().request_repaint();
                }
            }
        } else if capture.dragging && capture.released && let Some(width) = capture.resize_width() &&
            (width - capture.hit.size.x).abs() >= 0.5
        {
            command = Some(Command::Resize(capture.hit.index, width.round() as u32));
        }
        if capture.released {
            // TextEdit was inactive for the press and release; restore its selection on the next frame.
            command = command.or(Some(Command::Select(capture.hit.index)));
            self.cancel();
        }
        command
    }
}

fn drop_indicator(doc: &Document, geometry: &ImageGeometry, output: &TextEditOutput, canvas: Rect,
                  point: Pos2, painter: &egui::Painter) -> PictureDestination {
    if let Some(cell) = geometry.cells.iter().find(|cell| cell.rect(output).expand2(egui::vec2(3.0, 0.0)).contains(point)) {
        let rect = cell.rect(output);
        painter.rect(rect, 0, ACTIVE.gamma_multiply(0.35), Stroke::new(1.0_f32, OUTLINE), egui::StrokeKind::Inside);
        return PictureDestination::Cell { row: cell.line, column: cell.column };
    }
    let at = canvas::index_at(output, point).min(doc.len());
    let mut start = doc.start(at);
    let mut end = doc.end(at);
    if doc.block(start).table() {
        while start > 0 && doc.block(start) == Block::TableRow {
            let previous = doc.start(start - 1);
            if !doc.block(previous).table() { break; }
            start = previous;
        }
        while end + 1 < doc.len() && doc.block(end + 1) == Block::TableRow {
            end = doc.end(end + 1);
        }
    }
    let top = canvas::char_rect(output, start).top();
    let bottom = canvas::char_rect(output, end).bottom();
    let (at, y) = if point.y < (top + bottom) * 0.5 { (start, top) }
        else { ((end + 1).min(doc.len()), bottom) };
    painter.hline(canvas.x_range(), y, Stroke::new(1.5_f32, OUTLINE));
    PictureDestination::Boundary(at)
}
