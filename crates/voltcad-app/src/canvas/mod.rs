//! Infinite schematic canvas in the monochrome blueprint style: pan/zoom, faint dotted grid, framed sheet
//! with corner crosshairs, symbol rendering, placement, orthogonal wiring (wires and buses), text notes,
//! ruler, probes, moving with attached wires, and live-simulation overlays.

use crate::components::{normal_closed, strip_head, symbol, xf_local, Component, Kind, Prim};
use crate::export::net_label_pos;
use crate::library::{Model, Op};
use crate::netlist::Netlist;
use crate::phase::{Phase, Scheme};
use crate::project::{Note, Project, Wire};
use crate::solver::Runtime;
use crate::theme::*;
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, PointerButton, Pos2, Rect, Sense, Shape, Stroke, Ui, Vec2};
use std::collections::HashSet;

mod select;
pub use select::{Clip, SelSet};

#[derive(Clone, Copy, PartialEq)]
pub enum Tool {
    Select,
    Wire,
    Bus,
    Place(Kind),
    Probe,
    Text,
    Ruler,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sel {
    None,
    Comp(usize),
    Wire(usize),
    Note(usize),
}

/// Which layers are drawn.
pub struct Layers {
    pub grid: bool,
    pub wires: bool,
    pub parts: bool,
    pub labels: bool,
    pub pins: bool,
    pub nets: bool,
    pub notes: bool,
    pub junctions: bool,
    /// Colour wires by phase while simulating and for the selected net.
    pub phases: bool,
}

impl Default for Layers {
    fn default() -> Self {
        Self { grid: true, wires: true, parts: true, labels: true, pins: true, nets: true, notes: true, junctions: true, phases: true }
    }
}

/// One wire segment in a phase colour: bright and solid when energised, dim and dashed when dead.
/// Colours too close to the sheet (IEC L2 black on the dark theme, white or yellow on the light paper) get a
/// contrasting outline so every phase stays distinguishable in both themes; PE gets yellow stripes.
fn phase_seg(p: &Painter, a: Pos2, b: Pos2, width: f32, col: Option<Color32>, stripe: Option<Color32>, live: bool) {
    let base = col.unwrap_or(ink());
    let lum = |c: Color32| 0.299 * c.r() as f32 + 0.587 * c.g() as f32 + 0.114 * c.b() as f32;
    let dark = (lum(base) - lum(bg())).abs() < 90.0;
    if !live {
        let dim = if dark { faint() } else { base.gamma_multiply(0.42) };
        p.extend(Shape::dashed_line(&[a, b], Stroke::new(width, dim), 7.0, 5.0));
        return;
    }
    if dark {
        p.line_segment([a, b], Stroke::new(width + 2.0, dim()));
    }
    p.line_segment([a, b], Stroke::new(width, base));
    if let Some(st) = stripe {
        p.extend(Shape::dashed_line(&[a, b], Stroke::new(width, st), 6.0, 6.0));
    }
}

enum Drag {
    Comp { comp: usize, start_mouse: Pos2, start_pos: [f32; 2], attached: Vec<(usize, bool, usize)>, orig: Vec<(usize, Vec<[f32; 2]>)> },
    Note { note: usize, start_mouse: Pos2, start_pos: [f32; 2] },
}

/// Label places and what they were worked out for.
type LabelCache = ((u64, u16, i32), Vec<Option<(crate::geom::Pos2, bool)>>);

/// Seconds the hover readout on a wire holds its values.
const READING_HOLD: f64 = 1.0;

/// Voltage and current shown for a hovered wire segment, sampled at `at` (input time, s).
#[derive(Clone, Copy)]
struct Reading {
    seg: usize,
    at: f64,
    volts: f64,
    amps: f64,
}

/// Whether the hover readout must be sampled anew (other segment, none yet, or the hold ran out).
fn reading_due(prev: Option<Reading>, seg: usize, now: f64) -> bool {
    prev.is_none_or(|r| r.seg != seg || now - r.at >= READING_HOLD)
}

pub struct Canvas {
    /// Every selected item; `sel` is the primary one (shown in the inspector).
    pub set: SelSet,
    last_sel: Sel,
    /// Rubber band in world coordinates (start, current) while box-selecting.
    band: Option<(Pos2, Pos2)>,
    /// Group drag: where it started and what moves.
    group_drag: Option<(Pos2, select::Plan)>,
    /// The selection was moved with the keyboard: draw a focus ring.
    pub keyboard_focus: bool,
    /// The sheet being shown and edited (index into `Project::sheets`).
    pub sheet: u16,
    pub offset: Vec2,
    pub zoom: f32,
    pub tool: Tool,
    pub sel: Sel,
    pub grid: f32,
    pub snap: bool,
    pub ortho: bool,
    pub layers: Layers,
    /// Parts ticked in the component list: outlined on the sheet.
    pub highlight: HashSet<usize>,
    pub place_rot: u8,
    pub place_mx: bool,
    pub place_my: bool,
    pub fit_request: bool,
    /// View size, zoom and offset as last fitted.
    fitted: Option<(Vec2, f32, Vec2)>,
    /// Gauge given to new wires (mm²).
    pub wire_gauge: f32,
    /// Net picked with the probe tool, for the app to add to the scope.
    pub probe_request: Option<String>,
    draft: Option<Vec<Pos2>>,
    drag: Option<Drag>,
    held: Option<usize>,
    ruler: Option<(Pos2, Pos2)>,
    pub cursor: Pos2,
    /// Phase of every net (from `phase::analyze`), set by the app each frame.
    pub phases: Vec<Phase>,
    pub scheme: Scheme,
    /// Last canvas rectangle on screen (for menu zoom).
    pub view_rect: Rect,
    /// Part whose environment popover is open, its screen rect, and whether its PRESS button is held.
    env_ci: Option<usize>,
    env_rect: Rect,
    env_hold: bool,
    /// Status line in millimetres (else inches).
    pub units_mm: bool,
    /// Mascot mood in the canvas corner (None = hidden) and whether animation is allowed.
    pub mascot: Option<crate::mascot::Mood>,
    pub motion: bool,
    /// Scroll wheel zooms instead of panning (Settings → Canvas).
    pub scroll_zooms: bool,
    /// Changes whenever the drawing does (set by the app); label spots are recomputed only then.
    pub layout_key: u64,
    /// Label spots for (layout key, sheet, text scale in 1/16), by part.
    labels: Option<LabelCache>,
    /// Hover readout on a wire while simulating, held between samples.
    reading: Option<Reading>,
    /// True while touch pointers are active, widening hit-test targets for fingers.
    touch_input: bool,
}

impl Default for Canvas {
    fn default() -> Self {
        Self {
            offset: vec2(80.0, 60.0),
            zoom: 1.0,
            tool: Tool::Select,
            sel: Sel::None,
            grid: 20.0,
            snap: true,
            ortho: true,
            layers: Layers::default(),
            highlight: HashSet::new(),
            place_rot: 0,
            place_mx: false,
            place_my: false,
            fit_request: true, fitted: None,
            wire_gauge: 2.5,
            probe_request: None,
            draft: None,
            drag: None,
            held: None,
            ruler: None,
            cursor: Pos2::ZERO,
            phases: Vec::new(),
            scheme: Scheme::Iec,
            view_rect: Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0)),
            env_ci: None,
            env_rect: Rect::NOTHING,
            env_hold: false,
            scroll_zooms: false,
            reading: None,
            units_mm: true,
            mascot: Some(crate::mascot::Mood::Idle),
            motion: true,
            sheet: 0,
            set: SelSet::default(),
            last_sel: Sel::None,
            band: None,
            group_drag: None,
            keyboard_focus: false,
            layout_key: 0,
            labels: None,
            touch_input: false,
        }
    }
}

