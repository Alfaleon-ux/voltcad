//! The shared "hub" layout used by Learning, Settings, Feedback and Donate: numbered cards, bracket chips,
//! the vertical rail with bracket-corner icon buttons, underlined text tabs, the Voltå card with a speech
//! bubble and the footer. Written once so the four screens can't drift apart.

use crate::dots;
use crate::mascot::{self, Mood};
use crate::theme::*;
use egui::{pos2, vec2, Align2, Color32, CornerRadius, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui};

/// What the search field holds, for the red underlines. `jump` = scroll to the first match drawn next.
#[derive(Clone, Default)]
struct Search {
    q: Vec<char>,
    jump: bool,
}

fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

fn search_id() -> egui::Id {
    egui::Id::unique("hub-search")
}

/// Call once per frame, before any hub widget. One letter marks nothing.
pub fn set_search(ctx: &egui::Context, text: &str) {
    let q: Vec<char> = text.trim().chars().map(fold).collect();
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Search>(search_id()).q = if q.len() > 1 { q } else { Vec::new() });
}

pub fn set_jump(ctx: &egui::Context, on: bool) {
    ctx.data_mut(|d| d.get_temp_mut_or_default::<Search>(search_id()).jump = on);
}

/// Is a jump still waiting for its match?
pub fn jumping(ctx: &egui::Context) -> bool {
    ctx.data(|d| d.get_temp::<Search>(search_id())).is_some_and(|s| s.jump)
}

