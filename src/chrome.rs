use crate::canvas::{self, ACTIVE, BORDER, HOVER, INK, MUTED};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

pub const ROW_HEIGHT: f32 = 22.0;
const FIELD_HEIGHT: f32 = 28.0;
const BUTTON_WIDTH: f32 = 82.0;
pub const FORM_WIDTH: f32 = 270.0;
pub const BACKDROP: Color32 = Color32::from_black_alpha(56);
pub const CAPTION_HEIGHT: f32 = 29.0;
const WINDOW_BORDER: Color32 = Color32::from_rgb(79, 104, 73);

pub fn window_outline(ctx: &egui::Context) {
    let screen = ctx.content_rect();
    let rect = Rect::from_min_max(canvas::snap_point(ctx, screen.min), canvas::snap_point(ctx, screen.max));
    ctx.layer_painter(egui::LayerId::new(egui::Order::Foreground, egui::Id::new("window-outline")))
        .rect_stroke(rect, 0, Stroke::new(canvas::pixel_size(ctx), WINDOW_BORDER), egui::StrokeKind::Inside);
}

fn border() -> Stroke { Stroke::new(1.0_f32, BORDER) }

pub fn scrollbar() -> egui::ScrollArea {
    egui::ScrollArea::vertical().min_scrolled_height(0.0).auto_shrink([true, true])
}

pub fn scrollbar_style() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle {
        floating: true,
        bar_width: 8.0,
        floating_width: 6.0,
        handle_min_length: 22.0,
        bar_inner_margin: 3.0,
        foreground_color: false,
        dormant_background_opacity: 0.0,
        active_background_opacity: 0.75,
        interact_background_opacity: 1.0,
        dormant_handle_opacity: 0.65,
        active_handle_opacity: 1.0,
        interact_handle_opacity: 1.0,
        ..egui::style::ScrollStyle::thin()
    }
}

pub fn document_scrollbar_style() -> egui::style::ScrollStyle {
    egui::style::ScrollStyle { floating: false, bar_width: 13.0, bar_outer_margin: 7.0,
        ..scrollbar_style() }
}

pub fn button(ui: &mut Ui, label: &str, primary: bool) -> Response {
    ui.add_sized([BUTTON_WIDTH, FIELD_HEIGHT], egui::Button::new(label)
        .corner_radius(0).selected(primary).frame_when_inactive(true).stroke(border()))
}

pub fn checkbox(ui: &mut Ui, value: &mut bool, label: &str) -> Response {
    ui.scope(|ui| {
        ui.spacing_mut().icon_width = 15.0;
        ui.spacing_mut().icon_width_inner = 9.0;
        ui.spacing_mut().icon_spacing = 8.0;
        ui.spacing_mut().interact_size.y = FIELD_HEIGHT;
        if label.is_empty() {
            ui.spacing_mut().icon_spacing = 0.0;
            ui.spacing_mut().button_padding.x = 2.0;
        }
        ui.checkbox(value, label)
    }).inner
}

pub fn text_input(ui: &mut Ui, value: &mut String, width: f32, hint: &str) -> Response {
    ui.add_sized([width, FIELD_HEIGHT],
        egui::TextEdit::singleline(value).hint_text(hint)
            .font(egui::TextStyle::Body).vertical_align(egui::Align::Center)
            .margin(egui::Margin::symmetric(8, 4))
            .frame(egui::Frame::NONE.fill(canvas::PAPER).stroke(border())))
}

pub fn dropdown_search(ui: &mut Ui, query: &mut String) -> Response {
    let width = ui.available_width();
    let header = Rect::from_min_size(ui.cursor().min, egui::vec2(width, FIELD_HEIGHT));
    ui.scope_builder(egui::UiBuilder::new().max_rect(header), |ui| {
        ui.set_clip_rect(ui.clip_rect().intersect(header));
        text_input(ui, query, width, "Search fonts")
    }).inner
}

pub fn numeric_input(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>,
                     decimals: usize, suffix: &str) -> Response {
    numeric_input_width(ui, value, range, decimals, suffix, 90.0)
}

pub fn numeric_input_width(ui: &mut Ui, value: &mut f32, range: std::ops::RangeInclusive<f32>,
                           decimals: usize, suffix: &str, width: f32) -> Response {
    ui.add_sized([width, FIELD_HEIGHT], egui::DragValue::new(value)
        .range(range).fixed_decimals(decimals).suffix(suffix)
        .speed(if decimals == 0 { 1.0 } else { 0.05 }))
}

