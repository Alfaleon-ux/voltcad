//! The isometric component study in the Learning hub: symbol beside the exploded drawing, datasheet,
//! parts list, and the Inspector thumbnail that links here.

use super::iso::{self as view, Cache, Look};
use super::lessons;
use crate::app::VoltApp;
use crate::canvas::paint_prims;
use crate::components::{normal_closed, symbol, Component, Kind};
use crate::hub::{self, Mark};
use crate::hubs::{study_parts, HubKind, LearnView};
use crate::theme::*;
use egui::{pos2, vec2, Align2, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui};
use voltcad_core::iso::{self, Model};

/// Built-in studies and the lesson each belongs to.
const LESSONS: [(&str, &str); 6] = [
    ("schneider-lc1d09", "contactor"),
    ("schneider-ic60n-c16", "breaker"),
    ("schneider-lrd10", "overload"),
    ("schneider-gv2me10", "breaker"),
    ("schneider-xb5aa31", "pushbutton"),
    ("schneider-xb5as8445", "pushbutton"),
];

const NOTE: &str = "Educational illustration drawn from datasheet dimensions. Internal parts are simplified. Schneider Electric, Acti9, TeSys and Harmony are trademarks of their owner; VoltCAD is not affiliated.";

pub struct Study {
    /// Index into `iso::models()`; None = the lesson has no isometric study.
    pub model: Option<usize>,
    /// Explode slider position now, and where the animation is heading.
    t: f32,
    target: f32,
    callouts: bool,
    axes: bool,
    /// The highlighted part, and the one the pointer is on this frame (drawing, callout, list or terminal).
    hover: Option<usize>,
    next: Option<usize>,
    cache: Cache,
    thumb: Cache,
}

impl Default for Study {
    fn default() -> Self {
        Self { model: Some(0), t: 0.0, target: 0.0, callouts: true, axes: true, hover: None, next: None, cache: Cache::default(), thumb: Cache::default() }
    }
}

impl Study {
    /// Start of a hub frame: apply the hover found last frame and move the animation on.
    pub fn next_frame(&mut self, ui: &Ui, reduce_motion: bool) {
        let next = self.next.take();
        if next != self.hover {
            self.hover = next;
            ui.ctx().request_repaint();
        }
        if self.t != self.target {
            // 900 ms end to end; the easing is in the geometry.
            let step = if reduce_motion { 1.0 } else { ui.input(|i| i.stable_dt).min(0.05) / 0.9 };
            self.t += (self.target - self.t).clamp(-step, step);
            ui.ctx().request_repaint();
        }
    }

    fn set(&mut self, model: Option<usize>) {
        if self.model != model {
            (self.t, self.target, self.hover) = (0.0, 0.0, None);
        }
        self.model = model;
    }

    /// Show the study that goes with a lesson (none for lessons without one).
    pub fn for_lesson(&mut self, lesson: &str) {
        let current = self.model.and_then(|k| iso::models().get(k).copied());
        if !current.is_some_and(|m| LESSONS.contains(&(m.id.as_str(), lesson))) {
            self.set(LESSONS.iter().find(|x| x.1 == lesson).and_then(|x| iso::find(x.0)));
        }
    }
}

/// The schematic symbols shown beside a study.
fn symbols(model: &str) -> Vec<Component> {
    let one = |k: Kind, des: &str, value: &str| {
        let mut c = Component::new(k, crate::geom::pos2(0.0, 0.0), des.into());
        c.value = value.into();
        vec![c]
    };
    let rated = |lesson: &str, from: &str, to: &str| {
        let mut v = study_parts(lesson);
        v.iter_mut().filter(|c| c.value == from).for_each(|c| c.value = to.into());
        v
    };
    match model {
        // The lessons' generic 16 A contactor and 8 A relay, at these products' ratings.
        "schneider-lc1d09" => rated("contactor", "AC-3 16A", "AC-3 9A"),
        "schneider-lrd10" => rated("overload", "8A", "4…6 A"),
        "schneider-ic60n-c16" => one(Kind::Mcb, "Q2", "C16"),
        "schneider-gv2me10" => one(crate::library::find("mpcb").map_or(Kind::Mccb, |i| Kind::Lib(i as u16)), "Q1", "4…6.3 A"),
        "schneider-xb5aa31" => one(Kind::PushNO, "S2", "START"),
        "schneider-xb5as8445" => one(Kind::EStop, "S0", "E-STOP"),
        _ => Vec::new(),
    }
}