/// Where each match of `q` (already folded) starts in `text`, in characters. Matches don't overlap.
fn matches(text: &str, q: &[char]) -> Vec<usize> {
    let t: Vec<char> = text.chars().map(fold).collect();
    let mut out = Vec::new();
    let mut i = 0;
    while !q.is_empty() && i + q.len() <= t.len() {
        if t[i..i + q.len()] == *q {
            out.push(i);
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

/// Red underline below the search matches in a text drawn at `at`.
pub(crate) fn underline(ui: &Ui, at: Pos2, g: &egui::Galley) {
    let Some(s) = ui.ctx().data(|d| d.get_temp::<Search>(search_id())).filter(|s| !s.q.is_empty()) else { return };
    let found = matches(g.text(), &s.q);
    for &i in &found {
        // Letter by letter, so a match can run over a line break.
        for c in i..i + s.q.len() {
            let a = g.pos_from_cursor(egui::text::CCursor::new(c)).translate(at.to_vec2());
            let b = g.pos_from_cursor(egui::text::CCursor::new(c + 1)).translate(at.to_vec2());
            if b.top() <= a.top() + 1.0 {
                ui.painter().line_segment([a.left_bottom(), pos2(b.left(), a.bottom())], Stroke::new(2.0, ACCENT));
            }
        }
    }
    if s.jump && let Some(&i) = found.first() {
        ui.scroll_to_rect(g.pos_from_cursor(egui::text::CCursor::new(i)).translate(at.to_vec2()), Some(egui::Align::Center));
        set_jump(ui.ctx(), false);
    }
}

/// Wrapped text whose search matches are underlined.
pub fn text(ui: &mut Ui, rt: RichText) -> egui::Response {
    let label = egui::Label::new(rt).wrap();
    if ui.ctx().data(|d| d.get_temp::<Search>(search_id())).is_none_or(|s| s.q.is_empty()) {
        return ui.add(label);
    }
    let (at, g, r) = label.layout_in_ui(ui);
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, g.text()));
    ui.painter().galley(at, g.clone(), ink());
    underline(ui, at, &g);
    r
}

/// Small grey explanation under a group of rows.
pub fn note(ui: &mut Ui, body: &str) {
    text(ui, RichText::new(body).size(T_BODY).color(dim()));
}

/// The red dot left of a setting that isn't applied yet.
fn changed_dot(ui: &Ui, row: Rect, changed: bool) {
    if changed {
        ui.painter().circle_filled(pos2(row.left() - 10.0, row.center().y), 3.0, ACCENT);
    }
}

fn spoken(label: &str, changed: bool) -> String {
    if changed { format!("{label}, not applied yet") } else { label.to_string() }
}

/// A hairline-bordered block, like the hub cards but without a header.
pub fn frame<R>(ui: &mut Ui, margin: i8, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::NONE
        .stroke(Stroke::new(HAIRLINE, dim()))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(egui::Margin::same(margin))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
}

/// Numbered card: `01 // TITLE`, a hairline rule, then the content.
pub fn card<R>(ui: &mut Ui, n: usize, title: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    card_with(ui, n, title, "", add)
}

/// A card with a grey caption at the right of its header.
pub fn card_with<R>(ui: &mut Ui, n: usize, title: &str, caption: &str, add: impl FnOnce(&mut Ui) -> R) -> R {
    egui::Frame::NONE
        .stroke(Stroke::new(HAIRLINE, dim()))
        .corner_radius(CornerRadius::same(CARD_RADIUS))
        .inner_margin(egui::Margin { left: L as i8, right: L as i8, top: M as i8, bottom: L as i8 })
        .show(ui, |ui| {
            let w = ui.available_width();
            ui.set_width(w);
            let side = ui.painter().layout_no_wrap(caption.to_uppercase(), FontId::monospace(T_CAPTION), caption_ink());
            let room = if caption.is_empty() { w } else { w - side.size().x - 16.0 };
            let head = ui.horizontal_top(|ui| {
                ui.set_max_width(room);
                dots::label(ui, 2.6, &format!("{n:02}"), &format!("Card {n}"));
                ui.vertical(|ui| text(ui, RichText::new(format!("// {}", title.to_uppercase())).monospace().size(T_HEAD).strong().color(ink()).extra_letter_spacing(0.4))).inner
            });
            if !caption.is_empty() {
                let r = head.inner.rect;
                ui.painter().galley(pos2(head.response.rect.left() + w - side.size().x, r.center().y - side.size().y / 2.0), side, caption_ink());
            }
            ui.add_space(3.0);
            let r = ui.cursor();
            ui.painter().line_segment([r.left_top(), pos2(r.left() + w, r.top())], Stroke::new(HAIRLINE, dim()));
            ui.add_space(M);
            add(ui)
        })
        .inner
}

/// Page header: the title in dots on a halftone, with a caption below it.
pub fn hero(ui: &mut Ui, title: &str, caption: &str) {
    hero_with(ui, title, caption, |_| {});
}

/// A hero with more below its caption.
pub fn hero_with(ui: &mut Ui, title: &str, caption: &str, add: impl FnOnce(&mut Ui)) {
    let slot = ui.painter().add(egui::Shape::Noop);
    let r = frame(ui, L as i8, |ui| {
        let pitch = (ui.available_width() / dots::size(1.0, title).x).min(5.0);
        dots::label(ui, pitch, title, title);
        ui.add_space(XS);
        ui.add(egui::Label::new(RichText::new(caption.to_uppercase()).monospace().size(T_CAPTION).color(caption_ink())).wrap());
        add(ui);
    });
    ui.painter().set(slot, dots::halftone(r.response.rect));
}

/// Width of one of `n` tiles side by side in this Ui; a tile is PHI times as wide as it is high.
pub fn tile_width(ui: &Ui, n: usize) -> f32 {
    ((ui.available_width() - M * (n - 1) as f32) / n as f32).floor()
}

/// Clickable hairline tile of golden proportion; the caller draws its content into the rect.
pub fn tile(ui: &mut Ui, width: f32, spoken: &str) -> (Rect, egui::Response) {
    let (r, resp) = ui.allocate_exact_size(vec2(width, (width / PHI).round()), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, spoken));
    let p = ui.painter();
    let hot = resp.hovered() || resp.has_focus();
    if hot {
        p.rect_filled(r, 8.0, row_hover());
    }
    p.rect_stroke(r, 8.0, Stroke::new(1.0, if hot { ink() } else { faint() }), egui::StrokeKind::Inside);
    focus_ring(p, &resp, r, 8.0);
    (r, resp.on_hover_cursor(egui::CursorIcon::PointingHand))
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

/// Stepped slider: the value in brackets right of the track, a tick label under every stop. Double-click
/// goes back to stop `default`.
pub fn step_slider(ui: &mut Ui, idx: &mut usize, ticks: &[&str], unit: &str, label: &str, default: usize) -> bool {
    const BOX: f32 = 82.0;
    let w = (ui.available_width() - BOX).max(90.0);
    let n = ticks.len();
    let mut v = *idx as f32 / (n - 1) as f32;
    let mut changed = false;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 0.0;
        changed = track(ui, &mut v, n, w, label, default as f32 / (n - 1) as f32);
        *idx = (v * (n - 1) as f32).round() as usize;
        let (r, _) = ui.allocate_exact_size(vec2(BOX, 24.0), Sense::hover());
        ui.painter().text(r.right_center(), Align2::RIGHT_CENTER, format!("[ {}{unit} ]", ticks[*idx]), FontId::monospace(T_BODY), ink());
    });
    let (r, _) = ui.allocate_exact_size(vec2(w, 12.0), Sense::hover());
    let thumb = ((w - 8.0) / n as f32).min(64.0);
    for (k, t) in ticks.iter().enumerate() {
        let x = egui::lerp(r.left() + 4.0 + thumb / 2.0..=r.right() - 4.0 - thumb / 2.0, k as f32 / (n - 1) as f32);
        ui.painter().text(pos2(x, r.center().y), Align2::CENTER_CENTER, t, FontId::monospace(T_CAPTION), if k == *idx { ink() } else { caption_ink() });
    }
    changed
}

