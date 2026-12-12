//! The shared "hub" layout used by Learning, Settings, Feedback and Donate: numbered cards, bracket chips,
//! the vertical rail with bracket-corner icon buttons, underlined text tabs, the Voltå card with a speech
//! bubble and the footer. Written once so the four screens can't drift apart.

use crate::mascot::{self, Mood};
use crate::theme::*;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui};

/// Card corner radius and border, matching the main window's panels.
pub const CARD_RADIUS: u8 = 14;

/// Numbered card: `01 // TITLE`, a hairline rule, then the content.
pub fn card<R>(ui: &mut Ui, n: usize, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::NONE
        .stroke(Stroke::new(1.0, dim()))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(egui::Margin { left: 22, right: 22, top: 18, bottom: 20 })
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            ui.label(RichText::new(format!("{n:02} // {}", title.to_uppercase())).monospace().size(17.0).color(ink()).extra_letter_spacing(0.6));
            ui.add_space(8.0);
            let r = ui.cursor();
            ui.painter().line_segment([pos2(r.left(), r.top()), pos2(r.left() + ui.available_width(), r.top())], Stroke::new(1.0, dim()));
            ui.add_space(14.0);
            add(ui)
        })
        .inner
}

/// Single-choice chip in the bracket style: `[● 2.50 mm]` when chosen, `[ 2.50 mm ]` otherwise.
pub fn chip(ui: &mut Ui, label: &str, on: bool) -> egui::Response {
    let text = if on { format!("[● {label}]") } else { format!("[ {label} ]") };
    let r = ui.add(egui::Label::new(RichText::new(text).monospace().size(13.0).color(if on { ink() } else { dim() })).sense(Sense::click()));
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A row: caption on the left in caps, chips after it. Returns the index picked this frame.
pub fn chip_row(ui: &mut Ui, caption: &str, labels: &[&str], current: usize) -> Option<usize> {
    let mut picked = None;
    ui.horizontal_wrapped(|ui| {
        ui.add_sized(vec2(230.0, 20.0), egui::Label::new(RichText::new(format!("{}:", caption.to_uppercase())).monospace().size(13.0).color(ink())));
        for (k, l) in labels.iter().enumerate() {
            if chip(ui, l, k == current).clicked() {
                picked = Some(k);
            }
        }
    });
    ui.add_space(4.0);
    picked
}

/// Caption for free-form rows (sliders, text fields) aligned with `chip_row`.
pub fn caption(ui: &mut Ui, text: &str) {
    ui.add_sized(vec2(230.0, 20.0), egui::Label::new(RichText::new(format!("{}:", text.to_uppercase())).monospace().size(13.0).color(ink())));
}

/// Square checkbox with a label (the main window's style).
pub fn check_row(ui: &mut Ui, on: &mut bool, label: &str) -> bool {
    let mut changed = false;
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
        let p = ui.painter();
        if *on {
            p.rect_filled(rect, 3.0, ink());
            p.line_segment([rect.min + vec2(4.5, 10.5), rect.min + vec2(8.5, 14.5)], Stroke::new(2.0, bg()));
            p.line_segment([rect.min + vec2(8.5, 14.5), rect.min + vec2(15.5, 5.5)], Stroke::new(2.0, bg()));
        } else {
            p.rect_stroke(rect, 3.0, Stroke::new(1.0, ink()), egui::StrokeKind::Inside);
        }
        let l = ui.add(egui::Label::new(RichText::new(label.to_uppercase()).monospace().size(13.5).color(ink())).sense(Sense::click()));
        let clicked = resp.clicked() || l.clicked();
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, label));
        if clicked {
            *on = !*on;
            changed = true;
        }
    });
    changed
}