/// The part that carries a symbol's terminal (`upper` = drawn on the symbol's top side).
fn terminal_part(model: &str, kind: Kind, upper: bool) -> &'static str {
    match (model, kind) {
        ("schneider-lc1d09", Kind::ContactorCoil) => "cover",
        ("schneider-lc1d09", _) => "contact-block",
        ("schneider-lrd10", Kind::Overload) if upper => "pins",
        ("schneider-lrd10", Kind::Overload) => "cover",
        ("schneider-lrd10", _) => "auxunit",
        ("schneider-ic60n-c16", _) => "screws",
        ("schneider-gv2me10", _) => "housing-near",
        ("schneider-xb5aa31", _) => "contact",
        ("schneider-xb5as8445", _) => "contacts",
        _ => "",
    }
}

fn spoken(m: &Model, i: usize) -> String {
    let p = &m.parts[i];
    if p.inner { format!("{}, inside, visible when exploded", p.name) } else { p.name.clone() }
}

impl VoltApp {
    /// Open the Learning hub on a study.
    pub fn open_study(&mut self, k: usize, explode: f32) {
        self.open_hub(HubKind::Learning);
        self.hub.tabs[0] = 0;
        self.pick_study(k);
        (self.hub.study.t, self.hub.study.target) = (explode.clamp(0.0, 1.0), explode.clamp(0.0, 1.0));
    }

    fn pick_study(&mut self, k: usize) {
        self.hub.view = LearnView::Components;
        self.hub.study.set(Some(k));
        let id = iso::models().get(k).map_or("", |m| m.id.as_str());
        if let Some(i) = LESSONS.iter().find(|x| x.0 == id).and_then(|x| lessons().iter().position(|l| l.id == x.1)) {
            self.hub.lesson = i;
            (self.hub.quiz_q, self.hub.quiz_pick, self.hub.quiz_right) = (0, None, 0);
        }
    }

    /// Open the first study a search (lower case) names.
    pub(crate) fn pick_study_named(&mut self, q: &str) -> bool {
        let hit = iso::models().iter().position(|m| format!("{} {}", m.title, m.datasheet.family).to_lowercase().contains(q));
        if let Some(k) = hit {
            self.pick_study(k);
        }
        hit.is_some()
    }

    /// COMPONENTS tab: the studies, then the parts of the one on screen.
    pub(crate) fn study_list(&mut self, ui: &mut Ui) {
        let models = iso::models();
        let q = self.hub.search.trim().to_lowercase();
        let shown = self.hub.study.model.filter(|_| self.hub.view == LearnView::Components);
        ui.spacing_mut().item_spacing.y = 2.0;
        for (k, m) in models.iter().enumerate() {
            let title = format!("{} · {}", m.datasheet.reference.trim_end_matches('•'), m.short());
            if !q.is_empty() && !format!("{} {}", m.title, m.datasheet.family).to_lowercase().contains(&q) {
                continue;
            }
            if hub::row(ui, Mark::Square, &title, &m.datasheet.family.to_uppercase(), shown == Some(k), false, &format!("Component study: {title}")).clicked() {
                self.pick_study(k);
            }
        }
        let Some(m) = shown.and_then(|k| models.get(k)) else {
            ui.add_space(8.0);
            return;
        };
        ui.add_space(8.0);
        ui.label(RichText::new("PARTS — HOVER TO HIGHLIGHT").monospace().size(T_CAPTION).color(caption_ink()));
        let hot = self.hub.study.hover.map(|i| m.parts[i].name.as_str());
        let mut seen = std::collections::HashSet::new();
        for (i, p) in m.parts.iter().enumerate() {
            if !seen.insert(&p.name) {
                continue;
            }
            let r = hub::row(ui, Mark::Dot, &p.name, if p.inner { "INSIDE · VISIBLE WHEN EXPLODED" } else { "" }, false, hot == Some(p.name.as_str()), &spoken(m, i));
            if r.hovered() || r.has_focus() {
                self.hub.study.next = Some(i);
            }
            if r.clicked() && p.inner && self.hub.study.target < 1.0 {
                self.hub.study.target = 1.0;
            }
        }
        ui.add_space(10.0);
    }

