//! The four hub screens (Learning, Settings, Feedback, Donate). Each replaces the canvas area inside the
//! main window and is built from the shared pieces in `hub.rs`: title, numbered cards on the left, the
//! vertical rail, and the right panel (tabs, search, checkbox list, sliders, pill buttons, footer).
//! The drawing and the simulation keep running underneath; Esc or the back arrow returns to them.

use crate::app::VoltApp;
use crate::canvas::{paint_prims, ToCore, ToEgui};
use crate::components::{symbol, Component, Kind};
use crate::dots;
use crate::hub::{self, RailIcon};
use crate::mascot::Mood;
use crate::project::{Note, Project};
use crate::theme::*;
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui};
use voltcad_core::layout;
use voltcad_core::glossary::{self, Category};
use voltcad_core::lessons::{self, cases, lessons, Case, Lesson};

/// What the dialogs call a settings file.
pub(crate) const PROFILE: &str = "VoltCAD settings";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HubKind {
    Home,
    Learning,
    Settings,
    Feedback,
    Donate,
}

/// What the Learning hub shows on the left.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum LearnView {
    Book,
    #[default]
    Components,
    Circuits,
    Faults,
    Quiz,
    Glossary,
    Bookmarks,
}

/// A running "find the fault" exercise in the real simulator.
#[derive(Clone, Debug)]
pub struct FaultRun {
    pub case: String,
    pub target: String,
    pub started: f64,
    pub tries: u32,
}

/// Donation links. Replace the placeholders with the real pages; a placeholder shows "coming soon".
pub const DONATE_LINKS: [(&str, &str, &str); 2] = [
    ("GitHub Sponsors", "Monthly or one-time support through GitHub.", "https://github.com/sponsors/Alfaleon-ux"),
    ("Saweria", "Dukungan dari Indonesia (QRIS, e-wallet).", "https://saweria.co/Voltcad"),
];

const GITHUB_REPO: &str = "https://github.com/Alfaleon-ux/voltcad";

/// A donate link is live only once its placeholder has been replaced with a real https address.
pub fn link_ready(url: &str) -> bool {
    url.starts_with("https://") && !url.contains("PLACEHOLDER")
}

/// English / Indonesian strings for the Donate hub.
const DONATE_TEXT: [[&str; 2]; 3] = [
    ["VoltCAD is free and open source. Donations pay for development time, new symbol libraries and Learning content.", "VoltCAD gratis dan open source. Donasi membantu waktu pengembangan, pustaka simbol baru, dan materi Learning."],
    ["VoltCAD never handles payments, card data or accounts: each button opens the platform's own page in your browser.", "VoltCAD tidak pernah memproses pembayaran, data kartu, atau akun: setiap tombol membuka halaman platform di browser Anda."],
    ["Thank you for keeping VoltCAD going!", "Terima kasih sudah mendukung VoltCAD!"],
];

const TIPS: [&str; 8] = [
    "Drag left to right to select what's inside, right to left for anything touched.",
    "Hold Shift while box-selecting to add to the selection.",
    "Arrow keys nudge the selection one grid step; Shift moves five.",
    "Tab cycles through the parts on the sheet.",
    "Wires with the same net name connect across sheets.",
    "TEST CIRCUIT hides a fault in a real circuit: find it with the meters.",
    "Every PDF page gets a zone grid and coil/contact cross-references.",
    "Esc takes you back to the drawing.",
];

#[derive(Default)]
pub struct HubState {
    pub open: Option<HubKind>,
    /// Last tab per hub.
    pub tabs: [usize; 5],
    pub search: String,
    pub view: LearnView,
    pub lesson: usize,
    pub case: usize,
    pub quiz_q: usize,
    pub quiz_pick: Option<usize>,
    pub quiz_right: usize,
    /// The ten questions of this round, and a shuffled deck per lesson for the whole session.
    pub quiz_round: Vec<lessons::Asked>,
    pub quiz_decks: std::collections::HashMap<String, lessons::Deck>,
    pub quiz_rng: Option<lessons::Rng>,
    /// Glossary: category chip, page, and the (search, category) the page belongs to.
    pub glossary_cat: usize,
    pub glossary_page: usize,
    pub glossary_seen: (String, usize),
    pub try_on: bool,
    pub hover_pin: Option<(usize, usize)>,
    /// Voltå's mood and speech until a time.
    pub react: Option<(Mood, String, f64)>,
    pub tip: usize,
    pub confirm: Option<&'static str>,
    /// Settings as last applied, while the Settings hub is open: what DISCARD goes back to.
    pub saved: crate::settings::Settings,
    /// Short message in the bar under the Settings cards, and until when.
    pub toast: Option<(String, f64)>,
    pub scroll_to: Option<usize>,
    pub indonesian: bool,
    pub previous: Vec<(String, String)>,
    pub previous_loaded: bool,
    /// The last pack check: what was refused, or what happened.
    pub pack_report: Vec<String>,
    /// A downgrade (or reinstall) waiting for confirmation.
    pub pending_pack: Option<std::path::PathBuf>,
    /// The isometric component study.
    pub study: crate::learning::study::Study,
    /// Below 1100 px: whether the right panel (a drawer then) is open.
    pub drawer: bool,
    /// The downloaded glossary and quiz data.
    pub fetch: crate::learning::online::Fetch,
}

impl HubState {
    pub(crate) fn reset_quiz(&mut self) {
        (self.quiz_q, self.quiz_pick, self.quiz_right) = (0, None, 0);
        self.quiz_round.clear();
    }
}

/// A different quiz order each session. `RandomState` is constant on wasm32, so the browser supplies it.
fn seed() -> u64 {
    #[cfg(target_arch = "wasm32")]
    {
        #[wasm_bindgen::prelude::wasm_bindgen]
        extern "C" {
            #[wasm_bindgen(js_namespace = Math)]
            fn random() -> f64;
        }
        (random() * (1u64 << 53) as f64) as u64
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::hash::{BuildHasher, Hasher};
        std::collections::hash_map::RandomState::new().build_hasher().finish()
    }
}

/// Narrower hubs move the rail into a row on top and turn the right panel into a drawer.
pub const NARROW: f32 = 1100.0;

fn kind_index(k: HubKind) -> usize {
    match k {
        HubKind::Learning => 0,
        HubKind::Settings => 1,
        HubKind::Feedback => 2,
        HubKind::Donate => 3,
        HubKind::Home => 4,
    }
}

const SETTINGS_TABS: [&str; 7] = ["GENERAL", "DRAFTING", "SIMULATION", "LIBRARIES", "PRIVACY", "SHORTCUTS", "WORKSPACE"];
const LEARN_TABS: [&str; 3] = ["COMPONENTS", "CASES", "BOOKMARKS"];

/// Every setting: caption, other words people search for, the card holding it.
const SETTING_INDEX: [(&str, &str, usize); 33] = [
    ("Snap grid spacing", "mm", 1),
    ("Snap to grid", "", 1),
    ("Wire routing", "orthogonal free angle", 1),
    ("Junction dots", "", 1),
    ("Dimension unit", "metric imperial inch mm units", 1),
    ("Default wire gauge", "mm² size", 1),
    ("Phase colours", "phase colors iec colour-blind", 1),
    ("Scroll wheel", "pan zoom mouse", 1),
    ("PDF page", "a3 a4 paper size", 1),
    ("Drawn by", "title block name", 1),
    ("Drawing no.", "title block number", 1),
    ("Revision", "title block", 1),
    ("Simulation time step", "ms", 2),
    ("Integration method", "euler trapezoidal", 2),
    ("Simulation speed", "", 2),
    ("Scope refresh", "hz", 2),
    ("Rules check alerts", "erc drc short floating duplicate dangling", 2),
    ("Training difficulty", "level l1 l2 l3", 3),
    ("Fault injection rate", "simulation", 3),
    ("Progress", "reset lessons", 3),
    ("Theme", "dark light system", 4),
    ("Interface scale", "zoom size", 4),
    ("Show Voltå", "volta mascot", 4),
    ("Reduce motion", "animation", 4),
    ("Libraries", "library pack symbols install voltlib", 5),
    ("Ask AI troubleshooting", "privacy anthropic", 6),
    ("Autosave", "minutes", 6),
    ("Recent files", "clear", 6),
    ("Feedback folder", "open", 6),
    ("Shortcuts", "keyboard keys", 7),
    ("User profile", "account display name encryption", 8),
    ("Workspace settings", "visibility share public preferences", 8),
    ("Collaborate", "invite members shared workspace", 8),
];

/// The setting a search means, as (caption, tab, card): every word must fit. The open tab wins.
fn find_setting(q: &str, open_tab: usize) -> Option<(&'static str, usize, usize)> {
    let q = q.trim().to_lowercase();
    if q.is_empty() {
        return None;
    }
    let hits: Vec<_> = SETTING_INDEX
        .iter()
        .filter(|(name, more, _)| {
            let hay = format!("{} {more}", name.to_lowercase());
            q.split_whitespace().all(|w| hay.contains(w))
        })
        .collect();
    let on_tab = |t: usize| hits.iter().find(|h| settings_cards(t).contains(&h.2)).map(|h| (h.0, t, h.2));
    on_tab(open_tab).or_else(|| (0..SETTINGS_TABS.len()).find_map(on_tab))
}

/// Interface scale stops.
const SCALES: [f32; 5] = [0.8, 0.9, 1.0, 1.25, 1.5];

/// Time step slider: 0.001 ms to 1 ms, logarithmic, two significant digits.
fn step_at(v: f32) -> f64 {
    let ms = 10f64.powf(f64::from(v) * 3.0 - 3.0);
    let d = 10f64.powf(1.0 - ms.log10().floor());
    (ms * d).round() / d * 1e-3
}

fn step_pos(dt: f64) -> f32 {
    (((dt * 1e3).max(1e-3).log10() + 3.0) / 3.0).clamp(0.0, 1.0) as f32
}

fn step_text(dt: f64) -> String {
    let ms = dt * 1e3;
    format!("{ms:.*} ms", (1.0 - (ms.log10() + 1e-9).floor()).max(0.0) as usize)
}

/// Which settings cards each tab shows.
fn settings_cards(tab: usize) -> &'static [usize] {
    match tab {
        0 => &[3, 4, 6],
        1 => &[1],
        2 => &[2],
        3 => &[5],
        4 => &[6],
        5 => &[7],
        _ => &[8],
    }
}

/// The parts a component lesson studies (kind, designator, value, pins).
pub(crate) fn study_parts(lesson: &str) -> Vec<Component> {
    let mk = |k: Kind, d: &str, v: &str, pins: Option<[&str; 2]>| {
        let mut c = Component::new(k, voltcad_core::geom::pos2(0.0, 0.0), d.into());
        c.value = v.into();
        if let Some(p) = pins {
            c.pins = vec![p[0].into(), p[1].into()];
        }
        c
    };
    match lesson {
        "contactor" => vec![mk(Kind::MainContacts, "KM1", "AC-3 16A", None), mk(Kind::ContactorCoil, "KM1", "24VDC", None), mk(Kind::AuxNO, "KM1", "13-14", Some(["13", "14"]))],
        "overload" => vec![mk(Kind::Overload, "F4", "8A", None), mk(Kind::OverloadNC, "F4", "95-96", None), mk(Kind::OverloadNO, "F4", "97-98", None)],
        "breaker" => vec![mk(Kind::Mccb, "Q1", "3P 16A", None), mk(Kind::Mcb, "Q2", "C10", None)],
        "fuse" => vec![mk(Kind::Fuse, "F1", "2A gG", None)],
        "pushbutton" => vec![mk(Kind::PushNO, "S2", "START", None), mk(Kind::PushNC, "S1", "STOP", None), mk(Kind::EStop, "S0", "E-STOP", None), mk(Kind::PilotLamp, "H1", "RUN 24V", None)],
        "prox_sensor" => vec![mk(Kind::LimitSwitch, "B1", "PNP 24V", None)],
        "rc" => vec![mk(Kind::Resistor, "R1", "1k", None), mk(Kind::Capacitor, "C1", "1u", None)],
        _ => vec![mk(Kind::ContactorCoil, "K1", "24VDC", None)],
    }
}

/// Callout text size and the padding around it.
const CALLOUT_FONT: f32 = 11.5;
const CALLOUT_PAD: f32 = 8.0;

/// How a project's sheet 1 is drawn into a rectangle.
#[derive(Clone)]
struct Sketch {
    scale: f32,
    off: Pos2,
    /// Tag size in pixels and where each part's tag goes (world).
    font: f32,
    tags: Vec<Option<(voltcad_core::geom::Pos2, bool)>>,
    /// On screen: the faulty part's frame and its callout, clear of everything drawn.
    mark: Option<(Rect, Rect)>,
    /// The dashed line between the two.
    leader: [Pos2; 2],
}

impl Sketch {
    fn at(&self, q: Pos2) -> Pos2 {
        self.off + q.to_vec2() * self.scale
    }

    fn new(rect: Rect, proj: &Project, mark: Option<(&lessons::Fault, &str)>) -> Option<Self> {
        let mut b = Rect::NOTHING;
        for c in proj.components.iter().filter(|c| c.sheet == 0) {
            b = b.union(c.bbox().e());
        }
        for w in proj.wires.iter().filter(|w| w.sheet == 0) {
            w.pts().e().into_iter().for_each(|q| b.extend_with(q));
        }
        if !b.is_positive() {
            return None;
        }
        let b = b.expand(30.0);
        let part = mark.and_then(|(f, text)| Some((&proj.components[*lessons::targets(proj, f).first()?], text)));
        // A full sheet leaves no room for the callout: then the drawing gives up a strip at the bottom.
        let mut out = None;
        for strip in [0.0, 56.0] {
            let fit = rect.with_max_y(rect.bottom() - strip);
            let s = (fit.width() / b.width()).min(fit.height() / b.height());
            let font = (11.0 * s).clamp(8.0, 13.0);
            let row = |c: &Component| layout::Row { dy: 0.0, size: font / s, chars: c.designator.chars().count(), soft: false };
            let mut k = Self { scale: s, off: fit.center() - b.center().to_vec2() * s, font, tags: layout::labels(proj, 0, &|_, c| vec![row(c)]), mark: None, leader: [Pos2::ZERO; 2] };
            let Some((c, text)) = part else { return Some(k) };
            let mut obs = layout::Obstacles::new(proj, 0);
            for (c, tag) in proj.components.iter().zip(&k.tags) {
                if let Some((at, left)) = tag {
                    obs.add_rect(layout::label_rect(*at, *left, &[row(c)]));
                }
            }
            let world = |r: Rect| voltcad_core::geom::Rect::from_two_pos(((r.min - k.off) / s).to_pos2().c(), ((r.max - k.off) / s).to_pos2().c());
            // The frame takes in the part's tag, so its line does not run through it.
            let tag = proj.components.iter().position(|o| std::ptr::eq(o, c)).and_then(|i| k.tags[i]);
            let b = tag.map_or(c.bbox(), |(at, left)| c.bbox().union(layout::label_rect(at, left, &[row(c)]))).e();
            let frame = Rect::from_two_pos(k.at(b.min), k.at(b.max)).expand(5.0);
            let size = vec2(text.chars().count().max(5) as f32 * CALLOUT_FONT * 0.62, CALLOUT_FONT * 2.5) + 2.0 * vec2(CALLOUT_PAD, CALLOUT_PAD);
            let spot = obs.free_spot(((size + vec2(12.0, 12.0)) / s).c(), world(frame.expand(12.0)), world(rect));
            k.mark = spot.map(|r| (frame, Rect::from_two_pos(k.at(r.min.e()), k.at(r.max.e())).shrink(6.0)));
            let found = k.mark.is_some();
            if let Some((frame, call)) = k.mark {
                // The shortest leader that crosses the fewest tags.
                let tags: Vec<_> = proj.components.iter().zip(&k.tags).filter_map(|(c, t)| t.map(|(at, left)| layout::label_rect(at, left, &[row(c)]).expand(1.0))).collect();
                let ends = |r: Rect| [r.left_top(), r.center_top(), r.right_top(), r.right_center(), r.right_bottom(), r.center_bottom(), r.left_bottom(), r.left_center()];
                let cost = |a: Pos2, z: Pos2| {
                    let (wa, wz) = (((a - k.off) / s).to_pos2().c(), ((z - k.off) / s).to_pos2().c());
                    tags.iter().filter(|t| layout::seg_hits(wa, wz, **t)).count() as f32 * 1000.0 + a.distance(z)
                };
                let pairs = ends(frame).into_iter().flat_map(|a| ends(call).map(|z| [a, z]));
                k.leader = pairs.min_by(|a, b| cost(a[0], a[1]).total_cmp(&cost(b[0], b[1]))).unwrap_or_default();
            }
            out = Some(k);
            if found {
                break;
            }
        }
        out
    }
}