/// Underlined text tabs (in rows of four). Returns true when the tab changed.
pub fn tabs(ui: &mut Ui, names: &[&str], idx: &mut usize) -> bool {
    let mut changed = false;
    let size = if names.len() > 4 { 13.5 } else { 14.5 };
    for (row, chunk) in names.chunks(4).enumerate() {
        if row > 0 {
            ui.add_space(10.0);
        }
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 22.0;
            for (j, n) in chunk.iter().enumerate() {
                let k = row * 4 + j;
                let on = *idx == k;
                let r = ui.add(egui::Label::new(RichText::new(*n).monospace().size(size).color(if on { ink() } else { dim() }).extra_letter_spacing(0.6)).sense(Sense::click()));
                if on {
                    ui.painter().line_segment([r.rect.left_bottom() + vec2(0.0, 4.0), r.rect.right_bottom() + vec2(0.0, 4.0)], Stroke::new(2.0, ink()));
                }
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, *n));
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                    *idx = k;
                    changed = true;
                }
            }
        });
    }
    ui.add_space(10.0);
    let r = ui.cursor();
    ui.painter().line_segment([pos2(r.left(), r.top()), pos2(r.left() + ui.available_width(), r.top())], Stroke::new(1.0, sep()));
    ui.add_space(14.0);
    changed
}

/// Outlined pill button (filled when `on`), like the right panel's action buttons.
pub fn pill(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    let label = RichText::new(text.to_uppercase()).monospace().size(12.5).extra_letter_spacing(0.6).color(if enabled { ink() } else { dim() });
    ui.add_enabled(enabled, egui::Button::new(label).fill(Color32::TRANSPARENT).stroke(Stroke::new(1.0, if enabled { ink() } else { faint() })).corner_radius(CornerRadius::same(255)).min_size(vec2(0.0, 30.0)))
}

/// The footer drawn inside a bottom-up layout (items in reverse order).
pub fn footer_reversed(ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("VOLTCAD // ELECTRICAL INDUSTRIES STANDARD CAD").monospace().size(10.5).color(dim()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new("© 2026").monospace().size(10.5).color(dim())));
    });
    ui.add_space(8.0);
    let r = ui.cursor();
    ui.painter().line_segment([pos2(r.left(), r.bottom()), pos2(r.left() + ui.available_width(), r.bottom())], Stroke::new(1.0, sep()));
}

/// Checkbox that toggles plus a label that selects: (toggled, label clicked).
pub fn check_label(ui: &mut Ui, on: &mut bool, label: &str, current: bool) -> (bool, bool) {
    let mut out = (false, false);
    ui.horizontal(|ui| {
        let (rect, resp) = ui.allocate_exact_size(vec2(20.0, 20.0), Sense::click());
        let p = ui.painter();
        if *on {
            p.rect_filled(rect, 3.0, ink());
            p.line_segment([rect.min + vec2(4.5, 10.5), rect.min + vec2(8.5, 14.5)], Stroke::new(2.0, bg()));
            p.line_segment([rect.min + vec2(8.5, 14.5), rect.min + vec2(15.5, 5.5)], Stroke::new(2.0, bg()));
        } else {
            p.rect_stroke(rect, 3.0, Stroke::new(1.0, ink()), egui::StrokeKind::Inside);
        }
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, format!("Completed: {label}")));
        if resp.clicked() {
            *on = !*on;
            out.0 = true;
        }
        let l = ui.add(egui::Label::new(RichText::new(label.to_uppercase()).monospace().size(13.5).color(if current { ink() } else { dim() }).strong()).sense(Sense::click()));
        out.1 = l.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
    });
    out
}

/// Footer line of every right panel.
pub fn footer(ui: &mut Ui) {
    ui.add_space(6.0);
    let r = ui.cursor();
    ui.painter().line_segment([pos2(r.left(), r.top()), pos2(r.left() + ui.available_width(), r.top())], Stroke::new(1.0, sep()));
    ui.add_space(8.0);
    ui.horizontal(|ui| {
        ui.label(RichText::new("VOLTCAD // ELECTRICAL INDUSTRIES STANDARD CAD").monospace().size(10.5).color(dim()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new("© 2026").monospace().size(10.5).color(dim())));
    });
}

