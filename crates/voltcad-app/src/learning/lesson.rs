//! The Lessons page of the Learning hub: a hero with the lesson number in dots, "what it is" tiles, the wiring
//! as chip flows, one tile per fault, and a closing strip. All text goes through `hub::text` or a hand-made
//! galley with `hub::underline`, so the search keeps marking matches.

use crate::app::VoltApp;
use crate::hub;
use crate::hubs::{HubKind, LearnView};
use crate::mascot::{self, Mood};
use crate::theme::*;
use egui::{pos2, vec2, Align, FontId, Galley, Painter, Pos2, Rect, RichText, Sense, Shape, Stroke, StrokeKind, Ui};
use std::sync::Arc;
use voltcad_core::lessons::{self, lessons, Lesson};

/// 5 x 7 dot-matrix digits, one byte per row (the left dot is bit 4).
const DIGITS: [[u8; 7]; 10] = [
    [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
    [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
    [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
    [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
    [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
    [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
    [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
    [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
    [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
];
const PITCH: f32 = 8.0;
const LEVELS: [&str; 3] = ["JUNIOR", "TECHNICIAN", "SENIOR"];
/// Space between the page's cards.
const GAP: f32 = 24.0;
/// Width of the column with the step circles.
const STEP_COL: f32 = 40.0;
const ARROW: f32 = 24.0;

#[derive(Clone, Copy)]
enum Act {
    Quiz,
    Step(isize),
}

fn dot_number(p: &Painter, at: Pos2, n: usize) {
    for (k, ch) in format!("{n:02}").chars().enumerate() {
        for (r, bits) in DIGITS[ch.to_digit(10).unwrap_or(0) as usize].iter().enumerate() {
            for c in 0..5 {
                let lit = bits >> (4 - c) & 1 == 1;
                let centre = at + vec2(((k * 6 + c) as f32 + 0.5) * PITCH, (r as f32 + 0.5) * PITCH);
                p.circle_filled(centre, PITCH * 0.36, if lit { ink() } else { faint().gamma_multiply(0.7) });
            }
        }
    }
}

/// Halftone dots that fade out to the left of the hero's right edge.
fn halftone(rect: Rect) -> Shape {
    let (pitch, span) = (10.0, (rect.width() * 0.5).min(380.0));
    let mut dots = Vec::new();
    let mut row = 0;
    let mut y = rect.top() + 12.0;
    while y < rect.bottom() - 8.0 {
        let mut x = rect.right() - 12.0 - if row % 2 == 1 { pitch / 2.0 } else { 0.0 };
        while x > rect.right() - span {
            let k = ((x - (rect.right() - span)) / span).clamp(0.0, 1.0);
            dots.push(Shape::circle_filled(pos2(x, y), 3.6 * k * k, faint().gamma_multiply(0.55)));
            x -= pitch;
        }
        y += pitch / 2.0;
        row += 1;
    }
    Shape::Vec(dots)
}

/// Small filled tag.
fn tag(ui: &mut Ui, text: &str) {
    let g = ui.painter().layout_no_wrap(text.to_string(), FontId::monospace(11.5), bg());
    let (r, resp) = ui.allocate_exact_size(g.size() + vec2(14.0, 6.0), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, text));
    ui.painter().rect_filled(r, 5.0, ink());
    ui.painter().galley(r.center() - g.size() / 2.0, g, bg());
}

/// A hairline-bordered block, like the hub cards but without a header.
fn frame<R>(ui: &mut Ui, margin: i8, add: impl FnOnce(&mut Ui) -> R) -> egui::InnerResponse<R> {
    egui::Frame::NONE
        .stroke(Stroke::new(HAIRLINE, dim()))
        .corner_radius(egui::CornerRadius::same(CARD_RADIUS))
        .inner_margin(egui::Margin::same(margin))
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            add(ui)
        })
}

/// The text of a tile or chip laid out by hand: wraps only between words.
fn layout(ui: &Ui, text: &str, size: f32, width: f32) -> Arc<Galley> {
    ui.painter().layout(text.to_string(), FontId::monospace(size), ink(), width)
}

/// Small plus of dots, the bullet of a tile.
fn bullet(p: &Painter, c: Pos2) {
    for d in [vec2(0.0, 0.0), vec2(3.5, 0.0), vec2(-3.5, 0.0), vec2(0.0, 3.5), vec2(0.0, -3.5)] {
        p.circle_filled(c + d, 1.2, ink());
    }
}

/// Entries as hairline tiles in 1 or 2 columns; a row of tiles is as tall as its tallest.
fn tiles(ui: &mut Ui, cols: &[(&str, &[String])]) {
    const GAP: f32 = 16.0;
    const PAD: f32 = 12.0;
    let w = ui.available_width();
    let cw = (w - GAP * (cols.len() - 1) as f32) / cols.len() as f32;
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        let at = |r: Rect, k: usize| r.min + vec2(k as f32 * (cw + GAP), 0.0);
        let caps: Vec<_> = cols.iter().map(|c| ui.painter().layout_no_wrap(c.0.to_string(), FontId::monospace(T_CAPTION), caption_ink())).collect();
        let (r, _) = ui.allocate_exact_size(vec2(w, caps[0].size().y), Sense::hover());
        for (k, g) in caps.into_iter().enumerate() {
            ui.painter().galley(at(r, k), g, caption_ink());
        }
        for row in 0..cols.iter().map(|c| c.1.len()).max().unwrap_or(0) {
            let gs: Vec<_> = cols.iter().map(|c| c.1.get(row).map(|t| layout(ui, t, 13.0, cw - 2.0 * PAD - 16.0))).collect();
            let h = gs.iter().flatten().map(|g| g.size().y).fold(0.0, f32::max) + 20.0;
            let (r, resp) = ui.allocate_exact_size(vec2(w, h), Sense::hover());
            resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, gs.iter().flatten().map(|g| g.text()).collect::<Vec<_>>().join(". ")));
            for (k, g) in gs.into_iter().enumerate().filter_map(|(k, g)| Some((k, g?))) {
                let tile = Rect::from_min_size(at(r, k), vec2(cw, h));
                ui.painter().rect_stroke(tile, 8.0, Stroke::new(1.0, faint()), StrokeKind::Inside);
                bullet(ui.painter(), pos2(tile.left() + PAD + 3.5, tile.top() + 10.0 + g.rows[0].height() / 2.0));
                let text = tile.min + vec2(PAD + 16.0, 10.0);
                ui.painter().galley(text, g.clone(), ink());
                hub::underline(ui, text, &g);
            }
        }
    });
}

/// `A → B → C` as outlined chips joined by arrows, wrapping to new lines between chips.
fn flow(ui: &mut Ui, parts: &[&str]) {
    const PAD: (f32, f32) = (10.0, 5.0);
    let w = ui.available_width();
    let gs: Vec<_> = parts.iter().map(|t| layout(ui, t, 12.5, w - ARROW - 2.0 * PAD.0)).collect();
    let (mut at, mut row_h) = (Pos2::ZERO, 0.0f32);
    let spots: Vec<Rect> = gs
        .iter()
        .enumerate()
        .map(|(k, g)| {
            let (cw, ch) = (g.size().x + 2.0 * PAD.0, g.size().y + 2.0 * PAD.1);
            let unit = cw + if k + 1 < gs.len() { ARROW } else { 0.0 };
            if at.x > 0.0 && at.x + unit > w {
                at = pos2(0.0, at.y + row_h + 8.0);
                row_h = 0.0;
            }
            let r = Rect::from_min_size(at, vec2(cw, ch));
            at.x += unit;
            row_h = row_h.max(ch);
            r
        })
        .collect();
    let (area, resp) = ui.allocate_exact_size(vec2(w, at.y + row_h), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, parts.join(", then ")));
    let p = ui.painter();
    for (k, (g, r)) in gs.into_iter().zip(&spots).enumerate() {
        let r = r.translate(area.min.to_vec2());
        p.rect_stroke(r, 6.0, Stroke::new(1.2, dim()), StrokeKind::Inside);
        let text = r.min + vec2(PAD.0, PAD.1);
        p.galley(text, g.clone(), ink());
        hub::underline(ui, text, &g);
        if k + 1 < spots.len() {
            let (a, b) = (pos2(r.right() + 5.0, r.center().y), pos2(r.right() + ARROW - 5.0, r.center().y));
            let s = Stroke::new(1.2, dim());
            p.line_segment([a, b], s);
            p.line_segment([b + vec2(-4.5, -4.0), b], s);
            p.line_segment([b + vec2(-4.5, 4.0), b], s);
        }
    }
}

/// One wiring step: a signal chain (two or more arrows) as chips under its `Xxx:` caption, else plain text.
fn step(ui: &mut Ui, w: &str) {
    // The font has no ∥.
    let w = w.replace('∥', "||");
    let w = w.as_str();
    if w.matches(" → ").count() < 2 {
        hub::text(ui, RichText::new(w).monospace().size(13.0).color(ink()));
        return;
    }
    let (cap, chain) = match w.split_once(": ") {
        Some((c, rest)) if !c.contains(" → ") => (Some(c), rest),
        _ => (None, w),
    };
    if let Some(c) = cap {
        hub::text(ui, RichText::new(c.to_uppercase()).monospace().size(T_CAPTION).color(caption_ink()));
        ui.add_space(4.0);
    }
    flow(ui, &chain.split(" → ").collect::<Vec<_>>());
}

fn what_it_is(ui: &mut Ui, n: usize, l: &Lesson) {
    hub::card(ui, n, "What it is", |ui| {
        hub::text(ui, RichText::new(&l.definition).monospace().size(13.5).color(ink()).line_height(Some(20.0)));
        ui.add_space(16.0);
        let (types, uses) = (("TYPES", l.types.as_slice()), ("APPLICATIONS", l.applications.as_slice()));
        if ui.available_width() >= 700.0 {
            tiles(ui, &[types, uses]);
        } else {
            tiles(ui, &[types]);
            ui.add_space(16.0);
            tiles(ui, &[uses]);
        }
    });
}

/// Numbered steps, their circles joined by a vertical hairline.
fn wiring(ui: &mut Ui, n: usize, l: &Lesson) {
    hub::card(ui, n, "Wiring", |ui| {
        for (k, w) in l.wiring.iter().enumerate() {
            let (top, left) = (ui.cursor().top(), ui.cursor().left());
            let row = ui
                .horizontal_top(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    ui.add_space(STEP_COL);
                    ui.vertical(|ui| {
                        ui.set_width(ui.available_width());
                        ui.set_min_height(24.0);
                        ui.add_space(1.0);
                        step(ui, w);
                    });
                })
                .response
                .rect;
            let (p, c) = (ui.painter(), pos2(left + 12.0, top + 12.0));
            if k + 1 < l.wiring.len() {
                p.line_segment([c + vec2(0.0, 12.0), pos2(c.x, row.bottom() + 16.0)], Stroke::new(1.0, dim()));
            }
            p.circle(c, 12.0, bg(), Stroke::new(1.2, ink()));
            p.text(c, egui::Align2::CENTER_CENTER, k + 1, FontId::monospace(12.0), ink());
            if k + 1 < l.wiring.len() {
                ui.add_space(16.0);
            }
        }
    });
}