pub fn dialog<R>(ctx: &egui::Context, title: &str, preferred_width: f32, content: impl FnOnce(&mut Ui, bool) -> R) -> R {
    let id = egui::Id::new("dialog");
    let padding = 12.0;
    let width = (preferred_width + padding * 2.0).min((ctx.content_rect().width() - 18.0).max(1.0));
    egui::Modal::new(id)
        .area(egui::Modal::default_area(id).default_width(width + 2.0).fade_in(false))
        .backdrop_color(BACKDROP)
        .frame(canvas::surface(ctx, egui::Margin::ZERO))
        .show(ctx, |ui| {
            ui.set_width(width);
            ui.spacing_mut().item_spacing.y = 0.0;
            let (header, _) = ui.allocate_exact_size(egui::vec2(width, 35.0), Sense::hover());
            ui.painter().rect_filled(header.shrink(1.0), 0, canvas::CHROME);
            ui.painter().hline(header.x_range(), header.bottom(), border());
            ui.painter().text(header.center(), Align2::CENTER_CENTER, title, FontId::proportional(14.0), INK);
            let close_rect = Rect::from_center_size(header.right_center() - egui::vec2(17.0, 0.0), Vec2::splat(22.0));
            let close = ui.interact(close_rect, ui.id().with("close"), Sense::click());
            if close.hovered() { ui.painter().rect_filled(close_rect, 0, HOVER); }
            let c = close_rect.center();
            for sign in [-1.0, 1.0] {
                ui.painter().line_segment([c + egui::vec2(-3.0, -3.0 * sign), c + egui::vec2(3.0, 3.0 * sign)],
                    Stroke::new(1.0_f32, INK));
            }
            egui::Frame::NONE.inner_margin(egui::Margin::same(padding as i8)).show(ui, |ui| {
                ui.spacing_mut().item_spacing = egui::vec2(8.0, 6.0);
                ui.spacing_mut().scroll.floating_allocated_width = 0.0;
                ui.set_width((width - padding * 2.0).max(1.0));
                content(ui, !close.clicked())
            }).inner
        }).inner
}

pub fn tab(ui: &mut Ui, label: &str, active: bool, height: f32, padding: f32) -> Response {
    let text = ui.painter().layout_no_wrap(label.into(), FontId::proportional(13.0), INK);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(text.size().x.ceil() + padding, height), Sense::click());
    let rect = Rect::from_min_max(canvas::snap_point(ui.ctx(), rect.min), canvas::snap_point(ui.ctx(), rect.max));
    if active || response.hovered() {
        ui.painter().rect_filled(rect, 0.0, if active { ACTIVE } else { HOVER });
    }
    ui.painter().galley(rect.center() - text.size() * 0.5, text, INK);
    response
}

pub fn caption_brand(ui: &mut Ui, icon: Option<&egui::TextureHandle>) -> Rect {
    let text = ui.painter().layout_no_wrap("lilypad".into(), FontId::new(13.0, egui::FontFamily::Name("ui-bold".into())), INK);
    let (rect, _) = ui.allocate_exact_size(egui::vec2(29.0 + text.size().x, CAPTION_HEIGHT), Sense::hover());
    if let Some(icon) = icon {
        let icon_rect = Rect::from_center_size(rect.left_center() + egui::vec2(15.0, 0.0), Vec2::splat(18.0));
        ui.painter().image(icon.id(), icon_rect, Rect::from_min_max(Pos2::ZERO, egui::pos2(1.0, 1.0)), Color32::WHITE);
    }
    ui.painter().galley(rect.left_center() + egui::vec2(26.0, -text.size().y * 0.5), text, INK);
    rect
}