/// Paint symbol primitives through a local→screen mapping; `scale` converts world sizes to pixels.
pub fn paint_prims(painter: &Painter, prims: &[Prim], xf: &dyn Fn(Vec2) -> Pos2, stroke: Stroke, scale: f32) {
    for p in prims {
        match p {
            Prim::Line(a, b) => {
                painter.line_segment([xf(a.e()), xf(b.e())], stroke);
            }
            Prim::Dash(a, b) => {
                painter.extend(Shape::dashed_line(&[xf(a.e()), xf(b.e())], stroke, 4.0 * scale, 3.0 * scale));
            }
            Prim::Poly(pts, closed) => {
                let v: Vec<Pos2> = pts.iter().map(|q| xf(q.e())).collect();
                painter.add(if *closed { Shape::closed_line(v, stroke) } else { Shape::line(v, stroke) });
            }
            Prim::Circle(c, r) => {
                painter.circle_stroke(xf(c.e()), r * scale, stroke);
            }
            Prim::Dot(c, r) => {
                painter.circle_filled(xf(c.e()), r * scale, stroke.color);
            }
            Prim::Text(at, s, size) => {
                if size * scale >= 4.0 {
                    painter.text(xf(at.e()), Align2::CENTER_CENTER, s, FontId::monospace(size * scale), stroke.color);
                }
            }
        }
    }
}

pub fn fmt_si(v: f64, unit: &str) -> String {
    let a = v.abs();
    let (s, p) = if a >= 1e6 {
        (v / 1e6, "M")
    } else if a >= 1e3 {
        (v / 1e3, "k")
    } else if a >= 1.0 || a == 0.0 {
        (v, "")
    } else if a >= 1e-3 {
        (v * 1e3, "m")
    } else if a >= 1e-6 {
        (v * 1e6, "µ")
    } else {
        (v * 1e9, "n")
    };
    format!("{s:.2} {p}{unit}")
}

fn dist_to_seg(p: Pos2, a: Pos2, b: Pos2) -> f32 {
    let ab = b - a;
    let t = if ab.length_sq() > 0.0 { ((p - a).dot(ab) / ab.length_sq()).clamp(0.0, 1.0) } else { 0.0 };
    (a + ab * t).distance(p)
}

/// Drop repeated and collinear middle points.
pub fn simplify(pts: &mut Vec<Pos2>) {
    pts.dedup_by(|a, b| a.distance(*b) < 0.01);
    let mut i = 1;
    while i + 1 < pts.len() {
        let (a, b, c) = (pts[i - 1], pts[i], pts[i + 1]);
        let cross = (b - a).x * (c - b).y - (b - a).y * (c - b).x;
        if cross.abs() < 0.01 && (b - a).dot(c - b) >= 0.0 {
            pts.remove(i);
        } else {
            i += 1;
        }
    }
}

/// "+" crosshair mark.
fn crosshair(painter: &Painter, at: Pos2, r: f32, stroke: Stroke) {
    painter.line_segment([at - vec2(r, 0.0), at + vec2(r, 0.0)], stroke);
    painter.line_segment([at - vec2(0.0, r), at + vec2(0.0, r)], stroke);
}

/// Monospace text with a thin outline box, for live readings.
fn boxed(painter: &Painter, at: Pos2, text: String, size: f32, align_left: bool) {
    let galley = painter.layout_no_wrap(text, FontId::monospace(size), ink());
    let sz = galley.size() + vec2(8.0, 4.0);
    let min = if align_left { at - vec2(0.0, sz.y / 2.0) } else { at - vec2(sz.x, sz.y / 2.0) };
    let r = Rect::from_min_size(min, sz);
    painter.rect_filled(r, 2.0, bg());
    painter.rect_stroke(r, 2.0, Stroke::new(1.0, ink()), egui::StrokeKind::Inside);
    painter.galley(r.min + vec2(4.0, 2.0), galley, ink());
}

/// Size of a part's tag on screen.
fn label_font(zoom: f32) -> f32 {
    (10.5 * zoom).clamp(8.0, 20.0)
}

/// Text grows in world units when its font is clamped at low zoom; rows and spacing grow with it.
fn text_scale(zoom: f32) -> f32 {
    (label_font(zoom) / (10.5 * zoom) * 16.0).round() / 16.0
}

fn note_rect(n: &Note) -> Rect {
    let w = 0.6 * 10.0 * n.text.chars().count().max(1) as f32;
    Rect::from_min_size(pos2(n.pos[0], n.pos[1] - 7.0), vec2(w, 14.0))
}

impl Canvas {
    fn to_world(&self, origin: Pos2, s: Pos2) -> Pos2 {
        ((s - origin - self.offset) / self.zoom).to_pos2()
    }

    fn snap_pt(&self, p: Pos2) -> Pos2 {
        if self.snap {
            let g = self.grid;
            pos2((p.x / g).round() * g, (p.y / g).round() * g)
        } else {
            p
        }
    }

    /// Controls for a sensor's environment value or an operator device's position. Returns true on change.
    fn env_controls(&mut self, ui: &mut Ui, c: &mut Component, live: Option<(bool, f64)>) -> bool {
        let mut changed = false;
        let small = |s: String| egui::RichText::new(s).monospace().size(11.5);
        ui.label(small(format!("{} // {}", c.designator, voltcad_core::config::name(c).to_uppercase())).color(ink()));
        ui.label(small("TEST STATE (SAVED WITH THE FILE)".into()).size(9.5).color(dim()));
        ui.add_space(4.0);
        match crate::config::model(c).as_deref() {
            Some(m @ Model::Sensor { param, unit, min, max, def, set, out, below, nc, .. }) => {
                let mut x = c.env.unwrap_or(*def);
                ui.label(small(format!("{param} ({unit})")).color(dim()));
                if ui.add(egui::Slider::new(&mut x, *min..=*max).suffix(format!(" {unit}"))).changed() {
                    c.env = Some(x);
                    changed = true;
                }
                let (val, u) = crate::library::sensor_output(m, x);
                let shown = live.map_or(val, |l| l.1);
                let text = match (out.as_str(), u) {
                    (_, "A") => format!("OUTPUT {:.2} mA", shown * 1e3),
                    (_, "") => format!("OUTPUT {}  ({} {} {set} {unit}{})", if shown > 0.5 { "ON / CLOSED" } else { "OFF / OPEN" }, if *below { "≤" } else { "≥" }, param.to_lowercase(), if *nc { ", NC" } else { "" }),
                    _ => format!("OUTPUT {}", fmt_si(shown, u)),
                };
                ui.label(small(text).color(ink()));
            }
            Some(Model::Switch { op: Op::Rotary(n), .. }) => {
                ui.horizontal(|ui| {
                    for k in 0..*n {
                        if ui.selectable_label(c.position == k, small(format!("POS {k}"))).clicked() {
                            c.position = k;
                            c.actuated = k != 0;
                            changed = true;
                        }
                    }
                });
            }
            _ => {
                let momentary = crate::config::momentary(c);
                ui.horizontal(|ui| {
                    if momentary {
                        let b = ui.add(egui::Button::new(small("HOLD TO PRESS".into())).min_size(vec2(120.0, 28.0)));
                        let down = b.is_pointer_button_down_on();
                        if down != self.env_hold {
                            self.env_hold = down;
                            c.actuated = down;
                        }
                    }
                    let label = if momentary { "LATCH" } else { "ACTUATE" };
                    if ui.add(egui::Button::selectable(c.actuated && !self.env_hold, small(label.into()))).clicked() {
                        c.actuated = !c.actuated;
                        changed = true;
                    }
                });
            }
        }
        if let Some((closed, _)) = live.filter(|_| c.kind.lib().is_none_or(|d| !matches!(d.model, Model::Sensor { .. }))) {
            ui.label(small(format!("CONTACT {}", if closed { "CLOSED" } else { "OPEN" })).color(dim()));
        }
        changed
    }

    /// Zoom about the centre of the canvas (menu Zoom In / Zoom Out).
    pub fn zoom_by(&mut self, f: f32) {
        let r = self.view_rect;
        let c = r.center();
        let world = self.to_world(r.min, c);
        self.zoom = (self.zoom * f).clamp(0.1, 8.0);
        self.offset = c - r.min - world.to_vec2() * self.zoom;
    }

    pub fn cancel(&mut self) {
        self.draft = None;
        self.drag = None;
        self.group_drag = None;
        self.band = None;
        self.ruler = None;
    }

    /// The project was swapped (open, undo): drop everything that points into the old one.
    pub fn forget(&mut self, sheets: usize) {
        self.cancel();
        self.held = None;
        self.env_ci = None;
        self.env_hold = false;
        self.reading = None;
        self.highlight.clear();
        self.set_selection(SelSet::default());
        self.sheet = self.sheet.min(sheets.saturating_sub(1) as u16);
    }

    /// The push button held with the mouse, if any; it counts as let go from now on.
    pub fn release(&mut self) -> Option<usize> {
        self.env_hold = false;
        self.held.take()
    }