/// Rail icons, in rail order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RailIcon {
    Book,
    Chip,
    Diagram,
    Warning,
    Checklist,
    Bookmark,
    Gear,
    Feedback,
    Heart,
    Back,
}

pub const RAIL: [(RailIcon, &str); 10] = [
    (RailIcon::Book, "Learning: lessons"),
    (RailIcon::Chip, "Components: study a part"),
    (RailIcon::Diagram, "Circuits"),
    (RailIcon::Warning, "Faults: learning from events"),
    (RailIcon::Checklist, "Quiz"),
    (RailIcon::Bookmark, "Bookmarks"),
    (RailIcon::Gear, "Settings (⌘,)"),
    (RailIcon::Feedback, "Rate & feedback"),
    (RailIcon::Heart, "Support VoltCAD"),
    (RailIcon::Back, "Back to drawing (Esc)"),
];

/// Line icons drawn around `c`.
pub fn rail_icon(p: &egui::Painter, icon: RailIcon, c: Pos2, col: Color32) {
    let s = Stroke::new(1.6, col);
    let v = |x: f32, y: f32| c + vec2(x, y);
    match icon {
        RailIcon::Book => {
            p.add(egui::Shape::closed_line(vec![v(0.0, -6.0), v(-10.0, -9.0), v(-10.0, 8.0), v(0.0, 10.0)], s));
            p.add(egui::Shape::closed_line(vec![v(0.0, -6.0), v(10.0, -9.0), v(10.0, 8.0), v(0.0, 10.0)], s));
        }
        RailIcon::Chip => {
            p.rect_stroke(Rect::from_center_size(c, vec2(12.0, 12.0)), 1.0, s, egui::StrokeKind::Middle);
            for k in [-3.0, 3.0] {
                p.line_segment([v(k, -11.0), v(k, -6.0)], s);
                p.line_segment([v(k, 6.0), v(k, 11.0)], s);
                p.line_segment([v(-11.0, k), v(-6.0, k)], s);
                p.line_segment([v(6.0, k), v(11.0, k)], s);
            }
        }
        RailIcon::Diagram => {
            p.rect_stroke(Rect::from_center_size(v(-6.0, -6.0), vec2(7.0, 6.0)), 0.0, s, egui::StrokeKind::Middle);
            p.rect_stroke(Rect::from_center_size(v(6.0, 6.0), vec2(7.0, 6.0)), 0.0, s, egui::StrokeKind::Middle);
            p.add(egui::Shape::line(vec![v(-2.5, -6.0), v(1.0, -6.0), v(1.0, 6.0), v(2.5, 6.0)], s));
            p.circle_stroke(v(-6.0, 8.0), 2.0, s);
        }
        RailIcon::Warning => {
            p.add(egui::Shape::closed_line(vec![v(0.0, -10.0), v(11.0, 9.0), v(-11.0, 9.0)], s));
            p.line_segment([v(0.0, -3.0), v(0.0, 3.0)], s);
            p.circle_filled(v(0.0, 6.0), 1.4, col);
        }
        RailIcon::Checklist => {
            p.rect_stroke(Rect::from_center_size(c, vec2(18.0, 20.0)), 2.0, s, egui::StrokeKind::Middle);
            for y in [-5.0, 0.0, 5.0] {
                p.line_segment([v(-5.0, y), v(-3.5, y + 1.5)], s);
                p.line_segment([v(-3.5, y + 1.5), v(-1.0, y - 1.5)], s);
                p.line_segment([v(1.5, y), v(6.0, y)], s);
            }
        }
        RailIcon::Bookmark => {
            p.add(egui::Shape::closed_line(vec![v(-7.0, -10.0), v(7.0, -10.0), v(7.0, 10.0), v(0.0, 4.0), v(-7.0, 10.0)], s));
        }
        RailIcon::Gear => {
            p.circle_stroke(c, 6.0, s);
            p.circle_stroke(c, 2.2, s);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * 7.5, c + d * 10.5], Stroke::new(2.6, col));
            }
        }
        RailIcon::Feedback => {
            let b = Rect::from_center_size(v(0.0, -1.5), vec2(20.0, 14.0));
            p.rect_stroke(b, 3.0, s, egui::StrokeKind::Middle);
            p.line_segment([b.left_bottom() + vec2(4.0, 0.0), b.left_bottom() + vec2(3.0, 4.0)], s);
            p.line_segment([b.left_bottom() + vec2(3.0, 4.0), b.left_bottom() + vec2(8.0, 0.0)], s);
            let pts: Vec<Pos2> = (0..10)
                .map(|k| {
                    let a = std::f32::consts::PI * (k as f32 / 5.0) - std::f32::consts::FRAC_PI_2;
                    let r = if k % 2 == 0 { 4.5 } else { 1.9 };
                    b.center() + vec2(a.cos() * r, a.sin() * r)
                })
                .collect();
            p.add(egui::Shape::closed_line(pts, Stroke::new(1.1, col)));
        }
        RailIcon::Heart => {
            let pts: Vec<Pos2> = (0..=40)
                .map(|k| {
                    let t = k as f32 / 40.0 * std::f32::consts::TAU;
                    let x = 16.0 * t.sin().powi(3);
                    let y = -(13.0 * t.cos() - 5.0 * (2.0 * t).cos() - 2.0 * (3.0 * t).cos() - (4.0 * t).cos());
                    v(x * 0.6, y * 0.6 + 1.0)
                })
                .collect();
            p.add(egui::Shape::closed_line(pts, s));
        }
        RailIcon::Back => {
            p.line_segment([v(-10.0, 0.0), v(10.0, 0.0)], s);
            p.line_segment([v(-10.0, 0.0), v(-4.0, -6.0)], s);
            p.line_segment([v(-10.0, 0.0), v(-4.0, 6.0)], s);
        }
    }
}

