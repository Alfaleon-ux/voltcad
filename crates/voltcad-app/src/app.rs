//! Application shell in the monochrome "technical blueprint" style: title row, PLAY/PAUSE/STOP toolbar with
//! speed stops and menus, left tool rail, canvas, right SCHEMATIC / COMPONENTS / LAYERS panel, and a
//! collapsible diagnostics panel (scope, netlist, rules check, troubleshooting).

use crate::dots;
use crate::hub;
use crate::canvas::{fmt_si, paint_prims, Canvas, Sel, Tool};
use crate::components::{all_kinds, classification, device_type, normal_closed, symbol, Category, Component, Kind};
use crate::settings::{Settings, ACTIONS};
use crate::menubar::{Cmd, MenuBar};
use crate::netlist::{self, Level, Netlist};
use crate::phase::{self, Phase, Scheme};
use crate::scope::Scope;
use crate::project::Project;
use crate::solver::Runtime;
use crate::theme::*;
use crate::troubleshoot::{self, Severity};
use crate::hubs::HubKind;
use crate::{examples, export};
use egui::{pos2, vec2, Align, Align2, Color32, CornerRadius, FontId, Key, Layout, Pos2, Rect, RichText, Sense, Stroke, Ui};
use std::path::PathBuf;
use std::sync::mpsc::Receiver;

#[derive(PartialEq, Clone, Copy)]
pub(crate) enum Mode {
    Schematic,
    Simulation,
}

#[derive(PartialEq, Clone, Copy)]
pub(crate) enum Tab {
    Scope,
    Netlist,
    Drc,
    Trouble,
}

const GAUGES: [f32; 9] = [0.5, 0.75, 1.0, 1.5, 2.5, 4.0, 6.0, 10.0, 16.0];
const SNAPS_MM: [f32; 4] = [1.25, 2.5, 5.0, 10.0];
pub(crate) const SPEEDS: [f64; 4] = [0.5, 1.0, 2.0, 5.0];

pub struct VoltApp {
    /// `doc_key` of the drawing as it is in its file (or as it was opened).
    saved_key: u64,
    /// Asks about unsaved changes; a field so that tests don't open a dialog.
    ask_unsaved: fn(&str) -> Option<bool>,
    pub(crate) project: Project,
    pub(crate) path: Option<PathBuf>,
    pub(crate) canvas: Canvas,
    pub(crate) mode: Mode,
    pub(crate) nl: Netlist,
    pub(crate) rt: Option<Runtime>,
    pub(crate) running: bool,
    pub(crate) sim_debt: f64,
    pub(crate) speed_mul: f64,
    pub(crate) search: String,
    pub(crate) lib_search: String,
    pub(crate) tab: Tab,
    pub(crate) show_diag: bool,
    pub(crate) show_panel: bool,
    pub(crate) show_help: bool,
    pub(crate) status: String,
    pub(crate) probes: Vec<String>,
    pub(crate) last_kind: Option<Kind>,
    pub(crate) ai_question: String,
    pub(crate) ai_key: String,
    pub(crate) ai_answer: String,
    pub(crate) ai_job: Option<Receiver<Result<String, String>>>,
    pub(crate) screenshot: Option<PathBuf>,
    pub(crate) frame: u64,
    pub(crate) scope: Scope,
    pub(crate) menubar: Option<MenuBar>,
    /// Undo / redo as snapshots of the saved document.
    pub(crate) undo: Vec<String>,
    pub(crate) redo: Vec<String>,
    pub(crate) last_json: String,
    pub(crate) clip: Option<crate::canvas::Clip>,
    pub(crate) phases: Vec<Phase>,
    pub(crate) scheme: Scheme,
    pub(crate) settings: Settings,
    pub(crate) capture_key: Option<usize>,
    pub(crate) lib_view: u8,
    /// Component library filter by pack id ("" = every pack).
    pub(crate) lib_pack: String,
    /// Fingerprint of the drawing the netlist was built from.
    pub(crate) nl_hash: u64,
    /// Lightweight fingerprint of the project used to skip per-frame JSON serialization.
    pub(crate) doc_fp: u64,
    pub(crate) erc_cache: Vec<netlist::Issue>,
    pub(crate) erc_cache_key: (u64, Vec<String>),
    pub(crate) lib_show_all: std::collections::HashSet<String>,
    pub(crate) last_device: Option<DeviceClass>,
    pub(crate) last_autosave: f64,
    pub(crate) feedback: crate::feedback::Feedback,
    pub(crate) last_input: f64,
    pub(crate) hub: crate::hubs::HubState,
    pub(crate) fault_run: Option<crate::hubs::FaultRun>,
    /// The egui context, kept so settings can be applied from anywhere.
    pub(crate) ctx: Option<egui::Context>,
    #[cfg(test)]
    pub(crate) last_rail_rect: Rect,
    #[cfg(test)]
    pub(crate) last_diag_rect: Rect,
}


/// Uppercase monospace label with a little letter-spacing.
pub(crate) fn t(s: impl AsRef<str>) -> RichText {
    RichText::new(s.as_ref().to_uppercase()).monospace().extra_letter_spacing(0.8)
}

/// Outlined (or filled when `on`) pill; `small` for the panels.
pub(crate) fn button(ui: &mut Ui, text: &str, on: bool, small: bool) -> egui::Response {
    let label = t(text).size(if small { 11.5 } else { T_BODY }).color(if on { bg() } else { ink() });
    ui.add(
        egui::Button::new(label)
            .fill(if on { ink() } else { Color32::TRANSPARENT })
            .stroke(Stroke::new(1.0, if on { ink() } else { dim() }))
            .corner_radius(CornerRadius::same(255))
            .min_size(vec2(0.0, 26.0)),
    )
}

#[derive(Clone, Copy)]
enum Icon {
    Home,
    Fit,
    Learn,
    Feedback,
    Theme,
    Heart,
}

/// Small outlined toolbar icon button, drawn with lines so it follows the theme. `tip` is also its
/// accessible name for VoiceOver.
fn icon_button(ui: &mut Ui, icon: Icon, on: bool, tip: &str) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(32.0, 26.0), Sense::click());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Button, true, tip));
    let p = ui.painter();
    let fg = if on { bg() } else { ink() };
    if on {
        p.rect_filled(rect, 5.0, ink());
    } else if resp.hovered() {
        p.rect_filled(rect, 5.0, hover());
    }
    p.rect_stroke(rect, 5.0, Stroke::new(1.0, if on { ink() } else { dim() }), egui::StrokeKind::Inside);
    if resp.has_focus() {
        p.rect_stroke(rect.expand(2.0), 6.0, Stroke::new(2.0, ink()), egui::StrokeKind::Outside);
    }
    let c = rect.center();
    let st = Stroke::new(1.4, fg);
    match icon {
        Icon::Learn => {
            // Mortarboard: diamond top, cap band, tassel.
            let top = [c + vec2(0.0, -7.0), c + vec2(10.0, -2.5), c + vec2(0.0, 2.0), c + vec2(-10.0, -2.5)];
            p.add(egui::Shape::convex_polygon(top.to_vec(), fg, Stroke::NONE));
            p.line_segment([c + vec2(-6.0, 0.0), c + vec2(-6.0, 4.5)], st);
            p.line_segment([c + vec2(6.0, 0.0), c + vec2(6.0, 4.5)], st);
            p.line_segment([c + vec2(-6.0, 4.5), c + vec2(6.0, 4.5)], st);
            p.line_segment([c + vec2(10.0, -2.5), c + vec2(10.0, 5.0)], st);
            p.circle_filled(c + vec2(10.0, 6.0), 1.4, fg);
        }
        Icon::Home => hub::rail_icon(p, hub::RailIcon::Home, c, fg),
        Icon::Fit => {
            // Frame corners around a small sheet.
            for (x, y) in [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)] {
                let q = c + vec2(11.0 * x, 8.0 * y);
                p.add(egui::Shape::line(vec![q - vec2(5.0 * x, 0.0), q, q - vec2(0.0, 4.0 * y)], st));
            }
            p.rect_stroke(Rect::from_center_size(c, vec2(10.0, 6.0)), 1.0, st, egui::StrokeKind::Middle);
        }
        Icon::Heart => hub::rail_icon(p, hub::RailIcon::Heart, c, fg),
        Icon::Feedback => {
            // Speech bubble with a star.
            let b = Rect::from_center_size(c + vec2(0.0, -1.5), vec2(18.0, 12.0));
            p.rect_stroke(b, 3.0, st, egui::StrokeKind::Middle);
            p.line_segment([b.left_bottom() + vec2(4.0, 0.0), b.left_bottom() + vec2(3.0, 4.0)], st);
            p.line_segment([b.left_bottom() + vec2(3.0, 4.0), b.left_bottom() + vec2(8.0, 0.0)], st);
            let pts: Vec<Pos2> = (0..10).map(|k| {
                let a = std::f32::consts::PI * (k as f32 / 5.0) - std::f32::consts::FRAC_PI_2;
                let r = if k % 2 == 0 { 4.2 } else { 1.8 };
                b.center() + vec2(a.cos() * r, a.sin() * r)
            }).collect();
            p.add(egui::Shape::closed_line(pts, Stroke::new(1.1, fg)));
        }
        Icon::Theme => {
            // Half-filled circle: light/dark.
            p.circle_stroke(c, 7.0, st);
            let half: Vec<Pos2> = (0..=16).map(|k| {
                let a = -std::f32::consts::FRAC_PI_2 + std::f32::consts::PI * k as f32 / 16.0;
                c + vec2(a.cos() * 7.0, a.sin() * 7.0)
            }).collect();
            p.add(egui::Shape::convex_polygon(half, fg, Stroke::NONE));
        }
    }
    resp.on_hover_text(tip)
}

/// A value in dots between its name and unit.
fn reading(ui: &mut Ui, name: &str, value: &str, unit: &str) {
    ui.horizontal(|ui| {
        ui.label(t(name).size(T_CAPTION).color(dim()));
        dots::label(ui, 2.2, value, value);
        // Not `t`: units keep their case.
        ui.label(RichText::new(unit).monospace().size(T_CAPTION).color(dim()));
    });
}

/// Square checkbox: white fill with a dark tick when on.
pub(crate) fn check(ui: &mut Ui, on: bool) -> egui::Response {
    let (rect, resp) = ui.allocate_exact_size(vec2(18.0, 18.0), Sense::click());
    let p = ui.painter();
    if on {
        p.rect_filled(rect, 3.0, ink());
        p.line_segment([rect.min + vec2(4.0, 9.5), rect.min + vec2(8.0, 13.5)], Stroke::new(2.0, bg()));
        p.line_segment([rect.min + vec2(8.0, 13.5), rect.min + vec2(14.5, 5.0)], Stroke::new(2.0, bg()));
    } else {
        p.rect_stroke(rect, 3.0, Stroke::new(1.0, ink()), egui::StrokeKind::Inside);
    }
    resp
}

/// Horizontal pill slider over discrete steps; returns true when the step changed.
pub(crate) fn pill_slider(ui: &mut Ui, idx: &mut usize, steps: usize, width: f32) -> bool {
    let (rect, resp) = ui.allocate_exact_size(vec2(width, 24.0), Sense::click_and_drag());
    let p = ui.painter();
    p.rect_stroke(rect, 12.0, Stroke::new(1.2, ink()), egui::StrokeKind::Inside);
    let frac = (*idx as f32 + 1.0) / steps as f32;
    let fill = Rect::from_min_size(rect.min + vec2(3.0, 3.0), vec2((rect.width() - 6.0) * frac, rect.height() - 6.0));
    p.rect_filled(fill, 9.0, ink());
    if let Some(pos) = resp.interact_pointer_pos() {
        let k = (((pos.x - rect.left()) / rect.width() * steps as f32).ceil() as usize).clamp(1, steps) - 1;
        if k != *idx {
            *idx = k;
            return true;
        }
    }
    false
}

/// Small line icons for the tool rail, drawn around `c`.
pub(crate) fn tool_icon(p: &egui::Painter, tool: usize, c: Pos2, col: Color32) {
    let s = Stroke::new(1.6, col);
    let v = |x: f32, y: f32| c + vec2(x, y);
    match tool {
        0 => {
            let pts = vec![v(-6.0, -10.0), v(-6.0, 8.0), v(-1.5, 3.5), v(2.0, 11.0), v(5.0, 9.6), v(1.5, 2.5), v(7.5, 2.5)];
            p.add(egui::Shape::closed_line(pts, s));
        }
        1 => {
            let pts: Vec<Pos2> = (0..=14)
                .map(|k| {
                    let t = k as f32 / 14.0;
                    let a = v(-8.0, 8.0);
                    let (b1, b2, d) = (v(2.0, 8.0), v(-2.0, -8.0), v(8.0, -8.0));
                    let u = 1.0 - t;
                    (a.to_vec2() * u * u * u + b1.to_vec2() * 3.0 * u * u * t + b2.to_vec2() * 3.0 * u * t * t + d.to_vec2() * t * t * t).to_pos2()
                })
                .collect();
            p.add(egui::Shape::line(pts, s));
            p.circle_filled(v(-8.0, 8.0), 2.5, col);
            p.circle_filled(v(8.0, -8.0), 2.5, col);
        }
        2 => {
            p.rect_stroke(Rect::from_center_size(c, vec2(12.0, 12.0)), 0.0, s, egui::StrokeKind::Middle);
            for (a, b) in [((0.0, -11.0), (0.0, -6.0)), ((0.0, 6.0), (0.0, 11.0)), ((-11.0, 0.0), (-6.0, 0.0)), ((6.0, 0.0), (11.0, 0.0))] {
                p.line_segment([v(a.0, a.1), v(b.0, b.1)], s);
            }
        }
        3 => {
            for y in [-6.0, 0.0, 6.0] {
                p.line_segment([v(-10.0, y), v(10.0, y)], s);
            }
        }
        4 => {
            p.circle_stroke(c, 7.0, s);
            p.circle_filled(c, 2.5, col);
            p.line_segment([v(-12.0, 0.0), v(-7.0, 0.0)], s);
            p.line_segment([v(7.0, 0.0), v(12.0, 0.0)], s);
        }
        5 => {
            p.text(c, Align2::CENTER_CENTER, "T", FontId::monospace(22.0), col);
        }
        6 => {
            let (dx, dy) = (vec2(0.707, -0.707), vec2(0.707, 0.707));
            let corner = |a: f32, b: f32| c + dx * a + dy * b;
            p.add(egui::Shape::closed_line(vec![corner(-12.0, -4.5), corner(12.0, -4.5), corner(12.0, 4.5), corner(-12.0, 4.5)], s));
            for k in -2..=2 {
                let x = k as f32 * 4.5;
                p.line_segment([corner(x, -4.5), corner(x, if k % 2 == 0 { -0.5 } else { -2.0 })], s);
            }
        }
        _ => {
            p.circle_stroke(c, 6.0, s);
            p.circle_stroke(c, 2.2, s);
            for k in 0..8 {
                let a = k as f32 * std::f32::consts::TAU / 8.0;
                let d = vec2(a.cos(), a.sin());
                p.line_segment([c + d * 7.5, c + d * 10.5], Stroke::new(2.6, col));
            }
        }
    }
}