/// Draw a project's sheet 1 scaled into `rect`, optionally framing the part with a fault and naming the fault.
pub fn draw_project(p: &egui::Painter, rect: Rect, proj: &Project, mark: Option<(&lessons::Fault, &str)>) {
    let k = match mark {
        // Finding room for a callout takes milliseconds, so it is kept until the card moves or the case changes.
        Some((_, text)) => {
            let id = egui::Id::unique("fault-sketch");
            let key = format!("{text}{rect:?}");
            let kept = p.ctx().data(|d| d.get_temp::<(String, Option<Sketch>)>(id)).filter(|k| k.0 == key);
            kept.map(|k| k.1).unwrap_or_else(|| {
                let k = Sketch::new(rect, proj, mark);
                p.ctx().data_mut(|d| d.insert_temp(id, (key, k.clone())));
                k
            })
        }
        None => Sketch::new(rect, proj, None),
    };
    let Some(k) = k else { return };
    let stroke = Stroke::new(1.2, ink());
    // The accent colour keeps frame and leader apart from wires and dashed actuators.
    let red = Stroke::new(1.5, ACCENT);
    if k.mark.is_some() {
        // Under the drawing, so symbols and tags it passes stay readable.
        p.extend(egui::Shape::dashed_line(&k.leader, red, 4.0, 3.0));
    }
    for w in proj.wires.iter().filter(|w| w.sheet == 0) {
        let pts: Vec<Pos2> = w.pts().e().into_iter().map(|q| k.at(q)).collect();
        p.add(egui::Shape::line(pts, stroke));
    }
    for (c, tag) in proj.components.iter().zip(&k.tags).filter(|(c, _)| c.sheet == 0) {
        let prims = symbol(c, crate::components::normal_closed(c), 0.0);
        paint_prims(p, &prims, &|q| k.at(c.xf(q.c()).e()), stroke, k.scale);
        if let Some((at, left)) = tag.filter(|_| k.scale > 0.35) {
            p.text(k.at(at.e()), if left { Align2::LEFT_CENTER } else { Align2::RIGHT_CENTER }, &c.designator, FontId::monospace(k.font), ink());
        }
    }
    if let (Some((frame, call)), Some((_, text))) = (k.mark, mark) {
        p.extend(egui::Shape::dashed_line(&[frame.left_top(), frame.right_top(), frame.right_bottom(), frame.left_bottom(), frame.left_top()], red, 5.0, 4.0));
        p.rect(call, 5.0, bg(), red, egui::StrokeKind::Inside);
        p.text(call.min + vec2(CALLOUT_PAD, CALLOUT_PAD), Align2::LEFT_TOP, format!("FAULT\n{text}"), FontId::monospace(CALLOUT_FONT), ink());
    }
}

impl VoltApp {
    /// Show a theme for this run without saving it (the `--light` / `--dark` preview flags).
    pub fn preview_theme(&mut self, light: bool) {
        self.settings.theme = u8::from(light);
        self.hub.saved.theme = self.settings.theme;
        crate::theme::set_light(light);
    }

    pub fn open_hub(&mut self, k: HubKind) {
        if self.hub.open != Some(k) {
            self.leave_settings();
            if k == HubKind::Settings {
                // Kept sorted, so switching an alert off and on again is no change.
                self.settings.erc_off.sort();
                self.hub.saved = self.settings.clone();
                self.hub.toast = None;
            }
        }
        self.hub.open = Some(k);
        self.hub.search.clear();
        self.hub.react = None;
        self.hub.drawer = false;
    }

    pub(crate) fn close_hub(&mut self) {
        self.leave_settings();
        self.hub.open = None;
    }

    /// Leaving Settings applies what was changed, so nothing is lost.
    fn leave_settings(&mut self) {
        self.capture_key = None;
        self.hub.confirm = None;
        if self.settings_dirty() {
            self.apply_hub_settings();
        }
    }

    /// Does the Settings hub hold changes that aren't applied?
    pub(crate) fn settings_dirty(&self) -> bool {
        self.hub.open == Some(HubKind::Settings) && self.settings != self.hub.saved
    }

    /// Save what changed outside the Settings cards (recent files, packs). Unapplied changes stay unsaved.
    pub(crate) fn save_settings(&mut self) {
        if self.hub.open == Some(HubKind::Settings) {
            self.hub.saved.recent = self.settings.recent.clone();
            self.hub.saved.disabled_packs = self.settings.disabled_packs.clone();
            self.hub.saved.save();
        } else {
            self.settings.save();
        }
    }

    pub(crate) fn hub_title(&self) -> Option<String> {
        let v = env!("CARGO_PKG_VERSION");
        let k = self.hub.open?;
        let t = self.hub.tabs[kind_index(k)];
        Some(match k {
            HubKind::Learning => {
                let sec = match self.hub.view {
                    LearnView::Book => "LESSONS",
                    LearnView::Components => "COMPONENTS & LFE",
                    LearnView::Circuits => "CIRCUITS",
                    LearnView::Faults => "FAULT CASES",
                    LearnView::Quiz => "QUIZ",
                    LearnView::Glossary => "GLOSSARY",
                    LearnView::Bookmarks => "BOOKMARKS",
                };
                format!("VOLTCAD // LEARNING_HUB // {sec} // v{v}")
            }
            HubKind::Settings => format!("VOLTCAD // SETTINGS // {} // v{v}", SETTINGS_TABS[t.min(SETTINGS_TABS.len() - 1)]),
            HubKind::Home => format!("VOLTCAD // HOME // v{v}"),
            HubKind::Feedback => format!("VOLTCAD // FEEDBACK // v{v}"),
            HubKind::Donate => format!("VOLTCAD // SUPPORT_VOLTCAD // v{v}"),
        })
    }

    /// Voltå reacts for a few seconds with a mood and an electric-sound bubble.
    pub(crate) fn react(&mut self, mood: Mood, line: &str, now: f64) {
        self.hub.react = Some((mood, line.to_string(), now + 3.5));
    }

    /// `--hub glossary` / `--hub quiz`: open the Learning hub on that page.
    pub fn show_learn_view(&mut self, name: &str) {
        match name {
            "glossary" => self.hub.view = LearnView::Glossary,
            "quiz" => self.hub.view = LearnView::Quiz,
            _ => {}
        }
    }

    fn hub_mood(&self, now: f64) -> (Mood, String) {
        if let Some((m, l, until)) = &self.hub.react
            && now < *until {
                return (*m, l.clone());
            }
        if now - self.last_input > 60.0 {
            return (Mood::Sleepy, "ZZZ... MOVE THE MOUSE TO WAKE ME".into());
        }
        let blink = !self.settings.reduce_motion && (now % 4.0) < 0.18;
        match self.hub.open {
            Some(HubKind::Learning) if self.hub.view == LearnView::Quiz && self.hub.quiz_pick.is_none() && self.hub.quiz_q < self.hub.quiz_round.len() => (Mood::Thinking, "HMMM... PICK AN ANSWER".into()),
            Some(HubKind::Learning) if self.fault_run.is_some() => (Mood::Thinking, "A FAULT IS HIDING IN THE CIRCUIT".into()),
            Some(HubKind::Settings) => (if blink { Mood::Blink } else { Mood::Idle }, if self.settings_dirty() { "PRESS APPLY TO KEEP CHANGES".into() } else { "TUNE ME UP".into() }),
            Some(HubKind::Feedback) if !self.feedback.text.trim().is_empty() => (Mood::Happy, "BZZZ! I'M LISTENING".into()),
            Some(HubKind::Donate) => (Mood::Happy, "EVERY SPARK HELPS".into()),
            _ => (if blink { Mood::Blink } else { Mood::Idle }, TIPS[self.hub.tip % TIPS.len()].into()),
        }
    }