/// A setting on a pill track: caption, track, `[ 0.10 ms ]`. `v` is the position 0..1.
pub fn slider_row(ui: &mut Ui, cap: &str, v: &mut f32, value: impl Fn(f32) -> String, reset: f32, changed: bool) -> bool {
    let mut moved = false;
    let narrow = ui.available_width() < 520.0;
    let track_w = if narrow { (ui.available_width() - 104.0).clamp(110.0, 240.0) } else { 240.0 };
    if narrow {
        ui.vertical(|ui| {
            caption(ui, cap, changed);
            ui.horizontal(|ui| {
                moved = track(ui, v, 0, track_w, cap, reset);
                ui.label(RichText::new(format!("[ {} ]", value(*v))).monospace().size(T_BODY).color(ink()));
            });
        });
    } else {
        ui.horizontal_wrapped(|ui| {
            caption(ui, cap, changed);
            moved = track(ui, v, 0, track_w, cap, reset);
            ui.label(RichText::new(format!("[ {} ]", value(*v))).monospace().size(T_BODY).color(ink()));
        });
    }
    ui.add_space(XS);
    moved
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
    p.galley_with_override_text_color(at, g.clone(), fg);
    underline(ui, at, &g);
    if !sub.is_empty() {
        p.text(at + vec2(0.0, below + 1.0), Align2::LEFT_TOP, sub, FontId::monospace(T_CAPTION), sub_fg);
    }
    focus_ring(p, &resp, rect.shrink(2.0), 6.0);
    resp.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// `PROGRESS 3/8 · 38 %` with a thin bar.
pub fn progress(ui: &mut Ui, done: usize, total: usize) {
    let f = if total == 0 { 0.0 } else { done as f32 / total as f32 };
    ui.horizontal(|ui| {
        ui.label(RichText::new(format!("PROGRESS {done}/{total}")).monospace().size(T_CAPTION).color(caption_ink()));
        let pct = format!("{:.0}%", f * 100.0);
        dots::label(ui, 2.0, &pct, &pct);
    });
    let (r, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 3.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::ProgressIndicator, true, format!("{done} of {total} complete")));
    ui.painter().rect_filled(r, 1.5, sep());
    ui.painter().rect_filled(Rect::from_min_size(r.min, vec2(r.width() * f, r.height())), 1.5, ink());
}

/// Empty state: Voltå and one line in caps.
pub fn empty(ui: &mut Ui, text: &str) {
    ui.add_space(S);
    let cell = 4.0;
    let (r, _) = ui.allocate_exact_size(vec2(ui.available_width(), mascot::size(cell).y + 8.0), Sense::hover());
    mascot::draw(ui.painter(), pos2(r.center().x - mascot::size(cell).x / 2.0, r.top() + 4.0), cell, Mood::Sleepy, 0.0, false);
    ui.vertical_centered(|ui| ui.add(egui::Label::new(RichText::new(text.to_uppercase()).monospace().size(T_BODY).color(caption_ink())).wrap()));
    ui.add_space(S);
}