    pub fn has_draft(&self) -> bool {
        self.draft.is_some()
    }

    fn route(&self, from: Pos2, to: Pos2) -> Vec<Pos2> {
        if !self.ortho || from.x == to.x || from.y == to.y {
            return vec![to];
        }
        let d = to - from;
        if d.x.abs() >= d.y.abs() {
            vec![pos2(to.x, from.y), to]
        } else {
            vec![pos2(from.x, to.y), to]
        }
    }

    fn fit(&mut self, p: &Project, rect: Rect) {
        let mut b = Rect::NOTHING;
        for c in p.components.iter().filter(|c| c.sheet == self.sheet) {
            b = b.union(c.bbox().e());
        }
        for w in p.wires.iter().filter(|w| w.sheet == self.sheet) {
            for q in w.pts().e() {
                b.extend_with(q);
            }
        }
        for n in p.notes.iter().filter(|n| n.sheet == self.sheet) {
            b = b.union(note_rect(n));
        }
        if !b.is_positive() {
            b = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 300.0));
        }
        b = b.expand2(vec2(80.0, 50.0));
        // The status line at the bottom stays clear of the drawing.
        let inner = rect.shrink(28.0).with_max_y(rect.bottom() - 52.0);
        self.zoom = (inner.width() / b.width()).min(inner.height() / b.height()).clamp(0.2, 4.0);
        // Tags keep a readable size, so they reach further out the smaller the drawing gets.
        for _ in 0..2 {
            let rows = voltcad_core::layout::canvas_rows(text_scale(self.zoom));
            for (c, tag) in p.components.iter().zip(voltcad_core::layout::labels(p, self.sheet, &rows)) {
                if let Some((at, left)) = tag {
                    b = b.union(voltcad_core::layout::label_rect(at, left, &rows(0, c)).e());
                }
            }
            self.zoom = (inner.width() / b.width()).min(inner.height() / b.height()).clamp(0.2, 4.0);
        }
        self.offset = inner.center() - rect.min - b.center().to_vec2() * self.zoom;
        self.fitted = Some((rect.size(), self.zoom, self.offset));
    }

    pub fn comp_at(&self, p: &Project, w: Pos2) -> Option<usize> {
        let pad = if self.touch_input { 8.0 } else { 3.0 };
        p.components.iter().rposition(|c| c.sheet == self.sheet && c.bbox().e().expand(pad).contains(w))
    }

    fn wire_at(&self, p: &Project, w: Pos2) -> Option<usize> {
        let base = if self.touch_input { 12.0 } else { 6.0 };
        let tol = (base / self.zoom).max(2.0);
        p.wires.iter().rposition(|wi| wi.sheet == self.sheet && wi.pts().e().windows(2).any(|s| dist_to_seg(w, s[0], s[1]) < tol))
    }

    fn note_at(&self, p: &Project, w: Pos2) -> Option<usize> {
        let pad = if self.touch_input { 6.0 } else { 2.0 };
        p.notes.iter().rposition(|n| n.sheet == self.sheet && note_rect(n).expand(pad).contains(w))
    }

    fn pin_at(&self, p: &Project, w: Pos2) -> Option<Pos2> {
        let base = if self.touch_input { 14.0 } else { 7.0 };
        let tol = (base / self.zoom).max(3.0);
        p.components.iter().filter(|c| c.sheet == self.sheet).flat_map(|c| (0..c.pin_count()).map(move |i| c.pin_pos(i).e())).find(|q| q.distance(w) < tol)
    }

    fn is_connection(&self, p: &Project, nl: &Netlist, q: Pos2) -> bool {
        nl.points.iter().zip(&nl.point_sheet).any(|(x, sh)| *sh == self.sheet && x.e().distance(q) < 0.5) || p.wires.iter().any(|w| w.sheet == self.sheet && w.pts().e().windows(2).any(|s| dist_to_seg(q, s[0], s[1]) < 0.5))
    }

    fn finish_draft(&mut self, p: &mut Project) -> bool {
        let Some(mut pts) = self.draft.take() else { return false };
        simplify(&mut pts);
        if pts.len() >= 2 {
            let mut w = Wire::new(pts.c());
            w.sheet = self.sheet;
            w.bus = self.tool == Tool::Bus;
            w.gauge = self.wire_gauge;
            p.wires.push(w);
            self.sel = Sel::Wire(p.wires.len() - 1);
            return true;
        }
        false
    }

    pub fn delete_selection(&mut self, p: &mut Project) -> bool {
        if self.set.len() > 1 {
            return self.delete_set(p);
        }
        // A drag in progress points at items by index.
        self.cancel();
        match self.sel {
            Sel::Comp(i) if i < p.components.len() => {
                p.components.remove(i);
                self.highlight.clear();
            }
            Sel::Wire(i) if i < p.wires.len() => {
                p.wires.remove(i);
            }
            Sel::Note(i) if i < p.notes.len() => {
                p.notes.remove(i);
            }
            _ => return false,
        }
        self.sel = Sel::None;
        true
    }

    pub fn rotate(&mut self, p: &mut Project) {
        if self.tool == Tool::Select && self.transform_group(p, 0) {
            return;
        }
        match (self.sel, self.tool) {
            (Sel::Comp(i), Tool::Select) if i < p.components.len() => p.components[i].rot = (p.components[i].rot + 1) % 4,
            _ => self.place_rot = (self.place_rot + 1) % 4,
        }
    }

    pub fn mirror(&mut self, p: &mut Project, x: bool) {
        if self.tool == Tool::Select && self.transform_group(p, if x { 1 } else { 2 }) {
            return;
        }
        match (self.sel, self.tool) {
            (Sel::Comp(i), Tool::Select) if i < p.components.len() => {
                let c = &mut p.components[i];
                if x {
                    c.mirror_x = !c.mirror_x
                } else {
                    c.mirror_y = !c.mirror_y
                }
            }
            _ => {
                if x {
                    self.place_mx = !self.place_mx
                } else {
                    self.place_my = !self.place_my
                }
            }
        }
    }

    /// Draw and interact. Returns true when the project changed.
    pub fn show(&mut self, ui: &mut Ui, p: &mut Project, nl: &Netlist, mut rt: Option<&mut Runtime>) -> bool {
        let rect = ui.available_rect_before_wrap();
        self.view_rect = rect;
        let resp = ui.allocate_rect(rect, Sense::click_and_drag());
        let painter = ui.painter_at(rect);
        let o = rect.min;
        let mut changed = false;
        self.sync_selection();
        // A fitted view the user has not moved follows the window, also when the screen cuts the first size down.
        let follow = self.fitted.is_some_and(|(size, zoom, off)| size != rect.size() && zoom == self.zoom && off == self.offset);
        if self.fit_request || follow {
            self.fit(p, rect);
            self.fit_request = false;
        }
        let sim = rt.is_some();
        let lay = &self.layers;

        // --- pan & zoom (trackpad scroll pans, pinch / ⌘-scroll / multi-touch zooms around the cursor)
        self.touch_input = ui.input(|i| i.any_touches());
        if let Some(mt) = ui.input(|i| i.multi_touch())
            && rect.contains(mt.center_pos)
        {
            if (mt.zoom_delta - 1.0).abs() > 1e-4 {
                let before = self.to_world(o, mt.center_pos);
                self.zoom = (self.zoom * mt.zoom_delta).clamp(0.1, 8.0);
                self.offset = mt.center_pos - o - before.to_vec2() * self.zoom;
            }
            self.offset += mt.translation_delta;
        }
        if resp.hovered() {
            let (scroll, zoom, hover) = ui.input(|i| (i.smooth_scroll_delta(), i.zoom_delta(), i.pointer.hover_pos()));
            let zoom = if self.scroll_zooms && scroll.y != 0.0 { (scroll.y * 0.004).exp() } else { zoom };
            let scroll = if self.scroll_zooms { Vec2::ZERO } else { scroll };
            if zoom != 1.0 {
                if let Some(h) = hover {
                    let before = self.to_world(o, h);
                    self.zoom = (self.zoom * zoom).clamp(0.1, 8.0);
                    self.offset = h - o - before.to_vec2() * self.zoom;
                }
            } else {
                self.offset += scroll;
            }
        }
        if resp.dragged_by(PointerButton::Middle) || resp.dragged_by(PointerButton::Secondary) {
            self.offset += resp.drag_delta();
        }
        let hover = resp.hover_pos();
        let world = hover.map(|h| self.to_world(o, h));
        let snapped = world.map(|w| self.snap_pt(w));
        if let Some(w) = snapped {
            self.cursor = w;
        }
        let zs = self.zoom;
        let off = self.offset;
        let sc = move |q: Pos2| o + off + q.to_vec2() * zs;

        // --- background, faint dotted grid, sheet frame with corner crosshairs
        painter.rect_filled(rect, 0.0, bg());
        let frame = rect.shrink(22.0);
        if lay.grid {
            let w0 = self.to_world(o, frame.min);
            let w1 = self.to_world(o, frame.max);
            let mut step = self.grid;
            while step * zs < 9.0 {
                step *= 2.0;
            }
            if (w1.x - w0.x) / step * (w1.y - w0.y) / step < 60000.0 {
                let mut x = (w0.x / step).ceil() * step;
                while x <= w1.x {
                    let mut y = (w0.y / step).ceil() * step;
                    while y <= w1.y {
                        let major = ((x / step).round() as i64 % 5 == 0) && ((y / step).round() as i64 % 5 == 0);
                        painter.circle_filled(sc(pos2(x, y)), if major { 1.3 } else { 0.9 }, if major { faint() } else { grid() });
                        y += step;
                    }
                    x += step;
                }
            }
        }
        painter.rect_stroke(frame, 0.0, Stroke::new(1.0, sep()), egui::StrokeKind::Middle);
        for c in [frame.left_top(), frame.right_top(), frame.left_bottom(), frame.right_bottom()] {
            crosshair(&painter, c, 7.0, Stroke::new(1.2, ink()));
        }
        let painter = painter.with_clip_rect(frame.shrink(1.0));

        let lw = (1.4 * zs).clamp(1.0, 3.0);
        // --- wires: white; while simulating, energised ones bright and thick, the rest dim
        let vmax = rt.as_ref().map_or(1.0, |r| (0..nl.points.len()).map(|i| r.point_abs(i)).fold(1.0, f64::max));
        let scheme = self.scheme;
        let phases_v = self.phases.clone();
        let phase_of = |pt: usize| nl.point_net.get(pt).and_then(|&n| phases_v.get(n)).copied().unwrap_or(Phase::None);
        let colours = |ph: Phase| -> (Option<Color32>, Option<Color32>) { (crate::theme::phase_color(ph, scheme), (ph == Phase::PE).then(|| crate::theme::pe_stripe(scheme))) };
        let sel_net = match self.sel {
            Sel::Wire(wi) => nl.wire_net(wi),
            _ => None,
        };
        if lay.wires {
            if let Some(r) = rt.as_ref() {
                for (k, s) in nl.segs.iter().enumerate() {
                    if p.wires[s.wire].sheet != self.sheet {
                        continue;
                    }
                    let live = r.point_abs(s.a) > (0.02 * vmax).max(2.0) || r.seg_abs[k] > 1e-3;
                    let base = if p.wires[s.wire].bus { 2.4 } else { 1.0 };
                    let width = lw * base * if live { 1.7 } else { 1.0 };
                    let (a, b) = (sc(nl.points[s.a].e()), sc(nl.points[s.b].e()));
                    if lay.phases {
                        let (col, stripe) = colours(phase_of(s.a));
                        phase_seg(&painter, a, b, width, col, stripe, live);
                    } else {
                        painter.line_segment([a, b], Stroke::new(width, if live { ink() } else { faint() }));
                    }
                }
            } else {
                for (wi, w) in p.wires.iter().enumerate() {
                    if w.sheet != self.sheet {
                        continue;
                    }
                    let width = lw * if w.bus { 2.4 } else { 1.0 };
                    let pts: Vec<Pos2> = w.pts().e().into_iter().map(sc).collect();
                    let on_sel = sel_net.is_some() && nl.wire_net(wi) == sel_net;
                    if self.sel == Sel::Wire(wi) || self.set.wires.contains(&wi) {
                        painter.add(Shape::line(pts.clone(), Stroke::new(width + 4.0, faint())));
                    }
                    if on_sel && lay.phases {
                        // The selected net shows its phase colour.
                        let ph = nl.wire_net(wi).and_then(|n| self.phases.get(n)).copied().unwrap_or(Phase::None);
                        let (col, stripe) = colours(ph);
                        for s in pts.windows(2) {
                            phase_seg(&painter, s[0], s[1], width * 1.4, col, stripe, true);
                        }
                    } else {
                        painter.add(Shape::line(pts, Stroke::new(width, ink())));
                    }
                }
            }
        }
        if lay.nets && zs > 0.45 {
            for w in p.wires.iter().filter(|w| !w.net.is_empty() && w.sheet == self.sheet) {
                if let Some(at) = net_label_pos(&w.pts()) {
                    painter.text(sc(at.e()), Align2::LEFT_CENTER, w.net.to_uppercase(), FontId::monospace((9.5 * zs).clamp(8.0, 16.0)), ink());
                }
            }
        }
        // current-flow dots
        if let (Some(r), true) = (rt.as_deref_mut(), lay.wires) {
            let dt = ui.input(|i| i.stable_dt).min(0.1);
            for (k, s) in nl.segs.iter().enumerate() {
                if p.wires[s.wire].sheet != self.sheet {
                    continue;
                }
                // AC currents average to ~0, so they animate by magnitude.
                let i = if r.seg_ema[k].abs() > 0.3 * r.seg_abs[k] { r.seg_ema[k] } else { r.seg_abs[k] };
                if i.abs() < 1e-4 {
                    continue;
                }
                let speed = (20.0 + 30.0 * (i.abs() / 1e-4).log10()).clamp(20.0, 160.0) as f32 * i.signum() as f32;
                if self.motion {
                    r.seg_phase[k] = (r.seg_phase[k] + speed * dt).rem_euclid(16.0);
                }
                let (a, b) = (nl.points[s.a].e(), nl.points[s.b].e());
                let len = a.distance(b);
                let mut d = r.seg_phase[k];
                while d < len {
                    painter.circle_filled(sc(a + (b - a) * (d / len)), (1.8 * zs).clamp(1.2, 3.0), ink());
                    d += 16.0;
                }
            }
        }
        if lay.junctions {
            for (j, _) in nl.junctions.iter().zip(&nl.junction_sheet).filter(|(_, sh)| **sh == self.sheet) {
                let pt = nl.points.iter().zip(&nl.point_sheet).position(|(q, sh)| *sh == self.sheet && q.distance(*j) < 0.5).unwrap_or(0);
                let col = if sim && lay.phases { crate::theme::phase_color(phase_of(pt), scheme).filter(|c| c.r() as u32 + c.g() as u32 + c.b() as u32 >= 150).unwrap_or(ink()) } else { ink() };
                painter.circle_filled(sc(j.e()), (3.6 * zs).clamp(2.5, 6.0), col);
            }
        }
        if !sim && zs > 0.4 && lay.wires {
            for (d, _) in nl.dangling.iter().zip(&nl.dangling_sheet).filter(|(_, sh)| **sh == self.sheet) {
                painter.circle_stroke(sc(d.e()), (3.5 * zs).max(3.0), Stroke::new(1.0, dim()));
            }
        }

        // --- components
        let hovered_comp = world.and_then(|w| self.comp_at(p, w));
        let label_font = label_font(zs);
        let k = text_scale(zs);
        if lay.labels && zs > 0.3 {
            let key = (self.layout_key, self.sheet, (k * 16.0) as i32);
            if self.labels.as_ref().is_none_or(|l| l.0 != key) {
                self.labels = Some((key, voltcad_core::layout::labels(p, self.sheet, &voltcad_core::layout::canvas_rows(k))));
            }
        }
        for (ci, c) in p.components.iter().enumerate() {
            if c.sheet != self.sheet {
                continue;
            }
            if !lay.parts {
                break;
            }
            let st = rt.as_ref().map(|r| r.state[ci].clone());
            let closed = st.as_ref().map_or(normal_closed(c), |s| if c.kind.clickable() || c.kind.is_linked_contact() { s.closed } else { normal_closed(c) });
            let angle = st.as_ref().map_or(-std::f32::consts::FRAC_PI_2, |s| s.angle);
            let xf = |q: Vec2| sc(c.xf(q.c()).e());
            if let Some(s) = &st {
                match c.kind {
                    k if (k.is_coil() || k == Kind::Solenoid) && s.energized => {
                        painter.rect_filled(Rect::from_two_pos(xf(vec2(-16.0, -10.0)), xf(vec2(16.0, 10.0))), 0.0, ink());
                    }
                    Kind::PilotLamp | Kind::Led | Kind::Buzzer if s.glow > 0.05 => {
                        let col = crate::config::colour(c).map_or(ink(), crate::theme::lens_color);
                        painter.circle_filled(xf(Vec2::ZERO), 21.0 * zs, col.gamma_multiply(0.2 * s.glow));
                        painter.circle_filled(xf(Vec2::ZERO), 12.0 * zs, col.gamma_multiply(s.glow));
                    }
                    Kind::Heater if s.glow > 0.05 => {
                        painter.rect_filled(Rect::from_two_pos(xf(vec2(-8.0, -20.0)), xf(vec2(8.0, 20.0))), 0.0, ink().gamma_multiply(0.6 * s.glow));
                    }
                    _ => {}
                }
            }
            let hot = sim && c.kind.clickable() && hovered_comp == Some(ci);
            let selected = self.sel == Sel::Comp(ci) || self.set.comps.contains(&ci);
            let width = if selected || hot { lw * 1.8 } else { lw };
            paint_prims(&painter, &symbol(c, closed, angle), &xf, Stroke::new(width, ink()), zs);
            if selected || self.highlight.contains(&ci) {
                let bb = Rect::from_two_pos(sc(c.bbox().e().min), sc(c.bbox().e().max)).expand(6.0);
                if selected {
                    painter.extend(Shape::dashed_line(&[bb.left_top(), bb.right_top(), bb.right_bottom(), bb.left_bottom(), bb.left_top()], Stroke::new(1.0, ink()), 4.0, 3.0));
                }
                // corner brackets
                let k = 6.0;
                for (corner, dx, dy) in [(bb.left_top(), k, k), (bb.right_top(), -k, k), (bb.left_bottom(), k, -k), (bb.right_bottom(), -k, -k)] {
                    painter.line_segment([corner, corner + vec2(dx, 0.0)], Stroke::new(1.2, ink()));
                    painter.line_segment([corner, corner + vec2(0.0, dy)], Stroke::new(1.2, ink()));
                }
            }
            for i in 0..c.pin_count() {
                let pp = sc(c.pin_pos(i).e());
                if lay.pins && zs > 0.7 && !matches!(c.kind, Kind::Ground | Kind::Terminal) {
                    let local = c.kind.info().pins[i];
                    let dir = xf_local(crate::geom::vec2(local.1, local.2), c.rot, c.mirror_x, c.mirror_y).e();
                    let shift = if dir.y.abs() >= dir.x.abs() { vec2(3.0, -dir.y.signum() * 9.0) } else { vec2(-dir.x.signum() * 9.0, -6.0) };
                    painter.text(pp + shift * zs, Align2::LEFT_CENTER, c.pin_label(i), FontId::monospace(voltcad_core::layout::pin_label_size(c) * zs), dim());
                }
            }
            if lay.labels && zs > 0.3 {
                if c.kind == Kind::Terminal {
                    if strip_head(&p.components, ci) {
                        let bb = c.bbox().e();
                        painter.text(sc(pos2(bb.min.x - 5.0, bb.center().y)), Align2::RIGHT_CENTER, format!("{}:", c.designator), FontId::monospace(label_font), ink());
                    }
                } else if let Some((at, left)) = self.labels.as_ref().and_then(|l| l.1.get(ci).copied().flatten()) {
                    let al = if left { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER };
                    let at = sc(at.e());
                    let tag_rect = painter.text(at, al, c.designator.to_uppercase(), FontId::monospace(label_font), ink());
                    // Meters show the phase they measure, in its colour.
                    let meter = matches!(c.kind, Kind::Voltmeter | Kind::Ammeter) || matches!(c.kind.lib().map(|d| &d.model), Some(Model::Meter { .. }));
                    if meter && lay.phases {
                        let ph = nl.pin_net(ci, 0).and_then(|n| self.phases.get(n)).copied().unwrap_or(Phase::None);
                        if let Some(col) = crate::theme::phase_color(ph, scheme).filter(|_| matches!(ph, Phase::L1 | Phase::L2 | Phase::L3 | Phase::N)) {
                            let col = if !is_light() && (col.r() as u32 + col.g() as u32 + col.b() as u32) < 150 { Color32::from_rgb(150, 150, 150) } else { col };
                            let (pos, a2) = if left { (tag_rect.right_center() + vec2(5.0, 0.0), Align2::LEFT_CENTER) } else { (tag_rect.left_center() - vec2(5.0, 0.0), Align2::RIGHT_CENTER) };
                            painter.text(pos, a2, format!("[{}]", ph.name()), FontId::monospace(label_font), col);
                        }
                    }
                    painter.text(at + vec2(0.0, 13.0 * k * zs), al, c.value.to_uppercase(), FontId::monospace(8.5 * k * zs), dim());
                    if let Some(s) = &st {
                        let ac = c.value.to_ascii_uppercase().contains("AC");
                        let readout = match c.kind {
                            Kind::Voltmeter => Some(if ac { format!("{} RMS", fmt_si(s.rms, "V")) } else { fmt_si(s.reading, "V") }),
                            Kind::Ammeter => Some(if ac { format!("{} RMS", fmt_si(s.rms, "A")) } else { fmt_si(s.reading, "A") }),
                            Kind::Motor3Ph => Some(format!("{} RMS", fmt_si(s.reading, "A"))),
                            Kind::Overload | Kind::Fuse if s.tripped => Some("TRIPPED".into()),
                            Kind::ContactorCoil | Kind::TimerCoil if s.energized => Some("ON".into()),
                            Kind::Lib(_) => match &c.kind.lib().unwrap().model {
                                Model::Meter { what, .. } => Some(match what.as_str() {
                                    "W" => fmt_si(s.rms, "W"),
                                    "kWh" => format!("{:.4} kWh", s.rms),
                                    "PF" => format!("cos φ {:.2}", s.rms),
                                    "Hz" => fmt_si(s.rms, "Hz"),
                                    _ => format!("{} RMS", fmt_si(s.rms, "A")),
                                }),
                                Model::Breaker { .. } if s.tripped => Some("TRIPPED".into()),
                                Model::DcSupply => Some(fmt_si(s.rms, "V")),
                                Model::Motor { .. } => Some(format!("{} RMS", fmt_si(s.reading, "A"))),
                                Model::Coil { .. } if s.energized => Some("ON".into()),
                                _ => None,
                            },
                            _ => None,
                        };
                        if let Some(txt) = readout {
                            boxed(&painter, at + vec2(0.0, 30.0 * k * zs), txt, 9.5 * k * zs, left);
                        }
                    }
                }
            }
        }
        // --- text notes
        if lay.notes {
            for (ni, n) in p.notes.iter().enumerate() {
                if n.sheet != self.sheet {
                    continue;
                }
                let at = sc(pos2(n.pos[0], n.pos[1]));
                painter.text(at, Align2::LEFT_CENTER, n.text.to_uppercase(), FontId::monospace((10.0 * zs).clamp(7.0, 20.0)), ink());
                if self.sel == Sel::Note(ni) || self.set.notes.contains(&ni) {
                    let r = note_rect(n);
                    painter.line_segment([sc(r.left_bottom()), sc(r.right_bottom())], Stroke::new(1.0, ink()));
                }
            }
        }

        // --- tool previews
        if !sim {
            if let (Tool::Place(kind), Some(at)) = (self.tool, snapped) {
                let mut g = Component::new(kind, at.c(), String::new());
                g.rot = self.place_rot;
                g.mirror_x = self.place_mx;
                g.mirror_y = self.place_my;
                let prims = symbol(&g, normal_closed(&g), -std::f32::consts::FRAC_PI_2);
                paint_prims(&painter, &prims, &|q| sc(g.xf(q.c()).e()), Stroke::new(lw, dim()), zs);
            }
            if let (Some(d), Some(at)) = (&self.draft, snapped) {
                let mut pts: Vec<Pos2> = d.iter().copied().map(sc).collect();
                pts.extend(self.route(*d.last().unwrap(), at).into_iter().map(sc));
                let width = if self.tool == Tool::Bus { lw * 2.4 } else { lw };
                for s in pts.windows(2) {
                    painter.extend(Shape::dashed_line(&[s[0], s[1]], Stroke::new(width, ink()), 6.0, 4.0));
                }
            }
            if let (Some(w), Some(s)) = (world, snapped) {
                if let Some(pp) = self.pin_at(p, w) {
                    painter.circle_stroke(sc(pp), 6.0, Stroke::new(1.2, ink()));
                }
                if matches!(self.tool, Tool::Wire | Tool::Bus | Tool::Text | Tool::Ruler | Tool::Probe) {
                    crosshair(&painter, sc(s), 8.0, Stroke::new(1.0, ink()));
                }
            }
        }
        if let Some((a, b)) = self.ruler {
            let (sa, sb) = (sc(a), sc(b));
            painter.line_segment([sa, sb], Stroke::new(1.0, ink()));
            crosshair(&painter, sa, 5.0, Stroke::new(1.0, ink()));
            crosshair(&painter, sb, 5.0, Stroke::new(1.0, ink()));
            let d = a.distance(b) / UNITS_PER_MM;
            boxed(&painter, sa + (sb - sa) / 2.0 + vec2(8.0, -12.0), format!("{d:.1} MM"), 11.0, true);
        }

        // --- environment popover: hover a sensor or operator device to set its real-world input
        let env_capable = |c: &Component| {
            matches!(c.kind, Kind::PushNO | Kind::PushNC | Kind::EStop | Kind::ToggleSwitch | Kind::Selector | Kind::LimitSwitch)
                || matches!(c.kind.lib().map(|d| &d.model), Some(Model::Sensor { .. }) | Some(Model::Switch { op: Op::Toggle | Op::Momentary | Op::Rotary(_), .. }))
        };
        let ptr = ui.input(|i| i.pointer.hover_pos());
        let over_pop = ptr.is_some_and(|q| self.env_rect.expand(10.0).contains(q));
        if self.tool == Tool::Select && self.draft.is_none() && self.drag.is_none() {
            match hovered_comp.filter(|&ci| env_capable(&p.components[ci])) {
                Some(ci) if !over_pop => self.env_ci = Some(ci),
                _ if over_pop || self.env_hold => {}
                _ => self.env_ci = None,
            }
        } else {
            self.env_ci = None;
        }
        if let Some(ci) = self.env_ci.filter(|&ci| ci < p.components.len()) {
            let live = rt.as_ref().map(|r| (r.state[ci].closed, r.state[ci].reading));
            let at = sc(p.components[ci].bbox().e().right_top()) + vec2(14.0, 0.0);
            let resp = egui::Area::new(egui::Id::unique("env_popover")).order(egui::Order::Foreground).fixed_pos(at).show(ui.ctx(), |ui| {
                egui::Frame::popup(ui.style()).fill(deep()).stroke(Stroke::new(1.0, ink())).show(ui, |ui| {
                    ui.set_width(250.0);
                    changed |= self.env_controls(ui, &mut p.components[ci], live);
                })
            });
            self.env_rect = resp.response.rect;
        } else {
            self.env_rect = Rect::NOTHING;
        }

        // --- interaction
        if rt.is_none() {
            self.reading = None;
        }
        let (pressed, released, double) = ui.input(|i| (i.pointer.primary_pressed(), i.pointer.primary_released(), i.pointer.button_double_clicked(PointerButton::Primary)));
        if self.tool == Tool::Probe && resp.clicked() {
            if let Some(wi) = world.and_then(|w| self.wire_at(p, w)) {
                self.probe_request = nl.segs.iter().find(|s| s.wire == wi).map(|s| nl.nets[nl.point_net[s.a]].name.clone());
            }
        } else if self.tool == Tool::Ruler {
            if resp.drag_started_by(PointerButton::Primary)
                && let Some(s) = ui.input(|i| i.pointer.press_origin()).map(|s| self.snap_pt(self.to_world(o, s))) {
                    self.ruler = Some((s, s));
                }
            if let (Some((a, _)), Some(s), true) = (self.ruler, snapped, resp.dragged_by(PointerButton::Primary)) {
                self.ruler = Some((a, s));
            }
        } else if let Some(r) = rt.as_deref_mut() {
            // Live operation of push buttons (held), breakers / E-stop / switches (toggle), overload and fuse reset.
            if pressed && resp.hovered() {
                let lib_model = hovered_comp.and_then(|ci| p.components[ci].kind.lib()).map(|d| &d.model);
                if let (Some(ci), Some(model)) = (hovered_comp, lib_model) {
                    match model {
                        Model::Breaker { .. } if r.state[ci].tripped => r.reset_breaker(p, ci),
                        Model::Switch { op: Op::Momentary, .. } if crate::config::momentary(&p.components[ci]) => {
                            p.components[ci].actuated = true;
                            self.held = Some(ci);
                        }
                        Model::Switch { op: Op::Rotary(n), .. } => {
                            let c = &mut p.components[ci];
                            c.position = c.position.saturating_add(1) % n;
                            c.actuated = c.position != 0;
                        }
                        Model::Switch { op: Op::Toggle | Op::Momentary, .. } | Model::Breaker { .. } => {
                            let c = &mut p.components[ci];
                            c.actuated = !c.actuated;
                        }
                        _ => {}
                    }
                } else if let Some(ci) = hovered_comp.filter(|&ci| p.components[ci].kind.clickable()) {
                    let des = p.components[ci].designator.clone();
                    let tripped = p.components.iter().zip(&r.state).any(|(k, s)| k.kind == Kind::Overload && k.designator == des && s.tripped);
                    let c = &mut p.components[ci];
                    match c.kind {
                        Kind::PushNO | Kind::PushNC if crate::config::momentary(c) => {
                            c.actuated = true;
                            self.held = Some(ci);
                        }
                        Kind::OverloadNC if tripped => r.reset_overload(p, ci),
                        Kind::Fuse => {
                            if r.state[ci].tripped {
                                r.reset_fuse(p, ci);
                            }
                        }
                        _ => c.actuated = !c.actuated,
                    }
                }
                self.sel = hovered_comp.map_or(Sel::None, Sel::Comp);
            }
            if released
                && let Some(c) = self.held.take().and_then(|ci| p.components.get_mut(ci)) {
                    c.actuated = false;
                }
            let mut hovered_seg = false;
            if let (Some(w), Some(h)) = (world, hover)
                && let Some(k) = nl.segs.iter().position(|s| p.wires[s.wire].sheet == self.sheet && dist_to_seg(w, nl.points[s.a].e(), nl.points[s.b].e()) < 5.0 / zs) {
                    let s = &nl.segs[k];
                    let now = ui.input(|i| i.time);
                    if reading_due(self.reading, k, now) {
                        self.reading = Some(Reading { seg: k, at: now, volts: r.point_v(s.a), amps: r.sim.current(r.seg_elem[k]).abs() });
                    }
                    let held = self.reading.unwrap();
                    let ph = phase_of(s.a);
                    let txt = format!("{}{}  {}  I={}", nl.nets[nl.point_net[s.a]].name.to_uppercase(), if ph == Phase::None { String::new() } else { format!(" [{}]", ph.name()) }, fmt_si(held.volts, "V"), fmt_si(held.amps, "A"));
                    boxed(&painter, h + vec2(14.0, 14.0), txt, 11.0, true);
                    hovered_seg = true;
                }
            if !hovered_seg {
                self.reading = None;
            }
        } else if let (Some(w), Some(at)) = (world, snapped) {
            let right_click = resp.clicked_by(PointerButton::Secondary);
            match self.tool {
                Tool::Place(kind) => {
                    if resp.clicked() {
                        let mut c = Component::new(kind, at.c(), p.next_designator(kind.info().prefix));
                        c.rot = self.place_rot;
                        c.mirror_x = self.place_mx;
                        c.mirror_y = self.place_my;
                        c.sheet = self.sheet;
                        p.components.push(c);
                        self.sel = Sel::Comp(p.components.len() - 1);
                        changed = true;
                    }
                    if right_click {
                        self.tool = Tool::Select;
                    }
                }
                Tool::Text => {
                    if resp.clicked() {
                        p.notes.push(Note { pos: [at.x, at.y], text: "NOTE".into(), sheet: self.sheet });
                        self.sel = Sel::Note(p.notes.len() - 1);
                        self.tool = Tool::Select;
                        changed = true;
                    }
                }
                Tool::Wire | Tool::Bus | Tool::Select => {
                    let on_pin = self.pin_at(p, w);
                    if resp.clicked() || double {
                        if self.draft.is_some() {
                            let target = on_pin.unwrap_or(at);
                            let last = *self.draft.as_ref().unwrap().last().unwrap();
                            let tail = self.route(last, target);
                            self.draft.as_mut().unwrap().extend(tail);
                            if double || self.is_connection(p, nl, target) {
                                changed |= self.finish_draft(p);
                            }
                        } else if self.tool != Tool::Select || on_pin.is_some() {
                            self.draft = Some(vec![on_pin.unwrap_or(at)]);
                        } else {
                            let hit = match (self.note_at(p, w), hovered_comp, self.wire_at(p, w)) {
                                (Some(ni), _, _) => Sel::Note(ni),
                                (None, Some(ci), _) => Sel::Comp(ci),
                                (None, None, Some(wi)) => Sel::Wire(wi),
                                _ => Sel::None,
                            };
                            let m = ui.input(|i| i.modifiers);
                            if (m.command || m.shift) && hit != Sel::None {
                                // Shift adds, Cmd toggles; the set is kept as is otherwise.
                                let mut s = self.set.clone();
                                s.add(hit, m.command);
                                self.set_selection(s);
                            } else if !(m.command || m.shift) {
                                self.sel = hit;
                            }
                            self.keyboard_focus = false;
                        }
                    }
                    if right_click {
                        changed |= self.finish_draft(p);
                    }
                    if self.tool == Tool::Select && self.draft.is_none() {
                        changed |= self.drag_items(ui, &resp, p, o, w);
                    }
                }
                Tool::Probe | Tool::Ruler => {}
            }
        }

        // --- rubber band: solid for window (left→right), dashed for crossing (right→left)
        if let Some((a, b)) = self.band {
            let r = Rect::from_two_pos(sc(a), sc(b));
            if b.x >= a.x {
                painter.rect_filled(r, 0.0, ink().gamma_multiply(0.06));
                painter.rect_stroke(r, 0.0, Stroke::new(1.0, ink()), egui::StrokeKind::Middle);
            } else {
                painter.rect_filled(r, 0.0, dim().gamma_multiply(0.12));
                let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                painter.extend(Shape::dashed_line(&pts, Stroke::new(1.0, ink()), 5.0, 4.0));
            }
        }
        if self.keyboard_focus
            && let Sel::Comp(ci) = self.sel
                && let Some(c) = p.components.get(ci).filter(|c| c.sheet == self.sheet) {
                    let r = Rect::from_two_pos(sc(c.bbox().e().min), sc(c.bbox().e().max)).expand(9.0);
                    let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
                    painter.extend(Shape::dashed_line(&pts, Stroke::new(1.5, ink()), 4.0, 3.0));
                }
        // --- status line
        let status = if let Some(r) = rt.as_ref() {
            format!("T = {}   {}", fmt_si(r.sim.t, "S"), r.error.clone().unwrap_or_default().to_uppercase())
        } else {
            let tool = match self.tool {
                Tool::Select => "SELECT".to_string(),
                Tool::Wire => "WIRE".into(),
                Tool::Bus => "BUS".into(),
                Tool::Place(k) => format!("PLACE {}", k.info().name.to_uppercase()),
                Tool::Probe => "PROBE".into(),
                Tool::Text => "TEXT".into(),
                Tool::Ruler => "RULER".into(),
            };
            let (div, u) = if self.units_mm { (UNITS_PER_MM, "MM") } else { (UNITS_PER_MM * 25.4, "IN") };
            format!("X {:.2} {u}   Y {:.2} {u}   ZOOM {:.0}%   TOOL: {}", self.cursor.x / div, self.cursor.y / div, self.zoom * 100.0, tool)
        };
        painter.text(frame.left_bottom() + vec2(12.0, -10.0), Align2::LEFT_BOTTOM, status, FontId::monospace(11.0), dim());
        if let Some(mood) = self.mascot {
            let cell = 3.0;
            let sz = crate::mascot::size(cell);
            crate::mascot::draw(&painter, frame.right_bottom() - sz - vec2(18.0, 14.0), cell, mood, ui.input(|i| i.time), self.motion);
            if self.motion {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(80));
            }
        }
        changed
    }

    /// Move a component (its attached wire ends follow orthogonally) or a text note.
    fn drag_items(&mut self, ui: &Ui, resp: &egui::Response, p: &mut Project, o: Pos2, w: Pos2) -> bool {
        if resp.drag_started_by(PointerButton::Primary) {
            let origin = ui.input(|i| i.pointer.press_origin()).map(|s| self.to_world(o, s));
            if let Some(ow) = origin {
                let on_pin = self.pin_at(p, ow).is_some();
                let hit_comp = if on_pin { None } else { self.comp_at(p, ow) };
                let hit_note = self.note_at(p, ow);
                let in_group = self.set.len() > 1 && (hit_comp.is_some_and(|c| self.set.comps.contains(&c)) || hit_note.is_some_and(|n| self.set.notes.contains(&n)) || self.wire_at(p, ow).is_some_and(|wi| self.set.wires.contains(&wi)));
                if in_group {
                    self.group_drag = Some((ow, self.plan(p)));
                } else if hit_note.is_none() && hit_comp.is_none() && !on_pin {
                    self.band = Some((ow, ow));
                }
            }
            if let (Some(ow), None, None) = (origin, &self.group_drag, &self.band) {
                if let Some(ni) = self.note_at(p, ow) {
                    self.drag = Some(Drag::Note { note: ni, start_mouse: ow, start_pos: p.notes[ni].pos });
                    self.sel = Sel::Note(ni);
                } else if let Some(ci) = if self.pin_at(p, ow).is_some() { None } else { self.comp_at(p, ow) } {
                    let c = &p.components[ci];
                    let mut attached = Vec::new();
                    let mut orig = Vec::new();
                    for (wi, wr) in p.wires.iter().enumerate() {
                        if wr.sheet != c.sheet {
                            continue;
                        }
                        let pts = wr.pts().e();
                        let before = attached.len();
                        for pin in 0..c.pin_count() {
                            let pp = c.pin_pos(pin).e();
                            if pts[0].distance(pp) < 0.5 {
                                attached.push((wi, false, pin));
                            } else if pts.last().unwrap().distance(pp) < 0.5 {
                                attached.push((wi, true, pin));
                            }
                        }
                        if attached.len() > before {
                            orig.push((wi, wr.points.clone()));
                        }
                    }
                    self.drag = Some(Drag::Comp { comp: ci, start_mouse: ow, start_pos: c.pos, attached, orig });
                    self.sel = Sel::Comp(ci);
                }
            }
        }
        let mut changed = false;
        if resp.dragged_by(PointerButton::Primary) {
            if let Some((start, plan)) = &self.group_drag {
                let d = select::snapped(self, *start, w);
                self.apply_move(p, plan, d);
                changed = true;
            }
            if let Some(b) = self.band.as_mut() {
                b.1 = w;
            }
            // Auto-scroll when dragging past the edge.
            if (self.band.is_some() || self.group_drag.is_some())
                && let Some(h) = ui.input(|i| i.pointer.hover_pos()) {
                    let r = self.view_rect.shrink(24.0);
                    let push = vec2(if h.x < r.left() { 1.0 } else if h.x > r.right() { -1.0 } else { 0.0 }, if h.y < r.top() { 1.0 } else if h.y > r.bottom() { -1.0 } else { 0.0 });
                    if push != Vec2::ZERO {
                        self.offset += push * 10.0;
                        ui.ctx().request_repaint();
                    }
                }
            match &self.drag {
                Some(Drag::Note { note, start_mouse, start_pos }) => {
                    let t = self.snap_pt(pos2(start_pos[0], start_pos[1]) + (w - *start_mouse));
                    p.notes[*note].pos = [t.x, t.y];
                    changed = true;
                }
                Some(Drag::Comp { comp, start_mouse, start_pos, attached, orig }) => {
                    let target = self.snap_pt(pos2(start_pos[0], start_pos[1]) + (w - *start_mouse));
                    p.components[*comp].pos = [target.x, target.y];
                    for (wi, pts) in orig {
                        p.wires[*wi].points = pts.clone();
                    }
                    for &(wi, last, pin) in attached {
                        let np = p.components[*comp].pin_pos(pin).e();
                        let mut pts = p.wires[wi].pts().e();
                        if last {
                            pts.reverse();
                        }
                        let old_end = pts[0];
                        pts[0] = np;
                        if self.ortho {
                            let horiz = (old_end.y - pts[1].y).abs() < 0.01;
                            if pts.len() == 2 {
                                let far = pts[1];
                                let corner = if horiz { pos2(far.x, np.y) } else { pos2(np.x, far.y) };
                                if corner.distance(far) > 0.01 {
                                    pts.insert(1, corner);
                                }
                            } else if horiz {
                                pts[1].y = np.y;
                            } else {
                                pts[1].x = np.x;
                            }
                        }
                        if last {
                            pts.reverse();
                        }
                        p.wires[wi].points = pts.iter().map(|q| [q.x, q.y]).collect();
                    }
                    changed = true;
                }
                None => {}
            }
        }
        if resp.drag_stopped() {
            if let Some((a, b)) = self.band.take() {
                let picked = self.band_pick(p, a, b);
                let m = ui.input(|i| i.modifiers);
                let mut s = if m.shift || m.command { self.set.clone() } else { SelSet::default() };
                if m.command {
                    for &c in &picked.comps {
                        s.add(Sel::Comp(c), true);
                    }
                    for &wi in &picked.wires {
                        s.add(Sel::Wire(wi), true);
                    }
                    for &n in &picked.notes {
                        s.add(Sel::Note(n), true);
                    }
                } else {
                    s.union(&picked);
                }
                self.set_selection(s);
            }
            if let Some((_, plan)) = self.group_drag.take() {
                let _ = plan;
                changed = true;
            }
            if let Some(Drag::Comp { orig, .. }) = self.drag.take() {
                for (wi, _) in orig {
                    let mut pts = p.wires[wi].pts().e();
                    simplify(&mut pts);
                    p.wires[wi].points = pts.iter().map(|q| [q.x, q.y]).collect();
                }
                // Dropped onto its neighbour: the wire between them has no length left.
                p.wires.retain(|w| w.points.len() >= 2);
            }
        }
        changed
    }

    /// Auto-wire: join pairs of unconnected pins that face each other on one line with a straight wire.
    pub fn auto_wire(p: &mut Project, nl: &Netlist) -> usize {
        let mut free = Vec::new();
        for (ci, c) in p.components.iter().enumerate() {
            for i in 0..c.pin_count() {
                if nl.pin_net(ci, i).is_some_and(|n| nl.nets[n].pins.len() == 1 && nl.nets[n].wires.is_empty()) {
                    let local = c.kind.info().pins[i];
                    let dir = xf_local(crate::geom::vec2(local.1, local.2), c.rot, c.mirror_x, c.mirror_y).e();
                    let dir = if dir.x.abs() > dir.y.abs() { vec2(dir.x.signum(), 0.0) } else { vec2(0.0, dir.y.signum()) };
                    free.push((ci, c.pin_pos(i).e(), dir));
                }
            }
        }
        let mut used = HashSet::new();
        let mut added = 0;
        for a in 0..free.len() {
            if used.contains(&a) {
                continue;
            }
            let (ca, pa, da) = free[a];
            let best = (0..free.len())
                .filter(|&b| b != a && !used.contains(&b) && free[b].0 != ca && p.components[free[b].0].sheet == p.components[ca].sheet)
                .filter(|&b| {
                    let (_, pb, db) = free[b];
                    let d = pb - pa;
                    let along = d.dot(da);
                    along > 0.0 && (d - da * along).length() < 0.5 && db.dot(da) < -0.5 && along <= 400.0
                })
                .min_by(|&x, &y| pa.distance(free[x].1).total_cmp(&pa.distance(free[y].1)));
            if let Some(b) = best {
                let mut w = Wire::new(vec![pa, free[b].1].c());
                w.sheet = p.components[ca].sheet;
                p.wires.push(w);
                used.insert(a);
                used.insert(b);
                added += 1;
            }
        }
        added
    }
}