pub fn caption(ui: &mut Ui, bar: Rect, brand: Rect, menu_right: f32, filename: &str,
               enabled: bool, native_hover: bool) -> (bool, Option<Rect>) {
    use egui::ViewportCommand;
    let maximized = ui.input(|input| input.viewport().maximized == Some(true));
    let width = 33.0;
    let controls_left = bar.right() - 3.0 * width;
    let title_area = Rect::from_min_max(egui::pos2(menu_right + 8.0, bar.top()),
        egui::pos2(controls_left - 8.0, bar.bottom()));
    if let Some(galley) = caption_title(ui.painter(), filename, title_area.width())
    {
        let origin = caption_title_origin(bar, title_area, galley.size());
        ui.painter().with_clip_rect(title_area).galley(canvas::snap_point(ui.ctx(), origin), galley, MUTED);
    }
    let mut close = false;
    let mut maximize = None;
    ui.add_enabled_ui(enabled, |ui| {
        for (index, label) in ["Minimize", if maximized { "Restore" } else { "Maximize" }, "Close"].into_iter().enumerate() {
            let rect = Rect::from_min_size(egui::pos2(controls_left + width * index as f32, bar.top()), egui::vec2(width, bar.height()));
            let button = ui.interact(rect, ui.id().with(label), Sense::click()).on_hover_text(label);
            let hovered = enabled && (button.hovered() || index == 1 && native_hover);
            let color = if hovered && index == 2 { Color32::WHITE } else { INK };
            if hovered {
                let fill = if index == 2 { Color32::from_rgb(204, 42, 52) } else { HOVER };
                ui.painter().rect_filled(rect, 0, fill);
            }
            let c = canvas::snap_point(ui.ctx(), rect.center());
            let pen = Stroke::new(1.0, color);
            let line = |a: (f32, f32), b: (f32, f32)| {
                ui.painter().line_segment([c + egui::vec2(a.0, a.1), c + egui::vec2(b.0, b.1)], pen);
            };
            let square = |center, size| ui.painter().rect_stroke(Rect::from_center_size(center, Vec2::splat(size)),
                0, pen, egui::StrokeKind::Inside);
            match index {
                0 => { line((-5.0, 2.0), (5.0, 2.0)); }
                1 => {
                    maximize = enabled.then_some(rect);
                    square(c, 9.0);
                    if maximized {
                        line((-2.0, -6.0), (6.0, -6.0));
                        line((6.0, -6.0), (6.0, 2.0));
                    }
                }
                _ => {
                    line((-4.0, -4.0), (4.0, 4.0));
                    line((-4.0, 4.0), (4.0, -4.0));
                }
            }
            if button.clicked() {
                match index {
                    0 => ui.ctx().send_viewport_cmd(ViewportCommand::Minimized(true)),
                    1 => ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized)),
                    _ => close = true,
                }
            }
        }
        for (id, rect) in [("brand-drag", brand), ("caption-drag", Rect::from_min_max(
            egui::pos2(menu_right, bar.top()), egui::pos2(controls_left, bar.bottom()))) ] {
            if rect.width() <= 0.0 { continue; }
            let drag = ui.interact(rect, ui.id().with(id), Sense::click_and_drag());
            if drag.double_clicked() { ui.ctx().send_viewport_cmd(ViewportCommand::Maximized(!maximized)); }
            else if drag.drag_started_by(egui::PointerButton::Primary) { ui.ctx().send_viewport_cmd(ViewportCommand::StartDrag); }
        }
    });
    (close, maximize)
}

fn caption_title(painter: &egui::Painter, name: &str, width: f32) -> Option<std::sync::Arc<egui::Galley>> {
    let font = FontId::proportional(13.0);
    let full = painter.layout_no_wrap(name.into(), font.clone(), MUTED);
    if full.size().x <= width { return Some(full); }
    // Hide the name before the remaining space reduces it to a few characters.
    if width < 64.0 { return None; }
    let mut job = egui::text::LayoutJob::simple(name.into(), font, MUTED, width);
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    Some(painter.layout_job(job))
}

fn caption_title_origin(bar: Rect, area: Rect, size: Vec2) -> Pos2 {
    let centered = bar.center() - size * 0.5;
    egui::pos2(centered.x.clamp(area.left(), (area.right() - size.x).max(area.left())), centered.y)
}

#[test]
fn caption_title_uses_space_to_the_right_of_the_window_center() {
    let size = egui::vec2(84.0, 13.0);
    let area = Rect::from_min_max(egui::pos2(265.0, 0.0), egui::pos2(450.0, CAPTION_HEIGHT));
    let wide = Rect::from_min_size(Pos2::ZERO, egui::vec2(780.0, CAPTION_HEIGHT));
    let narrow = Rect::from_min_size(Pos2::ZERO, egui::vec2(500.0, CAPTION_HEIGHT));
    assert_eq!(caption_title_origin(wide, area, size) + size * 0.5, wide.center());
    assert_eq!(caption_title_origin(narrow, area, size).x, area.left());
}