/// One rail button: rounded square, corner brackets, filled when active. The tip is its VoiceOver label.
pub fn rail_button(ui: &mut Ui, icon: RailIcon, active: bool, tip: &str) -> egui::Response {
    let (outer, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 62.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, tip));
    let r = Rect::from_center_size(outer.center(), vec2(44.0, 44.0));
    let p = ui.painter();
    if active {
        p.rect_filled(r, 5.0, ink());
    } else {
        p.rect_stroke(r, 5.0, Stroke::new(1.2, if resp.hovered() { ink() } else { dim() }), egui::StrokeKind::Inside);
    }
    if resp.has_focus() {
        p.rect_stroke(r.expand(3.0), 6.0, Stroke::new(2.0, ink()), egui::StrokeKind::Outside);
    }
    let b = r.expand(6.0);
    for (c, dx, dy) in [(b.left_top(), 5.0, 5.0), (b.right_top(), -5.0, 5.0), (b.left_bottom(), 5.0, -5.0), (b.right_bottom(), -5.0, -5.0)] {
        p.line_segment([c, c + vec2(dx, 0.0)], Stroke::new(1.0, dim()));
        p.line_segment([c, c + vec2(0.0, dy)], Stroke::new(1.0, dim()));
    }
    rail_icon(p, icon, r.center(), if active { bg() } else { ink() });
    resp.on_hover_text(tip)
}