/// Short list description: "BREAKER", "CONTACTOR", ...
pub(crate) fn short_name(k: Kind) -> &'static str {
    match k {
        Kind::Mcb | Kind::Mccb => "BREAKER",
        Kind::ContactorCoil | Kind::MainContacts => "CONTACTOR",
        Kind::AuxNO | Kind::AuxNC => "AUX CONTACT",
        Kind::Overload | Kind::OverloadNC | Kind::OverloadNO => "OVERLOAD RELAY",
        Kind::Motor3Ph => "3~ MOTOR",
        Kind::PushNO => "START (NO)",
        Kind::PushNC => "STOP (NC)",
        Kind::EStop => "E-STOP (NC)",
        Kind::PilotLamp => "PILOT LAMP",
        Kind::Terminal => "TERMINAL STRIP",
        Kind::AcSource3Ph => "3~ SUPPLY",
        Kind::Transformer => "CONTROL TRANSFORMER",
        Kind::Fuse => "FUSE",
        Kind::TimerCoil | Kind::TimerNO | Kind::TimerNC => "TIMER RELAY",
        Kind::Voltmeter => "VOLTMETER",
        Kind::Ammeter => "AMMETER",
        _ => "",
    }
}

/// Global style: SF Mono everywhere, near-black panels, thin white outlines, rounded controls.
pub fn apply_style(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    if let Ok(bytes) = std::fs::read("/System/Library/Fonts/SFNSMono.ttf") {
        fonts.font_data.insert("sfmono".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        for fam in [egui::FontFamily::Monospace, egui::FontFamily::Proportional] {
            fonts.families.entry(fam).or_default().insert(0, "sfmono".into());
        }
    }
    // "ui": the system font, for the Settings window's standard macOS look.
    let mut ui_fam: Vec<String> = Vec::new();
    if let Ok(bytes) = std::fs::read("/System/Library/Fonts/SFNS.ttf") {
        fonts.font_data.insert("sfui".into(), std::sync::Arc::new(egui::FontData::from_owned(bytes)));
        ui_fam.push("sfui".into());
    }
    ui_fam.extend(fonts.families.get(&egui::FontFamily::Proportional).cloned().unwrap_or_default().into_iter().filter(|f| f != "sfmono"));
    fonts.families.insert(egui::FontFamily::Name("ui".into()), ui_fam);
    ctx.set_fonts(fonts);
    ctx.set_theme(if is_light() { egui::Theme::Light } else { egui::Theme::Dark });
    let mut v = if is_light() { egui::Visuals::light() } else { egui::Visuals::dark() };
    v.panel_fill = bg();
    v.window_fill = bg();
    v.extreme_bg_color = deep();
    v.faint_bg_color = hover();
    v.override_text_color = Some(ink());
    v.selection.bg_fill = if is_light() { Color32::from_rgb(200, 196, 186) } else { Color32::from_rgb(90, 90, 90) };
    v.selection.stroke = Stroke::new(1.0, ink());
    v.window_stroke = Stroke::new(1.0, ink());
    v.window_corner_radius = CornerRadius::same(8);
    v.menu_corner_radius = CornerRadius::same(6);
    for (w, fill) in [(&mut v.widgets.noninteractive, bg()), (&mut v.widgets.inactive, bg()), (&mut v.widgets.hovered, hover()), (&mut v.widgets.active, faint()), (&mut v.widgets.open, hover())] {
        w.bg_fill = fill;
        w.weak_bg_fill = fill;
        w.corner_radius = CornerRadius::same(5);
        w.fg_stroke = Stroke::new(1.2, ink());
    }
    v.widgets.noninteractive.bg_stroke = Stroke::new(1.0, sep());
    v.widgets.inactive.bg_stroke = Stroke::new(1.0, faint());
    v.widgets.hovered.bg_stroke = Stroke::new(1.0, ink());
    v.widgets.noninteractive.fg_stroke = Stroke::new(1.0, ink());
    ctx.set_visuals(v);
    ctx.all_styles_mut(|s| {
        s.spacing.item_spacing = vec2(8.0, 7.0);
        s.spacing.button_padding = vec2(12.0, 4.0);
        for (ts, size) in [(egui::TextStyle::Body, 13.0), (egui::TextStyle::Button, 13.0), (egui::TextStyle::Monospace, 13.0), (egui::TextStyle::Heading, 16.0), (egui::TextStyle::Small, 10.5)] {
            s.text_styles.insert(ts, FontId::monospace(size));
        }
    });
}

impl VoltApp {
    pub fn new(screenshot: Option<PathBuf>) -> Self {
        let settings = Settings::load();
        crate::packs::startup(&settings);
        let project = examples::dol_starter();
        let nl = netlist::build(&project);
        Self {
            saved_key: doc_key(&project),
            ask_unsaved: |name| crate::platform::get().ask_unsaved(name),
            project,
            path: None,
            canvas: Canvas::default(),
            mode: Mode::Schematic,
            nl,
            rt: None,
            running: false,
            sim_debt: 0.0,
            speed_mul: 1.0,
            search: String::new(),
            lib_search: String::new(),
            tab: Tab::Scope,
            show_diag: false,
            show_panel: true,
            show_help: false,
            status: "Loaded example: DOL 3-phase motor starter".into(),
            probes: Vec::new(),
            last_kind: None,
            ai_question: String::new(),
            ai_key: std::env::var("ANTHROPIC_API_KEY").unwrap_or_default(),
            ai_answer: String::new(),
            ai_job: None,
            screenshot,
            frame: 0,
            scope: Scope::default(),
            menubar: None,
            undo: Vec::new(),
            redo: Vec::new(),
            last_json: String::new(),
            clip: None,
            phases: Vec::new(),
            scheme: Scheme::Iec,
            settings,
            capture_key: None,
            lib_view: 0,
            lib_pack: String::new(),
            nl_hash: 0,
            doc_fp: 0,
            erc_cache: Vec::new(),
            erc_cache_key: (0, Vec::new()),
            lib_show_all: std::collections::HashSet::new(),
            last_device: None,
            last_autosave: 0.0,
            feedback: Default::default(),
            last_input: 0.0,
            hub: Default::default(),
            fault_run: None,
            ctx: None,
            #[cfg(test)]
            last_rail_rect: Rect::NOTHING,
            #[cfg(test)]
            last_diag_rect: Rect::NOTHING,
        }
    }

    /// Push saved preferences into the canvas, scope and window.
    pub fn apply_settings(&mut self, ctx: &egui::Context) {
        let s = &self.settings;
        self.canvas.grid = s.grid_mm * UNITS_PER_MM;
        self.canvas.snap = s.snap;
        self.canvas.wire_gauge = s.wire_gauge;
        self.canvas.ortho = s.ortho;
        self.canvas.layers.junctions = s.junctions;
        self.canvas.scroll_zooms = s.scroll_zooms;
        self.scheme = [Scheme::Iec, Scheme::UsId, Scheme::ColorBlind][s.scheme.min(2) as usize];
        self.scope.rate = s.scope_rate.min(3);
        ctx.set_zoom_factor(s.ui_scale.clamp(0.7, 1.6));
        let light = match s.theme {
            1 => true,
            2 => ctx.system_theme() == Some(egui::Theme::Light),
            _ => false,
        };
        set_light(light);
        apply_style(ctx);
        let motion = if s.reduce_motion { 0.0 } else { 0.14 };
        ctx.all_styles_mut(|s| s.animation_time = motion);
    }

    pub(crate) fn export_opts(&self) -> export::ExportOpts {
        let s = &self.settings;
        export::ExportOpts { a4: s.page_a4, drawn_by: s.drawn_by.clone(), drawing_no: s.drawing_no.clone(), revision: s.revision.clone(), bom_cols: s.bom_cols, sheet: self.canvas.sheet }
    }

    /// Put File / Edit / View / Insert / Tools / Window / Help into the macOS menu bar.
    pub fn install_menu(&mut self) {
        self.menubar = Some(MenuBar::install());
    }

    pub(crate) fn undo_step(&mut self, back: bool) {
        let (from, to) = if back { (&mut self.undo, &mut self.redo) } else { (&mut self.redo, &mut self.undo) };
        let Some(prev) = from.pop() else { return };
        match Project::from_text(&prev, false) {
            Ok(p) => {
                to.push(std::mem::replace(&mut self.last_json, prev));
                self.project = p;
                self.canvas.forget(self.project.sheets.len());
            }
            Err(e) => self.status = format!("Couldn't go back to that step: {e}"),
        }
    }

    /// Copy (or cut) the whole selection, including the wires between selected parts.
    pub(crate) fn copy(&mut self, cut: bool) {
        self.canvas.sync_selection();
        if let Some(clip) = self.canvas.copy_set(&self.project) {
            self.status = format!("{} {} item(s)", if cut { "Cut" } else { "Copied" }, clip.comps.len() + clip.wires.len() + clip.notes.len());
            self.clip = Some(clip);
            if cut {
                self.canvas.delete_set(&mut self.project);
            }
        }
    }

    /// Paste the clipboard one grid step down-right of the last paste, renumbering taken designators.
    pub(crate) fn paste(&mut self) {
        let Some(clip) = self.clip.clone() else { return };
        let step = (self.canvas.grid * 2.0).max(20.0);
        self.canvas.paste_clip(&mut self.project, &clip, vec2(step, step));
        // The next paste lands one more step away.
        let mut next = clip;
        next.comps.iter_mut().for_each(|c| c.pos = [c.pos[0] + step, c.pos[1] + step]);
        next.wires.iter_mut().for_each(|w| w.points.iter_mut().for_each(|q| *q = [q[0] + step, q[1] + step]));
        next.notes.iter_mut().for_each(|n| n.pos = [n.pos[0] + step, n.pos[1] + step]);
        self.clip = Some(next);
    }

    pub(crate) fn run_cmd(&mut self, ctx: &egui::Context, cmd: Cmd) {
        // With a hub on screen the drawing is hidden, so no menu command may change it.
        let edit = self.mode == Mode::Schematic && self.hub.open.is_none();
        // While typing in a field, clipboard commands go to the field.
        if ctx.egui_wants_keyboard_input() {
            match cmd {
                Cmd::Copy => return ctx.send_viewport_cmd(egui::ViewportCommand::RequestCopy),
                Cmd::Cut => return ctx.send_viewport_cmd(egui::ViewportCommand::RequestCut),
                Cmd::Paste => return ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste),
                Cmd::SelectAll | Cmd::Undo | Cmd::Redo | Cmd::Delete => return,
                _ => {}
            }
        }
        match cmd {
            Cmd::New => self.new_project(),
            Cmd::Quit => ctx.send_viewport_cmd(egui::ViewportCommand::Close),
            Cmd::Open => self.open(),
            Cmd::Save => self.save(),
            Cmd::SaveAs => self.save_as(false),
            Cmd::SaveRon => self.save_as(true),
            Cmd::ExportPdf => self.export("pdf"),
            Cmd::ExportSvg => self.export("svg"),
            Cmd::ExportBom => self.export("csv"),
            Cmd::ExampleDol => {
                self.replace(examples::dol_starter());
            }
            Cmd::ExampleRc => {
                self.replace(examples::rc_filter());
            }
            Cmd::ExampleStarDelta => {
                self.replace(examples::star_delta());
            }
            Cmd::ExampleFwdRev => {
                self.replace(examples::forward_reverse());
            }
            Cmd::ExampleTimer => {
                self.replace(examples::timer_delay());
            }
            Cmd::Undo if edit => self.undo_step(true),
            Cmd::Redo if edit => self.undo_step(false),
            Cmd::Cut if edit => self.copy(true),
            Cmd::Copy => {
                self.copy(false);
                // The browser only sends a paste when its clipboard holds something.
                #[cfg(target_arch = "wasm32")]
                ctx.copy_text(self.status.clone());
            }
            Cmd::Paste if edit => self.paste(),
            Cmd::Duplicate if edit => {
                self.copy(false);
                self.paste();
            }
            Cmd::SelectAll => self.canvas.select_all(&self.project),
            Cmd::Delete if edit => {
                self.canvas.delete_selection(&mut self.project);
            }
            Cmd::Rotate if edit => self.canvas.rotate(&mut self.project),
            Cmd::MirrorX if edit => self.canvas.mirror(&mut self.project, true),
            Cmd::MirrorY if edit => self.canvas.mirror(&mut self.project, false),
            Cmd::ZoomIn => self.canvas.zoom_by(1.25),
            Cmd::ZoomOut => self.canvas.zoom_by(0.8),
            Cmd::Fit => self.canvas.fit_request = true,
            Cmd::Grid => self.canvas.layers.grid = !self.canvas.layers.grid,
            Cmd::Scope => {
                self.show_diag = !(self.show_diag && self.tab == Tab::Scope);
                self.tab = Tab::Scope;
            }
            Cmd::Inspector => self.show_panel = !self.show_panel,
            Cmd::Phases => self.canvas.layers.phases = !self.canvas.layers.phases,
            Cmd::Insert(kind) => self.place(kind),
            Cmd::Text if edit => self.canvas.tool = Tool::Text,
            Cmd::AutoWire if edit => self.auto_wire(),
            Cmd::Drc => self.drc(),
            Cmd::Simulate => self.play(),
            Cmd::Stop => self.stop_sim(),
            Cmd::DcOp => self.dc_op(),
            Cmd::Transient => self.batch_transient(),
            Cmd::Netlist => {
                self.show_diag = true;
                self.tab = Tab::Netlist;
            }
            Cmd::Troubleshoot => {
                self.show_diag = true;
                self.tab = Tab::Trouble;
            }
            Cmd::Home => self.open_hub(HubKind::Home),
            Cmd::Settings => self.open_hub(HubKind::Settings),
            Cmd::LearningHub => self.toggle_hub(HubKind::Learning),
            Cmd::Donate => self.open_hub(HubKind::Donate),
            Cmd::FeedbackHub => self.open_hub(HubKind::Feedback),
            Cmd::Section(k) => self.set_section(ctx, k as usize, None),
            Cmd::Shortcuts => self.show_help = true,
            _ => {}
        }
    }

    pub(crate) fn file_title(&self) -> String {
        let stem = self.path.as_ref().and_then(|p| p.file_stem()).map(|s| s.to_string_lossy().to_string()).unwrap_or_else(|| self.project.name.replace(['/', ' '], "_"));
        format!("VOLTCAD // {}.voltcad // v{}", stem.to_uppercase(), env!("CARGO_PKG_VERSION"))
    }

    /// Does the drawing hold changes that aren't in its file? Operating switches doesn't count.
    pub(crate) fn unsaved(&self) -> bool {
        #[cfg(target_arch = "wasm32")]
        if crate::platform::web::saving() {
            return true; // not saved until the server says so
        }
        doc_key(&self.project) != self.saved_key
    }

    /// Ask about unsaved changes before they would be lost. False: stay with this drawing.
    pub(crate) fn may_discard(&mut self) -> bool {
        if !self.unsaved() {
            return true;
        }
        match (self.ask_unsaved)(&self.project.name) {
            Some(true) => {
                self.save();
                !self.unsaved() // still unsaved when the save dialog was cancelled or the write failed
            }
            answer => answer == Some(false),
        }
    }

    /// Put a new drawing (no file yet) in place of this one. False when the person kept the old one.
    pub(crate) fn replace(&mut self, p: Project) -> bool {
        let go = self.may_discard();
        if go {
            self.load(p, None);
        }
        go
    }

    /// An empty drawing in place of this one.
    pub(crate) fn new_project(&mut self) {
        self.replace(Project { name: "Untitled".into(), ..Default::default() });
    }

    /// Take over a drawing without asking; see `replace` and `open_file`.
    fn load(&mut self, p: Project, path: Option<PathBuf>) {
        self.stop_sim();
        self.status = format!("Opened {}", p.name);
        self.project = p;
        self.saved_key = doc_key(&self.project);
        self.path = path;
        self.fault_run = None;
        self.canvas.sheet = 0;
        self.canvas.forget(self.project.sheets.len());
        self.canvas.fit_request = true;
        self.probes.clear();
        self.undo.clear();
        self.redo.clear();
        self.last_json.clear();
        self.nl_hash = 0;
        self.doc_fp = 0;
        self.erc_cache.clear();
        self.erc_cache_key = (0, Vec::new());
        // The home screen has done its job.
        if self.hub.open == Some(HubKind::Home) {
            self.close_hub();
        }
    }

    // ---------- simulation control
    pub(crate) fn start_sim(&mut self) {
        self.canvas.cancel();
        if !matches!(self.canvas.tool, Tool::Probe | Tool::Ruler) {
            self.canvas.tool = Tool::Select;
        }
        self.nl = netlist::build(&self.project);
        let probes: Vec<usize> = self.probes.iter().filter_map(|n| self.nl.nets.iter().position(|x| &x.name == n)).collect();
        self.rt = Some(Runtime::new(&self.project, &self.nl, &probes));
        self.mode = Mode::Simulation;
        self.running = true;
        self.sim_debt = 0.0;
        self.show_diag = true;
        self.tab = Tab::Scope;
    }

    pub(crate) fn stop_sim(&mut self) {
        self.rt = None;
        self.running = false;
        self.mode = Mode::Schematic;
        if let Some(c) = self.canvas.release().and_then(|ci| self.project.components.get_mut(ci)) {
            c.actuated = false;
        }
        for c in &mut self.project.components {
            if matches!(c.kind, Kind::PushNO | Kind::PushNC) {
                c.actuated = false;
            }
        }
    }

    pub fn play(&mut self) {
        if self.rt.is_some() {
            self.running = true;
        } else {
            self.start_sim();
        }
    }

    pub(crate) fn dc_op(&mut self) {
        self.start_sim();
        self.running = false;
        if let Some(rt) = &mut self.rt {
            rt.dc_op(&self.project);
            self.status = rt.error.clone().unwrap_or_else(|| "DC operating point solved (capacitors open, inductors shorted)".into());
        }
    }

    pub(crate) fn batch_transient(&mut self) {
        self.start_sim();
        self.running = false;
        let stop = self.project.sim.stop_time;
        if let Some(rt) = &mut self.rt {
            let mut n = 0;
            let budget = Budget::new(10.0);
            while rt.sim.t < stop && n < 500_000 && !budget.spent() && rt.step(&self.project) {
                n += 1;
            }
            let cut = if rt.sim.t < stop { " (stopped early: raise the time step or lower the stop time)" } else { "" };
            self.status = rt.error.clone().unwrap_or_else(|| format!("Transient: {} steps to {}{cut}", n, fmt_si(rt.sim.t, "s")));
        }
    }

    pub(crate) fn advance(&mut self, dt_real: f64) {
        let (Some(rt), true) = (&mut self.rt, self.running) else { return };
        self.sim_debt += dt_real * self.project.sim.speed * self.speed_mul;
        let h = rt.sim.h;
        let mut steps = 0;
        // A large drawing takes long per step: draw a frame in between so the window stays alive.
        let budget = Budget::new(0.05);
        while self.sim_debt >= h && steps < 3000 && !budget.spent() {
            if !rt.step(&self.project) {
                self.running = false;
                self.status = rt.error.clone().unwrap_or_default();
                break;
            }
            self.sim_debt -= h;
            steps += 1;
        }
        if steps == 3000 || budget.spent() {
            self.sim_debt = 0.0; // can't keep up: slow down rather than freeze
        }
    }

    /// Mascot mood from what the app is doing.
    pub(crate) fn mood(&self, now: f64) -> crate::mascot::Mood {
        use crate::mascot::Mood;
        if let Some((m, _, until)) = &self.hub.react
            && now < *until {
                return *m;
            }
        if self.ai_job.is_some() {
            Mood::Thinking
        } else if self.sim_status() == "FAULT" {
            Mood::Worried
        } else if self.running {
            Mood::Happy
        } else if now - self.last_input > 60.0 {
            Mood::Sleepy
        } else {
            Mood::Idle
        }
    }

    pub(crate) fn sim_status(&self) -> &'static str {
        match &self.rt {
            None => "READY",
            Some(r) if r.error.is_some() || r.state.iter().any(|s| s.tripped) => "FAULT",
            Some(_) if self.running => "RUNNING",
            Some(_) => "PAUSED",
        }
    }

    // ---------- files
    pub(crate) fn save_as(&mut self, ron_format: bool) {
        let (ext, desc) = if ron_format { ("ron", "RON project") } else { ("voltcad", "VoltCAD project (JSON)") };
        if let Some(path) = crate::platform::get().pick_save(desc, &[ext], &format!("{}.{ext}", crate::settings::file_stem(&self.project.name))) {
            self.write_project(path);
        }
    }

    pub(crate) fn save(&mut self) {
        match self.path.clone() {
            Some(p) => self.write_project(p),
            None => self.save_as(false),
        }
    }

    pub(crate) fn write_project(&mut self, path: PathBuf) {
        let ron_format = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ron"));
        self.project.record_packs();
        let text = if ron_format { self.project.to_ron() } else { self.project.to_json() };
        if text.is_empty() {
            self.status = "Save failed: the drawing couldn't be written out".into();
            return; // never replace a good file with nothing
        }
        self.status = match crate::settings::write_atomic(&path, text.as_bytes()) {
            Ok(()) => {
                self.saved_key = doc_key(&self.project);
                // On the web this only started the save; `web_frame` reports how it went.
                let s = if cfg!(target_arch = "wasm32") && path.starts_with("/cloud") { "Saving…".into() } else { format!("Saved {}", path.display()) };
                self.settings.add_recent(&path.to_string_lossy());
                self.save_settings();
                self.path = Some(path);
                s
            }
            Err(e) => format!("Save failed: {e}"),
        };
    }

    pub(crate) fn open(&mut self) {
        let Some(path) = crate::platform::get().pick_open("Project", &["voltcad", "json", "ron"]) else { return };
        self.open_file(path);
    }

    /// Open a project file (from the dialog, the command line or a file dropped on the window).
    pub fn open_file(&mut self, path: PathBuf) {
        let ron_format = path.extension().is_some_and(|e| e.eq_ignore_ascii_case("ron"));
        match crate::settings::read_limited(&path).and_then(|t| Project::from_text(&t, ron_format)) {
            Ok(_) if !self.may_discard() => {}
            // A file picked in the browser or opened from a public share can't be written back in place.
            Ok(p) if cfg!(target_arch = "wasm32") && (path.starts_with("/picked") || path.starts_with("/public")) => self.load(p, None),
            Ok(p) => {
                self.settings.add_recent(&path.to_string_lossy());
                self.save_settings();
                self.load(p, Some(path))
            }
            Err(e) => self.status = format!("Open failed: {e}"),
        }
    }

    /// A file dropped on the window, or on the web also one picked: a library pack or a project.
    fn take_file(&mut self, path: PathBuf) {
        if path.extension().is_some_and(|e| e == "voltlib") {
            self.install_pack(path, false);
            self.open_hub(HubKind::Settings);
            self.hub.tabs[1] = 3;
        } else {
            self.open_file(path);
        }
    }

    /// Dropped files and whatever the browser finished since the last frame.
    #[cfg(target_arch = "wasm32")]
    fn web_frame(&mut self, ctx: &egui::Context) {
        use crate::platform::web::{self, Event};
        for f in ctx.input(|i| i.raw.dropped_files.clone()) {
            web::dropped(f);
        }
        for e in web::events() {
            match e {
                Event::Opened(path, desc) if desc == crate::hubs::PROFILE => self.import_profile(&path, ctx.input(|i| i.time)),
                Event::Opened(path, _) => self.take_file(path),
                Event::Saved(path) => self.status = format!("Saved {}", path.file_name().unwrap_or_default().to_string_lossy()),
                Event::SaveFailed(e) => {
                    self.saved_key = 0;
                    self.status = format!("Save failed: {e}");
                }
                Event::Failed(e) => self.status = e,
            }
        }
        web::set_dirty(self.unsaved());
    }

    pub(crate) fn export(&mut self, ext: &str) {
        let Some(path) = crate::platform::get().pick_save(&ext.to_uppercase(), &[ext], &format!("{}.{ext}", crate::settings::file_stem(&self.project.name))) else { return };
        let nl = netlist::build(&self.project);
        let bytes = match ext {
            "pdf" => export::pdf_with(&self.project, &nl, &self.export_opts()),
            "svg" => export::svg_with(&self.project, &nl, &self.export_opts()).into_bytes(),
            _ => export::bom_csv_with(&self.project, self.settings.bom_cols).into_bytes(),
        };
        self.status = match crate::settings::write_atomic(&path, &bytes) {
            Ok(()) => format!("Exported {}", path.display()),
            Err(e) => format!("Export failed: {e}"),
        };
    }

    /// Rules-check issues, minus the alert kinds switched off in Settings (cached by netlist hash).
    pub(crate) fn erc_issues(&mut self) -> Vec<netlist::Issue> {
        let key = (self.nl_hash, self.settings.erc_off.clone());
        if self.erc_cache_key != key {
            self.erc_cache = self
                .nl
                .erc(&self.project)
                .into_iter()
                .filter(|i| !self.settings.erc_off.iter().any(|k| k == crate::settings::erc_kind(&i.msg)))
                .collect();
            self.erc_cache_key = key;
        }
        self.erc_cache.clone()
    }

    pub(crate) fn drc(&mut self) {
        let issues = self.erc_issues();
        let n = issues.iter().filter(|i| i.level != Level::Info).count();
        self.status = if n == 0 { "DRC check passed".into() } else { format!("DRC check: {n} issue(s)") };
        self.show_diag = true;
        self.tab = Tab::Drc;
    }

    // ---------- title row and toolbar
    pub(crate) fn title_row(&mut self, ui: &mut Ui) {
        let (rect, resp) = ui.allocate_exact_size(vec2(ui.available_width(), 34.0), Sense::click_and_drag());
        if resp.drag_started() {
            ui.ctx().send_viewport_cmd(egui::ViewportCommand::StartDrag);
        }
        if !crate::platform::get().native_menu() {
            let hit = ui.scope_builder(egui::UiBuilder::new().max_rect(rect.shrink2(vec2(M, 4.0))), crate::platform::menu::draw).inner;
            if let Some(cmd) = hit {
                let ctx = ui.ctx().clone();
                self.run_cmd(&ctx, cmd);
            }
        }
        let title = self.hub_title().unwrap_or_else(|| self.file_title());
        ui.painter().text(rect.center(), Align2::CENTER_CENTER, title, FontId::monospace(T_HEAD), ink());
    }

    pub(crate) fn toolbar(&mut self, ui: &mut Ui) {
        let w = ui.available_width();
        let dc = device_class(w);
        if dc == DeviceClass::Phone {
            self.mobile_toolbar(ui);
            return;
        }
        let roomy = w > 1180.0;
        ui.horizontal(|ui| {
            ui.add_space(M);
            let state = self.sim_status();
            if button(ui, "▶ PLAY", self.running, false).clicked() {
                self.play();
            }
            if button(ui, "|| PAUSE", self.rt.is_some() && !self.running, false).clicked() && self.rt.is_some() {
                self.running = false;
            }
            if button(ui, "■ STOP", false, false).clicked() {
                self.stop_sim();
            }
            ui.add_space(XS);
            ui.add(egui::Separator::default().vertical().spacing(14.0));
            if roomy {
                ui.label(t("SIMULATION SPEED").color(dim()));
            }
            self.speed_stops(ui);
            ui.add(egui::Separator::default().vertical().spacing(14.0));
            if ui.available_width() > 380.0 {
                dots::label(ui, 2.6, state, &format!("Simulation: {state}")).on_hover_text("Simulation state");
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(M);
                if dc == DeviceClass::Tablet && button(ui, "PANEL", self.show_panel, true).clicked() {
                    self.show_panel = !self.show_panel;
                }
                let hub = self.hub.open;
                if icon_button(ui, Icon::Home, false, "Home: new, open, recent projects (⇧⌘H)").clicked() {
                    self.open_hub(HubKind::Home);
                }
                if icon_button(ui, Icon::Learn, hub == Some(HubKind::Learning), "Learning hub (⌘L)").clicked() {
                    self.toggle_hub(HubKind::Learning);
                }
                if icon_button(ui, Icon::Heart, hub == Some(HubKind::Donate), "Support VoltCAD").clicked() {
                    self.toggle_hub(HubKind::Donate);
                }
                if icon_button(ui, Icon::Feedback, hub == Some(HubKind::Feedback), "Rate VoltCAD and send feedback").clicked() {
                    self.toggle_hub(HubKind::Feedback);
                }
                let names = ["Dark", "Light", "System"];
                let th = self.settings.theme.min(2) as usize;
                if icon_button(ui, Icon::Theme, false, &format!("Theme: {} (click for {})", names[th], names[(th + 1) % 3])).clicked() {
                    self.settings.theme = ((th + 1) % 3) as u8;
                    self.settings.save();
                    self.apply_settings(ui.ctx());
                    self.status = format!("Theme: {}", names[self.settings.theme as usize]);
                }
                if icon_button(ui, Icon::Fit, false, "Fit to screen (⌘0 or F)").clicked() {
                    self.canvas.fit_request = true;
                }
            });
        });
    }

    fn mobile_toolbar(&mut self, ui: &mut Ui) {
        ui.horizontal(|ui| {
            ui.add_space(S);
            ui.spacing_mut().item_spacing.x = 5.0;
            let ctx = ui.ctx().clone();
            egui::MenuBar::new().ui(ui, |ui| {
                ui.menu_button(t("☰").size(T_HEAD), |ui| {
                    for (lbl, cmd) in [
                        ("Home", Cmd::Home),
                        ("New Project", Cmd::New),
                        ("Open...", Cmd::Open),
                        ("Save", Cmd::Save),
                        ("Undo", Cmd::Undo),
                        ("Redo", Cmd::Redo),
                        ("Auto-Wire", Cmd::AutoWire),
                        ("DRC Check", Cmd::Drc),
                        ("Export PDF", Cmd::ExportPdf),
                        ("Learning Hub", Cmd::LearningHub),
                        ("Settings", Cmd::Settings),
                    ] {
                        if ui.button(t(lbl).size(T_BODY)).clicked() {
                            self.run_cmd(&ctx, cmd);
                            ui.close();
                        }
                    }
                });
            });
            if self.running {
                if button(ui, "||", true, true).clicked() {
                    self.running = false;
                }
                if button(ui, "■", false, true).clicked() {
                    self.stop_sim();
                }
            } else if button(ui, "▶", false, true).clicked() {
                self.play();
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                ui.add_space(S);
                if button(ui, "PANEL", self.show_panel, true).clicked() {
                    self.show_panel = !self.show_panel;
                    if self.show_panel {
                        self.show_diag = false;
                    }
                }
                if button(ui, "SCOPE", self.show_diag, true).clicked() {
                    self.show_diag = !self.show_diag;
                    if self.show_diag {
                        self.show_panel = false;
                    }
                }
                if button(ui, "FIT", false, true).clicked() {
                    self.canvas.fit_request = true;
                }
            });
        });
    }

    /// Horizontal touch-friendly tool strip along the bottom edge for phones.
    fn mobile_tool_bar(&mut self, ui: &mut Ui) {
        ui.set_clip_rect(ui.max_rect());
        let tools: [(Option<Tool>, &str); 8] = [
            (Some(Tool::Select), "Select"),
            (Some(Tool::Wire), "Wire"),
            (None, "Parts"),
            (Some(Tool::Bus), "Bus"),
            (Some(Tool::Probe), "Probe"),
            (Some(Tool::Text), "Text"),
            (Some(Tool::Ruler), "Ruler"),
            (None, "Settings"),
        ];
        egui::ScrollArea::horizontal().id_salt("mobile_tools_hscroll").auto_shrink([false, false]).show(ui, |ui| {
            ui.horizontal(|ui| {
                ui.add_space(S);
                ui.spacing_mut().item_spacing.x = 8.0;
                for (k, (tool, tip)) in tools.iter().enumerate() {
                    let active = match (k, tool) {
                        (2, _) => matches!(self.canvas.tool, Tool::Place(_)),
                        (7, _) => self.hub.open == Some(HubKind::Settings),
                        (_, Some(tl)) => self.canvas.tool == *tl,
                        _ => false,
                    };
                    let (outer, resp) = ui.allocate_exact_size(vec2(46.0, 46.0), Sense::click());
                    let r = Rect::from_center_size(outer.center(), egui::Vec2::splat(36.0));
                    let p = ui.painter();
                    if active {
                        p.rect_filled(r, 5.0, ink());
                    } else {
                        p.rect_stroke(r, 5.0, Stroke::new(1.2, if resp.hovered() { ink() } else { dim() }), egui::StrokeKind::Inside);
                    }
                    let b = r.expand(4.0);
                    for (c, dx, dy) in [(b.left_top(), 4.0, 4.0), (b.right_top(), -4.0, 4.0), (b.left_bottom(), 4.0, -4.0), (b.right_bottom(), -4.0, -4.0)] {
                        p.line_segment([c, c + vec2(dx, 0.0)], Stroke::new(1.0, dim()));
                        p.line_segment([c, c + vec2(0.0, dy)], Stroke::new(1.0, dim()));
                    }
                    tool_icon(p, k, r.center(), if active { bg() } else { ink() });
                    if resp.on_hover_text(*tip).clicked() {
                        match (k, tool) {
                            (2, _) => {
                                self.set_section(ui.ctx(), 1, Some(true));
                                self.show_panel = true;
                                self.show_diag = false;
                                if let Some(kind) = self.last_kind {
                                    self.place(kind);
                                }
                            }
                            (7, _) => self.toggle_hub(HubKind::Settings),
                            (_, Some(tl)) => {
                                self.canvas.cancel();
                                self.canvas.tool = *tl;
                            }
                            _ => {}
                        }
                    }
                }
                ui.add_space(S);
            });
        });
    }

    /// 1x / 2x / 5x speed stops: bracketed when selected, joined by a line with a thumb.
    pub(crate) fn speed_stops(&mut self, ui: &mut Ui) {
        let n = SPEEDS.len();
        let w = if ui.available_width() < 780.0 { 190.0 } else { 290.0 };
        let (rect, resp) = ui.allocate_exact_size(vec2(w, 28.0), Sense::click_and_drag());
        let p = ui.painter();
        let xs: Vec<f32> = (0..n).map(|k| rect.left() + 24.0 + k as f32 * (rect.width() - 48.0) / (n - 1) as f32).collect();
        let y = rect.center().y;
        let sel = SPEEDS.iter().position(|s| (*s - self.speed_mul).abs() < 1e-9).unwrap_or(1);
        for k in 0..n - 1 {
            let (a, b) = (xs[k] + 22.0, xs[k + 1] - 22.0);
            let col = if k < sel { ink() } else { faint() };
            p.line_segment([pos2(a, y), pos2(b, y)], Stroke::new(1.5, col));
        }
        if sel + 1 < n {
            p.circle_filled(pos2(xs[sel] + 28.0, y), 5.0, ink());
        }
        for (k, x) in xs.iter().enumerate() {
            let on = k == sel;
            let label = if SPEEDS[k] < 1.0 { format!("{}x", SPEEDS[k]) } else { format!("{}x", SPEEDS[k] as u32) };
            p.text(pos2(*x, y), Align2::CENTER_CENTER, &label, FontId::monospace(T_BODY), if on { ink() } else { dim() });
            if on {
                let r = Rect::from_center_size(pos2(*x, y), vec2(if SPEEDS[k] < 1.0 { 46.0 } else { 34.0 }, 22.0));
                for (side, dir) in [(r.left(), 1.0), (r.right(), -1.0)] {
                    p.line_segment([pos2(side, r.top()), pos2(side, r.bottom())], Stroke::new(1.2, ink()));
                    p.line_segment([pos2(side, r.top()), pos2(side + 4.0 * dir, r.top())], Stroke::new(1.2, ink()));
                    p.line_segment([pos2(side, r.bottom()), pos2(side + 4.0 * dir, r.bottom())], Stroke::new(1.2, ink()));
                }
            }
        }
        if let Some(pos) = resp.interact_pointer_pos() {
            let k = xs.iter().enumerate().min_by(|a, b| (a.1 - pos.x).abs().total_cmp(&(b.1 - pos.x).abs())).map(|(k, _)| k).unwrap_or(0);
            self.speed_mul = SPEEDS[k];
        }
        resp.on_hover_text(format!("Simulated time runs at {}× the project speed ({}× real time)", self.speed_mul, self.project.sim.speed * self.speed_mul));
    }

    /// Scope channel colour: the phase of the net it measures, else a grey shade.
    pub(crate) fn trace_color(&self, net: Option<usize>, k: usize) -> Color32 {
        let ph = net.and_then(|n| self.phases.get(n)).copied().unwrap_or(Phase::None);
        match crate::theme::phase_color(ph, self.scheme).filter(|_| self.canvas.layers.phases) {
            Some(c) if !is_light() && (c.r() as u32 + c.g() as u32 + c.b() as u32) < 150 => Color32::from_rgb(150, 150, 150),
            Some(c) => c,
            None => [ink(), Color32::from_rgb(170, 170, 170), Color32::from_rgb(110, 110, 110)][k % 3],
        }
    }

    /// Phase colour legend (swatch + name), for the right panel.
    pub(crate) fn legend(&self, ui: &mut Ui) {
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 10.0;
            const TEXT: f32 = 10.5;
            for ph in Phase::LEGEND {
                let Some(col) = crate::theme::phase_color(ph, self.scheme) else { continue };
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 5.0;
                    // Square swatch a little taller than the label's cap height, centred on its line.
                    let side = (TEXT * 1.15).round();
                    let (r, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
                    let lum = col.r() as u32 + col.g() as u32 + col.b() as u32;
                    if (!is_light() && lum < 150) || (is_light() && lum > 600) {
                        ui.painter().rect_stroke(r, 1.5, Stroke::new(1.0, dim()), egui::StrokeKind::Outside);
                    }
                    ui.painter().rect_filled(r, 1.5, col);
                    if ph == Phase::PE {
                        let band = Rect::from_min_size(r.min + vec2(0.0, side * 0.38), vec2(side, side * 0.24));
                        ui.painter().rect_filled(band, 0.0, crate::theme::pe_stripe(self.scheme));
                    }
                    ui.label(RichText::new(ph.name()).monospace().size(TEXT).color(dim()));
                });
            }
        });
    }

    pub(crate) fn place(&mut self, kind: Kind) {
        if self.mode == Mode::Schematic {
            self.canvas.tool = Tool::Place(kind);
            self.canvas.sel = Sel::None;
            self.last_kind = Some(kind);
            let key = serde_json::to_string(&kind).unwrap_or_default();
            self.settings.recent_parts.retain(|r| r != &key);
            self.settings.recent_parts.insert(0, key);
            self.settings.recent_parts.truncate(8);
            self.settings.save();
            self.status = format!("Placing {}: click the sheet (R rotates, Esc stops)", kind.info().name);
        }
    }

    pub(crate) fn auto_wire(&mut self) {
        if self.mode != Mode::Schematic {
            return;
        }
        let n = Canvas::auto_wire(&mut self.project, &self.nl);
        self.status = format!("Auto-wire: {n} connection(s) added");
    }

    // ---------- left tool rail
    pub(crate) fn tool_rail(&mut self, ui: &mut Ui) {
        ui.set_clip_rect(ui.max_rect());
        let avail_h = ui.available_height();
        let top_pad = if avail_h < 460.0 { S } else { L };
        let tools: [(Option<Tool>, &str); 8] = [
            (Some(Tool::Select), "Select (Esc)"),
            (Some(Tool::Wire), "Wire (W)"),
            (None, "Place component"),
            (Some(Tool::Bus), "Bus / lines (B)"),
            (Some(Tool::Probe), "Measure probe: click a wire to add it to the scope"),
            (Some(Tool::Text), "Text note (T)"),
            (Some(Tool::Ruler), "Ruler: drag to measure"),
            (None, "Settings"),
        ];
        let cell_h = ((avail_h - top_pad) / tools.len() as f32 - ui.spacing().item_spacing.y).clamp(36.0, 62.0);
        egui::ScrollArea::vertical()
            .id_salt("tool_rail_scroll")
            .auto_shrink([false, false])
            .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
            .show(ui, |ui| {
                ui.add_space(top_pad);
                for (k, (tool, tip)) in tools.iter().enumerate() {
                    let active = match (k, tool) {
                        (2, _) => matches!(self.canvas.tool, Tool::Place(_)),
                        (7, _) => self.hub.open == Some(HubKind::Settings),
                        (_, Some(tl)) => self.canvas.tool == *tl,
                        _ => false,
                    };
                    let (outer, resp) = ui.allocate_exact_size(vec2(ui.available_width(), cell_h), Sense::click());
                    let r = Rect::from_center_size(outer.center(), egui::Vec2::splat((cell_h - 12.0).clamp(24.0, 44.0)));
                    let p = ui.painter();
                    if active {
                        p.rect_filled(r, 5.0, ink());
                    } else {
                        p.rect_stroke(r, 5.0, Stroke::new(1.2, if resp.hovered() { ink() } else { dim() }), egui::StrokeKind::Inside);
                    }
                    // corner brackets
                    let b = r.expand(5.0);
                    for (c, dx, dy) in [(b.left_top(), 5.0, 5.0), (b.right_top(), -5.0, 5.0), (b.left_bottom(), 5.0, -5.0), (b.right_bottom(), -5.0, -5.0)] {
                        p.line_segment([c, c + vec2(dx, 0.0)], Stroke::new(1.0, dim()));
                        p.line_segment([c, c + vec2(0.0, dy)], Stroke::new(1.0, dim()));
                    }
                    tool_icon(p, k, r.center(), if active { bg() } else { ink() });
                    if resp.on_hover_text(*tip).clicked() {
                        match (k, tool) {
                            (2, _) => {
                                self.set_section(ui.ctx(), 1, Some(true));
                                self.show_panel = true;
                                if let Some(kind) = self.last_kind {
                                    self.place(kind);
                                }
                            }
                            (7, _) => self.toggle_hub(HubKind::Settings),
                            (_, Some(tl)) => {
                                self.canvas.cancel();
                                self.canvas.tool = *tl;
                            }
                            _ => {}
                        }
                    }
                }
            });
    }

    // ---------- right panel
    pub(crate) fn right_panel(&mut self, ui: &mut Ui) {
        // The sliders, legend, buttons and footer are pinned; the sections share what's left.
        egui::Panel::bottom("inspector_pinned").resizable(false).show_separator_line(false).frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin { top: S as i8, ..Default::default() })).show(ui, |ui| self.pinned_block(ui));
        egui::CentralPanel::no_frame().show(ui, |ui| {
            ui.add_space(S);
            egui::ScrollArea::vertical().id_salt("sections").auto_shrink([false, false]).show(ui, |ui| {
                if self.project.components.is_empty() {
                    self.empty_state(ui);
                }
                for (k, title) in ["SCHEMATIC", "COMPONENTS", "LAYERS"].into_iter().enumerate() {
                    self.section(ui, k, title);
                    ui.add_space(S);
                }
            });
        });
    }

    fn pinned_block(&mut self, ui: &mut Ui) {
        hub::frame(ui, M as i8, |ui| {
            self.sliders(ui);
            ui.add_space(XS);
            self.legend(ui);
        });
        ui.add_space(S);
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = XS;
            ui.spacing_mut().button_padding = vec2(S, 4.0);
            if button(ui, "AUTO-WIRE", false, true).clicked() {
                self.auto_wire();
            }
            if button(ui, "DRC CHECK", false, true).clicked() {
                self.drc();
            }
            if button(ui, "SIMULATE", self.running, true).clicked() {
                self.play();
            }
            if button(ui, "EXPORT BOM", false, true).clicked() {
                self.export("csv");
            }
        });
        hub::footer(ui);
    }

    /// Shown in the inspector while the drawing is empty: what to do first.
    pub(crate) fn empty_state(&mut self, ui: &mut Ui) {
        ui.add_space(XS);
        ui.horizontal(|ui| {
            if self.settings.show_mascot {
                let (r, _) = ui.allocate_exact_size(crate::mascot::size(2.5), Sense::hover());
                crate::mascot::draw(ui.painter(), r.min, 2.5, crate::mascot::Mood::Idle, ui.input(|i| i.time), !self.settings.reduce_motion);
                ui.add_space(S);
            }
            ui.vertical(|ui| {
                ui.label(RichText::new("Empty drawing").strong().color(ink()));
                ui.label(RichText::new("Pick a part from COMPONENTS and click on the sheet, or open a lesson to load an example.").size(T_BODY).color(dim()));
                if ui.link("Open Learning").clicked() {
                    self.open_hub(HubKind::Learning);
                }
            });
        });
        ui.add_space(S);
    }

    pub(crate) fn search_row(ui: &mut Ui, text: &mut String, hint: &str) -> bool {
        let mut go = false;
        ui.horizontal(|ui| {
            let w = ui.available_width() - 104.0;
            let empty = text.is_empty();
            let edit = egui::TextEdit::singleline(text)
                .text_color(bg())
                .background_color(ink())
                .font(FontId::monospace(T_BODY))
                .margin(vec2(14.0, 8.0))
                .desired_width(w);
            ui.scope(|ui| {
                ui.visuals_mut().widgets.inactive.corner_radius = CornerRadius::same(255);
                ui.visuals_mut().widgets.hovered.corner_radius = CornerRadius::same(255);
                ui.visuals_mut().widgets.active.corner_radius = CornerRadius::same(255);
                ui.visuals_mut().selection.stroke = Stroke::new(1.0, bg());
                let resp = ui.add(edit);
                go = resp.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
                let r = resp.rect;
                if empty {
                    // Placeholder drawn by hand so it stays readable on the white pill.
                    ui.painter().text(pos2(r.left() + 16.0, r.center().y), Align2::LEFT_CENTER, hint, FontId::monospace(T_BODY), if is_light() { Color32::from_rgb(175, 172, 165) } else { Color32::from_rgb(96, 96, 96) });
                }
            });
            go |= ui.add(egui::Button::new(t("SEARCH")).stroke(Stroke::new(1.2, ink())).corner_radius(CornerRadius::same(255)).min_size(vec2(92.0, 34.0))).clicked();
        });
        go
    }

    /// Sheet tabs: pick the sheet shown on the canvas, add one, rename the current one.
    pub(crate) fn sheet_tabs(&mut self, ui: &mut Ui) {
        if self.project.sheets.is_empty() {
            self.project.sheets.push(crate::project::Sheet { name: "Sheet 1".into() });
        }
        ui.horizontal_wrapped(|ui| {
            ui.spacing_mut().item_spacing.x = 6.0;
            ui.label(t("SHEETS").size(T_CAPTION).color(dim()));
            for k in 0..self.project.sheets.len() {
                let on = self.canvas.sheet as usize == k;
                if ui.selectable_label(on, t(format!("{}", k + 1)).size(T_CAPTION)).on_hover_text(&self.project.sheets[k].name).clicked() && !on {
                    self.canvas.sheet = k as u16;
                    self.canvas.sel = Sel::None;
                    self.canvas.fit_request = true;
                }
            }
            if ui.selectable_label(false, t("+").size(T_CAPTION)).on_hover_text("Add a sheet (parts on different sheets connect through equal net names)").clicked() && self.project.sheets.len() < 99 {
                let n = self.project.sheets.len() + 1;
                self.project.sheets.push(crate::project::Sheet { name: format!("Sheet {n}") });
                self.canvas.sheet = (n - 1) as u16;
                self.canvas.sel = Sel::None;
                self.status = format!("Sheet {n} added");
            }
        });
        let k = (self.canvas.sheet as usize).min(self.project.sheets.len() - 1);
        ui.add(egui::TextEdit::singleline(&mut self.project.sheets[k].name).char_limit(60).desired_width(f32::INFINITY).hint_text("Sheet name"));
        ui.add_space(S);
    }

    pub(crate) fn schematic_tab(&mut self, ui: &mut Ui) {
        self.sheet_tabs(ui);
        Self::search_row(ui, &mut self.search, "SEARCH COMPONENTS...");
        ui.add_space(S);
        // One row per device tag; a coil (or relay) stands for its contacts, a strip for its terminals.
        let q = self.search.to_uppercase();
        let mut rows: Vec<(String, usize, String)> = Vec::new();
        for (ci, c) in self.project.components.iter().enumerate() {
            if c.kind == Kind::Ground {
                continue;
            }
            if let Some(r) = rows.iter_mut().find(|r| r.0 == c.designator) {
                if matches!(c.kind, Kind::ContactorCoil | Kind::Overload | Kind::TimerCoil) {
                    r.1 = ci;
                }
                continue;
            }
            rows.push((c.designator.clone(), ci, String::new()));
        }
        for r in &mut rows {
            let c = &self.project.components[r.1];
            let n = self.project.components.iter().filter(|k| k.kind == Kind::Terminal && k.designator == c.designator).count();
            let name = if short_name(c.kind).is_empty() { voltcad_core::config::name(c).to_uppercase() } else { short_name(c.kind).to_string() };
            let value = c.value.to_uppercase();
            r.2 = if c.kind == Kind::Terminal {
                format!("{name} ({n}P)")
            } else if value.is_empty() || name.contains(&value) {
                name
            } else {
                format!("{name} ({value})")
            };
        }
        let list_h = 260.0;
        let mut listed = false;
        egui::ScrollArea::vertical().id_salt("devlist").max_height(list_h).auto_shrink([false, true]).show(ui, |ui| {
            for (tag, ci, desc) in rows.iter().filter(|r| q.is_empty() || r.0.to_uppercase().contains(&q) || r.2.contains(&q)) {
                let members: Vec<usize> = self.project.components.iter().enumerate().filter(|(_, k)| &k.designator == tag && k.kind != Kind::Ground).map(|(i, _)| i).collect();
                let on = members.iter().all(|m| self.canvas.highlight.contains(m));
                ui.horizontal(|ui| {
                    if check(ui, on).clicked() {
                        for m in &members {
                            if on {
                                self.canvas.highlight.remove(m);
                            } else {
                                self.canvas.highlight.insert(*m);
                            }
                        }
                    }
                    ui.add_space(XS);
                    let selected = self.canvas.sel == Sel::Comp(*ci);
                    let text = format!("{:<5} {}", tag.to_uppercase(), desc);
                    let resp = ui.add(egui::Label::new(RichText::new(text).monospace().size(T_BODY).color(ink()).extra_letter_spacing(0.5)).sense(Sense::click()).truncate());
                    if selected {
                        let r = resp.rect;
                        ui.painter().line_segment([pos2(r.left(), r.bottom() + 1.0), pos2(r.right(), r.bottom() + 1.0)], Stroke::new(1.0, ink()));
                    }
                    if resp.clicked() {
                        listed = true;
                        self.canvas.sel = Sel::Comp(*ci);
                        self.canvas.highlight.extend(members.iter().copied());
                    }
                });
                ui.add_space(XS);
            }
        });
        // A part picked on the sheet brings its properties into view; a click in the list above leaves the list where it is.
        let seen = egui::Id::unique("props_sel");
        let before = ui.data(|d| d.get_temp::<Sel>(seen));
        ui.data_mut(|d| d.insert_temp(seen, self.canvas.sel));
        if !matches!(self.canvas.sel, Sel::None) {
            ui.add_space(XS);
            let line = ui.separator();
            if !listed && before != Some(self.canvas.sel) {
                line.scroll_to_me(Some(egui::Align::TOP));
            }
            self.properties(ui);
        }
    }

    pub(crate) fn toggle_hub(&mut self, k: HubKind) {
        if self.hub.open == Some(k) {
            self.close_hub();
        } else {
            self.open_hub(k);
        }
    }

    /// Inspector for a multi-selection: the count and the fields the items have in common.
    pub(crate) fn group_properties(&mut self, ui: &mut Ui) {
        let set = self.canvas.set.clone();
        ui.label(t(format!("{} items selected", set.len())).size(T_BODY));
        ui.label(RichText::new(format!("{} parts · {} wires · {} notes", set.comps.len(), set.wires.len(), set.notes.len())).size(T_CAPTION).color(dim()));
        ui.add_space(XS);
        let wires: Vec<usize> = set.wires.iter().copied().filter(|&i| i < self.project.wires.len()).collect();
        if !wires.is_empty() {
            let g = self.project.wires[wires[0]].gauge;
            ui.horizontal(|ui| {
                ui.label(t("WIRE GAUGE").size(T_CAPTION).color(dim()));
                for v in [1.5, 2.5, 4.0, 6.0] {
                    if ui.selectable_label((g - v).abs() < 1e-3, format!("{v} mm²")).clicked() {
                        wires.iter().for_each(|&i| self.project.wires[i].gauge = v);
                    }
                }
            });
        }
        let comps: Vec<usize> = set.comps.iter().copied().filter(|&i| i < self.project.components.len()).collect();
        if let Some(&first) = comps.first() {
            let kind = self.project.components[first].kind;
            if comps.iter().all(|&i| self.project.components[i].kind == kind) {
                let mut v = self.project.components[first].value.clone();
                ui.horizontal(|ui| {
                    ui.label(t(format!("{} RATING", short_name(kind))).size(T_CAPTION).color(dim()));
                    if ui.add(egui::TextEdit::singleline(&mut v).desired_width(140.0)).changed() {
                        comps.iter().for_each(|&i| self.project.components[i].value = v.clone());
                    }
                });
            }
        }
        ui.label(RichText::new("Drag to move · arrows nudge · R rotate · X/Y mirror · ⌘C/⌘X/⌘V/⌘D · Delete").size(T_CAPTION).color(dim()));
    }

    pub(crate) fn properties(&mut self, ui: &mut Ui) {
        if let (Some(run), Sel::Comp(ci)) = (self.fault_run.clone(), self.canvas.sel)
            && let Some(des) = self.project.components.get(ci).map(|c| c.designator.clone()) {
                ui.horizontal(|ui| {
                    ui.label(t(format!("FAULT CASE {}", run.case)).size(T_CAPTION));
                    if button(ui, &format!("THIS IS THE FAULT: {des}"), false, true).on_hover_text("Name this part as the faulty one").clicked() {
                        let now = ui.input(|i| i.time);
                        self.judge_fault(&des, now);
                    }
                });
                ui.add_space(XS);
            }
        if self.canvas.set.len() > 1 {
            self.group_properties(ui);
            return;
        }
        let edit = self.mode == Mode::Schematic;
        match self.canvas.sel {
            Sel::Comp(ci) if ci < self.project.components.len() => {
                let kind = self.project.components[ci].kind;
                ui.label(t(format!("PROPERTIES // {}", voltcad_core::config::name(&self.project.components[ci]))).size(T_CAPTION).color(dim()));
                egui::Grid::new("props").num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
                    let c = &mut self.project.components[ci];
                    ui.label(t("TAG").color(dim()));
                    ui.add_enabled(edit, egui::TextEdit::singleline(&mut c.designator).desired_width(150.0));
                    ui.end_row();
                    ui.label(t("RATING").color(dim()));
                    ui.add_enabled(edit, egui::TextEdit::singleline(&mut c.value).desired_width(150.0));
                    ui.end_row();
                    ui.label(t("ROTATE").color(dim()));
                    ui.horizontal(|ui| {
                        for r in 0..4u8 {
                            if ui.add_enabled(edit, egui::Button::selectable(c.rot == r, t(format!("{}°", r as u32 * 90)))).clicked() {
                                c.rot = r;
                            }
                        }
                    });
                    ui.end_row();
                    ui.label(t("MIRROR").color(dim()));
                    ui.horizontal(|ui| {
                        ui.add_enabled(edit, egui::Checkbox::new(&mut c.mirror_x, t("X")));
                        ui.add_enabled(edit, egui::Checkbox::new(&mut c.mirror_y, t("Y")));
                    });
                    ui.end_row();
                    for i in 0..c.pin_count() {
                        if c.pins.len() <= i {
                            c.pins.resize(i + 1, String::new());
                        }
                        ui.label(t(format!("PIN {}", kind.info().pins[i].0)).color(dim()));
                        ui.horizontal(|ui| {
                            ui.add_enabled(edit, egui::TextEdit::singleline(&mut c.pins[i]).desired_width(44.0));
                            ui.label(t(format!("NET {}", self.nl.pin_net_name(ci, i))).color(dim()));
                        });
                        ui.end_row();
                    }
                });
                self.datasheet_fields(ui, ci, edit);
                if let Some(rt) = &self.rt {
                    let s = &rt.state[ci];
                    let c = &self.project.components[ci];
                    let mut line = format!("LIVE // I = {}", fmt_si(rt.comp_current(ci), "A"));
                    if c.pin_count() >= 2 {
                        line += &format!("   V = {}", fmt_si(rt.pin_v(ci, 0) - rt.pin_v(ci, 1), "V"));
                    }
                    if kind == Kind::Motor3Ph {
                        line += &format!("   SPEED {:.0} %", s.speed * 100.0);
                    }
                    ui.label(t(line));
                }
                self.iso_thumbnail(ui, kind);
                if edit && button(ui, "DELETE", false, true).clicked() {
                    self.canvas.delete_selection(&mut self.project);
                }
            }
            Sel::Wire(wi) if wi < self.project.wires.len() => {
                ui.label(t("PROPERTIES // WIRE").size(T_CAPTION).color(dim()));
                let net = self.nl.wire_net(wi);
                let mut name = net.map(|n| self.nl.nets[n].name.clone()).unwrap_or_default();
                ui.horizontal(|ui| {
                    ui.label(t("NET").color(dim()));
                    if ui.add_enabled(edit, egui::TextEdit::singleline(&mut name).desired_width(150.0)).changed() {
                        match net {
                            Some(n) => self.nl.nets[n].wires.iter().for_each(|&w| self.project.wires[w].net = name.clone()),
                            None => self.project.wires[wi].net = name.clone(),
                        }
                    }
                });
                let w = &mut self.project.wires[wi];
                ui.add_enabled(edit, egui::Checkbox::new(&mut w.bus, t("Draw as bus")));
                ui.label(t(format!("GAUGE {} MM²", w.gauge)).color(dim()));
                if let Some(n) = net {
                    let nm = self.nl.nets[n].name.clone();
                    if !self.probes.contains(&nm) && button(ui, "PROBE ON SCOPE", false, true).clicked() {
                        self.probes.push(nm);
                        self.status = "Probe added: it shows on the scope when the simulation starts".into();
                    }
                }
                if edit && button(ui, "DELETE", false, true).clicked() {
                    self.canvas.delete_selection(&mut self.project);
                }
            }
            Sel::Note(ni) if ni < self.project.notes.len() => {
                ui.label(t("PROPERTIES // TEXT NOTE").size(T_CAPTION).color(dim()));
                ui.add_enabled(edit, egui::TextEdit::singleline(&mut self.project.notes[ni].text).desired_width(260.0));
                if edit && button(ui, "DELETE", false, true).clicked() {
                    self.canvas.delete_selection(&mut self.project);
                }
            }
            _ => {}
        }
    }

    /// The settings this device has on its datasheet: contact form, colour, range, trip class, output...
    fn datasheet_fields(&mut self, ui: &mut Ui, ci: usize, edit: bool) {
        use crate::config::{self, Ctl};
        let fields = config::fields(&self.project.components[ci]);
        let source = config::source(&self.project.components[ci]);
        if fields.is_empty() && source.is_empty() {
            return;
        }
        ui.add_space(XS);
        ui.label(t("SETTINGS // DATASHEET").size(T_CAPTION).color(dim()));
        let mut change = None;
        egui::Grid::new(("datasheet", ci)).num_columns(2).spacing([10.0, 5.0]).show(ui, |ui| {
            for f in &fields {
                let name = ui.label(t(f.label).color(dim()));
                ui.add_enabled_ui(edit, |ui| match &f.ctl {
                    Ctl::Choice(o) if o.len() <= 3 && o.iter().map(String::len).sum::<usize>() < 18 => {
                        ui.horizontal(|ui| {
                            for v in o {
                                if ui.add(egui::Button::selectable(*v == f.now, t(v))).clicked() {
                                    change = Some((f.key, v.clone()));
                                }
                            }
                        });
                    }
                    Ctl::Choice(o) => {
                        let shown = if f.now.is_empty() { "CHOOSE" } else { &f.now };
                        let combo = egui::ComboBox::from_id_salt((ci, f.key)).width(150.0).selected_text(t(shown)).show_ui(ui, |ui| {
                            for v in o {
                                if ui.selectable_label(*v == f.now, t(v)).clicked() {
                                    change = Some((f.key, v.clone()));
                                }
                            }
                        });
                        combo.response.labelled_by(name.id);
                    }
                    Ctl::Number { min, max, unit } => {
                        let mut v: f64 = f.now.parse().unwrap_or(*min);
                        let step = (v.abs() * 0.01).max(0.01);
                        let drag = egui::DragValue::new(&mut v).range(*min..=*max).speed(step).max_decimals(2).suffix(format!(" {unit}"));
                        if ui.add(drag).on_hover_text(format!("{min} to {max} {unit}: drag, or click and type")).labelled_by(name.id).changed() {
                            change = Some((f.key, v.to_string()));
                        }
                    }
                });
                ui.end_row();
            }
        });
        if !source.is_empty() {
            ui.add(egui::Label::new(RichText::new(source).size(T_CAPTION).color(dim())).wrap());
        }
        if let Some((key, v)) = change {
            config::set(&mut self.project, ci, key, &v);
        }
    }

    /// `--select <tag>`: select the first part with this tag.
    pub fn select_tag(&mut self, tag: &str) {
        if let Some(i) = self.project.components.iter().position(|c| c.designator == tag) {
            self.canvas.sel = Sel::Comp(i);
            self.settings.panels = [true, false, false];
        }
    }

    pub(crate) fn sliders(&mut self, ui: &mut Ui) {
        let w = ui.available_width() - 48.0;
        ui.horizontal(|ui| {
            ui.vertical(|ui| {
                ui.set_width(w);
                let sel_wire = match self.canvas.sel {
                    Sel::Wire(i) if i < self.project.wires.len() => Some(i),
                    _ => None,
                };
                let gauge = sel_wire.map_or(self.canvas.wire_gauge, |i| self.project.wires[i].gauge);
                reading(ui, "WIRE GAUGE", &gauge.to_string(), "mm²");
                let mut gi = GAUGES.iter().position(|g| (*g - gauge).abs() < 1e-3).unwrap_or(4);
                if pill_slider(ui, &mut gi, GAUGES.len(), w) {
                    match sel_wire {
                        Some(i) => self.project.wires[i].gauge = GAUGES[gi],
                        None => self.canvas.wire_gauge = GAUGES[gi],
                    }
                }
                ui.add_space(S);
                let mm = self.canvas.grid / UNITS_PER_MM;
                reading(ui, "SNAP GRID", &mm.to_string(), "mm");
                let mut si = SNAPS_MM.iter().position(|s| (*s - mm).abs() < 1e-3).unwrap_or(2);
                if pill_slider(ui, &mut si, SNAPS_MM.len(), w) {
                    self.canvas.grid = SNAPS_MM[si] * UNITS_PER_MM;
                    self.settings.grid_mm = SNAPS_MM[si];
                    self.settings.save();
                }
            });
            // Vertical zoom slider.
            let (rect, resp) = ui.allocate_exact_size(vec2(30.0, 120.0), Sense::click_and_drag());
            let p = ui.painter();
            p.rect_stroke(rect, 15.0, Stroke::new(1.2, ink()), egui::StrokeKind::Inside);
            let (lo, hi) = (0.2f32.ln(), 4.0f32.ln());
            let frac = ((self.canvas.zoom.ln() - lo) / (hi - lo)).clamp(0.0, 1.0);
            let y = rect.bottom() - 15.0 - frac * (rect.height() - 30.0);
            p.circle_filled(pos2(rect.center().x, y), 10.0, ink());
            if let Some(pos) = resp.interact_pointer_pos() {
                let f = ((rect.bottom() - 15.0 - pos.y) / (rect.height() - 30.0)).clamp(0.0, 1.0);
                self.canvas.zoom = (lo + f * (hi - lo)).exp();
            }
            resp.on_hover_text(format!("Zoom {:.0} %", self.canvas.zoom * 100.0));
        });
    }

    /// Collapsible right-panel section: chevron or double-click on the title toggles; state persists.
    pub(crate) fn section(&mut self, ui: &mut Ui, k: usize, title: &str) {
        let id = egui::Id::unique(("vc_section", k));
        let mut state = egui::collapsing_header::CollapsingState::load_with_default_open(ui.ctx(), id, self.settings.panels[k]);
        let openness = state.openness(ui.ctx());
        hub::frame(ui, M as i8, |ui| {
        let toggle = ui
            .horizontal(|ui| {
                let (r, chev) = ui.allocate_exact_size(vec2(18.0, 20.0), Sense::click());
                let (c, a) = (r.center(), openness * std::f32::consts::FRAC_PI_2);
                let rot = |x: f32, y: f32| c + vec2(x * a.cos() - y * a.sin(), x * a.sin() + y * a.cos());
                ui.painter().add(egui::Shape::line(vec![rot(-3.0, -5.0), rot(3.0, 0.0), rot(-3.0, 5.0)], Stroke::new(1.6, ink())));
                dots::label(ui, 2.2, &format!("{:02}", k + 1), "");
                let lab = ui.add(egui::Label::new(t(format!("// {title}")).size(T_HEAD).color(if state.is_open() { ink() } else { dim() })).sense(Sense::click()));
                chev.on_hover_text(format!("Collapse / expand (⌘{})", k + 1)).clicked() || lab.double_clicked()
            })
            .inner;
        if toggle {
            state.toggle(ui);
            self.settings.panels[k] = state.is_open();
            self.settings.save();
        }
        state.show_body_unindented(ui, |ui| {
            let c = ui.cursor().min;
            ui.painter().line_segment([c, c + vec2(ui.available_width(), 0.0)], Stroke::new(HAIRLINE, dim()));
            ui.add_space(M);
            match k {
                0 => self.schematic_tab(ui),
                1 => self.components_tab(ui),
                _ => self.layers_tab(ui),
            }
        });
        });
    }

    /// Open, close or toggle (None) a right-panel section from a shortcut or the tool rail.
    pub(crate) fn set_section(&mut self, ctx: &egui::Context, k: usize, open: Option<bool>) {
        let id = egui::Id::unique(("vc_section", k));
        let mut s = egui::collapsing_header::CollapsingState::load_with_default_open(ctx, id, self.settings.panels[k]);
        s.set_open(open.unwrap_or(!s.is_open()));
        s.store(ctx);
        self.settings.panels[k] = s.is_open();
        self.settings.save();
    }

    pub(crate) fn components_tab(&mut self, ui: &mut Ui) {
        Self::search_row(ui, &mut self.lib_search, "SEARCH PARTS...");
        ui.horizontal(|ui| {
            ui.label(t("VIEW BY").size(T_CAPTION).color(dim()));
            for (v, s) in [(0u8, "DEFAULT"), (1, "CLASSIFICATION"), (2, "TYPE")] {
                if ui.selectable_label(self.lib_view == v, t(s).size(T_CAPTION)).clicked() {
                    self.lib_view = v;
                }
            }
        });
        let packs = crate::library::packs();
        if packs.len() > 1 {
            ui.horizontal_wrapped(|ui| {
                ui.label(t("PACK").size(T_CAPTION).color(dim()));
                if ui.selectable_label(self.lib_pack.is_empty(), t("ALL").size(T_CAPTION)).clicked() {
                    self.lib_pack.clear();
                }
                for p in &packs {
                    if ui.selectable_label(self.lib_pack == p.id, t(&p.id).size(T_CAPTION)).on_hover_text(format!("{} {}", p.name, p.version)).clicked() {
                        self.lib_pack = p.id.clone();
                    }
                }
            });
        }
        ui.add_space(XS);
        let q = self.lib_search.to_lowercase();
        let edit = self.mode == Mode::Schematic;
        let key = |k: Kind| serde_json::to_string(&k).unwrap_or_default();
        let pack_of = |k: Kind| k.lib().map_or(crate::library::BUILTIN, |d| d.pack);
        let kinds: Vec<Kind> = all_kinds()
            .into_iter()
            .filter(|k| !k.lib().is_some_and(|d| d.missing))
            .filter(|k| self.lib_pack.is_empty() || pack_of(*k) == self.lib_pack)
            .filter(|k| q.is_empty() || k.info().name.to_lowercase().contains(&q) || classification(*k).to_lowercase().contains(&q) || device_type(*k).to_lowercase().contains(&q))
            .collect();
        let mut groups: Vec<(String, Vec<Kind>)> = Vec::new();
        let favs: Vec<Kind> = kinds.iter().copied().filter(|k| self.settings.favorites.contains(&key(*k))).collect();
        if !favs.is_empty() {
            groups.push(("● FAVORITES".into(), favs));
        }
        let recent: Vec<Kind> = self.settings.recent_parts.iter().filter_map(|s| serde_json::from_str::<Kind>(s).ok()).filter(|k| kinds.contains(k)).collect();
        if !recent.is_empty() {
            groups.push(("RECENTLY USED".into(), recent));
        }
        let by = |f: fn(Kind) -> &'static str, groups: &mut Vec<(String, Vec<Kind>)>| {
            let mut names: Vec<&str> = kinds.iter().map(|k| f(*k)).collect();
            names.sort();
            names.dedup();
            for n in names {
                groups.push((n.to_string(), kinds.iter().copied().filter(|k| f(*k) == n).collect()));
            }
        };
        match self.lib_view {
            0 => {
                for (cat, title) in Category::ALL {
                    let v: Vec<Kind> = kinds.iter().copied().filter(|k| k.info().category == cat).collect();
                    if !v.is_empty() {
                        groups.push((title.to_string(), v));
                    }
                }
            }
            1 => by(classification, &mut groups),
            _ => by(device_type, &mut groups),
        }
        egui::ScrollArea::vertical().id_salt("library").max_height(380.0).auto_shrink([false, true]).show(ui, |ui| {
            for (gi, (title, ks)) in groups.iter().enumerate() {
                let open = gi == 0 || !q.is_empty() || title.starts_with("INDUSTRIAL");
                let show_all = !q.is_empty() || self.lib_show_all.contains(title);
                const PAGE_CAP: usize = 24;
                let limit = if show_all { ks.len() } else { PAGE_CAP.min(ks.len()) };
                egui::CollapsingHeader::new(t(title).size(T_BODY).color(dim())).id_salt((self.lib_view, title.as_str())).default_open(open).show(ui, |ui| {
                    for &kind in &ks[..limit] {
                        let on = self.canvas.tool == Tool::Place(kind);
                        let fav = self.settings.favorites.contains(&key(kind));
                        let (star, resp) = ui
                            .horizontal(|ui| {
                                let star = ui.add(egui::Button::new(RichText::new(if fav { "●" } else { "○" }).size(T_BODY)).frame(false)).on_hover_text("Favorite");
                                let (rect, _) = ui.allocate_exact_size(vec2(28.0, 28.0), Sense::hover());
                                let c = Component::new(kind, crate::geom::Pos2::ZERO, String::new());
                                let s = 28.0 / 120.0;
                                let center = rect.center();
                                paint_prims(ui.painter(), &symbol(&c, normal_closed(&c), -1.57), &|v| center + v * s, Stroke::new(1.0, ink()), s);
                                (star, ui.add(egui::Button::selectable(on, t(match kind.lib().map(|d| d.pack).filter(|p| *p != crate::library::BUILTIN) {
                                    Some(p) => format!("{}  [{}]", kind.info().name, p),
                                    None => kind.info().name.to_string(),
                                }).size(T_BODY)).frame(false)).on_hover_text(format!("{} // {} // pack {}", classification(kind), device_type(kind), pack_of(kind))))
                            })
                            .inner;
                        if star.clicked() {
                            if fav {
                                self.settings.favorites.retain(|f| f != &key(kind));
                            } else {
                                self.settings.favorites.push(key(kind));
                            }
                            self.settings.save();
                        }
                        if resp.clicked() && edit {
                            self.place(kind);
                        }
                    }
                    if ks.len() > limit {
                        if button(ui, &format!("SHOW ALL ({})", ks.len()), false, true).clicked() {
                            self.lib_show_all.insert(title.clone());
                        }
                    }
                });
            }
        });
    }

    pub(crate) fn layers_tab(&mut self, ui: &mut Ui) {
        let l = &mut self.canvas.layers;
        ui.label(t("VISIBLE LAYERS").size(T_CAPTION).color(dim()));
        ui.add_space(XS);
        for (on, name) in [(&mut l.grid, "Grid"), (&mut l.wires, "Wires & buses"), (&mut l.junctions, "Junction dots"), (&mut l.parts, "Components"), (&mut l.labels, "Tags & ratings"), (&mut l.pins, "Terminal numbers"), (&mut l.nets, "Net labels"), (&mut l.notes, "Text notes"), (&mut l.phases, "Phase colours")] {
            ui.horizontal(|ui| {
                if check(ui, *on).clicked() {
                    *on = !*on;
                }
                ui.label(t(name));
            });
        }
        ui.add_space(M);
        ui.label(t("EDITING").size(T_CAPTION).color(dim()));
        ui.add_space(XS);
        for (on, name) in [(&mut self.canvas.snap, "Snap to grid"), (&mut self.canvas.ortho, "Orthogonal wire routing")] {
            ui.horizontal(|ui| {
                if check(ui, *on).clicked() {
                    *on = !*on;
                }
                ui.label(t(name));
            });
        }
    }

    // ---------- diagnostics panel
    pub(crate) fn diagnostics(&mut self, ui: &mut Ui) {
        let issues = self.erc_issues();
        let errs = issues.iter().filter(|i| i.level != Level::Info).count();
        let phone = device_class(ui.available_width()) == DeviceClass::Phone;
        ui.add_space(XS);
        ui.horizontal_wrapped(|ui| {
            let labels = if phone {
                [(Tab::Scope, "SCOPE".to_string()), (Tab::Netlist, "NET".into()), (Tab::Drc, format!("DRC({errs})")), (Tab::Trouble, "FIX".into())]
            } else {
                [(Tab::Scope, "OSCILLOSCOPE".to_string()), (Tab::Netlist, "NETLIST".into()), (Tab::Drc, format!("DRC ({errs})")), (Tab::Trouble, "TROUBLESHOOT".into())]
            };
            for (tab, label) in labels {
                if button(ui, &label, self.tab == tab, true).clicked() {
                    self.tab = tab;
                }
            }
            if !phone {
                ui.add_space(S);
                ui.label(t(&self.status).color(dim()));
            }
            ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
                if button(ui, "×", false, true).on_hover_text("Hide").clicked() {
                    self.show_diag = false;
                }
            });
        });
        ui.add_space(XS);
        hub::frame(ui, if phone { S as i8 } else { M as i8 }, |ui| {
            ui.set_min_height(ui.available_height());
            self.diagnostics_body(ui, &issues);
        });
    }

    fn diagnostics_body(&mut self, ui: &mut Ui, issues: &[netlist::Issue]) {
        match self.tab {
            Tab::Scope => {
                let colors: Vec<Color32> = self.rt.as_ref().map(|rt| rt.traces.iter().enumerate().map(|(k, tr)| self.trace_color(tr.net, k)).collect()).unwrap_or_default();
                self.scope.ui(ui, self.rt.as_ref(), &colors);
            }
            Tab::Netlist => {
                let text = self.nl.report(&self.project, &self.phases);
                egui::ScrollArea::both().show(ui, |ui| ui.label(RichText::new(text).monospace().size(T_BODY)));
            }
            Tab::Drc => {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    if let Some(e) = self.rt.as_ref().and_then(|r| r.error.clone()) {
                        ui.label(t(format!("✖ {e}")));
                    }
                    for i in issues {
                        let icon = match i.level {
                            Level::Error => "✖",
                            Level::Warning => "▲",
                            Level::Info => "✔",
                        };
                        let r = ui.add(egui::Label::new(t(format!("{icon} {}", i.msg)).color(if i.level == Level::Info { dim() } else { ink() })).sense(Sense::click()));
                        if let (true, Some(c)) = (r.clicked(), i.comp) {
                            self.canvas.sel = Sel::Comp(c);
                        }
                    }
                });
            }
            Tab::Trouble => self.troubleshoot(ui),
        }
    }

    pub(crate) fn troubleshoot(&mut self, ui: &mut Ui) {
        let got = self.ai_job.as_ref().and_then(|rx| match rx.try_recv() {
            Err(std::sync::mpsc::TryRecvError::Empty) => None,
            Ok(res) => Some(res),
            Err(_) => Some(Err("the request ended without an answer".into())),
        });
        if let Some(res) = got {
            self.ai_answer = res.unwrap_or_else(|e| format!("AI request failed: {e}"));
            self.ai_job = None;
        }
        let findings = troubleshoot::diagnose(&self.project, &self.nl, self.rt.as_ref());
        let w = ui.available_width() - L;
        let (wide, side) = (w / PHI, w * (1.0 - 1.0 / PHI));
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(wide);
                ui.label(t("DIAGNOSIS").size(T_CAPTION).color(dim()));
                egui::ScrollArea::vertical().id_salt("diag").show(ui, |ui| {
                    for f in &findings {
                        let icon = match f.severity {
                            Severity::Problem => "✖",
                            Severity::Warning => "▲",
                            Severity::Info => "●",
                            Severity::Ok => "✔",
                        };
                        ui.label(t(format!("{icon} {}", f.title)));
                        ui.label(RichText::new(format!("   {}", f.fix)).monospace().size(T_BODY).color(dim()));
                        ui.add_space(XS);
                    }
                });
            });
            ui.separator();
            ui.vertical(|ui| {
                ui.set_width(side);
                ui.label(t("ASK THE AI ASSISTANT").size(T_CAPTION).color(dim()));
                ui.add(egui::TextEdit::multiline(&mut self.ai_question).hint_text("e.g. Why does the motor stop when I release START?").desired_rows(2).desired_width(side));
                ui.horizontal(|ui| {
                    // Shown while typing too; only a key from the environment hides it.
                    if std::env::var_os("ANTHROPIC_API_KEY").is_none_or(|k| k.is_empty()) {
                        ui.add(egui::TextEdit::singleline(&mut self.ai_key).password(true).hint_text("Anthropic API key").desired_width(200.0));
                    }
                    let busy = self.ai_job.is_some();
                    if ui.add_enabled(!busy && !self.ai_key.is_empty() && self.settings.ai_enabled, egui::Button::new(t(if busy { "ASKING…" } else { "ASK AI" })).corner_radius(CornerRadius::same(255)).stroke(Stroke::new(1.0, ink()))).clicked() {
                        let q = if self.ai_question.trim().is_empty() { "What is wrong with this circuit and how do I fix it?".to_string() } else { self.ai_question.clone() };
                        let ctx = troubleshoot::context(&self.project, &self.nl, self.rt.as_ref(), &findings);
                        self.ai_job = Some(troubleshoot::ask_ai(self.ai_key.clone(), q, ctx));
                        self.ai_answer.clear();
                    }
                    if busy {
                        ui.spinner();
                        ui.ctx().request_repaint();
                    }
                });
                ui.label(RichText::new("Sends this circuit's netlist and live state to Anthropic's Claude only when you press ASK AI. The key is kept for this session only.").size(T_CAPTION).color(dim()));
                egui::ScrollArea::vertical().id_salt("ai").show(ui, |ui| ui.label(RichText::new(&self.ai_answer).monospace().size(T_BODY)));
            });
        });
    }

    /// One settings page. Returns true when a preference changed.
    /// The shortcuts overview (Help › VoltCAD Shortcuts).
    pub(crate) fn help_window(&mut self, ctx: &egui::Context) {
        let mut help = self.show_help;
        egui::Window::new(t("SHORTCUTS")).open(&mut help).resizable(false).collapsible(false).show(ctx, |ui| {
            for line in ["W wire · B bus · T text · Esc select", "R rotate · X / Y mirror · ⌫ delete", "F or ⌘0 fit to screen · ⇧⌘H home", "⌘S save · ⌘O open · ⌘N new · Space play/pause", "Scroll or right-drag pans · pinch or ⌘-scroll zooms", "Simulation: hold push buttons; click breakers, E-stop,", "switches, a tripped 95-96 contact or a blown fuse"] {
                ui.label(t(line).size(T_BODY));
            }
        });
        self.show_help = help;
    }

    /// The window is about to close: keep it open when unsaved changes should stay.
    pub(crate) fn on_close(&mut self, ctx: &egui::Context) {
        if ctx.input(|i| i.viewport().close_requested()) && self.screenshot.is_none() && !self.may_discard() {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
        }
    }

    pub(crate) fn shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() || self.capture_key.is_some() {
            return;
        }
        // Rebindable single-key tool shortcuts (Settings → Shortcuts).
        // With a hub on screen the drawing is hidden, so no key may change it.
        let edit = self.mode == Mode::Schematic && self.hub.open.is_none();
        if self.hub.open.is_none() && !ctx.input(|i| i.modifiers.command) {
            let hit: Vec<&str> = ACTIONS.iter().map(|a| a.0).filter(|a| self.settings.key(a).is_some_and(|k| ctx.input(|i| i.key_pressed(k)))).collect();
            for a in hit {
                match a {
                    "wire" if edit => self.canvas.tool = Tool::Wire,
                    "bus" if edit => self.canvas.tool = Tool::Bus,
                    "text" if edit => self.canvas.tool = Tool::Text,
                    "rotate" if edit => self.canvas.rotate(&mut self.project),
                    "mirror_x" if edit => self.canvas.mirror(&mut self.project, true),
                    "mirror_y" if edit => self.canvas.mirror(&mut self.project, false),
                    "fit" => self.canvas.fit_request = true,
                    "play" => {
                        if self.running {
                            self.running = false;
                        } else {
                            self.play();
                        }
                    }
                    _ => {}
                }
            }
        }
        let (cmd, keys): (bool, Vec<Key>) = ctx.input(|i| (i.modifiers.command, [Key::Escape, Key::Delete, Key::Backspace, Key::S, Key::O, Key::N].into_iter().filter(|k| i.key_pressed(*k)).collect()));
        // Keyboard editing on the canvas: arrows nudge the selection (Shift = 5 steps), Tab cycles parts.
        if edit && !cmd {
            let (shift, arrows, tab) = ctx.input(|i| {
                let a = [(Key::ArrowLeft, -1.0, 0.0), (Key::ArrowRight, 1.0, 0.0), (Key::ArrowUp, 0.0, -1.0), (Key::ArrowDown, 0.0, 1.0)].into_iter().filter(|(k, _, _)| i.key_pressed(*k)).map(|(_, x, y)| vec2(x, y)).fold(egui::Vec2::ZERO, |a, b| a + b);
                (i.modifiers.shift, a, i.key_pressed(Key::Tab))
            });
            if arrows != egui::Vec2::ZERO {
                self.canvas.sync_selection();
                let step = self.canvas.grid.max(1.0) * if shift { 5.0 } else { 1.0 };
                if self.canvas.nudge(&mut self.project, arrows * step) {
                    self.canvas.keyboard_focus = true;
                }
            }
            if tab {
                self.canvas.cycle_focus(&self.project, shift);
            }
        }
        for k in keys {
            match (k, cmd) {
                (Key::S, true) => self.save(),
                (Key::O, true) => self.open(),
                (Key::N, true) => self.new_project(),
                (Key::Space, false) => {
                    if self.running {
                        self.running = false;
                    } else {
                        self.play();
                    }
                }
                (Key::F, false) => self.canvas.fit_request = true,
                (Key::R, false) if edit => self.canvas.rotate(&mut self.project),
                (Key::X, false) if edit => self.canvas.mirror(&mut self.project, true),
                (Key::Y, false) if edit => self.canvas.mirror(&mut self.project, false),
                (Key::W, false) if edit => self.canvas.tool = Tool::Wire,
                (Key::B, false) if edit => self.canvas.tool = Tool::Bus,
                (Key::T, false) if edit => self.canvas.tool = Tool::Text,
                (Key::Escape, _) if self.hub.open.is_some() && !self.hub.search.is_empty() => self.hub.search.clear(),
                (Key::Escape, _) if self.hub.open.is_some() => self.close_hub(),
                (Key::Escape, _) => {
                    if self.canvas.has_draft() {
                        self.canvas.cancel();
                    } else {
                        self.canvas.tool = Tool::Select;
                        self.canvas.set_selection(crate::canvas::SelSet::default());
                        self.canvas.keyboard_focus = false;
                    }
                }
                (Key::Delete | Key::Backspace, false) if edit => {
                    self.canvas.delete_selection(&mut self.project);
                }
                _ => {}
            }
        }
    }
}

