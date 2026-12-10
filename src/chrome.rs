use crate::canvas::{self, ACTIVE, BORDER, HOVER, INK, MUTED};
use eframe::egui::{self, Align2, Color32, FontId, Pos2, Rect, Response, Sense, Stroke, Ui, Vec2};

pub const ROW_HEIGHT: f32 = 22.0;
const FIELD_HEIGHT: f32 = 28.0;
const BUTTON_WIDTH: f32 = 82.0;
pub const FORM_WIDTH: f32 = 270.0;
pub const BACKDROP: Color32 = Color32::from_black_alpha(56);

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

pub fn tab(ui: &mut Ui, label: &str, active: bool) -> Response {
    let text = ui.painter().layout_no_wrap(label.into(), FontId::proportional(13.0), INK);
    let (rect, response) = ui.allocate_exact_size(egui::vec2(text.size().x.ceil() + 16.0, 25.0), Sense::click());
    let rect = Rect::from_min_max(canvas::snap_point(ui.ctx(), rect.min), canvas::snap_point(ui.ctx(), rect.max));
    if active || response.hovered() {
        ui.painter().rect_filled(rect, 0.0, if active { ACTIVE } else { HOVER });
    }
    ui.painter().galley(rect.center() - text.size() * 0.5, text, INK);
    response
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