fn trouble_tile(ui: &mut Ui, k: usize, t: &lessons::Trouble) {
    egui::Frame::NONE.stroke(Stroke::new(1.0, faint())).corner_radius(10).inner_margin(egui::Margin::same(16)).show(ui, |ui| {
        ui.set_width(ui.available_width());
        ui.horizontal_top(|ui| {
            tag(ui, &format!("{k:02}"));
            hub::text(ui, RichText::new(&t.symptom).monospace().size(14.5).strong().color(ink()));
        });
        ui.add_space(16.0);
        let col = |ui: &mut Ui, cap: &str, body: &str| {
            hub::text(ui, RichText::new(cap).monospace().size(T_CAPTION).color(caption_ink()));
            ui.add_space(4.0);
            hub::text(ui, RichText::new(body).monospace().size(13.0).color(ink()).line_height(Some(19.0)));
        };
        let line = Stroke::new(1.0, faint());
        if ui.available_width() >= 520.0 {
            let x = ui.cursor().left() + ui.available_width() / 2.0;
            ui.scope(|ui| {
                ui.spacing_mut().item_spacing.x = 32.0;
                let (a, b) = ui.columns(2, |c| {
                    // Columns are justified, which would stretch the words apart.
                    c[0].vertical(|ui| col(ui, "LIKELY CAUSE", &t.cause));
                    c[1].vertical(|ui| col(ui, "CHECK", &t.check));
                    (c[0].min_rect(), c[1].min_rect())
                });
                ui.painter().vline(x, a.top()..=a.bottom().max(b.bottom()), line);
            });
        } else {
            col(ui, "LIKELY CAUSE", &t.cause);
            ui.add_space(8.0);
            ui.separator();
            ui.add_space(8.0);
            col(ui, "CHECK", &t.check);
        }
    });
}