impl eframe::App for VoltApp {
    fn ui(&mut self, ui: &mut Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.ctx = Some(ctx.clone());
        self.frame += 1;
        if let Some(path) = self.screenshot.clone() {
            ctx.request_repaint();
            // The glossary and quizzes download first: wait for them, so the shot shows them (or why not).
            if self.frame == 120 && matches!(self.hub.fetch, crate::learning::online::Fetch::Busy(_)) {
                self.frame = 119;
            }
            if self.frame == 120 {
                ctx.request_screenshot(move |img| {
                    let ok = save_png(&path, &img);
                    std::process::exit(if ok { 0 } else { 1 });
                });
            }
            if self.frame > 900 {
                std::process::exit(2);
            }
        }
        self.on_close(&ctx);
        if !crate::platform::get().native_menu() {
            for cmd in crate::platform::menu::pressed(&ctx) {
                self.run_cmd(&ctx, cmd);
            }
        }
        self.shortcuts(&ctx);
        #[cfg(target_arch = "wasm32")]
        self.web_frame(&ctx);
        #[cfg(not(target_arch = "wasm32"))]
        if let Some(path) = ctx.input(|i| i.raw.dropped_files.iter().map(|f| f.path().to_path_buf()).find(|p| !p.as_os_str().is_empty())) {
            self.take_file(path);
        }
        let cmds = self.menubar.as_ref().map(|m| m.poll()).unwrap_or_default();
        for cmd in cmds {
            self.run_cmd(&ctx, cmd);
        }
        let dt = ctx.input(|i| i.stable_dt).min(0.1) as f64;
        self.advance(dt);
        if self.mode == Mode::Schematic {
            // Fast structural fingerprint avoids allocating a multi-KB JSON string on every frame.
            let h = project_fingerprint(&self.project);
            if h != self.nl_hash {
                crate::config::sync(&mut self.project);
                self.nl = netlist::build(&self.project);
                self.phases = phase::analyze(&self.project, &self.nl);
                self.nl_hash = project_fingerprint(&self.project);
            }
            // Undo snapshot once an edit settles (no button held).
            if !ctx.input(|i| i.pointer.any_down()) && self.nl_hash != self.doc_fp {
                let cur = self.project.to_json();
                self.doc_fp = self.nl_hash;
                if cur != self.last_json {
                    if !self.last_json.is_empty() {
                        self.undo.push(std::mem::replace(&mut self.last_json, cur));
                        self.redo.clear();
                        while self.undo.len() > 200 || self.undo.len() > 1 && self.undo.iter().map(String::len).sum::<usize>() > 256 << 20 {
                            self.undo.remove(0);
                        }
                    } else {
                        self.last_json = cur;
                    }
                }
            }
        }
        if self.settings.autosave && self.path.is_some() && ctx.input(|i| i.time) - self.last_autosave > self.settings.autosave_min as f64 * 60.0 {
            self.last_autosave = ctx.input(|i| i.time);
            // Not while simulating: the file would get the switch positions of that moment.
            if self.mode == Mode::Schematic && self.unsaved()
                && let Some(p) = self.path.clone() {
                    self.write_project(p);
                }
        }
        self.canvas.units_mm = self.settings.units_mm;
        let now = ctx.input(|i| i.time);
        if ctx.input(|i| !i.events.is_empty()) {
            self.last_input = now;
        }
        if self.settings.theme == 2 && (ctx.system_theme() == Some(egui::Theme::Light)) != is_light() {
            self.apply_settings(&ctx);
        }
        self.canvas.motion = !self.settings.reduce_motion;
        self.canvas.mascot = self.settings.show_mascot.then(|| self.mood(now));
        if self.phases.len() != self.nl.nets.len() {
            self.phases = phase::analyze(&self.project, &self.nl);
        }
        self.canvas.phases = self.phases.clone();
        self.canvas.scheme = self.scheme;
        self.canvas.layout_key = self.nl_hash;
        if self.mode == Mode::Schematic {
        } else {
            ctx.request_repaint();
        }
        if let Some(net) = self.canvas.probe_request.take()
            && !self.probes.contains(&net) {
                self.probes.push(net.clone());
                self.status = format!("Probe on net {net}: shown on the scope from the next PLAY");
                if self.rt.is_some() {
                    self.start_sim();
                }
            }
        let line = Stroke::new(1.0, sep());
        let hub = self.hub.open;
        let win_w = ui.available_width();
        let dc = device_class(win_w);
        if self.last_device != Some(dc) {
            if dc == DeviceClass::Phone {
                self.show_panel = false;
            }
            self.last_device = Some(dc);
        }
        egui::Panel::top("chrome").frame(egui::Frame::NONE.fill(bg())).show(ui, |ui| {
            if dc != DeviceClass::Phone {
                self.title_row(ui);
                let r = ui.cursor();
                ui.painter().line_segment([pos2(r.left(), r.top()), pos2(r.left() + ui.available_width(), r.top())], line);
            }
            if hub.is_none() {
                ui.add_space(if dc == DeviceClass::Phone { 4.0 } else { 9.0 });
                self.toolbar(ui);
                ui.add_space(if dc == DeviceClass::Phone { 4.0 } else { 9.0 });
            }
        });
        if let Some(k) = hub {
            // A hub replaces the drawing area; the project and the simulation stay as they are.
            self.hub_screen(ui, k);
            self.help_window(&ctx);
            return;
        }
        let w = ui.available_width();
        let h = ui.available_height();
        #[cfg(test)]
        {
            self.last_rail_rect = Rect::NOTHING;
            self.last_diag_rect = Rect::NOTHING;
        }
        if dc == DeviceClass::Phone {
            // Mutual exclusion on Phone so the schematic stays usable.
            if self.show_panel && self.show_diag {
                self.show_panel = false;
            }
            let rail_resp = egui::Panel::bottom("mobile_tool_bar").exact_size(54.0).resizable(false).frame(egui::Frame::NONE.fill(bg())).show(ui, |ui| self.mobile_tool_bar(ui));
            #[cfg(test)]
            {
                self.last_rail_rect = rail_resp.response.rect;
            }
            let _ = rail_resp;
            if self.show_diag {
                let diag_resp = egui::Panel::bottom("diagnostics").resizable(true).default_size((h * 0.46).clamp(180.0, 360.0)).min_size(140.0).frame(egui::Frame::NONE.fill(bg()).inner_margin(6)).show(ui, |ui| self.diagnostics(ui));
                #[cfg(test)]
                {
                    self.last_diag_rect = diag_resp.response.rect;
                }
                let _ = diag_resp;
            } else if self.show_panel {
                egui::Panel::bottom("mobile_inspector").resizable(true).default_size((h * 0.50).clamp(200.0, 400.0)).min_size(140.0).frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin { left: S as i8, right: S as i8, top: XS as i8, bottom: XS as i8 })).show(ui, |ui| self.right_panel(ui));
            }
        } else {
            // Left rail must be placed BEFORE the bottom diagnostics panel so the rail gets full vertical
            // room and never overflows into the OSCILLOSCOPE tab bar.
            let rail_resp = egui::Panel::left("rail").exact_size(RAIL_W).resizable(false).frame(egui::Frame::NONE.fill(bg())).show(ui, |ui| self.tool_rail(ui));
            #[cfg(test)]
            {
                self.last_rail_rect = rail_resp.response.rect;
            }
            let _ = rail_resp;
            if self.show_diag {
                let diag_resp = egui::Panel::bottom("diagnostics").resizable(true).default_size((h * (1.0 - 1.0 / PHI)).round()).min_size(160.0).frame(egui::Frame::NONE.fill(bg()).inner_margin(10)).show(ui, |ui| self.diagnostics(ui));
                #[cfg(test)]
                {
                    self.last_diag_rect = diag_resp.response.rect;
                }
                let _ = diag_resp;
            }
            if self.show_panel {
                egui::Panel::right("inspector").exact_size(side_panel(w)).resizable(false).frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin { left: M as i8, right: L as i8, top: 0, bottom: S as i8 })).show(ui, |ui| self.right_panel(ui));
            }
        }
        egui::CentralPanel::no_frame().show(ui, |ui| {
            let rt = self.rt.as_mut();
            self.canvas.show(ui, &mut self.project, &self.nl, rt);
        });
        self.help_window(&ctx);
        if self.mode == Mode::Schematic && self.canvas.tool != Tool::Select {
            ctx.request_repaint();
        }
    }
}

