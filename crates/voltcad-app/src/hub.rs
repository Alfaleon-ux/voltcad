//! The shared "hub" layout used by Learning, Settings, Feedback and Donate: numbered cards, bracket chips,
//! the vertical rail with bracket-corner icon buttons, underlined text tabs, the Voltå card with a speech
//! bubble and the footer. Written once so the four screens can't drift apart.

use crate::mascot::{self, Mood};
use crate::theme::*;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui};

/// Numbered card: `01 // TITLE`, a hairline rule, then the content.
pub fn card<R>(ui: &mut Ui, n: usize, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_with(ui, n, title, "", add)
}

/// A card with a grey caption at the right of its header.
pub fn card_with<R>(ui: &mut Ui, n: usize, title: &str, caption: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::NONE
        .stroke(Stroke::new(HAIRLINE, dim()))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(egui::Margin { left: 22, right: 22, top: 16, bottom: 20 })
        .show(ui, |ui| {
            let w = ui.available_width();
            ui.set_width(w);
            let side = ui.painter().layout_no_wrap(caption.to_uppercase(), FontId::monospace(T_CAPTION), caption_ink());
            let room = if caption.is_empty() { w } else { w - side.size().x - 16.0 };
            let head = ui.scope(|ui| {
                ui.set_max_width(room);
                ui.add(egui::Label::new(RichText::new(format!("{n:02} // {}", title.to_uppercase())).monospace().size(T_HEAD).strong().color(ink()).extra_letter_spacing(0.4)).wrap())
            });
            if !caption.is_empty() {
                let r = head.inner.rect;
                ui.painter().galley(pos2(r.left() + w - side.size().x, r.center().y - side.size().y / 2.0), side, caption_ink());
            }
            ui.add_space(3.0);
            let r = ui.cursor();
            ui.painter().line_segment([r.left_top(), pos2(r.left() + w, r.top())], Stroke::new(HAIRLINE, dim()));
            ui.add_space(12.0);
            add(ui)
        })
        .inner
}

/// The 2 px red ring around the focused control.
fn focus_ring(p: &egui::Painter, resp: &egui::Response, rect: Rect, radius: f32) {
    if resp.has_focus() {
        p.rect_stroke(rect.expand(2.0), radius + 2.0, Stroke::new(2.0, ACCENT), egui::StrokeKind::Outside);
    }
}