    /// Cards 01 and 02: symbol beside the isometric drawing, then the datasheet.
    pub(crate) fn iso_study(&mut self, ui: &mut Ui, k: usize, now: f64) {
        let Some(m) = iso::models().get(k).copied() else { return };
        let parts = symbols(&m.id);
        let des = parts.first().map_or(m.designator.as_str(), |c| c.designator.as_str());
        let reference = m.datasheet.reference.trim_end_matches('•');
        let lesson = LESSONS.iter().find(|x| x.0 == m.id).and_then(|x| lessons().iter().find(|l| l.id == x.1));
        hub::card_with(ui, 1, &format!("Component study: {} ({des})", m.short()), &format!("{} · {reference}", m.datasheet.family), |ui| {
            if let Some(l) = lesson {
                ui.horizontal_wrapped(|ui| {
                    self.bookmark_button(ui, &l.id);
                    if !parts.is_empty() {
                        hub::check_row(ui, &mut self.hub.try_on, "Try it: operate the symbol", None);
                    }
                });
                ui.add_space(4.0);
            }
            let w = ui.available_width();
            let stacked = ui.ctx().content_rect().width() < crate::hubs::NARROW;
            let pointer = ui.input(|i| i.pointer.hover_pos());
            if stacked || parts.is_empty() {
                if !parts.is_empty() {
                    let (r, _) = ui.allocate_exact_size(vec2(w, 190.0), Sense::hover());
                    self.study_symbols(ui, r, m, &parts, now);
                }
                let (r, _) = ui.allocate_exact_size(vec2(w, (w * 0.75).clamp(320.0, 520.0)), Sense::hover());
                self.study_drawing(ui, r, k, m, pointer);
            } else {
                let (r, _) = ui.allocate_exact_size(vec2(w, 500.0), Sense::hover());
                let (a, b) = r.split_left_right_at_x(r.left() + (w * 0.25).clamp(190.0, 300.0));
                self.study_symbols(ui, a, m, &parts, now);
                ui.painter().line_segment([a.right_top(), a.right_bottom()], Stroke::new(1.0, sep()));
                self.study_drawing(ui, b, k, m, pointer);
            }
            self.study_controls(ui, m);
            if let Some(l) = lesson {
                ui.add_space(14.0);
                hub::block(ui, "Concept", &l.concept);
                hub::block(ui, "Definition", &l.definition);
            }
        });
        ui.add_space(20.0);
        hub::card_with(ui, 2, &format!("Datasheet: {reference}"), "Public datasheet", |ui| datasheet(ui, m));
    }

    fn study_drawing(&mut self, ui: &Ui, rect: Rect, k: usize, m: &Model, pointer: Option<Pos2>) {
        let s = &mut self.hub.study;
        let look = Look { callouts: s.callouts, axes: s.axes, hl: s.hover.filter(|i| *i < m.parts.len()) };
        let free = pointer.filter(|q| ui.rect_contains_pointer(rect) && rect.contains(*q));
        if let Some(i) = view::show(&ui.painter_at(rect), rect, &mut s.cache, k, s.t, &look, free) {
            s.next = Some(i);
        }
    }

    /// The IEC symbols with their terminals. A lit terminal is one on the highlighted part.
    fn study_symbols(&mut self, ui: &Ui, rect: Rect, m: &Model, parts: &[Component], now: f64) {
        let on = self.hub.try_on && (self.settings.reduce_motion || (now % 2.4) < 1.2);
        if self.hub.try_on && !self.settings.reduce_motion {
            ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
        }
        let p = ui.painter_at(rect);
        let pointer = ui.input(|i| i.pointer.hover_pos()).filter(|_| ui.rect_contains_pointer(rect));
        let hot = self.hub.study.hover.and_then(|i| m.parts.get(i)).map(|p| p.name.as_str());
        let wide = rect.width() > rect.height();
        let n = parts.len() as f32;
        let cell = if wide { vec2(rect.width() / n, rect.height()) } else { vec2(rect.width(), rect.height() / n) };
        for (j, c) in parts.iter().enumerate() {
            let area = Rect::from_min_size(rect.min + if wide { vec2(cell.x * j as f32, 0.0) } else { vec2(0.0, cell.y * j as f32) }, cell);
            let bb = c.bbox();
            // Room for the designator above, and the terminal labels above and below.
            let s = ((cell.x - 40.0) / bb.width()).min((cell.y - 74.0) / bb.height()).clamp(0.4, 1.9);
            let mid = area.center() + vec2(0.0, 8.0);
            let sc = |q: crate::geom::Pos2| mid + vec2(q.x - bb.center().x, q.y - bb.center().y) * s;
            let closed = normal_closed(c) != on;
            paint_prims(&p, &symbol(c, closed, 0.0), &|q| sc(c.xf(crate::canvas::ToCore::c(q))), Stroke::new(HAIRLINE, ink()), s);
            p.text(pos2(area.center().x, area.top() + 4.0), Align2::CENTER_TOP, format!("{} · {}", c.designator, c.value), FontId::monospace(T_BODY), ink());
            // Poles too close for "1/L1" side by side show just the terminal number.
            let label = |i: usize| p.layout_no_wrap(c.pin_label(i).to_string(), FontId::monospace(T_CAPTION), ink()).size().x + 4.0;
            let tight = (0..c.pin_count()).any(|i| (0..i).any(|j| {
                let d = sc(c.pin_pos(i)) - sc(c.pin_pos(j));
                d.y.abs() < 1.0 && d.x.abs() < label(i)
            }));
            for i in 0..c.pin_count() {
                let at = sc(c.pin_pos(i));
                let up = c.pin_pos(i).y < bb.center().y;
                let part = m.parts.iter().position(|p| p.id == terminal_part(&m.id, c.kind, up));
                if pointer.is_some_and(|q| q.distance(at) < 12.0) && part.is_some() {
                    self.hub.study.next = part;
                }
                let lit = hot.is_some() && part.map(|k| m.parts[k].name.as_str()) == hot;
                let color = if lit { ACCENT } else { ink() };
                p.circle_filled(at, if lit { 4.5 } else { 2.5 }, color);
                let text = c.pin_label(i).to_string();
                let (dy, align) = if up { (-6.0, Align2::CENTER_BOTTOM) } else { (6.0, Align2::CENTER_TOP) };
                p.text(at + vec2(0.0, dy), align, if tight { text.split('/').next().unwrap_or_default() } else { &text }, FontId::monospace(T_CAPTION), if lit { ACCENT } else { caption_ink() });
            }
        }
    }