fn troubleshooting(ui: &mut Ui, n: usize, l: &Lesson) {
    hub::card(ui, n, "Troubleshooting", |ui| {
        ui.spacing_mut().item_spacing.y = 8.0;
        for (k, t) in l.trouble.iter().enumerate() {
            trouble_tile(ui, k + 1, t);
        }
    });
}

impl VoltApp {
    /// The Learning hub in the Book view on lesson `i` (`--lesson <id>`).
    pub fn open_lesson(&mut self, i: usize) {
        self.open_hub(HubKind::Learning);
        self.hub.tabs[0] = 0;
        self.hub.lesson = i;
        self.hub.view = LearnView::Book;
    }

    /// The whole lesson page; its cards are numbered from `n`.
    pub(crate) fn lesson_page(&mut self, ui: &mut Ui, l: &Lesson, n: usize) {
        let now = ui.input(|i| i.time);
        let i = lessons().iter().position(|x| x.id == l.id).unwrap_or(0);
        // A new lesson in the Book starts at the top.
        let seen = egui::Id::unique("lesson-page-seen");
        if n == 1 && ui.data(|d| d.get_temp::<usize>(seen)) != Some(i) {
            ui.scroll_to_cursor(Some(Align::TOP));
            ui.data_mut(|d| d.insert_temp(seen, i));
        }
        let mut act = self.hero(ui, l, i);
        ui.add_space(GAP);
        what_it_is(ui, n, l);
        ui.add_space(GAP);
        wiring(ui, n + 1, l);
        ui.add_space(GAP);
        troubleshooting(ui, n + 2, l);
        ui.add_space(GAP);
        act = self.closing_strip(ui, l, now).or(act);
        match act {
            Some(Act::Quiz) => {
                self.select_lesson(i);
                self.hub.view = LearnView::Quiz;
            }
            Some(Act::Step(d)) => {
                let (vis, book) = (self.visible_lessons(None), self.hub.view == LearnView::Book);
                let to = vis.iter().position(|&x| x == i).map_or(0, |k| (k as isize + d).rem_euclid(vis.len() as isize) as usize);
                if let Some(&j) = vis.get(to) {
                    self.select_lesson(j);
                    if book {
                        self.hub.view = LearnView::Book;
                    }
                }
            }
            None => {}
        }
    }