/// Fast structural fingerprint of `Project` (avoids allocating JSON every frame).
fn project_fingerprint(p: &Project) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut h = DefaultHasher::new();
    p.format_version.hash(&mut h);
    p.name.hash(&mut h);
    p.sheets.len().hash(&mut h);
    for s in &p.sheets {
        s.name.hash(&mut h);
    }
    p.sim.dt.to_bits().hash(&mut h);
    (p.sim.method as u8).hash(&mut h);
    p.sim.speed.to_bits().hash(&mut h);
    p.sim.window.to_bits().hash(&mut h);
    p.sim.stop_time.to_bits().hash(&mut h);
    p.components.len().hash(&mut h);
    for c in &p.components {
        format!("{:?}", c.kind).hash(&mut h);
        c.pos[0].to_bits().hash(&mut h);
        c.pos[1].to_bits().hash(&mut h);
        c.rot.hash(&mut h);
        c.mirror_x.hash(&mut h);
        c.mirror_y.hash(&mut h);
        c.designator.hash(&mut h);
        c.value.hash(&mut h);
        c.pins.hash(&mut h);
        c.actuated.hash(&mut h);
        c.position.hash(&mut h);
        c.env.map(f64::to_bits).hash(&mut h);
        c.cfg.len().hash(&mut h);
        for (k, v) in &c.cfg {
            k.hash(&mut h);
            v.hash(&mut h);
        }
        c.sheet.hash(&mut h);
    }
    p.wires.len().hash(&mut h);
    for w in &p.wires {
        w.points.len().hash(&mut h);
        for pt in &w.points {
            pt[0].to_bits().hash(&mut h);
            pt[1].to_bits().hash(&mut h);
        }
        w.net.hash(&mut h);
        w.bus.hash(&mut h);
        w.gauge.to_bits().hash(&mut h);
        w.sheet.hash(&mut h);
    }
    p.notes.len().hash(&mut h);
    for n in &p.notes {
        n.pos[0].to_bits().hash(&mut h);
        n.pos[1].to_bits().hash(&mut h);
        n.text.hash(&mut h);
        n.sheet.hash(&mut h);
    }
    h.finish()
}