/// Single-choice chip in the bracket style: `[● 2.50 mm]` when chosen, `[ 2.50 mm ]` otherwise. Hover
/// brightens the brackets, pressing inverts it.
fn chip(ui: &mut Ui, label: &str, on: bool, sense: Sense) -> egui::Response {
    let layout = |ui: &Ui, edge: Color32, text: Color32| {
        let mut job = egui::text::LayoutJob::default();
        let (a, b) = if on { ("[● ", "]") } else { ("[ ", " ]") };
        for (t, c) in [(a, edge), (label, text), (b, edge)] {
            job.append(t, 0.0, egui::TextFormat::simple(FontId::monospace(T_BODY), c));
        }
        ui.painter().layout_job(job)
    };
    let rest = if on { ink() } else { dim() };
    let g = layout(ui, rest, rest);
    let (rect, r) = ui.allocate_exact_size(g.size() + vec2(0.0, 4.0), sense);
    let g = if r.is_pointer_button_down_on() {
        ui.painter().rect_filled(rect.expand2(vec2(2.0, 0.0)), 4.0, ink());
        layout(ui, bg(), bg())
    } else if r.hovered() {
        layout(ui, ink(), rest)
    } else {
        g
    };
    let at = rect.min + vec2(0.0, 2.0);
    ui.painter().galley(at, g.clone(), ink());
    underline(ui, at, &g);
    r.widget_info(|| egui::WidgetInfo::selected(egui::Role::RadioButton, true, on, label));
    r.on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// A bracketed button on its own, e.g. `[ W ]` for a shortcut.
pub fn bracket_button(ui: &mut Ui, label: &str, name: &str) -> egui::Response {
    let r = chip(ui, label, false, Sense::click());
    r.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, name));
    focus_ring(ui.painter(), &r, r.rect, 4.0);
    r
}

/// A row: caption on the left in caps, chips after it. The chips are one focus stop; left and right arrows
/// change the choice. Returns the index picked this frame.
pub fn chip_row(ui: &mut Ui, cap: &str, labels: &[&str], current: usize, changed: bool) -> Option<usize> {
    let mut picked = None;
    setting(ui, cap, changed, |ui| {
        let mut area = Rect::NOTHING;
        for (k, l) in labels.iter().enumerate() {
            let r = chip(ui, l, k == current, Sense::CLICK);
            area = area.union(r.rect);
            if r.clicked() {
                picked = Some(k);
            }
        }
        let row = ui.interact(area, ui.make_persistent_id(("chips", cap)), Sense::focusable_noninteractive());
        if picked.is_some() {
            row.request_focus();
        }
        if row.has_focus() {
            ui.memory_mut(|m| m.set_focus_lock_filter(row.id, egui::EventFilter { horizontal_arrows: true, ..Default::default() }));
            let d = ui.input(|i| i.num_presses(egui::Key::ArrowRight) as isize - i.num_presses(egui::Key::ArrowLeft) as isize);
            let k = current.saturating_add_signed(d).min(labels.len().saturating_sub(1));
            if k != current {
                picked = Some(k);
            }
        }
        row.widget_info(|| egui::WidgetInfo::labeled(egui::Role::RadioGroup, true, format!("{}: {}", spoken(cap, changed), labels.get(current).unwrap_or(&""))));
        focus_ring(ui.painter(), &row, area.expand(1.0), 4.0);
    });
    ui.add_space(XS);
    picked
}

/// A row of controls right of its caption; stacks vertically on narrow screens.
pub fn setting(ui: &mut Ui, cap: &str, changed: bool, body: impl FnOnce(&mut Ui)) {
    if ui.available_width() < 520.0 {
        ui.vertical(|ui| {
            caption(ui, cap, changed);
            ui.horizontal_wrapped(body);
        });
    } else {
        ui.horizontal_top(|ui| {
            caption(ui, cap, changed);
            ui.horizontal_wrapped(body);
        });
    }
}

/// Caption of a settings row, with a red dot while its change isn't applied.
pub fn caption(ui: &mut Ui, text: &str, changed: bool) {
    let g = ui.painter().layout_no_wrap(format!("{}:", text.to_uppercase()), FontId::monospace(T_BODY), ink());
    let min_col = if ui.available_width() < 520.0 { g.size().x } else { g.size().x.max(230.0) };
    let (r, resp) = ui.allocate_exact_size(vec2(min_col.min(ui.available_width()), 20.0), Sense::hover());
    let at = pos2(r.left(), r.center().y - g.size().y / 2.0);
    ui.painter().galley(at, g.clone(), ink());
    underline(ui, at, &g);
    changed_dot(ui, r, changed);
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, spoken(text, changed)));
}