/// Voltå with a one-line speech bubble. Returns true when clicked (show the next tip).
pub fn volta_card(ui: &mut Ui, mood: Mood, line: &str, time: f64, motion: bool) -> bool {
    let cell = 9.0;
    let size = mascot::size(cell);
    let h = size.y + 16.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, format!("Voltå says: {line}. Click for the next tip.")));
    let p = ui.painter();
    mascot::draw(p, rect.left_top() + vec2(4.0, 8.0), cell, mood, time, motion);
    // Speech bubble to the right, pointing at Voltå.
    let font = FontId::monospace(12.5);
    let galley = p.layout(line.to_uppercase(), font, ink(), rect.width() - size.x - 40.0);
    let bub = Rect::from_min_size(pos2(rect.left() + size.x + 24.0, rect.center().y - galley.size().y / 2.0 - 10.0), galley.size() + vec2(24.0, 20.0));
    p.rect_stroke(bub, 10.0, Stroke::new(1.0, ink()), egui::StrokeKind::Inside);
    let tip = [pos2(bub.left(), bub.center().y - 6.0), pos2(bub.left() - 10.0, bub.center().y), pos2(bub.left(), bub.center().y + 6.0)];
    p.add(egui::Shape::convex_polygon(tip.to_vec(), bg(), Stroke::NONE));
    p.line_segment([tip[0], tip[1]], Stroke::new(1.0, ink()));
    p.line_segment([tip[1], tip[2]], Stroke::new(1.0, ink()));
    p.galley(bub.min + vec2(12.0, 10.0), galley, ink());
    if motion {
        ui.ctx().request_repaint_after(std::time::Duration::from_millis(90));
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand).clicked()
}

/// Big dot-matrix star for the rating card (`on` = filled dots).
pub fn dot_star(ui: &mut Ui, on: bool, label: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(64.0, 64.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, label));
    let p = ui.painter();
    let c = rect.center();
    let star = |q: Pos2| {
        // Inside test for a 5-point star of radius 28 / 12.
        let pts: Vec<Pos2> = (0..10)
            .map(|k| {
                let a = std::f32::consts::PI * (k as f32 / 5.0) - std::f32::consts::FRAC_PI_2;
                let r = if k % 2 == 0 { 29.0 } else { 12.5 };
                c + vec2(a.cos() * r, a.sin() * r)
            })
            .collect();
        let mut inside = false;
        let mut j = pts.len() - 1;
        for i in 0..pts.len() {
            let (a, b) = (pts[i], pts[j]);
            if (a.y > q.y) != (b.y > q.y) && q.x < (b.x - a.x) * (q.y - a.y) / (b.y - a.y) + a.x {
                inside = !inside;
            }
            j = i;
        }
        inside
    };
    let step = 5.0;
    let mut y = rect.top() + step / 2.0;
    while y < rect.bottom() {
        let mut x = rect.left() + step / 2.0;
        while x < rect.right() {
            let q = pos2(x, y);
            if star(q) {
                if on {
                    p.circle_filled(q, 2.0, ink());
                } else {
                    p.circle_stroke(q, 1.6, Stroke::new(0.8, dim()));
                }
            }
            x += step;
        }
        y += step;
    }
    if resp.hovered() {
        p.rect_stroke(rect, 6.0, Stroke::new(1.0, faint()), egui::StrokeKind::Inside);
    }
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Text block: caps heading and wrapped body, as in the LFE card.
pub fn block(ui: &mut Ui, head: &str, body: &str) {
    ui.label(RichText::new(format!("{}:", head.to_uppercase())).monospace().size(13.5).color(ink()).strong());
    ui.add(egui::Label::new(RichText::new(body).monospace().size(13.0).color(ink())).wrap());
    ui.add_space(10.0);
}

/// Small filled tag pill, e.g. the case id.
pub fn tag(ui: &mut Ui, text: &str) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::monospace(14.0), bg());
    let (r, _) = ui.allocate_exact_size(galley.size() + vec2(18.0, 12.0), Sense::hover());
    ui.painter().rect_filled(r, 5.0, ink());
    ui.painter().galley(r.min + vec2(9.0, 6.0), galley, bg());
}

/// Centred title text in the chrome row.
pub fn title_text(p: &egui::Painter, rect: Rect, text: &str) {
    p.text(rect.center(), Align2::CENTER_CENTER, text, FontId::monospace(14.0), ink());
}