    /// The whole hub screen inside the main window (below the title row).
    pub(crate) fn hub_screen(&mut self, ui: &mut Ui, kind: HubKind) {
        self.hub.study.next_frame(ui, self.settings.reduce_motion);
        hub::set_search(ui.ctx(), &self.hub.search);
        let w = ui.available_width();
        let narrow = w < NARROW;
        let phone = matches!(device_class(w), DeviceClass::Phone);
        if narrow {
            egui::Panel::top("hub_rail_row").frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin::symmetric(if phone { 8 } else { 16 }, 0))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    egui::ScrollArea::horizontal().id_salt("hub_rail_hscroll").max_width((ui.available_width() - 88.0).max(120.0)).show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 4.0;
                            self.hub_rail(ui, kind);
                        });
                    });
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if hub::pill_on(ui, "PANEL", true, self.hub.drawer).on_hover_text("Show or hide the side panel").clicked() {
                            self.hub.drawer = !self.hub.drawer;
                        }
                    });
                });
            });
        }
        if !narrow || self.hub.drawer {
            let panel_w = if narrow { (w - 16.0).min(360.0).max(260.0) } else { side_panel(w) };
            egui::Panel::right("hub_right").exact_size(panel_w).resizable(false).frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin { left: if phone { M as i8 } else { L as i8 }, right: if phone { M as i8 } else { L as i8 }, top: M as i8, bottom: S as i8 })).show(ui, |ui| self.hub_right(ui, kind));
        }
        if !narrow {
            egui::Panel::right("hub_rail").exact_size(RAIL_W).resizable(false).frame(egui::Frame::NONE.fill(bg())).show(ui, |ui| {
                ui.add_space(L);
                self.hub_rail(ui, kind);
            });
        }
        if kind == HubKind::Settings {
            self.unsaved_bar(ui);
        }
        let cm = if phone { M as i8 } else { XL as i8 };
        let rm = if phone { M as i8 } else { L as i8 };
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin { left: cm, right: rm, top: M as i8, bottom: M as i8 })).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(("hub_scroll", kind_index(kind))).auto_shrink([false, false]).show(ui, |ui| {
                if let Some((title, line)) = self.hero_text(kind) {
                    hub::hero(ui, title, line);
                    ui.add_space(L);
                }
                match kind {
                    HubKind::Home => self.home_cards(ui, narrow),
                    HubKind::Learning => self.learning_cards(ui),
                    HubKind::Settings => self.settings_cards(ui),
                    HubKind::Feedback => self.feedback_cards(ui),
                    HubKind::Donate => self.donate_cards(ui),
                }
            });
        });
        // A jump that found nothing to scroll to doesn't wait for a later search.
        hub::set_jump(ui.ctx(), false);
    }

    /// The page header in dots. Home and the lesson pages draw their own.
    fn hero_text(&self, kind: HubKind) -> Option<(&'static str, &'static str)> {
        Some(match kind {
            HubKind::Home => return None,
            HubKind::Learning => match self.hub.view {
                LearnView::Book | LearnView::Circuits => return None,
                LearnView::Components => ("COMPONENTS", "See how a part is built, then find its fault"),
                LearnView::Faults => ("FAULT CASES", "Learning from events: symptom, root cause, action"),
                LearnView::Quiz => ("QUIZ", "Ten random questions a round"),
                LearnView::Glossary => ("GLOSSARY", "ANSI device numbers, electrical and industry terms, in English and Indonesian"),
                LearnView::Bookmarks => ("BOOKMARKS", "Lessons and cases you marked"),
            },
            HubKind::Settings => (SETTINGS_TABS[self.hub.tabs[1].min(SETTINGS_TABS.len() - 1)], "Settings apply when you press APPLY"),
            HubKind::Feedback => ("FEEDBACK", "Rate VoltCAD and tell us what to improve"),
            HubKind::Donate => ("SUPPORT", "Keep VoltCAD free and growing"),
        })
    }

    /// The bar under the Settings cards: unsaved changes with DISCARD and APPLY, then a short SAVED.
    fn unsaved_bar(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        let dirty = self.settings_dirty();
        let left = self.hub.toast.as_ref().map_or(0.0, |t| t.1 - now);
        if left > 0.0 {
            ui.ctx().request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        let k = ui.ctx().animate_bool(egui::Id::unique("unsaved-bar"), dirty || left > 0.0);
        if k == 0.0 {
            return;
        }
        egui::Panel::bottom("unsaved_bar").exact_size(54.0 * k).frame(egui::Frame::NONE.fill(row_hover()).inner_margin(egui::Margin::symmetric(34, 0))).show(ui, |ui| {
            ui.horizontal_centered(|ui| {
                if !dirty {
                    let text = self.hub.toast.as_ref().map_or("", |t| t.0.as_str());
                    ui.label(RichText::new(text).monospace().size(T_BODY).strong().color(ink()));
                    return;
                }
                ui.label(RichText::new("● ").size(T_BODY).color(ACCENT));
                ui.label(RichText::new("UNSAVED CHANGES").monospace().size(T_BODY).strong().color(ink()));
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if hub::pill_on(ui, "[ APPLY ]", true, true).clicked() {
                        self.apply_and_tell(now);
                    }
                    if hub::pill(ui, "[ DISCARD ]", true).clicked() {
                        self.discard_settings(now);
                    }
                });
            });
        });
    }

    fn apply_and_tell(&mut self, now: f64) {
        if self.apply_hub_settings() {
            self.hub.toast = Some(("SAVED".into(), now + 1.5));
            self.react(Mood::Happy, "BZZZ! SETTINGS SAVED", now);
        } else {
            self.hub.toast = Some(("IN USE, BUT COULD NOT BE SAVED TO DISK".into(), now + 4.0));
            self.react(Mood::Worried, "BZZT... COULD NOT SAVE", now);
        }
    }

    fn discard_settings(&mut self, now: f64) {
        self.settings = self.hub.saved.clone();
        self.capture_key = None;
        self.hub.toast = Some(("CHANGES DISCARDED".into(), now + 1.5));
    }

    fn hub_rail(&mut self, ui: &mut Ui, kind: HubKind) {
        for (icon, tip) in hub::RAIL {
            let active = match icon {
                RailIcon::Home => kind == HubKind::Home,
                RailIcon::Book => kind == HubKind::Learning && self.hub.view == LearnView::Book,
                RailIcon::Chip => kind == HubKind::Learning && self.hub.view == LearnView::Components,
                RailIcon::Diagram => kind == HubKind::Learning && self.hub.view == LearnView::Circuits,
                RailIcon::Warning => kind == HubKind::Learning && self.hub.view == LearnView::Faults,
                RailIcon::Checklist => kind == HubKind::Learning && self.hub.view == LearnView::Quiz,
                RailIcon::Glossary => kind == HubKind::Learning && self.hub.view == LearnView::Glossary,
                RailIcon::Bookmark => kind == HubKind::Learning && self.hub.view == LearnView::Bookmarks,
                RailIcon::Gear => kind == HubKind::Settings,
                RailIcon::Feedback => kind == HubKind::Feedback,
                RailIcon::Heart => kind == HubKind::Donate,
                RailIcon::Back => false,
            };
            if hub::rail_button(ui, icon, active, tip).clicked() {
                let learn = |v: LearnView, me: &mut VoltApp| {
                    me.hub.view = v;
                    if me.hub.open != Some(HubKind::Learning) {
                        me.open_hub(HubKind::Learning);
                    }
                };
                match icon {
                    RailIcon::Home => self.open_hub(HubKind::Home),
                    RailIcon::Book => learn(LearnView::Book, self),
                    RailIcon::Chip => learn(LearnView::Components, self),
                    RailIcon::Diagram => learn(LearnView::Circuits, self),
                    RailIcon::Warning => learn(LearnView::Faults, self),
                    RailIcon::Checklist => learn(LearnView::Quiz, self),
                    RailIcon::Glossary => learn(LearnView::Glossary, self),
                    RailIcon::Bookmark => learn(LearnView::Bookmarks, self),
                    RailIcon::Gear => self.open_hub(HubKind::Settings),
                    RailIcon::Feedback => self.open_hub(HubKind::Feedback),
                    RailIcon::Heart => self.open_hub(HubKind::Donate),
                    RailIcon::Back => self.close_hub(),
                }
            }
        }
    }

    fn hub_right(&mut self, ui: &mut Ui, kind: HubKind) {
        let now = ui.input(|i| i.time);
        if self.settings.show_mascot {
            let (mood, line) = self.hub_mood(now);
            if hub::volta_card(ui, mood, &line, now, !self.settings.reduce_motion) {
                self.hub.tip += 1;
                self.react(Mood::Happy, TIPS[self.hub.tip % TIPS.len()], now);
            }
            ui.add_space(S);
        }
        let ki = kind_index(kind);
        match kind {
            HubKind::Learning => {
                let mut t = self.hub.tabs[ki];
                if hub::tabs(ui, &LEARN_TABS, &mut t) {
                    self.hub.view = [LearnView::Components, LearnView::Faults, LearnView::Bookmarks][t];
                }
                self.hub.tabs[ki] = t;
                if self.search_field(ui, if self.hub.view == LearnView::Glossary { "SEARCH CODES OR TERMS..." } else { "SEARCH TOPICS OR LFE..." }) {
                    self.learning_jump(t);
                    hub::set_jump(ui.ctx(), true);
                }
                self.learning_list(ui, t);
                self.learning_controls(ui, now);
            }
            HubKind::Settings => {
                let mut t = self.hub.tabs[ki];
                hub::tabs(ui, &SETTINGS_TABS, &mut t);
                self.hub.tabs[ki] = t;
                let go = self.search_field(ui, "SEARCH SETTINGS...");
                if !self.hub.search.trim().is_empty() {
                    let hit = find_setting(&self.hub.search, t);
                    let line = hit.map_or_else(|| format!("NO SETTING MATCHES \"{}\"", self.hub.search.trim().to_uppercase()), |h| format!("ENTER: GO TO {} / {}", SETTINGS_TABS[h.1], h.0.to_uppercase()));
                    ui.add(egui::Label::new(RichText::new(line).monospace().size(T_CAPTION).color(caption_ink())).wrap());
                    ui.add_space(XS);
                    if go && let Some((_, tab, card)) = hit {
                        self.hub.tabs[ki] = tab;
                        self.hub.scroll_to = Some(card);
                    }
                }
                // Scrolls in a low window. The margin leaves room for the red dots left of the rows.
                let room = 14;
                let h = (ui.available_height() - 44.0).max(120.0);
                egui::Frame::NONE.outer_margin(egui::Margin { left: -room, ..Default::default() }).show(ui, |ui| {
                    egui::ScrollArea::vertical().id_salt("settings_quick").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
                        egui::Frame::NONE.inner_margin(egui::Margin { left: room, ..Default::default() }).show(ui, |ui| self.settings_quick(ui, now));
                    });
                });
            }
            HubKind::Home => self.home_side(ui),
            HubKind::Feedback => self.feedback_side(ui, now),
            HubKind::Donate => self.donate_side(ui),
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(XS);
            hub::footer_reversed(ui);
        });
    }

    /// The white pill search field and outlined SEARCH button. True when a search was submitted.
    fn search_field(&mut self, ui: &mut Ui, hint: &str) -> bool {
        let go = VoltApp::search_row(ui, &mut self.hub.search, hint);
        ui.add_space(S);
        go
    }

    // ---------------------------------------------------------------- Learning

    /// Enter in the Learning search: open the first match of the list on screen.
    fn learning_jump(&mut self, tab: usize) {
        let q = self.hub.search.trim().to_lowercase();
        if q.is_empty() || self.hub.view == LearnView::Glossary {
            return;
        }
        if tab == 1 {
            if let Some(&i) = self.visible_cases().first() {
                self.hub.case = i;
                self.hub.view = LearnView::Faults;
            }
        } else if tab == 0 && !self.pick_study_named(&q) && let Some(&i) = self.visible_lessons(None).first() {
            self.select_lesson(i);
        }
    }

    pub(crate) fn visible_lessons(&self, group: Option<&str>) -> Vec<usize> {
        let q = self.hub.search.to_lowercase();
        lessons()
            .iter()
            .enumerate()
            .filter(|(_, l)| group.is_none_or(|g| l.group == g))
            .filter(|(_, l)| lessons::level(l) <= self.settings.difficulty.max(1))
            .filter(|(_, l)| q.is_empty() || l.title.to_lowercase().contains(&q) || l.concept.to_lowercase().contains(&q) || l.definition.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    }

    fn visible_cases(&self) -> Vec<usize> {
        let q = self.hub.search.to_lowercase();
        cases()
            .iter()
            .enumerate()
            .filter(|(_, c)| c.level <= self.settings.difficulty.max(1))
            .filter(|(_, c)| q.is_empty() || c.title.to_lowercase().contains(&q) || c.id.to_lowercase().contains(&q) || c.symptom.to_lowercase().contains(&q))
            .map(|(i, _)| i)
            .collect()
    }

    fn learning_list(&mut self, ui: &mut Ui, tab: usize) {
        let h = (ui.available_height() - 330.0).max(160.0);
        egui::ScrollArea::vertical().id_salt("learn_list").max_height(h).auto_shrink([false, true]).show(ui, |ui| {
            let done = self.settings.completed_lessons.clone();
            match tab {
                0 => {
                    self.study_list(ui);
                    ui.label(RichText::new("LESSONS").monospace().size(T_CAPTION).color(caption_ink()));
                    if self.visible_lessons(None).is_empty() {
                        hub::empty(ui, &format!("No lesson matches \"{}\"", self.hub.search));
                    }
                    for i in self.visible_lessons(None) {
                        let l = &lessons()[i];
                        let mut on = done.contains(&l.id);
                        let (toggled, picked) = hub::check_label(ui, &mut on, &l.title, i == self.hub.lesson);
                        if toggled {
                            self.set_done(&l.id, on);
                        }
                        if picked {
                            self.select_lesson(i);
                        }
                    }
                }
                1 => {
                    if self.visible_cases().is_empty() {
                        hub::empty(ui, &format!("No case matches \"{}\"", self.hub.search));
                    }
                    for i in self.visible_cases() {
                        let c = &cases()[i];
                        let mut on = done.contains(&c.id);
                        let (toggled, picked) = hub::check_label(ui, &mut on, &format!("{}: {}", c.id, c.title), i == self.hub.case);
                        if toggled {
                            self.set_done(&c.id, on);
                        }
                        if picked {
                            self.hub.case = i;
                            self.hub.view = LearnView::Faults;
                        }
                    }
                }
                _ => {
                    let marks = self.settings.bookmarks.clone();
                    if marks.is_empty() {
                        hub::empty(ui, "No bookmarks yet — press BOOKMARK on any lesson");
                    }
                    for m in marks {
                        let name = lessons().iter().find(|l| l.id == m).map(|l| l.title.clone()).or_else(|| cases().iter().find(|c| c.id == m).map(|c| format!("{}: {}", c.id, c.title))).unwrap_or(m.clone());
                        let mut on = done.contains(&m);
                        if hub::check_row(ui, &mut on, &name, None) {
                            self.set_done(&m, on);
                        }
                    }
                }
            }
        });
        ui.add_space(XS);
        // Progress over everything in the tab, whatever the search or difficulty shows.
        let ids: Vec<&String> = match tab {
            0 => lessons().iter().map(|l| &l.id).collect(),
            1 => cases().iter().map(|c| &c.id).collect(),
            _ => self.settings.bookmarks.iter().collect(),
        };
        if !ids.is_empty() {
            hub::progress(ui, ids.iter().filter(|i| self.settings.completed_lessons.contains(i)).count(), ids.len());
        }
    }

    fn set_done(&mut self, id: &str, on: bool) {
        self.settings.completed_lessons.retain(|x| x != id);
        if on {
            self.settings.completed_lessons.push(id.to_string());
        }
        self.settings.save();
    }

    pub(crate) fn select_lesson(&mut self, i: usize) {
        self.hub.lesson = i;
        self.hub.reset_quiz();
        self.hub.study.for_lesson(&lessons()[i].id);
        self.hub.view = if lessons()[i].group == "component" { LearnView::Components } else { LearnView::Circuits };
        if let Some(k) = cases().iter().position(|c| c.lesson == lessons()[i].id) {
            self.hub.case = k;
        }
    }

    fn learning_controls(&mut self, ui: &mut Ui, now: f64) {
        ui.add_space(XS);
        let mut d = (self.settings.difficulty.clamp(1, 3) - 1) as usize;
        ui.label(RichText::new(format!("DIFFICULTY: {}", ["JUNIOR L1", "TECHNICIAN L2", "SENIOR L3"][d])).monospace().extra_letter_spacing(0.8));
        if hub::step_slider(ui, &mut d, &["L1", "L2", "L3"], "", "Difficulty", 1) {
            self.settings.difficulty = d as u8 + 1;
            self.settings.save();
        }
        ui.add_space(S);
        let mut f = (self.settings.fault_rate as usize / 25).min(4);
        ui.label(RichText::new(format!("FAULT SIMULATION: {}%", f * 25)).monospace().extra_letter_spacing(0.8));
        if hub::step_slider(ui, &mut f, &["0", "25", "50", "75", "100"], " %", "Fault simulation percent", 2) {
            self.settings.fault_rate = (f * 25) as u8;
            self.settings.save();
        }
        ui.add_space(M);
        ui.horizontal_wrapped(|ui| {
            if hub::pill(ui, "TEST CIRCUIT", true).on_hover_text("Open this case's circuit in the simulator with a hidden fault").clicked() {
                self.start_fault_case(now);
            }
            if hub::pill(ui, "NEXT LESSON", true).clicked() {
                let vis = self.visible_lessons(None);
                let k = vis.iter().position(|&i| i == self.hub.lesson).map_or(0, |k| (k + 1) % vis.len().max(1));
                if let Some(&i) = vis.get(k) {
                    self.select_lesson(i);
                }
            }
            if hub::pill(ui, "OPEN EXAMPLE", true).clicked()
                && let Some(p) = lessons().get(self.hub.lesson).and_then(|l| voltcad_core::examples::by_id(&l.example))
                && self.replace(p) {
                    self.close_hub();
                }
            if hub::pill(ui, "EXPORT PDF", true).clicked() {
                self.export_lesson_pdf();
            }
        });
    }

    /// Open the current case's circuit with its fault (and, at a high fault rate, a second one) hidden.
    fn start_fault_case(&mut self, now: f64) {
        let Some(c) = cases().get(self.hub.case).cloned() else { return };
        let Some(mut p) = voltcad_core::examples::by_id(&c.example) else { return };
        if self.settings.fault_rate == 0 {
            self.status = format!("{}: practice mode (fault simulation 0%): the circuit is healthy", c.id);
        } else if let Err(e) = lessons::inject(&mut p, &c.fault) {
            self.status = format!("Couldn't set up {}: {e}", c.id);
            return;
        }
        if self.settings.fault_rate >= 75 {
            // A second, unrelated fault from another case on the same circuit.
            if let Some(extra) = cases().iter().find(|x| x.example == c.example && x.id != c.id && x.fault.target != c.fault.target) {
                let _ = lessons::inject(&mut p, &extra.fault);
            }
        }
        p.name = format!("{} (fault case)", c.id);
        if !self.replace(p) {
            return;
        }
        self.fault_run = (self.settings.fault_rate > 0).then(|| FaultRun { case: c.id.clone(), target: c.fault.target.clone(), started: now, tries: 0 });
        self.close_hub();
        self.status = format!("{}: {}. Measure with PLAY and the meters, select the faulty part, then press THIS IS THE FAULT in the inspector.", c.id, c.symptom);
        self.react(Mood::Thinking, "ZUSSSHH... FIND THE FAULT", now);
    }

    /// The learner names a part in fault mode. True when right.
    pub(crate) fn judge_fault(&mut self, designator: &str, now: f64) -> bool {
        let Some(run) = self.fault_run.as_mut() else { return false };
        run.tries += 1;
        if designator == run.target {
            let secs = (now - run.started).max(0.0) as u32;
            let (id, tries) = (run.case.clone(), run.tries);
            self.settings.case_scores.push(crate::settings::CaseScore { id: id.clone(), secs, tries });
            self.set_done(&id, true);
            self.fault_run = None;
            self.status = format!("{id} solved in {secs} s ({tries} tr{})", if tries == 1 { "y" } else { "ies" });
            self.react(Mood::Celebrate, "TINGTING! FAULT FOUND", now);
            true
        } else {
            self.status = format!("{designator} is fine. Keep measuring.");
            self.react(Mood::Worried, "BZZT... NOT THAT ONE", now);
            false
        }
    }

    fn export_lesson_pdf(&mut self) {
        let Some(l) = lessons().get(self.hub.lesson) else { return };
        let mut p = Project { name: format!("Lesson: {}", l.title), ..Default::default() };
        for (k, mut c) in study_parts(&l.id).into_iter().enumerate() {
            c.pos = [100.0 + 120.0 * k as f32, 120.0];
            p.components.push(c);
        }
        let mut y = 240.0;
        let mut note = |t: String, p: &mut Project| {
            p.notes.push(Note { pos: [40.0, y], text: t, sheet: 0 });
            y += 18.0;
        };
        note(format!("CONCEPT: {}", l.concept), &mut p);
        note(format!("DEFINITION: {}", l.definition), &mut p);
        for w in &l.wiring {
            note(format!("WIRING: {w}"), &mut p);
        }
        if let Some(c) = cases().iter().find(|c| c.lesson == l.id) {
            note(format!("{}: {}", c.id, c.title), &mut p);
            note(format!("SYMPTOM: {}", c.symptom), &mut p);
            note(format!("ROOT CAUSE: {}", c.root_cause), &mut p);
            note(format!("ACTION: {}", c.action), &mut p);
        }
        let Some(path) = crate::platform::get().pick_save("PDF", &["pdf"], &format!("{}.pdf", l.id)) else { return };
        let nl = crate::netlist::build(&p);
        let study = self.hub.study.model.filter(|_| l.group == "component").and_then(|k| voltcad_core::iso::models().get(k).copied());
        let bytes = crate::export::pdf_with_study(&p, &nl, &self.export_opts(), study);
        self.status = match crate::settings::write_atomic(&path, &bytes) {
            Ok(()) => format!("Lesson sheet saved to {}", path.display()),
            Err(e) => format!("Export failed: {e}"),
        };
    }

    fn learning_cards(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        let lesson = lessons().get(self.hub.lesson.min(lessons().len().saturating_sub(1)));
        match self.hub.view {
            LearnView::Components => {
                let mut n = 2;
                if let Some(k) = self.hub.study.model {
                    self.iso_study(ui, k, now);
                    n = 3;
                } else if let Some(l) = lesson.filter(|l| l.group == "component") {
                    self.component_study(ui, l, now);
                } else if let Some(i) = self.visible_lessons(Some("component")).first().copied() {
                    self.hub.lesson = i;
                }
                ui.add_space(L);
                self.case_card(ui, n, now);
            }
            LearnView::Circuits => {
                if lesson.is_none_or(|l| l.group != "circuit")
                    && let Some(i) = self.visible_lessons(Some("circuit")).first().copied() {
                        self.hub.lesson = i;
                    }
                if let Some(l) = lessons().get(self.hub.lesson) {
                    self.circuit_card(ui, l);
                    ui.add_space(L);
                    self.lesson_page(ui, l, 2);
                }
            }
            LearnView::Book => {
                if let Some(l) = lesson {
                    self.lesson_page(ui, l, 1);
                }
            }
            LearnView::Faults => {
                self.case_card(ui, 1, now);
                ui.add_space(L);
                hub::card(ui, 2, "All fault cases", |ui| {
                    for i in self.visible_cases() {
                        let c = &cases()[i];
                        let done = self.settings.completed_lessons.contains(&c.id);
                        let best = self.settings.case_scores.iter().filter(|s| s.id == c.id).map(|s| s.secs).min();
                        let line = format!("{}{}  {}  [L{}]{}", if done { "✓ " } else { "  " }, c.id, c.title, c.level, best.map(|b| format!("  best {b} s")).unwrap_or_default());
                        if ui.add(egui::Label::new(RichText::new(line).monospace().size(T_BODY).color(if i == self.hub.case { ink() } else { dim() })).sense(Sense::click())).clicked() {
                            self.hub.case = i;
                        }
                    }
                });
            }
            LearnView::Quiz => {
                if let Some(l) = lesson
                    && self.online_quiz_ready(ui, &l.id, &format!("Quiz: {}", l.title), now)
                {
                    self.quiz_card(ui, l, now);
                }
            }
            LearnView::Glossary => {
                let cats = [None, Some(Category::Ansi), Some(Category::Electrical), Some(Category::Industrial)];
                let cat = cats[self.hub.glossary_cat.min(3)];
                if self.online_glossary_ready(ui, cat, "Glossary", now) {
                    self.glossary_cards(ui);
                }
            }
            LearnView::Bookmarks => {
                hub::card(ui, 1, "Bookmarks", |ui| {
                    let marks = self.settings.bookmarks.clone();
                    if marks.is_empty() {
                        hub::empty(ui, "No bookmarks yet — press BOOKMARK on any lesson");
                    }
                    for m in marks {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&m).monospace().size(T_BODY));
                            if hub::pill(ui, "OPEN", true).clicked() {
                                if let Some(i) = lessons().iter().position(|l| l.id == m) {
                                    self.select_lesson(i);
                                } else if let Some(k) = cases().iter().position(|c| c.id == m) {
                                    self.hub.case = k;
                                    self.hub.view = LearnView::Faults;
                                }
                            }
                            if hub::pill(ui, "REMOVE", true).clicked() {
                                self.settings.bookmarks.retain(|x| *x != m);
                                self.settings.save();
                            }
                        });
                    }
                });
            }
        }
    }

    pub(crate) fn bookmark_button(&mut self, ui: &mut Ui, id: &str) {
        let on = self.settings.bookmarks.iter().any(|b| b == id);
        if hub::pill(ui, if on { "● BOOKMARKED" } else { "○ BOOKMARK" }, true).clicked() {
            if on {
                self.settings.bookmarks.retain(|b| b != id);
            } else {
                self.settings.bookmarks.push(id.to_string());
            }
            self.settings.save();
        }
    }

    /// Card 01: the real symbols with labelled terminals, leader-line callouts, hover and "try it".
    fn component_study(&mut self, ui: &mut Ui, l: &Lesson, now: f64) {
        let parts = study_parts(&l.id);
        let des = parts.first().map(|c| c.designator.clone()).unwrap_or_default();
        hub::card(ui, 1, &format!("Component study: {} ({des})", l.title), |ui| {
            ui.horizontal(|ui| {
                hub::check_row(ui, &mut self.hub.try_on, "Try it: animate coil on / off", None);
                self.bookmark_button(ui, &l.id);
            });
            let energised = self.hub.try_on && (if self.settings.reduce_motion { true } else { (now % 2.4) < 1.2 });
            if self.hub.try_on && !self.settings.reduce_motion {
                ui.ctx().request_repaint_after(std::time::Duration::from_millis(100));
            }
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 340.0), Sense::hover());
            let p = ui.painter_at(rect);
            let s = 1.8;
            let left = rect.left() + 90.0;
            let mut callouts: Vec<(Pos2, String)> = Vec::new();
            let hover = ui.input(|i| i.pointer.hover_pos());
            let mut hovered = None;
            for (k, c) in parts.iter().enumerate() {
                let origin = pos2(left + k as f32 * 120.0, rect.center().y);
                let sc = |q: voltcad_core::geom::Pos2| origin + vec2(q.x, q.y) * s;
                let closed = if energised { !crate::components::normal_closed(c) } else { crate::components::normal_closed(c) };
                let prims = symbol(c, closed, 0.0);
                paint_prims(&p, &prims, &|q| sc(c.xf(q.c())), Stroke::new(1.6, ink()), s);
                if energised && c.kind == Kind::ContactorCoil {
                    let bb = c.bbox();
                    p.rect_filled(Rect::from_two_pos(sc(bb.min), sc(bb.max)).shrink(10.0), 2.0, ink().gamma_multiply(0.25));
                }
                p.text(sc(voltcad_core::geom::pos2(0.0, -64.0)), Align2::CENTER_BOTTOM, &c.designator, FontId::monospace(T_HEAD), ink());
                for i in 0..c.pin_count() {
                    let pp = sc(c.pin_pos(i));
                    let near = hover.is_some_and(|h| h.distance(pp) < 10.0);
                    if near {
                        hovered = Some((k, i));
                    }
                    let lit = near || self.hub.hover_pin == Some((k, i));
                    p.circle_filled(pp, if lit { 5.0 } else { 2.5 }, ink());
                    let up = c.pin_pos(i).y < 0.0;
                    p.text(pp + vec2(0.0, if up { -8.0 } else { 8.0 }), if up { Align2::CENTER_BOTTOM } else { Align2::CENTER_TOP }, c.pin_label(i), FontId::monospace(if lit { 13.0 } else { 11.0 }), if lit { ink() } else { dim() });
                }
                let what = match c.kind {
                    Kind::ContactorCoil => format!("{} COIL TERMINALS", c.pins.join("-")),
                    Kind::MainContacts | Kind::Mccb => format!("{} MAIN CONTACTS", c.pins.first().cloned().unwrap_or_default()),
                    _ => format!("{} {}", c.pins.join("-"), voltcad_core::config::name(c).to_uppercase()),
                };
                // Leader starts just under the lowest terminal label.
                let low = (0..c.pin_count()).map(|i| c.pin_pos(i).y).fold(c.bbox().max.y, f32::max);
                callouts.push((sc(voltcad_core::geom::pos2(0.0, low)) + vec2(0.0, 26.0), format!("{what} · {}", c.value)));
            }
            self.hub.hover_pin = hovered;
            // Leader lines run under the symbols (down, along, up) to a column of labels on the right.
            let col_x = rect.right() - 300.0;
            let n = callouts.len().max(1);
            for (k, (from, text)) in callouts.iter().enumerate() {
                let y = rect.top() + 30.0 + k as f32 * (rect.height() - 90.0) / n as f32;
                let base = rect.bottom() - 10.0 - k as f32 * 9.0;
                let turn = col_x - 24.0 - k as f32 * 9.0;
                let pts = vec![*from, pos2(from.x, base), pos2(turn, base), pos2(turn, y), pos2(col_x - 8.0, y)];
                p.add(egui::Shape::line(pts, Stroke::new(1.0, dim())));
                p.circle_filled(*from, 2.0, dim());
                p.text(pos2(col_x, y), Align2::LEFT_CENTER, text, FontId::monospace(T_BODY), ink());
            }
            if let Some((k, i)) = hovered {
                let c = &parts[k];
                ui.label(RichText::new(format!("TERMINAL {}:{}  ({})", c.designator, c.pin_label(i), voltcad_core::config::name(c))).monospace().size(T_BODY).strong());
            } else {
                ui.label(RichText::new("Hover a terminal to highlight it.").monospace().size(T_BODY).color(dim()));
            }
            ui.add_space(XS);
            hub::block(ui, "Concept", &l.concept);
            hub::block(ui, "Definition", &l.definition);
        });
    }

    /// Card: a "learning from event" case with SYMPTOM / ROOT CAUSE / ACTION and the live mini-schematic.
    fn case_card(&mut self, ui: &mut Ui, n: usize, now: f64) {
        let vis = self.visible_cases();
        if !vis.contains(&self.hub.case)
            && let Some(&k) = vis.first() {
                self.hub.case = k;
            }
        let Some(c): Option<Case> = cases().get(self.hub.case).cloned() else { return };
        hub::card(ui, n, &format!("Learning from event (LFE): case #{}", c.id), |ui| {
            let w = ui.available_width();
            if w < 680.0 {
                ui.vertical(|ui| {
                    ui.horizontal(|ui| {
                        hub::tag(ui, &c.id);
                        ui.add(egui::Label::new(RichText::new(c.title.to_uppercase()).monospace().size(T_HEAD).strong()).wrap());
                    });
                    ui.add_space(M);
                    hub::block(ui, "Symptom", &c.symptom);
                    hub::block(ui, "Root cause", &c.root_cause);
                    hub::block(ui, "Action", &c.action);
                    ui.horizontal_wrapped(|ui| {
                        if hub::pill(ui, "TEST CIRCUIT", true).clicked() {
                            self.start_fault_case(now);
                        }
                        self.bookmark_button(ui, &c.id);
                    });
                    ui.add_space(S);
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 220.0), Sense::hover());
                    if let Some(p) = voltcad_core::examples::by_id(&c.example) {
                        draw_project(&ui.painter_at(rect), rect, &p, Some((&c.fault, &c.callout)));
                    }
                });
            } else {
                ui.horizontal_top(|ui| {
                    ui.vertical(|ui| {
                        ui.set_width((w * (1.0 - 1.0 / PHI)).max(260.0));
                        ui.horizontal(|ui| {
                            hub::tag(ui, &c.id);
                            ui.add(egui::Label::new(RichText::new(c.title.to_uppercase()).monospace().size(T_HEAD).strong()).wrap());
                        });
                        ui.add_space(M);
                        hub::block(ui, "Symptom", &c.symptom);
                        hub::block(ui, "Root cause", &c.root_cause);
                        hub::block(ui, "Action", &c.action);
                        ui.horizontal_wrapped(|ui| {
                            if hub::pill(ui, "TEST CIRCUIT", true).clicked() {
                                self.start_fault_case(now);
                            }
                            self.bookmark_button(ui, &c.id);
                        });
                    });
                    let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 330.0), Sense::hover());
                    if let Some(p) = voltcad_core::examples::by_id(&c.example) {
                        draw_project(&ui.painter_at(rect), rect, &p, Some((&c.fault, &c.callout)));
                    }
                });
            }
        });
    }

    fn circuit_card(&mut self, ui: &mut Ui, l: &Lesson) {
        hub::card(ui, 1, &format!("Circuit: {}", l.title), |ui| {
            ui.horizontal(|ui| {
                self.bookmark_button(ui, &l.id);
                if hub::pill(ui, "OPEN EXAMPLE", true).clicked()
                    && let Some(p) = voltcad_core::examples::by_id(&l.example)
                    && self.replace(p) {
                        self.close_hub();
                    }
            });
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 360.0), Sense::hover());
            if let Some(p) = voltcad_core::examples::by_id(&l.example) {
                draw_project(&ui.painter_at(rect), rect, &p, None);
            }
        });
    }

    /// A round of ten random questions, big option buttons, instant feedback, then the score.
    fn quiz_card(&mut self, ui: &mut Ui, l: &Lesson, now: f64) {
        let bank = lessons::bank(&l.id);
        let total = bank.len().min(lessons::ROUND);
        if self.hub.quiz_round.is_empty() && total > 0 {
            let rng = self.hub.quiz_rng.get_or_insert_with(|| lessons::Rng::new(seed()));
            let deck = self.hub.quiz_decks.entry(l.id.clone()).or_default();
            self.hub.quiz_round = deck.draw(bank.len(), total, rng).into_iter().map(|i| lessons::ask(&bank[i], rng)).collect();
        }
        let q = self.hub.quiz_q;
        let title = format!("Quiz: {}", l.title);
        let Some(asked) = self.hub.quiz_round.get(q).cloned() else {
            let caption = format!("{total} of {} questions", bank.len());
            hub::card_with(ui, 1, &title, &caption, |ui| {
                if total == 0 {
                    ui.label("This lesson has no quiz.");
                    return;
                }
                let (right, pass) = (self.hub.quiz_right, lessons::passed(self.hub.quiz_right, total));
                hub::text(ui, RichText::new(format!("{right} of {total} right")).monospace().size(T_TITLE).strong().color(ink()));
                ui.add_space(S);
                let line = if pass { "80 % or more: this lesson counts as done." } else { "You need 80 % to finish the lesson. Try ten new questions." };
                hub::text(ui, RichText::new(line).monospace().size(T_HEAD).color(ink()));
                ui.add_space(M);
                if hub::pill(ui, "NEW QUESTIONS", true).clicked() {
                    self.hub.reset_quiz();
                }
            });
            return;
        };
        hub::card_with(ui, 1, &title, &format!("question {}/{total}", q + 1), |ui| {
            ui.add(egui::Label::new(RichText::new(&asked.q.q).monospace().size(T_HEAD)).wrap());
            ui.add_space(M);
            let reveal = self.hub.quiz_pick.is_some();
            for (k, o) in asked.options.iter().enumerate() {
                let picked = self.hub.quiz_pick == Some(k);
                let mark = if reveal && k == asked.right { "✓ " } else if picked { "✗ " } else { "  " };
                let btn = egui::Button::new(RichText::new(format!("{mark}{o}")).monospace().size(T_HEAD)).min_size(vec2(ui.available_width(), 44.0)).corner_radius(10).stroke(Stroke::new(if picked || (reveal && k == asked.right) { 2.0 } else { 1.0 }, ink())).fill(Color32::TRANSPARENT);
                if ui.add_enabled(!reveal, btn).clicked() {
                    self.hub.quiz_pick = Some(k);
                    if k == asked.right {
                        self.hub.quiz_right += 1;
                        self.react(Mood::Happy, "TINGTING! CORRECT", now);
                    } else {
                        self.react(Mood::Worried, "BZZT... NOT QUITE", now);
                    }
                }
                ui.add_space(XS);
            }
            if !reveal {
                return;
            }
            ui.add_space(XS);
            hub::text(ui, RichText::new(&asked.q.why).monospace().size(T_BODY).color(ink()));
            if let Some(r) = asked.q.src.as_deref().and_then(glossary::reference) {
                ui.add_space(XS);
                hub::source(ui, &r.cite, &r.url);
            }
            ui.add_space(M);
            let last = q + 1 >= total;
            if hub::pill(ui, if last { "FINISH" } else { "NEXT QUESTION" }, true).clicked() {
                if last && lessons::passed(self.hub.quiz_right, total) {
                    self.set_done(&l.id, true);
                    self.react(Mood::Celebrate, "ZUSSSHH! LESSON COMPLETE", now);
                    self.status = format!("{}: {}/{total} correct, lesson complete", l.title, self.hub.quiz_right);
                } else if last {
                    self.status = format!("{}: {}/{total} correct. 80 % finishes the lesson, try again!", l.title, self.hub.quiz_right);
                }
                self.hub.quiz_q += 1;
                self.hub.quiz_pick = None;
            }
        });
    }

    // ---------------------------------------------------------------- Glossary

    /// Category and language chips, then the matching terms a page at a time (about 320 terms: a page keeps
    /// the frame time flat where one tall list would lay out every card).
    fn glossary_cards(&mut self, ui: &mut Ui) {
        const PAGE: usize = 12;
        let cat = [None, Some(Category::Ansi), Some(Category::Electrical), Some(Category::Industrial)];
        let key = (self.hub.search.clone(), self.hub.glossary_cat);
        if key != self.hub.glossary_seen {
            self.hub.glossary_page = 0;
            self.hub.glossary_seen = key;
        }
        let hits = glossary::search(&self.hub.search, cat[self.hub.glossary_cat.min(3)]);
        let pages = hits.len().div_ceil(PAGE).max(1);
        let page = self.hub.glossary_page.min(pages - 1);
        let li = usize::from(self.hub.indonesian);
        hub::card(ui, 1, "Glossary", |ui| {
            if let Some(k) = hub::chip_row(ui, "Category", &["ALL", "ANSI", "ELECTRICAL", "INDUSTRY"], self.hub.glossary_cat, false) {
                self.hub.glossary_cat = k;
            }
            if let Some(k) = hub::chip_row(ui, "Language", &["EN", "ID"], li, false) {
                self.hub.indonesian = k == 1;
            }
            self.glossary_pager(ui, page, pages, hits.len());
        });
        ui.add_space(L);
        if hits.is_empty() {
            hub::empty(ui, &format!("No term matches \"{}\"", self.hub.search));
        }
        for t in hits.iter().skip(page * PAGE).take(PAGE) {
            let (name, other, def) = if li == 1 { (&t.idn, &t.en, &t.def_id) } else { (&t.en, &t.idn, &t.def_en) };
            hub::frame(ui, 16, |ui| {
                ui.horizontal_top(|ui| {
                    // The dot font has no brackets or stars: those codes go in bold text.
                    if t.id.len() <= 8 && t.id.chars().all(|c| c.is_ascii_alphanumeric() || ".:-/%&".contains(c)) {
                        dots::label(ui, 3.0, &t.id, &format!("Code {}", t.id));
                    } else {
                        hub::text(ui, RichText::new(&t.id).monospace().size(T_HEAD).strong().color(ink()));
                    }
                    ui.vertical(|ui| {
                        hub::text(ui, RichText::new(name).monospace().size(T_HEAD).strong().color(ink()));
                        hub::text(ui, RichText::new(other).monospace().size(T_BODY).color(dim()));
                    });
                });
                ui.add_space(S);
                hub::text(ui, RichText::new(def).monospace().size(T_BODY).color(ink()));
                let sources: Vec<_> = t.src.iter().filter_map(|k| glossary::reference(k)).collect();
                if !sources.is_empty() {
                    ui.add_space(S);
                    hub::text(ui, RichText::new(if li == 1 { "SUMBER" } else { "SOURCES" }).monospace().size(T_CAPTION).color(caption_ink()));
                    for r in sources {
                        hub::source(ui, &r.cite, &r.url);
                    }
                }
            });
            ui.add_space(S);
        }
        if pages > 1 {
            ui.horizontal(|ui| self.glossary_pager(ui, page, pages, hits.len()));
        }
    }

    fn glossary_pager(&mut self, ui: &mut Ui, page: usize, pages: usize, total: usize) {
        ui.horizontal_wrapped(|ui| {
            if hub::pill(ui, "← PREV", page > 0).clicked() {
                self.hub.glossary_page = page - 1;
            }
            if hub::pill(ui, "NEXT →", page + 1 < pages).clicked() {
                self.hub.glossary_page = page + 1;
            }
            hub::text(ui, RichText::new(format!("PAGE {}/{pages}  //  {total} TERMS", page + 1)).monospace().size(T_CAPTION).color(caption_ink()));
        });
    }

    // ---------------------------------------------------------------- Settings

    fn settings_quick(&mut self, ui: &mut Ui, now: f64) {
        let (s, b) = (&mut self.settings, &self.hub.saved);
        ui.spacing_mut().item_spacing.y = 6.0;
        hub::check_row(ui, &mut s.snap, "Snap to grid", Some(b.snap));
        hub::check_row(ui, &mut s.ortho, "Orthogonal wires", Some(b.ortho));
        hub::check_row(ui, &mut s.junctions, "Junction dots", Some(b.junctions));
        hub::check_row(ui, &mut s.autosave, "Autosave", Some(b.autosave));
        hub::check_row(ui, &mut s.show_mascot, "Show Voltå", Some(b.show_mascot));
        hub::check_row(ui, &mut s.reduce_motion, "Reduce motion", Some(b.reduce_motion));
        hub::check_row(ui, &mut s.ai_enabled, "Allow Ask AI", Some(b.ai_enabled));
        ui.add_space(S);
        let mut k = SCALES.iter().position(|x| (x - s.ui_scale).abs() < 0.01).unwrap_or(2);
        hub::caption(ui, "Interface scale", s.ui_scale != b.ui_scale);
        if hub::step_slider(ui, &mut k, &["80", "90", "100", "125", "150"], " %", "Interface scale percent", 2) {
            s.ui_scale = SCALES[k];
        }
        let mut r = s.scope_rate.min(3);
        hub::caption(ui, "Scope refresh", s.scope_rate != b.scope_rate);
        if hub::step_slider(ui, &mut r, &["10", "20", "30", "60"], " Hz", "Scope refresh in hertz", 2) {
            s.scope_rate = r;
        }
        ui.add_space(S);
        let idle = (!self.settings_dirty()).then_some("Nothing has changed since the last APPLY");
        ui.horizontal_wrapped(|ui| {
            if hub::pill(ui, "[ RESTORE DEFAULTS ]", true).clicked() {
                self.hub.confirm = Some("restore");
            }
            if hub::pill_why(ui, "[ APPLY ]", idle).clicked() && idle.is_none() {
                self.apply_and_tell(now);
            }
            if hub::pill(ui, "[ EXPORT PROFILE ]", true).clicked()
                && let Some(p) = crate::platform::get().pick_save(PROFILE, &["json"], "voltcad-settings.json") {
                    self.status = match crate::settings::write_atomic(&p, self.settings.to_profile().as_bytes()) {
                        Ok(()) => format!("Settings exported to {}", p.display()),
                        Err(e) => format!("Export failed: {e}"),
                    };
                }
            if hub::pill(ui, "[ IMPORT PROFILE ]", true).clicked()
                && let Some(p) = crate::platform::get().pick_open(PROFILE, &["json"]) {
                    self.import_profile(&p, now);
                }
        });
        if self.hub.confirm == Some("restore") {
            ui.horizontal(|ui| {
                ui.label(RichText::new("RESTORE ALL DEFAULTS?").monospace().strong());
                if hub::pill(ui, "YES, RESTORE", true).clicked() {
                    let keep = (self.settings.completed_lessons.clone(), self.settings.recent.clone(), self.settings.bookmarks.clone(), self.settings.case_scores.clone(), self.settings.favorites.clone());
                    self.settings = crate::settings::Settings::default();
                    (self.settings.completed_lessons, self.settings.recent, self.settings.bookmarks, self.settings.case_scores, self.settings.favorites) = keep;
                    self.apply_and_tell(now);
                    self.hub.confirm = None;
                    self.status = "Settings restored to defaults (progress, favourites and recent files kept)".into();
                }
                if hub::pill(ui, "CANCEL", true).clicked() {
                    self.hub.confirm = None;
                }
            });
        }
    }

    /// False when the settings are in use but couldn't be written to disk.
    pub(crate) fn apply_hub_settings(&mut self) -> bool {
        self.settings.validate();
        self.canvas.wire_gauge = self.settings.wire_gauge;
        let ctx = self.ctx.clone();
        if let Some(ctx) = ctx {
            self.apply_settings(&ctx);
        }
        self.hub.saved = self.settings.clone();
        self.settings.save()
    }

    fn settings_cards(&mut self, ui: &mut Ui) {
        let tab = self.hub.tabs[1].min(SETTINGS_TABS.len() - 1);
        let mut first = true;
        for &card in settings_cards(tab) {
            if !first {
                ui.add_space(L);
            }
            first = false;
            let target = self.hub.scroll_to == Some(card);
            hub::set_jump(ui.ctx(), target);
            let resp = ui.scope(|ui| self.settings_card(ui, card)).response;
            if target {
                self.hub.scroll_to = None;
                if hub::jumping(ui.ctx()) {
                    // Found by another word: no row to point at, so show the card.
                    ui.scroll_to_rect(resp.rect, Some(egui::Align::TOP));
                }
            }
        }
    }

    fn settings_card(&mut self, ui: &mut Ui, card: usize) {
        match card {
            1 => {
                hub::card_with(ui, 1, "Drafting & workspace", "Used by every drawing", |ui| {
                    let (s, b) = (&mut self.settings, &self.hub.saved);
                    const SNAPS: [f32; 4] = [1.25, 2.5, 5.0, 10.0];
                    let cur = SNAPS.iter().position(|x| (x - s.grid_mm).abs() < 1e-3).unwrap_or(2);
                    if let Some(k) = hub::chip_row(ui, "Snap grid spacing", &["1.25 mm", "2.50 mm", "5.00 mm", "10.0 mm"], cur, s.grid_mm != b.grid_mm) {
                        s.grid_mm = SNAPS[k];
                    }
                    if let Some(k) = hub::chip_row(ui, "Snap to grid", &["ON", "OFF"], if s.snap { 0 } else { 1 }, s.snap != b.snap) {
                        s.snap = k == 0;
                    }
                    if let Some(k) = hub::chip_row(ui, "Wire routing", &["ORTHOGONAL", "FREE ANGLE"], if s.ortho { 0 } else { 1 }, s.ortho != b.ortho) {
                        s.ortho = k == 0;
                    }
                    if let Some(k) = hub::chip_row(ui, "Junction dots", &["SHOW", "HIDE"], if s.junctions { 0 } else { 1 }, s.junctions != b.junctions) {
                        s.junctions = k == 0;
                    }
                    if let Some(k) = hub::chip_row(ui, "Dimension unit", &["METRIC (mm)", "IMPERIAL (inch)"], if s.units_mm { 0 } else { 1 }, s.units_mm != b.units_mm) {
                        s.units_mm = k == 0;
                    }
                    const GAUGES: [f32; 4] = [1.5, 2.5, 4.0, 6.0];
                    let g = GAUGES.iter().position(|x| (x - s.wire_gauge).abs() < 1e-3).unwrap_or(1);
                    if let Some(k) = hub::chip_row(ui, "Default wire gauge", &["1.5 mm²", "2.5 mm²", "4.0 mm²", "6.0 mm²"], g, s.wire_gauge != b.wire_gauge) {
                        s.wire_gauge = GAUGES[k];
                    }
                    if let Some(k) = hub::chip_row(ui, "Phase colours", &["IEC 60446", "US / ID", "COLOUR-BLIND SAFE"], s.scheme.min(2) as usize, s.scheme != b.scheme) {
                        s.scheme = k as u8;
                    }
                    if let Some(k) = hub::chip_row(ui, "Scroll wheel", &["PANS", "ZOOMS"], if s.scroll_zooms { 1 } else { 0 }, s.scroll_zooms != b.scroll_zooms) {
                        s.scroll_zooms = k == 1;
                    }
                    if let Some(k) = hub::chip_row(ui, "PDF page", &["A3 LANDSCAPE", "A4 LANDSCAPE"], if s.page_a4 { 1 } else { 0 }, s.page_a4 != b.page_a4) {
                        s.page_a4 = k == 1;
                    }
                    hub::text_row(ui, "Drawn by", &mut s.drawn_by, &b.drawn_by);
                    hub::text_row(ui, "Drawing no.", &mut s.drawing_no, &b.drawing_no);
                    hub::text_row(ui, "Revision", &mut s.revision, &b.revision);
                });
            }
            2 => {
                hub::card_with(ui, 2, "Simulation & rules check", "Time step saved with the project", |ui| {
                    let sim = &mut self.project.sim;
                    let mut v = step_pos(sim.dt);
                    if hub::slider_row(ui, "Simulation time step", &mut v, |v| step_text(step_at(v)), step_pos(crate::project::SimSettings::default().dt), false) {
                        sim.dt = step_at(v);
                    }
                    let m = if sim.method == crate::project::Method::BackwardEuler { 0 } else { 1 };
                    if let Some(k) = hub::chip_row(ui, "Integration method", &["BACKWARD EULER", "TRAPEZOIDAL"], m, false) {
                        sim.method = if k == 0 { crate::project::Method::BackwardEuler } else { crate::project::Method::Trapezoidal };
                    }
                    let sp = crate::app::SPEEDS.iter().position(|x| (x - self.speed_mul).abs() < 1e-9).unwrap_or(1);
                    if let Some(k) = hub::chip_row(ui, "Simulation speed", &["0.5x", "1.0x", "2.0x", "5.0x"], sp, false) {
                        self.speed_mul = crate::app::SPEEDS[k];
                    }
                    let (s, b) = (&mut self.settings, &self.hub.saved);
                    if let Some(k) = hub::chip_row(ui, "Scope refresh", &["10 Hz", "20 Hz", "30 Hz", "60 Hz"], s.scope_rate.min(3), s.scope_rate != b.scope_rate) {
                        s.scope_rate = k;
                    }
                    hub::setting(ui, "Rules check alerts", s.erc_off != b.erc_off, |ui| {
                        for (id, label) in crate::settings::ERC_KINDS {
                            let mut on = !s.erc_off.iter().any(|x| x == id);
                            if hub::check_row(ui, &mut on, label, None) {
                                s.erc_off.retain(|x| x != id);
                                if !on {
                                    s.erc_off.push(id.to_string());
                                    s.erc_off.sort();
                                }
                            }
                        }
                    });
                    hub::note(ui, "Time step, method and speed apply from the next PLAY; the time step is saved with the project.");
                });
            }
            3 => {
                hub::card_with(ui, 3, "Learning", "Lessons and fault cases", |ui| {
                    let (s, b) = (&mut self.settings, &self.hub.saved);
                    if let Some(k) = hub::chip_row(ui, "Training difficulty", &["JUNIOR L1", "TECHNICIAN L2", "SENIOR L3"], (s.difficulty.clamp(1, 3) - 1) as usize, s.difficulty != b.difficulty) {
                        s.difficulty = k as u8 + 1;
                    }
                    if let Some(k) = hub::chip_row(ui, "Fault injection rate", &["0%", "25%", "50%", "75%", "100%"], (s.fault_rate as usize / 25).min(4), s.fault_rate != b.fault_rate) {
                        s.fault_rate = (k * 25) as u8;
                    }
                    hub::note(ui, "0% opens cases without a fault (practice); 75% and above hide a second fault.");
                    ui.horizontal(|ui| {
                        hub::caption(ui, "Progress", s.completed_lessons != b.completed_lessons || s.case_scores != b.case_scores);
                        ui.label(RichText::new(format!("{} completed, {} case runs", s.completed_lessons.len(), s.case_scores.len())).monospace());
                        if hub::pill_why(ui, "RESET PROGRESS", (s.completed_lessons.is_empty() && s.case_scores.is_empty()).then_some("No progress yet")).clicked() {
                            self.hub.confirm = Some("progress");
                        }
                    });
                    if self.hub.confirm == Some("progress") {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new("DELETE ALL LEARNING PROGRESS?").monospace().strong());
                            if hub::pill(ui, "YES, RESET", true).clicked() {
                                s.completed_lessons.clear();
                                s.case_scores.clear();
                                self.hub.confirm = None;
                            }
                            if hub::pill(ui, "CANCEL", true).clicked() {
                                self.hub.confirm = None;
                            }
                        });
                    }
                });
            }
            4 => {
                hub::card_with(ui, 4, "Appearance", "Whole app", |ui| {
                    let (s, b) = (&mut self.settings, &self.hub.saved);
                    if let Some(k) = hub::chip_row(ui, "Theme", &["DARK", "LIGHT", "SYSTEM"], s.theme.min(2) as usize, s.theme != b.theme) {
                        s.theme = k as u8;
                    }
                    let k0 = SCALES.iter().position(|x| (x - s.ui_scale).abs() < 0.01).unwrap_or(2);
                    if let Some(k) = hub::chip_row(ui, "Interface scale", &["80%", "90%", "100%", "125%", "150%"], k0, s.ui_scale != b.ui_scale) {
                        s.ui_scale = SCALES[k];
                    }
                    if let Some(k) = hub::chip_row(ui, "Show Voltå", &["ON", "OFF"], if s.show_mascot { 0 } else { 1 }, s.show_mascot != b.show_mascot) {
                        s.show_mascot = k == 0;
                    }
                    if let Some(k) = hub::chip_row(ui, "Reduce motion", &["ON", "OFF"], if s.reduce_motion { 0 } else { 1 }, s.reduce_motion != b.reduce_motion) {
                        s.reduce_motion = k == 0;
                    }
                });
            }
            5 => self.libraries_card(ui),
            6 => {
                hub::card_with(ui, 6, "Privacy", "Nothing about you or your drawings is sent on its own", |ui| {
                    let (s, b) = (&mut self.settings, &self.hub.saved);
                    if let Some(k) = hub::chip_row(ui, "Ask AI troubleshooting", &["OFF", "ON"], if s.ai_enabled { 1 } else { 0 }, s.ai_enabled != b.ai_enabled) {
                        s.ai_enabled = k == 1;
                    }
                    hub::note(ui, "When on and you press ASK AI, the netlist and live state are sent to Anthropic with the key you enter. Nothing is sent to Anthropic otherwise.");
                    hub::note(ui, &format!("Opening the glossary or a quiz downloads the learning data from GitHub. That sends nothing about you or your drawings, and the data is kept {}.", crate::platform::HERE));
                    let mins = [1u32, 2, 5, 10, 15];
                    let cur = if !s.autosave { 0 } else { mins.iter().position(|m| *m == s.autosave_min).map_or(3, |k| k + 1) };
                    if let Some(k) = hub::chip_row(ui, "Autosave", &["OFF", "1 MIN", "2 MIN", "5 MIN", "10 MIN", "15 MIN"], cur, (s.autosave, s.autosave_min) != (b.autosave, b.autosave_min)) {
                        s.autosave = k > 0;
                        if k > 0 {
                            s.autosave_min = mins[k - 1];
                        }
                    }
                    ui.horizontal(|ui| {
                        hub::caption(ui, "Recent files", s.recent != b.recent);
                        ui.label(RichText::new(format!("{} remembered", s.recent.len())).monospace());
                        if hub::pill_why(ui, "CLEAR", s.recent.is_empty().then_some("The list is already empty")).clicked() {
                            s.recent.clear();
                        }
                    });
                    #[cfg(not(target_arch = "wasm32"))]
                    ui.horizontal(|ui| {
                        hub::caption(ui, "Feedback folder", false);
                        if hub::pill(ui, "OPEN FOLDER", true).clicked()
                            && let Some(d) = crate::settings::app_dir().map(|d| d.join("feedback")) {
                                let _ = std::fs::create_dir_all(&d);
                                crate::platform::get().open_url(&d.to_string_lossy());
                            }
                    });
                    hub::note(ui, if cfg!(target_arch = "wasm32") { "Projects are kept on VoltCAD's server, where the members of your workspace can open them. Settings and library packs stay in this browser." } else { "VoltCAD doesn't check for updates or contact any server on its own." });
                });
            }
            7 => {
                hub::card_with(ui, 7, "Shortcuts", "Click, then press a key", |ui| {
                    let (s, b) = (&mut self.settings, &self.hub.saved);
                    if let Some(i) = self.capture_key
                        && let Some(k) = ui.input(|inp| inp.events.iter().find_map(|e| if let egui::Event::Key { key, pressed: true, repeat: false, .. } = e { Some(*key) } else { None })) {
                            // Esc keeps the old key.
                            let id = crate::settings::ACTIONS[i].0;
                            if k != egui::Key::Escape {
                                match s.keys.iter_mut().find(|x| x.0 == id) {
                                    Some(x) => x.1 = k.name().to_string(),
                                    None => s.keys.push((id.to_string(), k.name().to_string())),
                                }
                            }
                            self.capture_key = None;
                        }
                    for (i, (id, label, _)) in crate::settings::ACTIONS.iter().enumerate() {
                        let of = |x: &crate::settings::Settings| x.keys.iter().find(|k| k.0 == *id).map(|k| k.1.clone()).unwrap_or_default();
                        let cur = of(s);
                        ui.horizontal_wrapped(|ui| {
                            hub::caption(ui, label, cur != of(b));
                            let text = if self.capture_key == Some(i) { "PRESS A KEY… ESC CANCELS" } else { cur.as_str() };
                            if hub::bracket_button(ui, text, &format!("{label}: {cur}. Press to change")).clicked() {
                                self.capture_key = Some(i);
                            }
                        });
                    }
                    hub::note(ui, "Menu shortcuts: ⌘N ⌘O ⌘S, ⌘Z ⌘⇧Z, ⌘C ⌘X ⌘V ⌘D ⌘A, ⌘, settings, ⌘L learning, Esc back.");
                    if hub::pill(ui, "RESTORE SHORTCUTS", true).clicked() {
                        s.keys = crate::settings::Settings::default().keys;
                    }
                });
            }
            _ => {
                hub::card_with(ui, 8, "Workspace & User", "Collaboration, public share & encrypted user profile", |ui| {
                    #[cfg(target_arch = "wasm32")]
                    {
                        use crate::platform::web;
                        let name = web::display_name();
                        let ws = web::workspace_name();
                        let role = web::workspace_role();
                        let vis = web::workspace_visibility();
                        hub::block(ui, "Display Name (public identity)", if name.is_empty() { "VoltCAD User" } else { &name });
                        hub::block(ui, "Active Workspace", &format!("{ws}  ·  ROLE: {}  ·  VISIBILITY: {}", role.to_uppercase(), vis.to_uppercase()));
                        ui.add_space(XS);
                        ui.horizontal_wrapped(|ui| {
                            if hub::pill(ui, "USER PROFILE & ENCRYPTION", true).clicked() {
                                web::open_web_modal("user");
                            }
                            if hub::pill(ui, "WORKSPACE SETTINGS", true).clicked() {
                                web::open_web_modal("workspace");
                            }
                            if hub::pill(ui, "COLLABORATE & SHARE", true).clicked() {
                                web::open_web_modal("collab");
                            }
                        });
                        ui.add_space(XS);
                        hub::note(ui, "User identity fields are stored encrypted with AES-256-GCM. Each user also has their own workspace preferences in Workspace Settings.");
                    }
                    #[cfg(not(target_arch = "wasm32"))]
                    {
                        let (s, b) = (&mut self.settings, &self.hub.saved);
                        hub::text_row(ui, "User / Drawn by", &mut s.drawn_by, &b.drawn_by);
                        hub::block(ui, "Local Workspace", &format!("Grid {} mm · Units: {}", s.grid_mm, if s.units_mm { "Metric (mm)" } else { "Imperial (inch)" }));
                        hub::note(ui, "On desktop, projects live in your local folder. Collaboration workspaces, public share links, and AES-256-GCM cloud profiles are built into VoltCAD Web.");
                    }
                });
            }
        }
    }

    /// Install a `.voltlib` (from the dialog or dropped on the window); a downgrade asks first.
    pub(crate) fn install_pack(&mut self, path: std::path::PathBuf, force: bool) {
        match crate::packs::install(&path, force) {
            Ok(crate::packs::Outcome::Installed { id, version, symbols, live }) => {
                self.hub.pack_report = vec![format!("Installed {id} {version}: {symbols} symbols{}", if live { ", ready to use" } else { "; restart VoltCAD to load this version" })];
                self.hub.pending_pack = None;
                self.status = self.hub.pack_report[0].clone();
            }
            Ok(crate::packs::Outcome::NeedsConfirm { id, installed, offered }) => {
                self.hub.pack_report = vec![format!("{id} {installed} is installed; the file is {offered}. Replace it?")];
                self.hub.pending_pack = Some(path);
            }
            Err(e) => {
                self.hub.pack_report = e.lines().map(str::to_string).collect();
                self.hub.pending_pack = None;
                self.status = format!("Library pack not installed: {}", self.hub.pack_report.first().cloned().unwrap_or_default());
            }
        }
    }

    /// Take over an exported settings profile.
    pub(crate) fn import_profile(&mut self, path: &std::path::Path, now: f64) {
        match crate::settings::read_limited(path).and_then(|t| crate::settings::Settings::from_profile(&t)) {
            Ok(s) => {
                // Someone else's profile never switches the online assistant on.
                self.settings = crate::settings::Settings { recent: self.settings.recent.clone(), ai_enabled: self.settings.ai_enabled, ..s };
                self.apply_and_tell(now);
                self.status = "Settings profile imported".into();
            }
            Err(e) => self.status = format!("Import failed: {e}"),
        }
    }

    pub(crate) fn libraries_card(&mut self, ui: &mut Ui) {
        hub::card_with(ui, 5, "Libraries", &format!("{} loaded", crate::library::packs().len()), |ui| {
            let loaded = crate::library::packs();
            let installed = crate::packs::installed();
            ui.horizontal(|ui| {
                if hub::pill(ui, "INSTALL PACK…", true).on_hover_text("Pick a .voltlib file, or drop one on the window").clicked()
                    && let Some(p) = crate::platform::get().pick_open("VoltCAD library pack", &["voltlib", "json"]) {
                        self.install_pack(p, false);
                    }
                ui.label(RichText::new("or drop a .voltlib file on the window").size(T_BODY).color(dim()));
            });
            ui.add_space(S);
            let mut rows: Vec<(String, String, String, String, String)> = Vec::new();
            for p in &loaded {
                let src = if p.id == crate::library::BUILTIN { "BUILT-IN" } else { "INSTALLED" };
                rows.push((p.name.clone(), p.id.clone(), p.version.clone(), p.symbols.to_string(), src.to_string()));
            }
            for p in &installed {
                if !loaded.iter().any(|l| l.id == p.id && l.version == p.version) {
                    let off = self.settings.disabled_packs.contains(&p.id);
                    if let Some(r) = rows.iter_mut().find(|r| r.1 == p.id) {
                        r.4 = format!("UPDATE {} · RESTART", p.version);
                    } else {
                        rows.push((p.id.clone(), p.id.clone(), p.version.clone(), "–".into(), (if off { "DISABLED" } else { "RESTART TO LOAD" }).into()));
                    }
                }
            }
            let mut action: Option<(&'static str, String)> = None;
            if ui.available_width() < 600.0 {
                for (name, id, version, n, src) in &rows {
                    hub::frame(ui, 10, |ui| {
                        ui.label(RichText::new(format!("{name}  ({id} · v{version})")).monospace().strong());
                        ui.label(RichText::new(format!("{n} symbols · {src}")).monospace().size(T_CAPTION).color(dim()));
                        ui.horizontal_wrapped(|ui| {
                            if id != crate::library::BUILTIN {
                                if hub::pill(ui, "UPDATE", true).clicked() {
                                    action = Some(("update", id.clone()));
                                }
                                let off = self.settings.disabled_packs.contains(id);
                                if hub::pill(ui, if off { "ENABLE" } else { "DISABLE" }, true).clicked() {
                                    action = Some(("toggle", id.clone()));
                                }
                                if hub::pill(ui, "REMOVE", true).clicked() {
                                    action = Some(("drop", id.clone()));
                                }
                            }
                            if hub::pill(ui, "EXPORT", true).clicked() {
                                action = Some(("export", id.clone()));
                            }
                        });
                    });
                    ui.add_space(XS);
                }
            } else {
                egui::Grid::new("packs").num_columns(6).spacing(vec2(16.0, 8.0)).striped(true).show(ui, |ui| {
                    for h in ["PACK", "ID", "VERSION", "SYMBOLS", "SOURCE", ""] {
                        ui.label(RichText::new(h).monospace().strong());
                    }
                    ui.end_row();
                    for (name, id, version, n, src) in &rows {
                        ui.label(RichText::new(name).monospace());
                        ui.label(RichText::new(id).monospace().color(dim()));
                        ui.label(RichText::new(version).monospace());
                        ui.label(RichText::new(n).monospace());
                        ui.label(RichText::new(src).monospace().size(T_BODY));
                        ui.horizontal(|ui| {
                            if id != crate::library::BUILTIN {
                                if hub::pill(ui, "UPDATE", true).on_hover_text("Install a newer version of this pack").clicked() {
                                    action = Some(("update", id.clone()));
                                }
                                let off = self.settings.disabled_packs.contains(id);
                                if hub::pill(ui, if off { "ENABLE" } else { "DISABLE" }, true).clicked() {
                                    action = Some(("toggle", id.clone()));
                                }
                                if hub::pill(ui, "REMOVE", true).clicked() {
                                    action = Some(("drop", id.clone()));
                                }
                            }
                            if hub::pill(ui, "EXPORT", true).clicked() {
                                action = Some(("export", id.clone()));
                            }
                        });
                        ui.end_row();
                    }
                });
            }
            match action {
                Some(("update", _)) => {
                    if let Some(p) = crate::platform::get().pick_open("VoltCAD library pack", &["voltlib", "json"]) {
                        self.install_pack(p, false);
                    }
                }
                Some(("toggle", id)) => {
                    let off = self.settings.disabled_packs.contains(&id);
                    self.settings.disabled_packs.retain(|x| *x != id);
                    if !off {
                        self.settings.disabled_packs.push(id.clone());
                    }
                    self.save_settings();
                    self.hub.pack_report = vec![format!("{id} {}: takes effect at the next start", if off { "enabled" } else { "disabled" })];
                }
                Some(("drop", id)) => {
                    self.hub.pack_report = vec![match crate::packs::remove(&id) {
                        Ok(()) => format!("{id} removed; its symbols stay until VoltCAD restarts, then drawings using them show placeholders"),
                        Err(e) => format!("Couldn't remove {id}: {e}"),
                    }];
                }
                Some(("export", id)) => {
                    if let (Some(text), Some(p)) = (crate::packs::text_of(&id), crate::platform::get().pick_save("VoltCAD library pack", &["voltlib"], &format!("{id}.voltlib"))) {
                        self.hub.pack_report = vec![match crate::settings::write_atomic(&p, text.as_bytes()) {
                            Ok(()) => format!("Exported {id} to {}", p.display()),
                            Err(e) => format!("Export failed: {e}"),
                        }];
                    }
                }
                _ => {}
            }
            if let Some(p) = self.hub.pending_pack.clone() {
                ui.horizontal(|ui| {
                    if hub::pill(ui, "YES, REPLACE", true).clicked() {
                        self.install_pack(p, true);
                    }
                    if hub::pill(ui, "CANCEL", true).clicked() {
                        self.hub.pending_pack = None;
                        self.hub.pack_report.clear();
                    }
                });
            }
            if !self.hub.pack_report.is_empty() {
                ui.add_space(S);
                egui::ScrollArea::vertical().id_salt("pack_report").max_height(160.0).show(ui, |ui| {
                    for line in &self.hub.pack_report {
                        ui.label(RichText::new(line).monospace().size(T_BODY));
                    }
                });
            }
            ui.add_space(XS);
            ui.label(RichText::new("Every entry is checked before a pack is installed (fields, unique ids, pins on the drawing, known primitives and models, at most 5 000 symbols, 20 MB); a pack with any refused entry is not installed. Symbols from a missing pack open as dashed placeholders.").size(T_BODY).color(dim()));
        });
    }

    // ---------------------------------------------------------------- Feedback

    fn feedback_cards(&mut self, ui: &mut Ui) {
        use crate::feedback::{CATEGORIES, MAX_TEXT};
        let now = ui.input(|i| i.time);
        hub::card(ui, 1, "Rate VoltCAD", |ui| {
            ui.horizontal(|ui| {
                for k in 1..=5u8 {
                    if hub::dot_star(ui, k <= self.feedback.stars, &format!("{k} star{}", if k > 1 { "s" } else { "" })).clicked() {
                        self.feedback.stars = k;
                        self.react(Mood::Happy, "BZZZ! THANKS", now);
                    }
                }
            });
            ui.label(RichText::new(if self.feedback.stars == 0 { "Choose 1 to 5 stars.".to_string() } else { format!("{} of 5", self.feedback.stars) }).monospace().color(dim()));
        });
        ui.add_space(L);
        hub::card(ui, 2, "Tell us more", |ui| {
            if let Some(k) = hub::chip_row(ui, "Category", &CATEGORIES, self.feedback.category, false) {
                self.feedback.category = k;
            }
            ui.add(egui::TextEdit::multiline(&mut self.feedback.text).desired_rows(7).desired_width(f32::INFINITY).char_limit(MAX_TEXT).hint_text("What happened, what you expected, or your idea").font(FontId::monospace(T_BODY)));
            ui.label(RichText::new(format!("{} / {MAX_TEXT}", self.feedback.text.chars().count())).monospace().size(T_CAPTION).color(dim()));
            ui.add_space(XS);
            hub::check_row(ui, &mut self.feedback.drawing, "Keep a copy of the current drawing with it", None);
            if self.feedback.drawing {
                let (rect, _) = ui.allocate_exact_size(vec2(360.0, 200.0), Sense::hover());
                ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, dim()), egui::StrokeKind::Inside);
                draw_project(&ui.painter_at(rect.shrink(6.0)), rect.shrink(6.0), &self.project, None);
            }
            ui.horizontal(|ui| {
                hub::caption(ui, "Email (optional)", false);
                ui.add(egui::TextEdit::singleline(&mut self.feedback.email).char_limit(254).hint_text("only if you'd like a reply").desired_width(280.0));
            });
            if let Err(e) = self.feedback.valid() {
                ui.label(RichText::new(e).size(T_BODY).color(dim()));
            }
        });
        ui.add_space(L);
        hub::card(ui, 3, "Your previous feedback", |ui| {
            if !self.hub.previous_loaded {
                self.hub.previous = crate::feedback::Feedback::previous();
                self.hub.previous_loaded = true;
            }
            if self.hub.previous.is_empty() {
                ui.label(RichText::new("Nothing saved yet.").monospace().color(dim()));
            }
            for (when, line) in &self.hub.previous {
                ui.horizontal(|ui| {
                    ui.label(RichText::new(when).monospace().size(T_BODY).color(dim()));
                    ui.add(egui::Label::new(RichText::new(line).monospace().size(T_BODY)).truncate());
                });
            }
        });
    }

    fn feedback_side(&mut self, ui: &mut Ui, now: f64) {
        ui.label(RichText::new(format!("Feedback is saved only {}. Nothing is sent unless you tick the box and press SEND BY EMAIL, which opens a draft in your own mail app. No tracking.", crate::platform::HERE)).size(T_BODY).color(dim()));
        ui.add_space(S);
        hub::check_row(ui, &mut self.feedback.consent, "I agree to share this feedback", None);
        ui.add_space(M);
        let ok = self.feedback.valid().is_ok();
        let mut save = false;
        let mut send = false;
        ui.horizontal_wrapped(|ui| {
            save |= hub::pill(ui, "SAVE", ok).clicked();
            send |= hub::pill_why(ui, "SEND BY EMAIL", (!(ok && self.feedback.consent)).then_some("Rate, write something and tick the consent box first")).clicked();
            #[cfg(not(target_arch = "wasm32"))]
            if hub::pill(ui, "OPEN FOLDER", true).clicked()
                && let Some(d) = crate::settings::app_dir().map(|d| d.join("feedback")) {
                    let _ = std::fs::create_dir_all(&d);
                    crate::platform::get().open_url(&d.to_string_lossy());
                }
        });
        if save || send {
            match crate::feedback::Feedback::new_dir().ok_or_else(|| "no home folder".to_string()).and_then(|d| self.feedback.save(&d).map(|_| d).map_err(|e| e.to_string())) {
                Ok(dir) => {
                    self.feedback.status = format!("Saved in {}", dir.display());
                    if self.feedback.drawing {
                        // The drawing itself, without the title block's name: a picture of the window would
                        // show this form with the email address in it.
                        let opts = voltcad_core::export::ExportOpts { sheet: self.canvas.sheet, ..Default::default() };
                        let svg = voltcad_core::export::svg_with(&self.project, &voltcad_core::netlist::build(&self.project), &opts);
                        if let Err(e) = crate::settings::write_atomic(&dir.join("drawing.svg"), svg.as_bytes()) {
                            self.feedback.status = format!("Saved, but the drawing couldn't be written: {e}");
                        }
                    }
                    if send {
                        crate::platform::get().open_url(&self.feedback.mailto());
                        self.feedback.status += " — mail draft opened";
                        if self.feedback.drawing {
                            self.feedback.status += "; drag drawing.svg into it if you want to share the drawing";
                        }
                    }
                    self.hub.previous_loaded = false;
                    self.react(Mood::Celebrate, "ZUSSSHH! FEEDBACK SAVED", now);
                }
                Err(e) => self.feedback.status = format!("Couldn't save feedback: {e}"),
            }
        }
        if !self.feedback.status.is_empty() {
            ui.add(egui::Label::new(RichText::new(&self.feedback.status).size(T_BODY)).wrap());
        }
    }

    // ---------------------------------------------------------------- Donate

    fn donate_cards(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        let li = usize::from(self.hub.indonesian);
        hub::card(ui, 1, "Support VoltCAD", |ui| {
            if let Some(k) = hub::chip_row(ui, "Language", &["ENGLISH", "BAHASA INDONESIA"], li, false) {
                self.hub.indonesian = k == 1;
            }
            ui.add(egui::Label::new(RichText::new(DONATE_TEXT[0][li]).monospace().size(T_HEAD)).wrap());
            ui.add_space(XS);
            ui.add(egui::Label::new(RichText::new(DONATE_TEXT[1][li]).monospace().size(T_BODY).color(dim())).wrap());
        });
        ui.add_space(L);
        hub::card(ui, 2, "Ways to support", |ui| {
            for (name, line, url) in DONATE_LINKS {
                let ready = link_ready(url);
                egui::Frame::NONE.stroke(Stroke::new(1.0, sep())).corner_radius(10).inner_margin(14).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                        hub::rail_icon(ui.painter(), RailIcon::Heart, r.center(), ink());
                        ui.vertical(|ui| {
                            ui.label(RichText::new(name.to_uppercase()).monospace().size(T_HEAD).strong());
                            ui.label(RichText::new(if ready { line.to_string() } else { format!("{line} (coming soon)") }).monospace().size(T_BODY).color(dim()));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if hub::pill(ui, if ready { "OPEN" } else { "COMING SOON" }, ready).on_hover_text(url).clicked() && crate::platform::get().open_url(url) {
                                self.react(Mood::Celebrate, "TINGTING! THANK YOU", now);
                                self.status = DONATE_TEXT[2][li].into();
                            }
                        });
                    });
                });
                ui.add_space(S);
            }
        });
        ui.add_space(L);
        hub::card(ui, 3, "Other ways to help", |ui| {
            ui.horizontal_wrapped(|ui| {
                if hub::pill(ui, "STAR THE GITHUB REPO", link_ready(GITHUB_REPO)).clicked() {
                    crate::platform::get().open_url(GITHUB_REPO);
                }
                if hub::pill(ui, "SHARE VOLTCAD", true).clicked() {
                    ui.ctx().copy_text("VoltCAD: free electrical CAD, wiring and simulation".into());
                    self.status = "Copied a short description to the clipboard".into();
                }
                if hub::pill(ui, "REPORT A BUG", true).clicked() {
                    self.feedback.category = 0;
                    self.open_hub(HubKind::Feedback);
                }
                if hub::pill(ui, "CONTRIBUTE SYMBOLS", true).clicked() {
                    self.open_hub(HubKind::Settings);
                    self.hub.tabs[1] = 3;
                }
            });
        });
    }

    fn donate_side(&mut self, ui: &mut Ui) {
        ui.label(RichText::new("SUPPORT VOLTCAD").monospace().size(T_HEAD));
        ui.add_space(S);
        for (name, _, url) in DONATE_LINKS {
            let mut ready = link_ready(url);
            ui.add_enabled_ui(false, |ui| hub::check_row(ui, &mut ready, &format!("{name}{}", if link_ready(url) { "" } else { " · soon" }), None));
        }
        ui.add_space(S);
        ui.label(RichText::new("Payments happen on each platform's own site. VoltCAD never sees card data or accounts.").size(T_BODY).color(dim()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn donate_links_are_live_and_https_only() {
        assert!(DONATE_LINKS.iter().all(|(_, _, u)| link_ready(u)), "all configured donate links must be live https URLs");
        assert!(link_ready(GITHUB_REPO));
        assert!(link_ready("https://ko-fi.com/voltcad"));
        assert!(!link_ready("http://ko-fi.com/voltcad"), "https only");
        assert!(!link_ready("https://saweria.co/PLACEHOLDER"), "placeholders stay disabled");
    }

    #[test]
    fn fault_callouts_frame_one_part_and_cover_nothing() {
        for c in cases() {
            let p = voltcad_core::examples::by_id(&c.example).unwrap();
            for size in [vec2(480.0, 330.0), vec2(330.0, 330.0), vec2(800.0, 330.0)] {
                let rect = Rect::from_min_size(pos2(100.0, 50.0), size);
                let k = Sketch::new(rect, &p, Some((&c.fault, &c.callout))).unwrap();
                let (frame, call) = k.mark.unwrap_or_else(|| panic!("{} at {size:?}: no callout", c.id));
                assert!(rect.expand(0.1).contains_rect(call) && !frame.intersects(call), "{} at {size:?}: {call:?}", c.id);
                assert!(frame.width() / k.scale < 190.0, "{}: frames one part, not every {}", c.id, c.fault.target);
                let r = voltcad_core::geom::Rect::from_two_pos(call.min.c(), call.max.c());
                for part in &p.components {
                    let (segs, _) = layout::geometry(part);
                    assert!(!segs.iter().any(|(a, b)| layout::seg_hits(k.at(a.e()).c(), k.at(b.e()).c(), r)), "{} at {size:?} covers {}", c.id, part.designator);
                }
            }
        }
    }

    #[test]
    fn settings_search_index_points_at_real_cards() {
        for (_, _, card) in SETTING_INDEX {
            assert!((0..SETTINGS_TABS.len()).any(|t| settings_cards(t).contains(&card)), "card {card} reachable from a tab");
        }
    }

    /// A hub on an imaginary screen.
    struct Screen {
        ctx: egui::Context,
        time: f64,
        size: egui::Vec2,
        app: VoltApp,
        shapes: Vec<egui::epaint::ClippedShape>,
    }

    impl Screen {
        fn new(kind: HubKind, size: egui::Vec2) -> Self {
            let mut app = VoltApp::new(None);
            app.settings = Default::default();
            app.open_hub(kind);
            let mut s = Self { ctx: egui::Context::default(), time: 0.0, size, app, shapes: Vec::new() };
            (0..3).for_each(|_| s.frame(Vec::new()));
            s
        }

        fn settings() -> Self {
            Self::new(HubKind::Settings, vec2(1470.0, 840.0))
        }

        /// The Learning hub in the Book view on lesson `i`, a window `w` wide and tall enough to show it all.
        fn lesson(w: f32, i: usize) -> Self {
            let mut s = Self::new(HubKind::Learning, vec2(w, 5000.0));
            s.app.settings.difficulty = 3;
            s.app.hub.view = LearnView::Book;
            s.app.hub.lesson = i;
            s.wait(0.2);
            s
        }

        fn frame(&mut self, events: Vec<egui::Event>) {
            self.time += 1.0 / 60.0;
            let input = egui::RawInput { screen_rect: Some(Rect::from_min_size(Pos2::ZERO, self.size)), time: Some(self.time), events, ..Default::default() };
            let app = &mut self.app;
            let mut out = self.ctx.run_ui(input, |ui| {
                app.shortcuts(&ui.ctx().clone());
                if let Some(k) = app.hub.open {
                    app.hub_screen(ui, k);
                }
            });
            out.textures_delta.clear();
            self.shapes = out.shapes;
        }

        fn wait(&mut self, seconds: f64) {
            (0..(seconds * 60.0) as usize).for_each(|_| self.frame(Vec::new()));
        }

        /// Where a text is drawn (the last one with it, so the bar wins over the panel's own button).
        fn find(&self, text: &str) -> Option<Rect> {
            self.shapes.iter().rev().find_map(|c| if let egui::Shape::Text(t) = &c.shape && t.galley.text() == text { Some(t.visual_bounding_rect()) } else { None })
        }

        fn click(&mut self, text: &str) {
            let at = self.find(text).unwrap_or_else(|| panic!("no \"{text}\" on screen")).center();
            self.frame(vec![egui::Event::PointerMoved(at)]);
            for pressed in [true, false] {
                self.frame(vec![egui::Event::PointerButton { pos: at, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
            }
            self.frame(Vec::new());
        }

        fn key(&mut self, key: egui::Key) {
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: true, repeat: false, modifiers: Default::default() }]);
            self.frame(vec![egui::Event::Key { key, physical_key: None, pressed: false, repeat: false, modifiers: Default::default() }]);
        }

        /// Every text drawn, with its galley and where it ends up.
        fn texts(&self) -> Vec<(std::sync::Arc<egui::Galley>, Rect)> {
            self.shapes.iter().filter_map(|c| if let egui::Shape::Text(t) = &c.shape { Some((t.galley.clone(), t.visual_bounding_rect())) } else { None }).collect()
        }

        fn marks(&self) -> usize {
            self.shapes.iter().filter(|c| matches!(&c.shape, egui::Shape::LineSegment { stroke, .. } if stroke.color == ACCENT)).count()
        }
    }

    #[test]
    fn arrow_keys_move_the_choice_in_a_chip_row() {
        let mut s = Screen::settings();
        s.app.hub.tabs[1] = 1;
        s.frame(Vec::new());
        s.click("[ 2.50 mm ]");
        assert_eq!(s.app.settings.grid_mm, 2.5);
        s.key(egui::Key::ArrowRight);
        assert_eq!(s.app.settings.grid_mm, 5.0);
        (0..3).for_each(|_| s.key(egui::Key::ArrowRight));
        assert_eq!(s.app.settings.grid_mm, 10.0, "stops at the last one");
        s.key(egui::Key::ArrowLeft);
        assert_eq!(s.app.settings.grid_mm, 5.0);
        assert!(s.app.settings.snap, "the other rows are untouched");
        s.key(egui::Key::Tab);
        s.key(egui::Key::ArrowRight);
        assert!(!s.app.settings.snap, "Tab goes to the next row, not the next chip");
    }

    #[test]
    fn unsaved_changes_can_be_discarded_or_applied() {
        let mut s = Screen::settings();
        assert!(!s.app.settings_dirty() && s.find("UNSAVED CHANGES").is_none());
        s.click("[ LIGHT ]");
        s.wait(0.3);
        assert!(s.app.settings_dirty() && s.find("UNSAVED CHANGES").is_some());
        // Opening a file saves the recent list, not the pending change.
        s.app.settings.add_recent("/tmp/a.voltcad");
        s.app.save_settings();
        let disk = crate::settings::Settings::load();
        assert_eq!((disk.theme, disk.recent.len()), (0, 1));
        s.click("[ DISCARD ]");
        assert_eq!(s.app.settings.theme, 0);
        assert!(!s.app.settings_dirty() && s.app.settings.recent.len() == 1);
        s.wait(2.0);
        s.click("[ LIGHT ]");
        s.wait(0.3);
        s.click("[ APPLY ]");
        assert!(!s.app.settings_dirty() && s.find("SAVED").is_some());
        assert_eq!(crate::settings::Settings::load().theme, 1);
        s.wait(2.0);
        assert!(s.find("SAVED").is_none(), "the message leaves by itself");
        set_light(false);
        // Going to another hub applies too.
        s.app.settings.snap = false;
        s.app.open_hub(HubKind::Learning);
        assert!(!crate::settings::Settings::load().snap);
    }

    #[test]
    fn settings_search_marks_jumps_and_clears() {
        assert_eq!(find_setting("gauge", 0), Some(("Default wire gauge", 1, 1)));
        assert_eq!(find_setting("mascot", 3).map(|h| h.2), Some(4), "by another word");
        assert_eq!(find_setting("autosave", 4).map(|h| h.1), Some(4), "the open tab wins");
        assert_eq!(find_setting("no such thing", 0), None);
        // Every indexed row is really on its card, under that name.
        for (name, _, card) in SETTING_INDEX.iter().filter(|x| ![5, 7, 8].contains(&x.2)) {
            let mut s = Screen::settings();
            s.app.hub.tabs[1] = (0..SETTINGS_TABS.len()).find(|t| settings_cards(*t).contains(card)).unwrap();
            s.frame(Vec::new());
            assert!(s.find(&format!("{}:", name.to_uppercase())).is_some(), "{name}");
        }
        let mut s = Screen::settings();
        let field = s.find("SEARCH SETTINGS...").unwrap().center();
        for pressed in [true, false] {
            s.frame(vec![egui::Event::PointerMoved(field), egui::Event::PointerButton { pos: field, button: egui::PointerButton::Primary, pressed, modifiers: Default::default() }]);
        }
        s.frame(vec![egui::Event::Text("revision".into())]);
        s.frame(Vec::new());
        assert_eq!((s.app.hub.search.as_str(), s.marks()), ("revision", 0));
        s.key(egui::Key::Enter);
        s.frame(Vec::new());
        assert_eq!(s.app.hub.tabs[1], 1, "opens DRAFTING");
        assert_eq!(s.marks(), "revision".len(), "one underline per letter");
        assert!(s.app.hub.scroll_to.is_none() && !hub::jumping(&s.ctx));
        s.key(egui::Key::Escape);
        assert!(s.app.hub.search.is_empty() && s.app.hub.open.is_some(), "Esc clears the search first");
        s.key(egui::Key::Escape);
        assert!(s.app.hub.open.is_none());
    }

    #[test]
    fn time_step_slider_rounds_and_comes_back() {
        assert_eq!(step_text(1e-4), "0.10 ms");
        assert_eq!(step_text(step_at(0.0)), "0.0010 ms");
        assert_eq!(step_text(step_at(1.0)), "1.0 ms");
        for dt in [1e-6, 2e-5, 1e-4, 2e-4, 1e-3] {
            assert!((step_at(step_pos(dt)) - dt).abs() < dt * 1e-6, "{dt}");
        }
    }

    #[test]
    fn lesson_text_never_breaks_a_word_or_leaves_the_page() {
        for w in [1470.0, 960.0] {
            // Right of the page: its margin, and in a wide window the rail and the side panel.
            let edge = w - L - if w < NARROW { 0.0 } else { side_panel(w) + RAIL_W };
            for (i, l) in lessons().iter().enumerate() {
                let s = Screen::lesson(w, i);
                let texts = s.texts();
                let last = &l.trouble.last().expect("every lesson has a fault table").check;
                assert!(texts.iter().any(|(g, _)| g.text() == last), "{} at {w}: the page is drawn", l.id);
                for (g, r) in &texts {
                    for pair in g.rows.windows(2) {
                        let (a, b) = (pair[0].text(), pair[1].text());
                        let split = !pair[0].ends_with_newline && a.ends_with(char::is_alphanumeric) && b.starts_with(char::is_alphanumeric);
                        assert!(!split, "{} at {w}: \"{a}\" | \"{b}\" splits a word", l.id);
                    }
                    assert!(!r.is_finite() || r.left() >= edge || r.right() <= edge + 0.5, "{} at {w}: \"{}\" ends at {} past {edge}", l.id, g.text(), r.right());
                }
            }
        }
    }

    /// The shipped learning data, as if it had been downloaded.
    fn learning_data(s: &mut Screen) {
        voltcad_core::content::install(include_str!("../../../content/learning.json")).unwrap();
        s.app.hub.fetch = crate::learning::online::Fetch::Ready;
    }

    #[test]
    fn loading_card_shows_while_the_download_runs() {
        use crate::learning::online::Fetch;
        let mut s = Screen::new(HubKind::Learning, vec2(1470.0, 1200.0));
        let (_tx, rx) = std::sync::mpsc::channel();
        s.app.hub.fetch = Fetch::Busy(rx);
        s.app.hub.view = LearnView::Glossary;
        s.wait(0.2);
        assert!(s.texts().iter().any(|(g, _)| g.text().starts_with("LOADING")));
        assert!(s.texts().iter().all(|(g, _)| g.text() != "TRY AGAIN"));
    }

    #[test]
    fn offline_glossary_ends_on_try_again_and_retries() {
        use crate::learning::online::Fetch;
        let mut s = Screen::new(HubKind::Learning, vec2(1470.0, 1200.0));
        s.app.hub.view = LearnView::Glossary;
        for _ in 0..300 {
            s.frame(Vec::new());
            if s.find("TRY AGAIN").is_some() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        assert!(matches!(&s.app.hub.fetch, Fetch::Failed(e) if e == "offline"));
        s.click("TRY AGAIN");
        assert!(matches!(s.app.hub.fetch, Fetch::Busy(_) | Fetch::Failed(_)), "started again");
    }

    #[test]
    fn glossary_chips_switch_category_and_language() {
        let mut s = Screen::new(HubKind::Learning, vec2(1470.0, 1200.0));
        learning_data(&mut s);
        s.app.hub.view = LearnView::Glossary;
        s.wait(0.2);
        s.click("[ ANSI ]");
        s.click("[ ID ]");
        assert_eq!((s.app.hub.glossary_cat, s.app.hub.indonesian), (1, true));
    }

    #[test]
    fn quiz_deals_ten_questions_and_ends_with_a_new_round() {
        let mut s = Screen::lesson(1470.0, 3);
        learning_data(&mut s);
        s.click("START QUIZ");
        s.wait(0.2);
        assert_eq!(s.app.hub.quiz_round.len(), 10);
        let first: Vec<_> = s.app.hub.quiz_round.iter().map(|a| a.q.q.clone()).collect();
        s.app.hub.quiz_q = 10;
        s.wait(0.2);
        s.click("NEW QUESTIONS");
        s.wait(0.2);
        let second: Vec<_> = s.app.hub.quiz_round.iter().map(|a| a.q.q.clone()).collect();
        assert!(second.len() == 10 && first.iter().all(|q| !second.contains(q)), "no repeat before the bank is used up");
    }

    #[test]
    fn lesson_page_starts_the_quiz_and_pages_through_the_book() {
        let mut s = Screen::lesson(1470.0, 3);
        s.app.hub.quiz_q = 1;
        s.app.hub.quiz_pick = Some(0);
        s.app.hub.quiz_right = 1;
        s.click("START QUIZ");
        let h = &s.app.hub;
        assert_eq!((h.view, h.lesson, h.quiz_q, h.quiz_pick, h.quiz_right), (LearnView::Quiz, 3, 0, None, 0));
        let mut s = Screen::lesson(1470.0, 3);
        s.click("NEXT →");
        assert_eq!((s.app.hub.view, s.app.hub.lesson), (LearnView::Book, 4));
        s.click("← PREV");
        s.click("← PREV");
        assert_eq!((s.app.hub.view, s.app.hub.lesson), (LearnView::Book, 2), "stays in the Book, whatever the lesson's group");
    }

    #[test]
    fn home_starts_reopens_and_lists_libraries() {
        let home = || Screen::new(HubKind::Home, vec2(1470.0, 2000.0));
        let mut s = home();
        assert!(s.find("SCHNEIDER ELECTRIC").is_some(), "the maker is listed by name");
        s.click("NEW PROJECT");
        assert_eq!((s.app.hub.open, s.app.project.name.as_str()), (None, "Untitled"));

        let mut s = home();
        s.click("ON-DELAY TIMER");
        assert_eq!((s.app.hub.open, s.app.project.name.clone()), (None, voltcad_core::examples::timer_delay().name));

        let dir = std::env::temp_dir().join(format!("voltcad_test_home_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("panel one.voltcad");
        std::fs::write(&file, voltcad_core::examples::rc_filter().to_json()).unwrap();
        let mut s = home();
        s.app.settings.recent = vec![file.to_string_lossy().into()];
        s.frame(Vec::new());
        s.click("PANEL ONE");
        assert_eq!((s.app.hub.open, s.app.path.clone()), (None, Some(file)));
        let _ = std::fs::remove_dir_all(&dir);

        let mut s = home();
        s.click("CONTINUE DRAWING");
        assert_eq!(s.app.hub.open, None);
    }
}