/// One-line text setting; `was` is its applied value.
pub fn text_row(ui: &mut Ui, cap: &str, v: &mut String, was: &str) {
    let narrow = ui.available_width() < 520.0;
    let w = if narrow { ui.available_width().min(280.0) } else { 260.0 };
    if narrow {
        ui.vertical(|ui| {
            caption(ui, cap, v != was);
            let r = ui.add(egui::TextEdit::singleline(v).char_limit(60).desired_width(w));
            focus_ring(ui.painter(), &r, r.rect, 4.0);
        });
    } else {
        ui.horizontal_wrapped(|ui| {
            caption(ui, cap, v != was);
            let r = ui.add(egui::TextEdit::singleline(v).char_limit(60).desired_width(w));
            focus_ring(ui.painter(), &r, r.rect, 4.0);
        });
    }
    ui.add_space(XS);
}

/// The 18 px box: filled with a tick when on.
fn check_box(p: &egui::Painter, slot: Rect, on: bool, down: bool) {
    let r = Rect::from_center_size(slot.center(), vec2(18.0, 18.0));
    if on {
        p.rect_filled(r, 4.0, if down { dim() } else { ink() });
        p.line_segment([r.min + vec2(4.0, 9.5), r.min + vec2(7.5, 13.0)], Stroke::new(2.0, bg()));
        p.line_segment([r.min + vec2(7.5, 13.0), r.min + vec2(14.0, 5.0)], Stroke::new(2.0, bg()));
    } else {
        if down {
            p.rect_filled(r, 4.0, dim());
        }
        p.rect_stroke(r, 4.0, Stroke::new(HAIRLINE, ink()), egui::StrokeKind::Inside);
    }
}

/// Square checkbox; its label is part of the button. `was` is the applied value of a setting.
pub fn check_row(ui: &mut Ui, on: &mut bool, label: &str, was: Option<bool>) -> bool {
    let g = ui.painter().layout_no_wrap(label.to_uppercase(), FontId::monospace(T_BODY), ink());
    let (rect, resp) = ui.allocate_exact_size(vec2(28.0 + g.size().x, 22.0), Sense::click());
    if resp.hovered() {
        ui.painter().rect_filled(rect.expand2(vec2(4.0, 1.0)), 6.0, row_hover());
    }
    if resp.clicked() {
        *on = !*on;
    }
    let changed = was.is_some_and(|w| w != *on);
    check_box(ui.painter(), Rect::from_min_size(rect.min, vec2(20.0, 22.0)), *on, resp.is_pointer_button_down_on());
    let at = pos2(rect.left() + 28.0, rect.center().y - g.size().y / 2.0);
    ui.painter().galley(at, g.clone(), ink());
    underline(ui, at, &g);
    changed_dot(ui, rect, changed);
    focus_ring(ui.painter(), &resp, rect, 4.0);
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, spoken(label, changed)));
    let clicked = resp.clicked();
    resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    clicked
}