/// Pill track with a white thumb. `steps` > 0 snaps to that many stops and draws their ticks. Drag, arrow
/// keys (Shift = ten steps) and double-click (back to `reset`). Returns true when the value changed.
pub fn track(ui: &mut Ui, v: &mut f32, steps: usize, width: f32, label: &str, reset: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click_and_drag());
    let before = *v;
    let thumb = vec2(if steps > 0 { ((rect.width() - 8.0) / steps as f32).min(64.0) } else { 30.0 }, 16.0);
    let (x0, x1) = (rect.left() + 4.0 + thumb.x / 2.0, rect.right() - 4.0 - thumb.x / 2.0);
    if let Some(q) = resp.interact_pointer_pos() {
        *v = ((q.x - x0) / (x1 - x0)).clamp(0.0, 1.0);
    }
    if resp.double_clicked() {
        *v = reset;
    }
    if resp.clicked() || resp.drag_started() {
        resp.request_focus();
    }
    let step = if steps > 1 { 1.0 / (steps - 1) as f32 } else { 0.01 };
    if resp.has_focus() {
        ui.memory_mut(|m| m.set_focus_lock_filter(resp.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
        let d = ui.input(|i| (i.num_presses(egui::Key::ArrowRight) as f32 - i.num_presses(egui::Key::ArrowLeft) as f32) * if i.modifiers.shift { 10.0 } else { 1.0 });
        *v = (*v + d * step).clamp(0.0, 1.0);
    }
    if steps > 1 {
        *v = (*v / step).round() * step;
    }
    resp.widget_info(|| egui::WidgetInfo::slider(ui.is_enabled(), f64::from(*v * 100.0), label));
    let p = ui.painter();
    if resp.hovered() {
        p.rect_filled(rect, 12.0, row_hover());
    }
    p.rect_stroke(rect, 12.0, Stroke::new(HAIRLINE, ink()), egui::StrokeKind::Inside);
    for k in 0..steps {
        let x = egui::lerp(x0..=x1, k as f32 * step);
        p.line_segment([pos2(x, rect.center().y - 4.0), pos2(x, rect.center().y + 4.0)], Stroke::new(1.0, caption_ink()));
    }
    p.rect_filled(Rect::from_center_size(pos2(egui::lerp(x0..=x1, *v), rect.center().y), thumb), 8.0, ink());
    focus_ring(p, &resp, rect, 12.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    *v != before
}

/// Stepped slider with a tick label under every stop (L1 / L2 / L3).
pub fn step_slider(ui: &mut Ui, idx: &mut usize, ticks: &[&str], label: &str) -> bool {
    let w = ui.available_width();
    let n = ticks.len();
    let mut v = *idx as f32 / (n - 1) as f32;
    let changed = track(ui, &mut v, n, w, label, 0.0);
    *idx = (v * (n - 1) as f32).round() as usize;
    let (r, _) = ui.allocate_exact_size(vec2(w, 12.0), Sense::hover());
    let thumb = ((w - 8.0) / n as f32).min(64.0);
    for (k, t) in ticks.iter().enumerate() {
        let x = egui::lerp(r.left() + 4.0 + thumb / 2.0..=r.right() - 4.0 - thumb / 2.0, k as f32 / (n - 1) as f32);
        ui.painter().text(pos2(x, r.center().y), Align2::CENTER_CENTER, t, FontId::monospace(T_CAPTION), if k == *idx { ink() } else { caption_ink() });
    }
    changed
}

/// How a list row is marked at its left edge.
#[derive(Clone, Copy, PartialEq)]
pub enum Mark {
    Square,
    Dot,
}

/// A selectable list row: marker, caps title, grey second line. `spoken` is its VoiceOver label.
pub fn row(ui: &mut Ui, mark: Mark, title: &str, sub: &str, on: bool, hot: bool, spoken: &str) -> egui::Response {
    let w = ui.available_width();
    let g = ui.painter().layout(title.to_uppercase(), FontId::monospace(T_BODY), ink(), w - 38.0);
    let h = g.size().y + if sub.is_empty() { 0.0 } else { 14.0 } + 10.0;
    let (rect, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, on, spoken));
    let p = ui.painter();
    let pressed = resp.is_pointer_button_down_on();
    let (fg, sub_fg) = if pressed { (bg(), bg()) } else { (ink(), caption_ink()) };
    if pressed {
        p.rect_filled(rect, 8.0, ink());
    } else if hot {
        p.rect_filled(rect, 8.0, iso_mark());
    } else if resp.hovered() {
        p.rect_filled(rect, 8.0, row_hover());
    }
    let c = pos2(rect.left() + 15.0, rect.top() + 5.0 + 8.0);
    match mark {
        Mark::Square => {
            let b = Rect::from_center_size(c, vec2(16.0, 16.0));
            p.rect_stroke(b, 4.0, Stroke::new(HAIRLINE, fg), egui::StrokeKind::Inside);
            if on {
                p.rect_filled(b.shrink(4.0), 1.0, fg);
            }
        }
        Mark::Dot if hot => {
            p.circle_filled(c, 5.0, ACCENT);
        }
        Mark::Dot => {
            p.circle_stroke(c, 4.5, Stroke::new(HAIRLINE, fg));
        }
    }
    let at = rect.min + vec2(32.0, 5.0);
    let below = g.size().y;
    p.galley_with_override_text_color(at, g, fg);
    if !sub.is_empty() {
        p.text(at + vec2(0.0, below + 1.0), Align2::LEFT_TOP, sub, FontId::monospace(T_CAPTION), sub_fg);
    }
    focus_ring(p, &resp, rect.shrink(2.0), 6.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// `PROGRESS 3/8 · 38 %` with a thin bar.
pub fn progress(ui: &mut Ui, done: usize, total: usize) {
    let f = if total == 0 { 0.0 } else { done as f32 / total as f32 };
    ui.label(RichText::new(format!("PROGRESS {done}/{total} · {:.0} %", f * 100.0)).monospace().size(T_CAPTION).color(caption_ink()));
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, format!("{done} of {total} complete")));
    ui.painter().rect_filled(r, 1.5, sep());
    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * f, r.height())), 1.5, ink());
}