#[test]
fn caption_hides_cramped_filenames_and_draws_a_one_pixel_outline() {
    let ctx = egui::Context::default();
    let mut input = egui::RawInput::default();
    input.viewports.get_mut(&egui::ViewportId::ROOT).unwrap().native_pixels_per_point = Some(1.25);
    let mut output = ctx.run_ui(input, |ui| {
        assert!(caption_title(ui.painter(), "example.md", 48.0).is_none());
        assert!(!caption_title(ui.painter(), "example.md", 120.0).unwrap().elided);
        assert!(caption_title(ui.painter(), "a very long document filename with another phrase.md", 120.0).unwrap().elided);
        window_outline(ui.ctx());
    });
    assert!(output.shapes.iter().any(|entry| matches!(&entry.shape, egui::Shape::Rect(rect)
        if rect.stroke.color == WINDOW_BORDER && (rect.stroke.width * 1.25 - 1.0).abs() < 0.001)));
    output.textures_delta.clear();
}

pub fn popup<R>(ctx: &egui::Context, id: &str, at: Pos2, width: f32, content_height: f32, add: impl FnOnce(&mut Ui) -> R)
    -> egui::InnerResponse<egui::InnerResponse<R>> {
    egui::Area::new(egui::Id::new(id)).order(egui::Order::Foreground)
        .fixed_pos(at).constrain(false).fade_in(false).default_width(width)
        .show(ctx, |ui| {
            canvas::surface(ctx, egui::Margin::same(2)).show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                let height = (ctx.content_rect().bottom() - at.y - 6.0).max(22.0);
                if content_height > height {
                    scrollbar().max_height(height).show(ui, add).inner
                } else { add(ui) }
            })
        })
}

pub fn options<R>(ctx: &egui::Context, id: &str, at: Pos2, width: f32, add: impl FnOnce(&mut Ui) -> R)
    -> egui::InnerResponse<egui::InnerResponse<R>> {
    egui::Area::new(egui::Id::new(id)).order(egui::Order::Tooltip)
        .fixed_pos(at).constrain(false).fade_in(false).default_width(width)
        .show(ctx, |ui| {
            canvas::surface(ctx, egui::Margin::same(3)).show(ui, |ui| {
                ui.set_width(width);
                ui.spacing_mut().item_spacing.y = 0.0;
                add(ui)
            })
        })
}

pub fn combo_arrow(ui: &mut Ui) -> Response {
    let response = ui.add_sized([26.0, FIELD_HEIGHT], egui::Button::new("").corner_radius(0).stroke(border()));
    let c = response.rect.center();
    ui.painter().add(egui::Shape::line(vec![c + egui::vec2(-3.0, -1.5), c + egui::vec2(0.0, 1.5),
        c + egui::vec2(3.0, -1.5)], Stroke::new(1.0_f32, INK)));
    response
}

pub fn combo_box(ui: &mut Ui, label: &str, width: f32, open: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(width, FIELD_HEIGHT), Sense::click());
    let fill = if open || response.hovered() { HOVER } else { canvas::PAPER };
    ui.painter().rect(rect, 0, fill, Stroke::new(1.0_f32, BORDER), egui::StrokeKind::Inside);
    ui.painter().with_clip_rect(rect.shrink2(egui::vec2(4.0, 1.0)).with_max_x(rect.right() - 23.0))
        .text(rect.left_center() + egui::vec2(8.0, 0.0), Align2::LEFT_CENTER, label, FontId::proportional(13.0), INK);
    let c = rect.right_center() - egui::vec2(13.0, 0.0);
    ui.painter().add(egui::Shape::line(vec![c + egui::vec2(-3.0, -1.5), c + egui::vec2(0.0, 1.5),
        c + egui::vec2(3.0, -1.5)], Stroke::new(1.0_f32, INK)));
    response
}