/// Underlined text tabs (in rows of four). Returns true when the tab changed.
pub fn tabs(ui: &mut Ui, names: &[&str], idx: &mut usize) -> bool {
    let mut changed = false;
    let mut line = None;
    let origin = ui.cursor().min;
    let size = if names.len() > 4 { 13.5 } else { 14.5 };
    for (row, chunk) in names.chunks(4).enumerate() {
        if row > 0 {
            ui.add_space(S);
        }
        ui.horizontal(|ui| {
            // Closer together in the narrow drawer, where four tabs would push the panel wider.
            ui.spacing_mut().item_spacing.x = if ui.available_width() < 380.0 { 12.0 } else { 22.0 };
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
    ui.add_space(S);
    let r = ui.cursor();
    ui.painter().line_segment([pos2(r.left(), r.top()), pos2(r.left() + ui.available_width(), r.top())], Stroke::new(1.0, sep()));
    ui.add_space(M);
    changed
}

/// Outlined pill button, like the right panel's action buttons.
pub fn pill(ui: &mut Ui, text: &str, enabled: bool) -> egui::Response {
    pill_on(ui, text, enabled, false)
}

/// A pill that is off for a reason, shown when pointed at.
pub fn pill_why(ui: &mut Ui, text: &str, why: Option<&str>) -> egui::Response {
    let r = pill(ui, text, why.is_none());
    match why {
        Some(w) => r.on_hover_text(w),
        None => r,
    }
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
    let fg = if enabled { ink() } else { ink().gamma_multiply(0.4) };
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
        ui.label(RichText::new("VOLTCAD // ELECTRICAL INDUSTRIES STANDARD CAD").monospace().size(T_CAPTION).color(dim()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new("© 2026").monospace().size(T_CAPTION).color(dim())));
    });
    ui.add_space(S);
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
        check_box(p, rect, *on, resp.is_pointer_button_down_on());
        resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::CheckBox, true, *on, format!("Completed: {label}")));
        if resp.clicked() {
            *on = !*on;
            out.0 = true;
        }
        focus_ring(p, &resp, rect, 3.0);
        // Finished items turn grey; their checkbox stays filled.
        let color = if *on && !current { caption_ink() } else { ink() };
        let (at, g, l) = egui::Label::new(RichText::new(label.to_uppercase()).monospace().size(T_BODY).color(color)).wrap().sense(Sense::click()).layout_in_ui(ui);
        ui.painter().galley(at, g.clone(), color);
        underline(ui, at, &g);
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
    ui.add_space(XS);
    let r = ui.cursor();
    ui.painter().line_segment([pos2(r.left(), r.top()), pos2(r.left() + ui.available_width(), r.top())], Stroke::new(1.0, sep()));
    ui.add_space(S);
    ui.horizontal(|ui| {
        ui.label(RichText::new("VOLTCAD // ELECTRICAL INDUSTRIES STANDARD CAD").monospace().size(T_CAPTION).color(dim()));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| ui.label(RichText::new("© 2026").monospace().size(T_CAPTION).color(dim())));
    });
}

/// Rail icons, in rail order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RailIcon {
    Home,
    Book,
    Chip,
    Diagram,
    Warning,
    Checklist,
    Glossary,
    Bookmark,
    Gear,
    Feedback,
    Heart,
    Back,
}