    fn study_controls(&mut self, ui: &mut Ui, m: &Model) {
        ui.add_space(8.0);
        ui.horizontal_wrapped(|ui| {
            let s = &mut self.hub.study;
            if hub::pill_on(ui, "ASSEMBLED", true, s.target == 0.0).clicked() {
                s.target = 0.0;
            }
            if hub::pill_on(ui, "EXPLODED", true, s.target == 1.0).clicked() {
                s.target = 1.0;
            }
            ui.label(RichText::new("EXPLODE").monospace().size(T_BODY));
            let mut v = s.t;
            if hub::track(ui, &mut v, 0, 190.0, "Explode percent", 0.0) {
                (s.t, s.target) = (v, v);
            }
            ui.label(RichText::new(format!("[ {:>3.0} % ]", s.t * 100.0)).monospace().size(T_BODY));
            hub::check_row(ui, &mut s.callouts, "Callouts", None);
            hub::check_row(ui, &mut s.axes, "Axes", None);
            if hub::pill(ui, "EXPORT SVG", true).clicked() {
                self.export_study_svg(m);
            }
        });
    }

    fn export_study_svg(&mut self, m: &Model) {
        let s = &self.hub.study;
        let t = iso::ease(f64::from(s.t));
        let hex = |c: egui::Color32| format!("#{:02x}{:02x}{:02x}", c.r(), c.g(), c.b());
        let text = iso::svg(m, t, &iso::SvgOpts { callouts: s.callouts, axes: s.axes, bg: &hex(iso_fill()), fg: &hex(iso_line()), frame: &[t] });
        let Some(path) = crate::platform::get().pick_save("SVG", &["svg"], &format!("{}-{:.0}.svg", m.id, s.t * 100.0)) else { return };
        self.status = match crate::settings::write_atomic(&path, text.as_bytes()) {
            Ok(()) => format!("Drawing saved to {}", path.display()),
            Err(e) => format!("Export failed: {e}"),
        };
        self.react(crate::mascot::Mood::Happy, if self.status.starts_with("Export") { "BZZT... COULD NOT SAVE" } else { "TINGTING! SVG SAVED" }, ui_time(self.ctx.as_ref()));
    }

    /// Inspector: a small assembled view of the selected part with a link to its study.
    pub(crate) fn iso_thumbnail(&mut self, ui: &mut Ui, kind: Kind) {
        let Some(k) = iso::model_for(kind) else { return };
        ui.add_space(6.0);
        let (r, _) = ui.allocate_exact_size(vec2(ui.available_width().min(260.0), 130.0), Sense::hover());
        let look = Look { callouts: false, axes: false, hl: None };
        view::show(&ui.painter_at(r), r, &mut self.hub.study.thumb, k, 0.0, &look, None);
        if ui.link(RichText::new("OPEN IN LEARNING HUB").monospace().size(T_BODY)).clicked() {
            self.open_study(k, 0.0);
        }
        ui.add_space(6.0);
    }
}