/// Fingerprint of what a save would keep, leaving out switch positions (they change while simulating).
fn doc_key(p: &Project) -> u64 {
    use std::hash::{DefaultHasher, Hash, Hasher};
    let mut p = p.clone();
    p.components.iter_mut().for_each(|c| (c.actuated, c.position) = (false, 0));
    let mut h = DefaultHasher::new();
    p.to_json().hash(&mut h);
    h.finish()
}

/// A wall-clock limit for work done between two frames.
struct Budget(web_time::Instant, f64);

impl Budget {
    fn new(seconds: f64) -> Self {
        Self(web_time::Instant::now(), seconds)
    }
    fn spent(&self) -> bool {
        self.0.elapsed().as_secs_f64() > self.1
    }
}

/// PNG with the image's alpha kept (icons).
pub fn save_png_rgba(path: &std::path::Path, img: &egui::ColorImage) -> bool {
    let Ok(file) = std::fs::File::create(path) else { return false };
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.width() as u32, img.height() as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = img.pixels().iter().flat_map(|c| c.to_srgba_unmultiplied()).collect();
    enc.write_header().and_then(|mut w| w.write_image_data(&data)).is_ok()
}

pub(crate) fn save_png(path: &std::path::Path, img: &egui::ColorImage) -> bool {
    let Ok(file) = std::fs::File::create(path) else { return false };
    let mut enc = png::Encoder::new(std::io::BufWriter::new(file), img.resolution()[0] as u32, img.resolution()[1] as u32);
    enc.set_color(png::ColorType::Rgba);
    enc.set_depth(png::BitDepth::Eight);
    let data: Vec<u8> = img.pixels().iter().flat_map(|c| [c.r(), c.g(), c.b(), 255]).collect();
    enc.write_header().and_then(|mut w| w.write_image_data(&data)).is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use egui::{Event, PointerButton};

    /// The whole app, driven without a window.
    struct Rig {
        ctx: egui::Context,
        time: f64,
        app: VoltApp,
    }

    impl Rig {
        fn new() -> Self {
            let mut app = VoltApp::new(None);
            app.settings = Default::default();
            let mut r = Self { ctx: egui::Context::default(), time: 0.0, app };
            (0..3).for_each(|_| r.frame(Vec::new()));
            r
        }

        fn frame(&mut self, events: Vec<Event>) {
            self.time += 1.0 / 60.0;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(1470.0, 840.0))), time: Some(self.time), events, ..Default::default() };
            let app = &mut self.app;
            let mut frame = eframe::Frame::_new_kittest();
            self.ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame)).textures_delta.clear();
        }

        fn button(&mut self, pos: Pos2, pressed: bool) {
            self.frame(vec![Event::PointerMoved(pos), Event::PointerButton { pos, button: PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }

        fn cmd(&mut self, c: Cmd) {
            let ctx = self.ctx.clone();
            self.app.run_cmd(&ctx, c);
        }
    }

    /// Random clicks, drags, menu commands and keys, in an order nobody would think of.
    #[test]
    fn random_use_never_panics() {
        let mut seed = 11u64;
        let mut below = |n: usize| {
            seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
            (seed >> 33) as usize % n
        };
        let n: usize = std::env::var("FUZZ").ok().and_then(|n| n.parse().ok()).unwrap_or(1500);
        let mut r = Rig::new();
        let cmds = [Cmd::Undo, Cmd::Undo, Cmd::Redo, Cmd::Cut, Cmd::Copy, Cmd::Paste, Cmd::Duplicate, Cmd::SelectAll, Cmd::Delete, Cmd::Rotate, Cmd::MirrorX, Cmd::AutoWire, Cmd::Simulate, Cmd::Simulate, Cmd::Stop, Cmd::Stop, Cmd::DcOp, Cmd::Fit, Cmd::New, Cmd::ExampleDol, Cmd::ExampleFwdRev, Cmd::ExampleTimer, Cmd::Insert(Kind::Motor3Ph), Cmd::Text, Cmd::Drc, Cmd::LearningHub];
        let keys = [Key::Escape, Key::Delete, Key::W, Key::B, Key::T, Key::R, Key::X, Key::Tab, Key::ArrowLeft, Key::Space, Key::F];
        let mut down = false;
        for _ in 0..n {
            // Mostly on or near a part, so that drags really hold something.
            let parts = &r.app.project.components;
            let at = if parts.is_empty() || below(4) == 0 {
                pos2(100.0 + below(900) as f32, 100.0 + below(700) as f32)
            } else {
                let c = parts[below(parts.len())].pos;
                r.app.canvas.view_rect.min + r.app.canvas.offset + vec2(c[0], c[1]) * r.app.canvas.zoom
            };
            // Only over the drawing: the panels hold buttons that open other things.
            let at = r.app.canvas.view_rect.shrink(4.0).clamp(at);
            match below(10) {
                0..=2 => {
                    down = !down;
                    r.button(at, down);
                }
                3..=5 => r.frame(vec![Event::PointerMoved(at)]),
                6 | 7 => r.cmd(cmds[below(cmds.len())]),
                8 => {
                    let key = keys[below(keys.len())];
                    r.frame(vec![Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
                    r.frame(vec![Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
                }
                _ => {
                    // Back to the select tool, or nearly every click would place a part.
                    r.app.hub.open = None;
                    r.app.canvas.tool = Tool::Select;
                }
            }
            r.frame(Vec::new());
        }
    }

    #[test]
    fn undo_and_delete_in_the_middle_of_a_drag() {
        for what in [Cmd::Undo, Cmd::Delete, Cmd::Cut, Cmd::New] {
            let mut r = Rig::new();
            r.cmd(Cmd::SelectAll);
            r.cmd(Cmd::Duplicate); // the undo step
            r.frame(Vec::new());
            r.cmd(Cmd::SelectAll);
            r.frame(Vec::new());
            let c = r.app.project.components.last().unwrap().pos;
            let at = r.app.canvas.view_rect.min + r.app.canvas.offset + vec2(c[0], c[1]) * r.app.canvas.zoom;
            r.button(at, true);
            r.frame(vec![Event::PointerMoved(at + vec2(30.0, 30.0))]);
            r.frame(vec![Event::PointerMoved(at + vec2(40.0, 40.0))]);
            assert_ne!(r.app.project.components.last().unwrap().pos, c, "the drag moves the parts");
            let n = r.app.project.components.len();
            r.cmd(what);
            assert!(r.app.project.components.len() < n, "{what:?} does its work");
            r.frame(vec![Event::PointerMoved(at + vec2(60.0, 60.0))]);
            r.button(at, false);
        }
    }

    #[test]
    fn unsaved_changes_are_asked_about_before_they_are_lost() {
        let dir = std::env::temp_dir().join(format!("voltcad_test_unsaved_{}", std::process::id()));
        let file = dir.join("a.voltcad");
        let mut r = Rig::new();
        r.app.ask_unsaved = |_| panic!("nothing changed, so nothing to ask");
        r.app.project.components[0].actuated ^= true; // operating a switch isn't an edit
        r.cmd(Cmd::ExampleDol);
        r.app.write_project(file.clone());

        r.app.project.name = "Edited".into();
        r.app.ask_unsaved = |_| None;
        r.cmd(Cmd::New);
        assert_eq!(r.app.project.name, "Edited", "cancel keeps the drawing");
        r.app.open_file(file.clone());
        assert_eq!(r.app.project.name, "Edited");

        r.app.ask_unsaved = |_| Some(true);
        r.cmd(Cmd::New);
        assert_eq!(r.app.project.name, "Untitled");
        assert!(std::fs::read_to_string(&file).unwrap().contains("Edited"), "saved before it was replaced");

        r.app.project.name = "Throw away".into();
        r.app.ask_unsaved = |_| Some(false);
        r.app.open_file(file.clone());
        assert_eq!(r.app.project.name, "Edited");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn menu_commands_leave_the_drawing_alone_behind_a_hub() {
        let mut r = Rig::new();
        r.cmd(Cmd::SelectAll);
        r.cmd(Cmd::LearningHub);
        let before = r.app.project.to_json();
        for c in [Cmd::Cut, Cmd::Delete, Cmd::Duplicate, Cmd::Rotate, Cmd::AutoWire] {
            r.cmd(c);
        }
        assert_eq!(r.app.project.to_json(), before);
    }

    #[test]
    fn tool_rail_never_overlaps_oscilloscope_on_short_windows() {
        for (w, h) in [(960.0f32, 640.0f32), (1280.0, 700.0), (390.0, 844.0)] {
            let mut r = Rig::new();
            r.app.show_diag = true;
            r.app.tab = Tab::Scope;
            let screen = Rect::from_min_size(Pos2::ZERO, vec2(w, h));
            for _ in 0..3 {
                r.time += 1.0 / 60.0;
                let input = egui::RawInput { screen_rect: Some(screen), time: Some(r.time), ..Default::default() };
                let app = &mut r.app;
                let mut frame = eframe::Frame::_new_kittest();
                r.ctx.run_ui(input, |ui| eframe::App::ui(app, ui, &mut frame)).textures_delta.clear();
            }
            if w < 720.0 {
                assert!(r.app.last_rail_rect.width() > 300.0 && r.app.last_rail_rect.height() >= 44.0, "mobile bottom tool bar should be visible at {w}x{h}");
            } else {
                assert!(r.app.last_rail_rect.height() > 100.0 && r.app.last_rail_rect.width() > 40.0, "rail should have positive area at {w}x{h}");
            }
            assert!(r.app.last_diag_rect.height() > 100.0 && r.app.last_diag_rect.width() > 200.0, "diag should have positive area at {w}x{h}");
            assert!(r.app.last_rail_rect.intersect(r.app.last_diag_rect).area() < 0.01, "rail {:?} overlaps diag {:?} at {w}x{h}", r.app.last_rail_rect, r.app.last_diag_rect);
            assert!(r.app.last_rail_rect.bottom() <= h + 0.5 && r.app.last_diag_rect.bottom() <= h + 0.5);
        }
    }
}