pub const RAIL: [(RailIcon, &str); 12] = [
    (RailIcon::Home, "Home: new, open, recent projects"),
    (RailIcon::Book, "Learning: lessons"),
    (RailIcon::Chip, "Components: study a part"),
    (RailIcon::Diagram, "Circuits"),
    (RailIcon::Warning, "Faults: learning from events"),
    (RailIcon::Checklist, "Quiz"),
    (RailIcon::Glossary, "Glossary: ANSI codes and terms"),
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
        RailIcon::Home => {
            p.add(egui::Shape::line(vec![v(-11.0, 0.0), v(0.0, -10.0), v(11.0, 0.0)], s));
            p.add(egui::Shape::line(vec![v(-7.5, -2.0), v(-7.5, 9.5), v(7.5, 9.5), v(7.5, -2.0)], s));
            p.add(egui::Shape::line(vec![v(-2.5, 9.5), v(-2.5, 3.0), v(2.5, 3.0), v(2.5, 9.5)], s));
        }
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
        RailIcon::Glossary => {
            p.circle_stroke(v(-2.5, -2.5), 7.0, s);
            p.line_segment([v(2.5, 2.5), v(10.0, 10.0)], Stroke::new(2.4, col));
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
                    v(x * 0.56, y * 0.56 - 1.0)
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

/// Height of one of a rail's `n` buttons: a little less than normal where the window is low.
pub fn rail_cell(ui: &Ui, n: usize) -> f32 {
    ((ui.max_rect().height() - S) / n as f32 - ui.spacing().item_spacing.y).clamp(36.0, 62.0)
}

/// One rail button: rounded square, corner brackets, filled when active. The tip is its VoiceOver label.
pub fn rail_button(ui: &mut Ui, icon: RailIcon, active: bool, tip: &str) -> egui::Response {
    // In the collapsed rail (a row) the buttons are only as wide as they need to be.
    let (w, h) = if ui.layout().is_horizontal() { (60.0, 62.0) } else { (ui.available_width(), rail_cell(ui, RAIL.len())) };
    let (outer, resp) = ui.allocate_exact_size(vec2(w, h), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::selected(egui::Role::Button, true, active, tip));
    let r = Rect::from_center_size(outer.center(), egui::Vec2::splat((h - 12.0).clamp(24.0, 44.0)));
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
    let b = r.expand(5.0);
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
    let font = FontId::monospace(T_BODY);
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
    text(ui, RichText::new(format!("{}:", head.to_uppercase())).monospace().size(T_BODY).color(ink()).strong());
    text(ui, RichText::new(body).monospace().size(T_BODY).color(ink()));
    ui.add_space(S);
}

/// A source line: the citation, and when it has a page, a link that opens it in the browser.
pub fn source(ui: &mut Ui, cite: &str, url: &str) {
    let rt = RichText::new(cite).monospace().size(T_CAPTION).color(caption_ink());
    if url.is_empty() {
        text(ui, rt);
    } else if ui.add(egui::Link::new(rt)).on_hover_text(url).on_hover_cursor(egui::CursorIcon::PointingHand).clicked() {
        crate::platform::get().open_url(url);
    }
}

/// Small filled tag pill, e.g. the case id.
pub fn tag(ui: &mut Ui, text: &str) {
    let galley = ui.painter().layout_no_wrap(text.to_string(), FontId::monospace(T_HEAD), bg());
    let (r, _) = ui.allocate_exact_size(galley.size() + vec2(18.0, 12.0), Sense::hover());
    ui.painter().rect_filled(r, 5.0, ink());
    ui.painter().galley(r.min + vec2(9.0, 6.0), galley, bg());
}

/// Centred title text in the chrome row.
pub fn title_text(p: &egui::Painter, rect: Rect, text: &str) {
    p.text(rect.center(), Align2::CENTER_CENTER, text, FontId::monospace(T_HEAD), ink());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn search_matches_ignore_case_and_do_not_overlap() {
        let q = |s: &str| s.chars().map(fold).collect::<Vec<_>>();
        assert_eq!(matches("Show Voltå, VOLTÅ", &q("voltå")), [5, 12]);
        assert_eq!(matches("aaaa", &q("aa")), [0, 2]);
        assert!(matches("abc", &q("abcd")).is_empty() && matches("abc", &[]).is_empty());
    }

    #[test]
    fn slider_steps_with_arrows_and_resets_on_double_click() {
        use egui::{Event, Key, Modifiers};
        let ctx = egui::Context::default();
        let (mut v, mut time) = (0.5f32, 0.0);
        let mut frame = |v: &mut f32, mut events: Vec<Event>, modifiers: Modifiers| {
            time += 0.02;
            events.insert(0, Event::ModifiersChanged(modifiers));
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 100.0))), time: Some(time), events, ..Default::default() };
            ctx.run_ui(input, |ui| {
                track(ui, v, 0, 200.0, "Test", 0.25);
            }).textures_delta.clear();
        };
        let button = |pressed| Event::PointerButton { pos: pos2(100.0, 12.0), button: egui::PointerButton::Primary, pressed, modifiers: Modifiers::NONE };
        frame(&mut v, vec![], Modifiers::NONE);
        for e in [Event::PointerMoved(pos2(100.0, 12.0)), button(true), button(false)] {
            frame(&mut v, vec![e], Modifiers::NONE);
        }
        let start = v;
        let mut key = |v: &mut f32, key, modifiers| {
            frame(v, vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers }], modifiers);
            frame(v, vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers }], modifiers);
        };
        key(&mut v, Key::ArrowRight, Modifiers::NONE);
        assert!((v - start - 0.01).abs() < 1e-4, "{start} -> {v}");
        key(&mut v, Key::ArrowLeft, Modifiers::SHIFT);
        assert!((v - start + 0.09).abs() < 1e-4, "{start} -> {v}");
        // Long enough after the first click not to count as a triple one.
        (0..40).for_each(|_| frame(&mut v, vec![], Modifiers::NONE));
        for e in [button(true), button(false), button(true), button(false)] {
            frame(&mut v, vec![e], Modifiers::NONE);
        }
        assert_eq!(v, 0.25, "double-click goes back to the default");
    }
}