/// World geometry (voltcad-core) → screen-side egui types.
pub trait ToEgui {
    type Out;
    fn e(self) -> Self::Out;
}
impl ToEgui for crate::geom::Pos2 {
    type Out = Pos2;
    fn e(self) -> Pos2 {
        self.into()
    }
}
impl ToEgui for crate::geom::Vec2 {
    type Out = Vec2;
    fn e(self) -> Vec2 {
        self.into()
    }
}
impl ToEgui for crate::geom::Rect {
    type Out = Rect;
    fn e(self) -> Rect {
        self.into()
    }
}
impl ToEgui for Vec<crate::geom::Pos2> {
    type Out = Vec<Pos2>;
    fn e(self) -> Vec<Pos2> {
        self.into_iter().map(Into::into).collect()
    }
}

/// egui types → world geometry for voltcad-core.
pub trait ToCore {
    type Out;
    fn c(self) -> Self::Out;
}
impl ToCore for Pos2 {
    type Out = crate::geom::Pos2;
    fn c(self) -> crate::geom::Pos2 {
        self.into()
    }
}
impl ToCore for Vec2 {
    type Out = crate::geom::Vec2;
    fn c(self) -> crate::geom::Vec2 {
        self.into()
    }
}
impl ToCore for Vec<Pos2> {
    type Out = Vec<crate::geom::Pos2>;
    fn c(self) -> Vec<crate::geom::Pos2> {
        self.into_iter().map(Into::into).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_fitted_drawing_stays_above_the_status_line() {
        for id in ["dol", "rc", "fr", "timer", "star_delta"] {
            let p = voltcad_core::examples::by_id(id).unwrap();
            for size in [vec2(560.0, 500.0), vec2(960.0, 725.0)] {
                let mut c = Canvas::default();
                c.fit(&p, Rect::from_min_size(pos2(90.0, 95.0), size));
                let low = p.components.iter().map(|k| k.bbox().max.y).fold(f32::MIN, f32::max) * c.zoom + c.offset.y;
                // The status text is 11 pt high and ends 32 pt above the edge.
                assert!(low < size.y - 46.0, "{id} {size:?}: {low}");
            }
        }
    }

    #[test]
    fn the_reading_holds_for_a_second_and_follows_the_pointer() {
        let r = Reading { seg: 3, at: 10.0, volts: 1.0, amps: 2.0 };
        assert!(reading_due(None, 3, 10.0));
        assert!(!reading_due(Some(r), 3, 10.5));
        assert!(reading_due(Some(r), 3, 11.0));
        assert!(reading_due(Some(r), 4, 10.1));
    }

    #[test]
    fn fit_keeps_every_tag_in_view() {
        let p = voltcad_core::examples::by_id("dol").unwrap();
        for size in [vec2(430.0, 500.0), vec2(960.0, 725.0)] {
            let mut c = Canvas::default();
            c.fit(&p, Rect::from_min_size(pos2(90.0, 95.0), size));
            let rows = voltcad_core::layout::canvas_rows(text_scale(c.zoom));
            for (part, tag) in p.components.iter().zip(voltcad_core::layout::labels(&p, 0, &rows)) {
                let Some((at, left)) = tag else { continue };
                let r = voltcad_core::layout::label_rect(at, left, &rows(0, part)).e();
                let on_screen = Rect::from_min_max(r.min * c.zoom + c.offset, r.max * c.zoom + c.offset);
                assert!(Rect::from_min_size(Pos2::ZERO, size).contains_rect(on_screen), "{} at {size:?}: {on_screen:?}", part.designator);
            }
        }
    }

    #[test]
    fn a_far_note_is_inside_the_view_after_fit() {
        let mut p = voltcad_core::examples::by_id("dol").unwrap();
        p.notes.push(Note { pos: [3000.0, -2000.0], text: "far away".into(), sheet: 0 });
        let rect = Rect::from_min_size(pos2(90.0, 95.0), vec2(960.0, 725.0));
        let mut c = Canvas::default();
        c.fit(&p, rect);
        let n = note_rect(p.notes.last().unwrap());
        let (a, b) = (n.min * c.zoom + c.offset, n.max * c.zoom + c.offset);
        let view = Rect::from_min_size(Pos2::ZERO, rect.size());
        assert!(view.contains(a) && view.contains(b), "{a:?} {b:?}");
    }
}