fn ui_time(ctx: Option<&egui::Context>) -> f64 {
    ctx.map_or(0.0, |c| c.input(|i| i.time))
}

fn datasheet(ui: &mut Ui, m: &Model) {
    let w = ui.available_width();
    ui.spacing_mut().item_spacing.y = 0.0;
    for [k, v] in &m.datasheet.specs {
        let left = w * 0.36;
        let a = ui.painter().layout(k.to_uppercase(), FontId::monospace(11.5), caption_ink(), left - 12.0);
        let b = ui.painter().layout(v.clone(), FontId::monospace(T_BODY), ink(), w - left);
        let (r, resp) = ui.allocate_exact_size(vec2(w, a.size().y.max(b.size().y) + 12.0), Sense::hover());
        resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, format!("{k}: {v}")));
        ui.painter().galley(r.min + vec2(0.0, 6.0), a, caption_ink());
        ui.painter().galley(r.min + vec2(left, 6.0), b, ink());
        ui.painter().extend(egui::Shape::dashed_line(&[r.left_bottom(), r.right_bottom()], Stroke::new(1.0, sep()), 4.0, 3.0));
    }
    ui.add_space(12.0);
    ui.horizontal_wrapped(|ui| {
        ui.label(RichText::new("SOURCES:").monospace().size(11.5).color(caption_ink()));
        for [name, url] in &m.datasheet.sources {
            if ui.link(RichText::new(name).monospace().size(11.5)).on_hover_text(url).clicked() {
                crate::platform::get().open_url(url);
            }
        }
    });
    ui.add_space(8.0);
    ui.add(egui::Label::new(RichText::new(NOTE).monospace().size(T_CAPTION).color(caption_ink())).wrap());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn studies_link_to_real_lessons_and_parts() {
        for (model, lesson) in LESSONS {
            let m = iso::models()[iso::find(model).expect(model)];
            assert!(lessons().iter().any(|l| l.id == lesson), "{lesson}");
            let parts = symbols(model);
            assert!(!parts.is_empty());
            for c in &parts {
                assert_eq!(iso::model_for(c.kind), iso::find(model), "{model}: {:?} links back", c.kind);
                for up in [true, false] {
                    let id = terminal_part(model, c.kind, up);
                    assert!(m.parts.iter().any(|p| p.id == id), "{model}: part {id}");
                }
            }
        }
    }

    #[test]
    fn picking_a_lesson_keeps_a_matching_study() {
        let mut s = Study::default();
        s.set(iso::find("schneider-gv2me10"));
        s.for_lesson("breaker");
        assert_eq!(s.model, iso::find("schneider-gv2me10"), "still the motor breaker");
        s.for_lesson("overload");
        assert_eq!(s.model, iso::find("schneider-lrd10"));
        s.for_lesson("fuse");
        assert_eq!(s.model, None);
    }

    /// The real screen without a window: hovering the drawing or a list row lights a part, and the
    /// explode animation arrives.
    #[test]
    fn hub_screen_hover_and_animation() {
        let ctx = egui::Context::default();
        let mut app = VoltApp::new(None);
        app.settings = Default::default();
        app.open_study(0, 0.0);
        let mut time = 0.0;
        let mut frame = |app: &mut VoltApp, at: Option<Pos2>| {
            time += 1.0 / 60.0;
            let events = at.map(egui::Event::PointerMoved).into_iter().collect();
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1470.0, 840.0))), time: Some(time), events, ..Default::default() };
            ctx.run_ui(input, |ui| app.hub_screen(ui, HubKind::Learning)).textures_delta.clear();
        };
        for _ in 0..3 {
            frame(&mut app, None);
        }
        app.hub.study.target = 1.0;
        for _ in 0..70 {
            frame(&mut app, None);
        }
        assert_eq!(app.hub.study.t, 1.0, "900 ms is over");
        let mut lit = std::collections::HashSet::new();
        for y in 0..20 {
            for x in 0..20 {
                // Over the drawing (right part of card 01).
                let at = pos2(440.0 + 15.0 * x as f32, 240.0 + 12.0 * y as f32);
                frame(&mut app, Some(at));
                frame(&mut app, Some(at));
                lit.extend(app.hub.study.hover);
            }
        }
        assert!(lit.len() >= 5, "hover reaches most parts: {lit:?}");
    }
}