    fn hero(&mut self, ui: &mut Ui, l: &Lesson, i: usize) -> Option<Act> {
        let done = self.settings.completed_lessons.contains(&l.id);
        let level = lessons::level(l) as usize;
        let back = ui.painter().add(Shape::Noop);
        let mut act = None;
        let r = frame(ui, 24, |ui| {
            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing.x = 24.0;
                let (r, resp) = ui.allocate_exact_size(vec2(11.0 * PITCH, 7.0 * PITCH), Sense::hover());
                resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("Lesson {}", i + 1)));
                dot_number(ui.painter(), r.min, i + 1);
                ui.vertical(|ui| {
                    ui.set_max_width(680.0);
                    ui.horizontal_wrapped(|ui| {
                        let line = format!("LESSON {:02} / {} · {} · L{level} {}", i + 1, lessons().len(), l.group.to_uppercase(), LEVELS[level.clamp(1, 3) - 1]);
                        hub::text(ui, RichText::new(line).monospace().size(T_CAPTION).color(caption_ink()).extra_letter_spacing(0.4));
                        if done {
                            tag(ui, "✓ DONE");
                        }
                    });
                    ui.add_space(8.0);
                    hub::text(ui, RichText::new(&l.title).monospace().size(26.0).strong().color(ink()).line_height(Some(32.0)));
                    ui.add_space(8.0);
                    hub::text(ui, RichText::new(&l.concept).monospace().size(15.0).color(ink()).line_height(Some(22.0)));
                    ui.add_space(16.0);
                    ui.horizontal_wrapped(|ui| {
                        self.bookmark_button(ui, &l.id);
                        if hub::pill(ui, "START QUIZ", !l.quiz.is_empty()).clicked() {
                            act = Some(Act::Quiz);
                        }
                    });
                });
            });
        });
        ui.painter().set(back, halftone(r.response.rect));
        act
    }

    /// Voltå, a line about the quiz, START QUIZ, and PREV / NEXT lesson.
    fn closing_strip(&mut self, ui: &mut Ui, l: &Lesson, now: f64) -> Option<Act> {
        let done = self.settings.completed_lessons.contains(&l.id);
        let (show, motion) = (self.settings.show_mascot, !self.settings.reduce_motion);
        let several = self.visible_lessons(None).len() > 1;
        let line = match (l.quiz.len(), done) {
            (0, _) => "THAT'S THE LESSON.".to_string(),
            (q, true) => format!("DONE! {q} QUESTION{} TO REVISIT?", if q == 1 { "" } else { "S" }),
            (q, false) => format!("{q} QUESTION{}. READY?", if q == 1 { "" } else { "S" }),
        };
        frame(ui, 16, |ui| {
            let left = |ui: &mut Ui| {
                if show {
                    let cell = 3.5;
                    let (r, _) = ui.allocate_exact_size(mascot::size(cell) + vec2(0.0, 10.0), Sense::hover());
                    mascot::draw(ui.painter(), r.min + vec2(0.0, 10.0), cell, if done { Mood::Celebrate } else { Mood::Thinking }, now, motion);
                    if motion {
                        ui.ctx().request_repaint_after(std::time::Duration::from_millis(90));
                    }
                }
                hub::text(ui, RichText::new(&line).monospace().size(13.0).strong().color(ink()));
                hub::pill(ui, "START QUIZ", !l.quiz.is_empty()).clicked().then_some(Act::Quiz)
            };
            let nav = |ui: &mut Ui, back: bool| hub::pill(ui, if back { "← PREV" } else { "NEXT →" }, several).clicked().then_some(Act::Step(if back { -1 } else { 1 }));
            if ui.available_width() >= 640.0 {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 16.0;
                    let quiz = left(ui);
                    let step = ui.with_layout(egui::Layout::right_to_left(Align::Center), |ui| nav(ui, false).or(nav(ui, true))).inner;
                    quiz.or(step)
                })
                .inner
            } else {
                ui.horizontal_wrapped(|ui| {
                    ui.spacing_mut().item_spacing = vec2(16.0, 8.0);
                    left(ui).or(nav(ui, true)).or(nav(ui, false))
                })
                .inner
            }
        })
        .inner
    }
}