/// Empty state: Voltå and one line in caps.
pub fn empty(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    let cell = 4.0;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), mascot::size(cell).y + 8.0), Sense::hover());
    mascot::draw(ui.painter(), pos2(r.center().x - mascot::size(cell).x / 2.0, r.top() + 4.0), cell, Mood::Sleepy, 0.0, false);
    ui.vertical_centered(|ui| ui.add(egui::Label::new(RichText::new(text.to_uppercase()).monospace().size(T_BODY).color(caption_ink())).wrap()));
    ui.add_space(8.0);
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
        focus_ring(ui.painter(), &resp, rect, 3.0);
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
    let mut line = None;
    let origin = ui.cursor().min;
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
                let slot = ui.painter().add(egui::Shape::Noop);
                let r = ui.add(egui::Label::new(RichText::new(*n).monospace().size(size).color(if on { ink() } else { caption_ink() }).extra_letter_spacing(0.6)).sense(Sense::click()));
                if r.hovered() && !on {
                    ui.painter().set(slot, egui::Shape::rect_filled(r.rect.expand2(vec2(6.0, 3.0)), 6.0, row_hover()));
                }
                if on {
                    line = Some((r.rect.left(), r.rect.right(), r.rect.bottom() + 4.0));
                }
                focus_ring(ui.painter(), &r, r.rect.expand(2.0), 4.0);
                r.widget_info(|| egui::WidgetInfo::selected(egui::Role::Tab, true, on, *n));
                if r.on_hover_cursor(egui::CursorIcon::PointingHand).clicked() && !on {
                    *idx = k;
                    changed = true;
                }
            }
        });
    }
    if let Some((a, b, y)) = line {
        // The underline slides to the active tab (instantly under Reduce motion: animation_time is 0).
        let time = ui.style().animation_time;
        let id = ui.scope_id().with(("tab-line", names.len()));
        let go = |k: &str, v: f32| ui.ctx().animate_value_with_time(id.with(k), v, time);
        // Relative to the row, so a window resize moves it at once.
        let (a, b, y) = (origin.x + go("a", a - origin.x), origin.x + go("b", b - origin.x), origin.y + go("y", y - origin.y));
        ui.painter().line_segment([pos2(a, y), pos2(b, y)], Stroke::new(2.0, ink()));
    }
    ui.add_space(10.0);
    let r = ui.cursor();
    ui.painter().line_segment([pos2(r.left(), r.top()), pos2(r.left() + ui.available_width(), r.top())], Stroke::new(1.0, sep()));
    ui.add_space(14.0);
    changed
}

/// Outlined pill button, like the right panel's action buttons.
pub fn pill(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    pill_on(ui, text, enabled, false)
}

/// A pill that stays filled while `on`.
pub fn pill_on(ui: &mut Ui, text: &str, enabled: bool, on: bool) -> egui::Response {
    // Allocated directly, not in a child Ui: rows only wrap widgets.
    let enabled = enabled && ui.is_enabled();
    let label = RichText::new(text.to_uppercase()).monospace().size(T_BODY).extra_letter_spacing(0.6);
    let g = egui::WidgetText::from(label).into_galley(ui, Some(egui::TextWrapMode::Extend), f32::INFINITY, egui::TextStyle::Button);
    let (rect, resp) = ui.allocate_exact_size(vec2(g.size().x + 26.0, 30.0), if enabled { Sense::click() } else { Sense::hover() });
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, enabled, on, text));
    let p = ui.painter();
    let fg = if enabled { ink() } else { dim() };
    let solid = on != resp.is_pointer_button_down_on();
    if solid {
        p.rect_filled(rect, 15.0, fg);
    } else if enabled && resp.hovered() {
        p.rect_filled(rect, 15.0, row_hover());
    }
    p.rect_stroke(rect, 15.0, Stroke::new(1.2, fg), egui::StrokeKind::Inside);
    p.galley_with_override_text_color(rect.center() - g.size() / 2.0, g, if solid { bg() } else { fg });
    focus_ring(p, &resp, rect, 15.0);
    resp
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
    let slot = ui.painter().add(egui::Shape::Noop);
    let line = ui.horizontal(|ui| {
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
        focus_ring(p, &resp, rect, 3.0);
        // Finished items turn grey; their checkbox stays filled.
        let l = ui.add(egui::Label::new(RichText::new(label.to_uppercase()).monospace().size(T_BODY).color(if *on && !current { caption_ink() } else { ink() })).wrap().sense(Sense::click()));
        l.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, current, label));
        focus_ring(ui.painter(), &l, l.rect.expand(1.0), 4.0);
        let down = l.is_pointer_button_down_on();
        out.1 = l.on_hover_cursor(egui::CursorIcon::PointingHand).clicked();
        down
    });
    let r = Rect::from_min_size(line.response.rect.min, vec2(ui.available_width(), line.response.rect.height())).expand2(vec2(4.0, 2.0));
    let fill = if line.inner { faint() } else if current || ui.rect_contains_pointer(r) { row_hover() } else { Color32::TRANSPARENT };
    ui.painter().set(slot, egui::Shape::rect_filled(r, 8.0, fill));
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
    // In the collapsed rail (a row) the buttons are only as wide as they need to be.
    let w = if ui.layout().is_horizontal() { 60.0 } else { ui.available_width() };
    let (outer, resp) = ui.allocate_exact_size(vec2(w, 62.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, tip));
    let r = Rect::from_center_size(outer.center(), vec2(44.0, 44.0));
    let p = ui.painter();
    if active {
        p.rect_filled(r, 5.0, ink());
    } else {
        p.rect_stroke(r, 5.0, Stroke::new(1.2, if resp.hovered() { ink() } else { dim() }), egui::StrokeKind::Inside);
    }
    if resp.hovered() && !active {
        p.rect_filled(r.shrink(1.0), 5.0, row_hover());
    }
    focus_ring(p, &resp, r, 5.0);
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