pub fn item(ui: &mut Ui, label: &str, shortcut: &str, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(ui.available_width(), ROW_HEIGHT), Sense::click());
    if active || response.hovered() {
        ui.painter().rect_filled(rect, 0.0, if active { ACTIVE } else { HOVER });
    }
    let y = rect.center().y;
    let color = if ui.is_enabled() { INK } else { MUTED };
    ui.painter().with_clip_rect(rect.shrink2(egui::vec2(3.0, 0.0)))
        .text(egui::pos2(rect.left() + 8.0, y), Align2::LEFT_CENTER, label, FontId::proportional(13.0), color);
    ui.painter().text(egui::pos2(rect.right() - 8.0, y), Align2::RIGHT_CENTER, shortcut, FontId::proportional(12.0), MUTED);
    response
}

pub fn divider(ui: &mut Ui, inset: f32) {
    let (rect, _) = ui.allocate_exact_size(egui::vec2(ui.available_width(), 7.0), Sense::hover());
    let line = rect.shrink2(egui::vec2(inset, 0.0));
    ui.painter().hline(line.x_range(), line.center().y, border());
}

pub enum Icon {
    Heading(u8), MoreHeadings(Option<u8>), Bold, Italic, Strike, Bullet, Number, Quote, Image, Table,
}

pub fn tool(ui: &mut Ui, icon: Icon, label: &str, active: bool) -> Response {
    let (rect, response) = ui.allocate_exact_size(egui::vec2(25.0, 22.0), Sense::click());
    let painter = ui.painter();
    if active || response.hovered() {
        painter.rect_filled(rect, 0, if active { ACTIVE } else { HOVER });
    }
    let c = rect.center();
    let ink = Stroke::new(1.0_f32, INK);
    let segment = |a: (f32, f32), b: (f32, f32)| {
        painter.line_segment([c + egui::vec2(a.0, a.1), c + egui::vec2(b.0, b.1)], ink);
    };
    match icon {
        Icon::Heading(level) => {
            painter.text(c, Align2::CENTER_CENTER, format!("H{level}"), FontId::proportional(11.0), INK);
        }
        Icon::MoreHeadings(level) => {
            let label = level.map_or_else(|| "H…".into(), |level| format!("H{level}"));
            painter.text(c, Align2::CENTER_CENTER, label, FontId::proportional(11.0), INK);
        }
        Icon::Bold | Icon::Strike => {
            let glyph = if matches!(icon, Icon::Bold) { "B" } else { "S" };
            painter.text(c, Align2::CENTER_CENTER, glyph, FontId::proportional(13.0), INK);
            if matches!(icon, Icon::Strike) { segment((-4.5, 0.0), (4.5, 0.0)); }
        }
        Icon::Italic => {
            segment((-0.5, -4.5), (4.0, -4.5));
            segment((1.7, -4.5), (-1.7, 4.5));
            segment((-4.0, 4.5), (0.5, 4.5));
        }
        Icon::Quote => {
            for x in [-2.4, 2.4] {
                painter.circle_filled(c + egui::vec2(x, -1.6), 1.65, INK);
                segment((x + 1.2, -1.1), (x + 0.3, 1.1));
                segment((x + 0.3, 1.1), (x - 1.1, 2.2));
            }
        }
        Icon::Bullet | Icon::Number => {
            for (index, y) in [-3.5, 0.0, 3.5].into_iter().enumerate() {
                segment((-0.5, y), (5.0, y));
                if matches!(icon, Icon::Bullet) {
                    painter.circle_filled(c + egui::vec2(-4.0, y), 0.8, INK);
                } else {
                    let number = ["1", "2", "3"][index];
                    painter.text(c + egui::vec2(-4.0, y), Align2::CENTER_CENTER, number, FontId::proportional(5.0), INK);
                }
            }
        }
        Icon::Image | Icon::Table => {
            let outline = Rect::from_center_size(c, Vec2::splat(11.0));
            painter.rect_stroke(outline, 0, ink, egui::StrokeKind::Inside);
            if matches!(icon, Icon::Table) {
                segment((-5.0, -1.5), (5.0, -1.5));
                segment((-5.0, 2.0), (5.0, 2.0));
                segment((0.0, -5.0), (0.0, 5.0));
            } else {
                painter.circle_filled(c + egui::vec2(2.6, -2.7), 1.0, INK);
                segment((-4.7, 3.0), (-1.6, -0.5));
                segment((-1.6, -0.5), (1.0, 2.0));
                segment((1.0, 2.0), (2.5, 0.8));
                segment((2.5, 0.8), (4.5, 3.0));
            }
        }
    }
    response.on_hover_text(label)
}
