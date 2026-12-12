//! The four hub screens (Learning, Settings, Feedback, Donate). Each replaces the canvas area inside the
//! main window and is built from the shared pieces in `hub.rs`: title, numbered cards on the left, the
//! vertical rail, and the right panel (tabs, search, checkbox list, sliders, pill buttons, footer).
//! The drawing and the simulation keep running underneath; Esc or the back arrow returns to them.

use crate::app::VoltApp;
use crate::canvas::{paint_prims, ToCore, ToEgui};
use crate::components::{symbol, Component, Kind};
use crate::hub::{self, RailIcon};
use crate::mascot::Mood;
use crate::project::{Note, Project};
use crate::theme::*;
use egui::{pos2, vec2, Align2, Color32, FontId, Pos2, Rect, RichText, Sense, Stroke, Ui};
use voltcad_core::lessons::{self, cases, lessons, Case, Lesson};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HubKind {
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
pub const DONATE_LINKS: [(&str, &str, &str); 4] = [
    ("GitHub Sponsors", "Monthly or one-time support through GitHub.", "https://github.com/sponsors/PLACEHOLDER"),
    ("Ko-fi", "Buy the developer a coffee.", "https://ko-fi.com/PLACEHOLDER"),
    ("Saweria", "Dukungan dari Indonesia (QRIS, e-wallet).", "https://saweria.co/PLACEHOLDER"),
    ("Trakteer", "Traktir kopi lewat Trakteer.", "https://trakteer.id/PLACEHOLDER"),
];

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
    pub tabs: [usize; 4],
    pub search: String,
    pub view: LearnView,
    pub lesson: usize,
    pub case: usize,
    pub quiz_q: usize,
    pub quiz_pick: Option<usize>,
    pub quiz_right: usize,
    pub try_on: bool,
    pub hover_pin: Option<(usize, usize)>,
    /// Voltå's mood and speech until a time.
    pub react: Option<(Mood, String, f64)>,
    pub tip: usize,
    pub confirm: Option<&'static str>,
    pub settings_dirty: bool,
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
}

/// Narrower hubs move the rail into a row on top and turn the right panel into a drawer.
pub const NARROW: f32 = 1100.0;

fn kind_index(k: HubKind) -> usize {
    match k {
        HubKind::Learning => 0,
        HubKind::Settings => 1,
        HubKind::Feedback => 2,
        HubKind::Donate => 3,
    }
}

const SETTINGS_TABS: [&str; 6] = ["GENERAL", "DRAFTING", "SIMULATION", "LIBRARIES", "PRIVACY", "SHORTCUTS"];
const LEARN_TABS: [&str; 3] = ["COMPONENTS", "CASES", "BOOKMARKS"];

/// Settings by name → the card holding them (for search).
const SETTING_INDEX: [(&str, usize); 24] = [
    ("snap grid", 1),
    ("ortho", 1),
    ("junction", 1),
    ("units", 1),
    ("wire gauge", 1),
    ("phase colour", 1),
    ("page", 1),
    ("title block", 1),
    ("time step", 2),
    ("speed", 2),
    ("integration", 2),
    ("rules check", 2),
    ("scope", 2),
    ("difficulty", 3),
    ("fault", 3),
    ("progress", 3),
    ("theme", 4),
    ("scale", 4),
    ("mascot", 4),
    ("motion", 4),
    ("library", 5),
    ("ask ai", 6),
    ("autosave", 6),
    ("shortcut", 7),
];

/// Which settings cards each tab shows.
fn settings_cards(tab: usize) -> &'static [usize] {
    match tab {
        0 => &[3, 4, 6],
        1 => &[1],
        2 => &[2],
        3 => &[5],
        4 => &[6],
        _ => &[7],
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

/// Draw a project's sheet 1 scaled into `rect`, optionally marking one part with a dashed callout.
pub fn draw_project(p: &egui::Painter, rect: Rect, proj: &Project, mark: Option<(&str, &str)>) {
    let mut b = Rect::NOTHING;
    for c in proj.components.iter().filter(|c| c.sheet == 0) {
        b = b.union(c.bbox().e());
    }
    for w in proj.wires.iter().filter(|w| w.sheet == 0) {
        w.pts().e().into_iter().for_each(|q| b.extend_with(q));
    }
    if !b.is_positive() {
        return;
    }
    let b = b.expand(30.0);
    let s = (rect.width() / b.width()).min(rect.height() / b.height());
    let off = rect.center() - b.center().to_vec2() * s;
    let sc = |q: Pos2| off + q.to_vec2() * s;
    let stroke = Stroke::new(1.2, ink());
    for w in proj.wires.iter().filter(|w| w.sheet == 0) {
        let pts: Vec<Pos2> = w.pts().e().into_iter().map(sc).collect();
        p.add(egui::Shape::line(pts, stroke));
    }
    for c in proj.components.iter().filter(|c| c.sheet == 0) {
        let prims = symbol(c, crate::components::normal_closed(c), 0.0);
        paint_prims(p, &prims, &|q| sc(c.xf(q.c()).e()), stroke, s);
        if s > 0.35 && c.kind != Kind::Ground && c.kind != Kind::Terminal {
            let (at, _) = crate::components::label_anchor(c);
            p.text(sc(at.e()), Align2::LEFT_CENTER, &c.designator, FontId::monospace((11.0 * s).clamp(8.0, 13.0)), ink());
        }
    }
    if let Some((des, text)) = mark {
        let mut m = Rect::NOTHING;
        for c in proj.components.iter().filter(|c| c.designator == des && c.sheet == 0) {
            m = m.union(Rect::from_two_pos(sc(c.bbox().e().min), sc(c.bbox().e().max)));
        }
        if m.is_positive() {
            let r = m.expand(6.0);
            let pts = [r.left_top(), r.right_top(), r.right_bottom(), r.left_bottom(), r.left_top()];
            p.extend(egui::Shape::dashed_line(&pts, Stroke::new(1.4, ink()), 5.0, 4.0));
            let at = pos2((r.right() + 30.0).min(rect.right() - 160.0), (r.top() - 24.0).max(rect.top() + 8.0));
            p.extend(egui::Shape::dashed_line(&[r.right_top(), at + vec2(-4.0, 10.0)], Stroke::new(1.2, ink()), 4.0, 3.0));
            p.text(at, Align2::LEFT_TOP, format!("[FAULT:\n{text}]"), FontId::monospace(11.5), ink());
        }
    }
}

impl VoltApp {
    /// Show a theme for this run without saving it (the `--light` / `--dark` preview flags).
    pub fn preview_theme(&mut self, light: bool) {
        self.settings.theme = u8::from(light);
        crate::theme::set_light(light);
    }

    pub fn open_hub(&mut self, k: HubKind) {
        self.hub.open = Some(k);
        self.hub.search.clear();
        self.hub.react = None;
        self.hub.drawer = false;
        if k == HubKind::Settings {
            self.hub.settings_dirty = false;
        }
    }

    pub(crate) fn close_hub(&mut self) {
        if self.hub.open == Some(HubKind::Settings) && self.hub.settings_dirty {
            // Leaving Settings applies what was changed, so nothing is lost.
            self.apply_hub_settings();
        }
        self.hub.open = None;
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
                    LearnView::Bookmarks => "BOOKMARKS",
                };
                format!("VOLTCAD // LEARNING_HUB // {sec} // v{v}")
            }
            HubKind::Settings => format!("VOLTCAD // SETTINGS // {} // v{v}", SETTINGS_TABS[t.min(5)]),
            HubKind::Feedback => format!("VOLTCAD // FEEDBACK // v{v}"),
            HubKind::Donate => format!("VOLTCAD // SUPPORT_VOLTCAD // v{v}"),
        })
    }

    /// Voltå reacts for a few seconds with a mood and an electric-sound bubble.
    pub(crate) fn react(&mut self, mood: Mood, line: &str, now: f64) {
        self.hub.react = Some((mood, line.to_string(), now + 3.5));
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
            Some(HubKind::Learning) if self.hub.view == LearnView::Quiz && self.hub.quiz_pick.is_none() => (Mood::Thinking, "HMMM... PICK AN ANSWER".into()),
            Some(HubKind::Learning) if self.fault_run.is_some() => (Mood::Thinking, "A FAULT IS HIDING IN THE CIRCUIT".into()),
            Some(HubKind::Settings) => (if blink { Mood::Blink } else { Mood::Idle }, if self.hub.settings_dirty { "PRESS APPLY TO KEEP CHANGES".into() } else { "TUNE ME UP".into() }),
            Some(HubKind::Feedback) if !self.feedback.text.trim().is_empty() => (Mood::Happy, "BZZZ! I'M LISTENING".into()),
            Some(HubKind::Donate) => (Mood::Happy, "EVERY SPARK HELPS".into()),
            _ => (if blink { Mood::Blink } else { Mood::Idle }, TIPS[self.hub.tip % TIPS.len()].into()),
        }
    }

    /// The whole hub screen inside the main window (below the title row).
    pub(crate) fn hub_screen(&mut self, ui: &mut Ui, kind: HubKind) {
        self.hub.study.next_frame(ui, self.settings.reduce_motion);
        let narrow = ui.available_width() < NARROW;
        if narrow {
            egui::Panel::top("hub_rail_row").frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin::symmetric(16, 0))).show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    self.hub_rail(ui, kind);
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if hub::pill_on(ui, "PANEL", true, self.hub.drawer).on_hover_text("Show or hide the side panel").clicked() {
                            self.hub.drawer = !self.hub.drawer;
                        }
                    });
                });
            });
        }
        if !narrow || self.hub.drawer {
            egui::Panel::right("hub_right").exact_size(if narrow { 380.0 } else { 440.0 }).resizable(false).frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin { left: 22, right: 22, top: 14, bottom: 10 })).show(ui, |ui| self.hub_right(ui, kind));
        }
        if !narrow {
            egui::Panel::right("hub_rail").exact_size(86.0).resizable(false).frame(egui::Frame::NONE.fill(bg())).show(ui, |ui| {
                ui.add_space(18.0);
                self.hub_rail(ui, kind);
            });
        }
        egui::CentralPanel::default().frame(egui::Frame::NONE.fill(bg()).inner_margin(egui::Margin { left: 34, right: 26, top: 16, bottom: 16 })).show(ui, |ui| {
            egui::ScrollArea::vertical().id_salt(("hub_scroll", kind_index(kind))).auto_shrink([false, false]).show(ui, |ui| match kind {
                HubKind::Learning => self.learning_cards(ui),
                HubKind::Settings => self.settings_cards(ui),
                HubKind::Feedback => self.feedback_cards(ui),
                HubKind::Donate => self.donate_cards(ui),
            });
        });
    }

    fn hub_rail(&mut self, ui: &mut Ui, kind: HubKind) {
        for (icon, tip) in hub::RAIL {
            let active = match icon {
                RailIcon::Book => kind == HubKind::Learning && self.hub.view == LearnView::Book,
                RailIcon::Chip => kind == HubKind::Learning && self.hub.view == LearnView::Components,
                RailIcon::Diagram => kind == HubKind::Learning && self.hub.view == LearnView::Circuits,
                RailIcon::Warning => kind == HubKind::Learning && self.hub.view == LearnView::Faults,
                RailIcon::Checklist => kind == HubKind::Learning && self.hub.view == LearnView::Quiz,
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
                    RailIcon::Book => learn(LearnView::Book, self),
                    RailIcon::Chip => learn(LearnView::Components, self),
                    RailIcon::Diagram => learn(LearnView::Circuits, self),
                    RailIcon::Warning => learn(LearnView::Faults, self),
                    RailIcon::Checklist => learn(LearnView::Quiz, self),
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
            ui.add_space(8.0);
        }
        let ki = kind_index(kind);
        match kind {
            HubKind::Learning => {
                let mut t = self.hub.tabs[ki];
                if hub::tabs(ui, &LEARN_TABS, &mut t) {
                    self.hub.view = [LearnView::Components, LearnView::Faults, LearnView::Bookmarks][t];
                }
                self.hub.tabs[ki] = t;
                self.search_field(ui, "SEARCH TOPICS OR LFE...");
                self.learning_list(ui, t);
                self.learning_controls(ui, now);
            }
            HubKind::Settings => {
                let mut t = self.hub.tabs[ki];
                hub::tabs(ui, &SETTINGS_TABS, &mut t);
                self.hub.tabs[ki] = t;
                if self.search_field(ui, "SEARCH SETTINGS...") {
                    let q = self.hub.search.to_lowercase();
                    if let Some((_, card)) = SETTING_INDEX.iter().find(|(name, _)| name.contains(q.trim()) || q.contains(name)) {
                        self.hub.tabs[ki] = (0..6).find(|&tab| settings_cards(tab).contains(card)).unwrap_or(0);
                        self.hub.scroll_to = Some(*card);
                    } else {
                        self.status = format!("No setting named \"{}\"", self.hub.search);
                    }
                }
                self.settings_quick(ui, now);
            }
            HubKind::Feedback => self.feedback_side(ui, now),
            HubKind::Donate => self.donate_side(ui),
        }
        ui.with_layout(egui::Layout::bottom_up(egui::Align::Min), |ui| {
            ui.add_space(4.0);
            hub::footer_reversed(ui);
        });
    }

    /// The white pill search field and outlined SEARCH button. True when a search was submitted.
    fn search_field(&mut self, ui: &mut Ui, hint: &str) -> bool {
        let go = VoltApp::search_row(ui, &mut self.hub.search, hint);
        ui.add_space(10.0);
        go
    }

    // ---------------------------------------------------------------- Learning

    fn visible_lessons(&self, group: Option<&str>) -> Vec<usize> {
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
                        hub::empty(ui, "No bookmarks yet — press ☆ on any lesson");
                    }
                    for m in marks {
                        let name = lessons().iter().find(|l| l.id == m).map(|l| l.title.clone()).or_else(|| cases().iter().find(|c| c.id == m).map(|c| format!("{}: {}", c.id, c.title))).unwrap_or(m.clone());
                        let mut on = done.contains(&m);
                        if hub::check_row(ui, &mut on, &name) {
                            self.set_done(&m, on);
                        }
                    }
                }
            }
        });
        ui.add_space(4.0);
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

    fn select_lesson(&mut self, i: usize) {
        self.hub.lesson = i;
        self.hub.quiz_q = 0;
        self.hub.quiz_pick = None;
        self.hub.quiz_right = 0;
        self.hub.study.for_lesson(&lessons()[i].id);
        self.hub.view = if lessons()[i].group == "component" { LearnView::Components } else { LearnView::Circuits };
        if let Some(k) = cases().iter().position(|c| c.lesson == lessons()[i].id) {
            self.hub.case = k;
        }
    }

    fn learning_controls(&mut self, ui: &mut Ui, now: f64) {
        ui.add_space(6.0);
        let mut d = (self.settings.difficulty.clamp(1, 3) - 1) as usize;
        ui.label(RichText::new(format!("DIFFICULTY: {}", ["JUNIOR L1", "TECHNICIAN L2", "SENIOR L3"][d])).monospace().extra_letter_spacing(0.8));
        if hub::step_slider(ui, &mut d, &["L1", "L2", "L3"], "Difficulty") {
            self.settings.difficulty = d as u8 + 1;
            self.settings.save();
        }
        ui.add_space(8.0);
        let mut f = (self.settings.fault_rate as usize / 25).min(4);
        ui.label(RichText::new(format!("FAULT SIMULATION: {}%", f * 25)).monospace().extra_letter_spacing(0.8));
        if hub::step_slider(ui, &mut f, &["0", "25", "50", "75", "100"], "Fault simulation percent") {
            self.settings.fault_rate = (f * 25) as u8;
            self.settings.save();
        }
        ui.add_space(12.0);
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
                && let Some(p) = lessons().get(self.hub.lesson).and_then(|l| voltcad_core::examples::by_id(&l.example)) {
                    self.load(p, None);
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
        self.load(p, None);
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
                ui.add_space(20.0);
                self.case_card(ui, n, now);
            }
            LearnView::Circuits => {
                if lesson.is_none_or(|l| l.group != "circuit")
                    && let Some(i) = self.visible_lessons(Some("circuit")).first().copied() {
                        self.hub.lesson = i;
                    }
                if let Some(l) = lessons().get(self.hub.lesson) {
                    self.circuit_card(ui, l);
                    ui.add_space(18.0);
                    self.lesson_text(ui, l, 2);
                }
            }
            LearnView::Book => {
                if let Some(l) = lesson {
                    self.lesson_text(ui, l, 1);
                }
            }
            LearnView::Faults => {
                self.case_card(ui, 1, now);
                ui.add_space(20.0);
                hub::card(ui, 2, "All fault cases", |ui| {
                    for i in self.visible_cases() {
                        let c = &cases()[i];
                        let done = self.settings.completed_lessons.contains(&c.id);
                        let best = self.settings.case_scores.iter().filter(|s| s.id == c.id).map(|s| s.secs).min();
                        let line = format!("{}{}  {}  [L{}]{}", if done { "✓ " } else { "  " }, c.id, c.title, c.level, best.map(|b| format!("  best {b} s")).unwrap_or_default());
                        if ui.add(egui::Label::new(RichText::new(line).monospace().size(13.0).color(if i == self.hub.case { ink() } else { dim() })).sense(Sense::click())).clicked() {
                            self.hub.case = i;
                        }
                    }
                });
            }
            LearnView::Quiz => {
                if let Some(l) = lesson {
                    self.quiz_card(ui, l, now);
                }
            }
            LearnView::Bookmarks => {
                hub::card(ui, 1, "Bookmarks", |ui| {
                    let marks = self.settings.bookmarks.clone();
                    if marks.is_empty() {
                        hub::empty(ui, "No bookmarks yet — press ☆ on any lesson");
                    }
                    for m in marks {
                        ui.horizontal(|ui| {
                            ui.label(RichText::new(&m).monospace().size(13.5));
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
        if hub::pill(ui, if on { "★ BOOKMARKED" } else { "☆ BOOKMARK" }, true).clicked() {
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
                hub::check_row(ui, &mut self.hub.try_on, "Try it: animate coil on / off");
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
                p.text(sc(voltcad_core::geom::pos2(0.0, -64.0)), Align2::CENTER_BOTTOM, &c.designator, FontId::monospace(14.0), ink());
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
                    _ => format!("{} {}", c.pins.join("-"), c.kind.info().name.to_uppercase()),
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
                p.text(pos2(col_x, y), Align2::LEFT_CENTER, text, FontId::monospace(12.0), ink());
            }
            if let Some((k, i)) = hovered {
                let c = &parts[k];
                ui.label(RichText::new(format!("TERMINAL {}:{}  ({})", c.designator, c.pin_label(i), c.kind.info().name)).monospace().size(13.0).strong());
            } else {
                ui.label(RichText::new("Hover a terminal to highlight it.").monospace().size(12.0).color(dim()));
            }
            ui.add_space(6.0);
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
            ui.horizontal_top(|ui| {
                let w = ui.available_width();
                ui.vertical(|ui| {
                    ui.set_width((w * 0.42).max(260.0));
                    ui.horizontal(|ui| {
                        hub::tag(ui, &c.id);
                        ui.add(egui::Label::new(RichText::new(c.title.to_uppercase()).monospace().size(14.0).strong()).wrap());
                    });
                    ui.add_space(12.0);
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
                    draw_project(&ui.painter_at(rect), rect, &p, Some((&c.fault.target, &c.callout)));
                }
            });
        });
    }

    fn circuit_card(&mut self, ui: &mut Ui, l: &Lesson) {
        hub::card(ui, 1, &format!("Circuit: {}", l.title), |ui| {
            ui.horizontal(|ui| {
                self.bookmark_button(ui, &l.id);
                if hub::pill(ui, "OPEN EXAMPLE", true).clicked()
                    && let Some(p) = voltcad_core::examples::by_id(&l.example) {
                        self.load(p, None);
                        self.close_hub();
                    }
            });
            let (rect, _) = ui.allocate_exact_size(vec2(ui.available_width(), 360.0), Sense::hover());
            if let Some(p) = voltcad_core::examples::by_id(&l.example) {
                draw_project(&ui.painter_at(rect), rect, &p, None);
            }
        });
    }

    fn lesson_text(&mut self, ui: &mut Ui, l: &Lesson, n: usize) {
        hub::card(ui, n, &l.title, |ui| {
            hub::block(ui, "Concept", &l.concept);
            hub::block(ui, "Definition", &l.definition);
            hub::block(ui, "Types", &l.types.join(" · "));
            hub::block(ui, "Applications", &l.applications.join(" · "));
            for w in &l.wiring {
                ui.add(egui::Label::new(RichText::new(format!("▸ {w}")).monospace().size(13.0)).wrap());
            }
            ui.add_space(10.0);
            egui::Grid::new(("trouble", &l.id)).striped(true).num_columns(3).spacing(vec2(14.0, 6.0)).show(ui, |ui| {
                for h in ["SYMPTOM", "LIKELY CAUSE", "CHECK"] {
                    ui.label(RichText::new(h).monospace().strong());
                }
                ui.end_row();
                for t in &l.trouble {
                    for s in [&t.symptom, &t.cause, &t.check] {
                        ui.add(egui::Label::new(RichText::new(s.as_str()).size(12.5)).wrap());
                    }
                    ui.end_row();
                }
            });
        });
    }

    /// One question at a time, big option buttons, instant feedback.
    fn quiz_card(&mut self, ui: &mut Ui, l: &Lesson, now: f64) {
        let total = l.quiz.len();
        let q = self.hub.quiz_q.min(total.saturating_sub(1));
        hub::card(ui, 1, &format!("Quiz: {} ({}/{})", l.title, q + 1, total), |ui| {
            let Some(question) = l.quiz.get(q) else {
                ui.label("This lesson has no quiz.");
                return;
            };
            ui.add(egui::Label::new(RichText::new(&question.q).monospace().size(17.0)).wrap());
            ui.add_space(14.0);
            for (k, o) in question.options.iter().enumerate() {
                let picked = self.hub.quiz_pick == Some(k);
                let reveal = self.hub.quiz_pick.is_some();
                let mark = if reveal && k == question.answer { "✓ " } else if picked { "✗ " } else { "  " };
                let btn = egui::Button::new(RichText::new(format!("{mark}{o}")).monospace().size(15.0)).min_size(vec2(ui.available_width(), 44.0)).corner_radius(10).stroke(Stroke::new(if picked || (reveal && k == question.answer) { 2.0 } else { 1.0 }, ink())).fill(Color32::TRANSPARENT);
                if ui.add_enabled(!reveal, btn).clicked() {
                    self.hub.quiz_pick = Some(k);
                    if k == question.answer {
                        self.hub.quiz_right += 1;
                        self.react(Mood::Happy, "TINGTING! CORRECT", now);
                    } else {
                        self.react(Mood::Worried, "BZZT... NOT QUITE", now);
                    }
                }
                ui.add_space(6.0);
            }
            if self.hub.quiz_pick.is_some() {
                ui.horizontal(|ui| {
                    let last = q + 1 >= total;
                    if hub::pill(ui, if last { "FINISH" } else { "NEXT QUESTION" }, true).clicked() {
                        if last {
                            if self.hub.quiz_right == total {
                                self.set_done(&l.id, true);
                                self.react(Mood::Celebrate, "ZUSSSHH! LESSON COMPLETE", now);
                                self.status = format!("{}: all {total} correct, lesson complete", l.title);
                            } else {
                                self.status = format!("{}: {}/{total} correct. Try again!", l.title, self.hub.quiz_right);
                            }
                            self.hub.quiz_q = 0;
                            self.hub.quiz_right = 0;
                        } else {
                            self.hub.quiz_q += 1;
                        }
                        self.hub.quiz_pick = None;
                    }
                });
            }
        });
    }

    // ---------------------------------------------------------------- Settings

    fn settings_quick(&mut self, ui: &mut Ui, now: f64) {
        let s = &mut self.settings;
        let mut ch = false;
        ch |= hub::check_row(ui, &mut s.snap, "Snap to grid");
        ch |= hub::check_row(ui, &mut s.ortho, "Orthogonal wires");
        ch |= hub::check_row(ui, &mut s.junctions, "Junction dots");
        ch |= hub::check_row(ui, &mut s.autosave, "Autosave");
        ch |= hub::check_row(ui, &mut s.show_mascot, "Show Voltå");
        ch |= hub::check_row(ui, &mut s.reduce_motion, "Reduce motion");
        ch |= hub::check_row(ui, &mut s.ai_enabled, "Allow Ask AI");
        ui.add_space(10.0);
        let w = ui.available_width();
        const SCALES: [f32; 5] = [0.8, 0.9, 1.0, 1.25, 1.5];
        let mut k = SCALES.iter().position(|x| (x - s.ui_scale).abs() < 0.01).unwrap_or(2);
        ui.label(RichText::new(format!("INTERFACE SCALE: {:.0}%", s.ui_scale * 100.0)).monospace().extra_letter_spacing(0.8));
        if crate::app::pill_slider(ui, &mut k, SCALES.len(), w) {
            s.ui_scale = SCALES[k];
            ch = true;
        }
        ui.add_space(8.0);
        let mut r = s.scope_rate.min(3);
        ui.label(RichText::new(format!("SCOPE REFRESH: {}", ["10 HZ", "20 HZ", "30 HZ", "60 HZ"][r])).monospace().extra_letter_spacing(0.8));
        if crate::app::pill_slider(ui, &mut r, 4, w) {
            s.scope_rate = r;
            ch = true;
        }
        if ch {
            self.hub.settings_dirty = true;
        }
        ui.add_space(12.0);
        ui.horizontal_wrapped(|ui| {
            if hub::pill(ui, "[ RESTORE DEFAULTS ]", true).clicked() {
                self.hub.confirm = Some("restore");
            }
            if hub::pill(ui, "[ APPLY ]", true).clicked() {
                self.apply_hub_settings();
                self.react(Mood::Happy, "BZZZ! SETTINGS APPLIED", now);
            }
            if hub::pill(ui, "[ EXPORT PROFILE ]", true).clicked()
                && let Some(p) = crate::platform::get().pick_save("VoltCAD settings", &["json"], "voltcad-settings.json") {
                    self.status = match crate::settings::write_atomic(&p, self.settings.to_profile().as_bytes()) {
                        Ok(()) => format!("Settings exported to {}", p.display()),
                        Err(e) => format!("Export failed: {e}"),
                    };
                }
            if hub::pill(ui, "[ IMPORT PROFILE ]", true).clicked()
                && let Some(p) = crate::platform::get().pick_open("VoltCAD settings", &["json"]) {
                    match crate::settings::read_limited(&p).and_then(|t| crate::settings::Settings::from_profile(&t)) {
                        Ok(s) => {
                            self.settings = s;
                            self.apply_hub_settings();
                            self.status = "Settings profile imported".into();
                        }
                        Err(e) => self.status = format!("Import failed: {e}"),
                    }
                }
        });
        if self.hub.confirm == Some("restore") {
            ui.horizontal(|ui| {
                ui.label(RichText::new("RESTORE ALL DEFAULTS?").monospace().strong());
                if hub::pill(ui, "YES, RESTORE", true).clicked() {
                    let keep = (self.settings.completed_lessons.clone(), self.settings.recent.clone(), self.settings.bookmarks.clone(), self.settings.case_scores.clone());
                    self.settings = crate::settings::Settings::default();
                    (self.settings.completed_lessons, self.settings.recent, self.settings.bookmarks, self.settings.case_scores) = keep;
                    self.apply_hub_settings();
                    self.hub.confirm = None;
                    self.status = "Settings restored to defaults (progress and recent files kept)".into();
                }
                if hub::pill(ui, "CANCEL", true).clicked() {
                    self.hub.confirm = None;
                }
            });
        }
    }

    pub(crate) fn apply_hub_settings(&mut self) {
        self.settings.validate();
        self.canvas.wire_gauge = self.settings.wire_gauge;
        let ctx = self.ctx.clone();
        if let Some(ctx) = ctx {
            self.apply_settings(&ctx);
        }
        self.settings.save();
        self.hub.settings_dirty = false;
    }

    fn settings_cards(&mut self, ui: &mut Ui) {
        let tab = self.hub.tabs[1].min(5);
        let mut first = true;
        for &card in settings_cards(tab) {
            if !first {
                ui.add_space(18.0);
            }
            first = false;
            let resp = ui.scope(|ui| self.settings_card(ui, card)).response;
            if self.hub.scroll_to == Some(card) {
                ui.scroll_to_rect(resp.rect, Some(egui::Align::TOP));
                self.hub.scroll_to = None;
            }
        }
    }

    fn settings_card(&mut self, ui: &mut Ui, card: usize) {
        let mut ch = false;
        match card {
            1 => {
                hub::card(ui, 1, "Drafting & workspace", |ui| {
                    let s = &mut self.settings;
                    const SNAPS: [f32; 4] = [1.25, 2.5, 5.0, 10.0];
                    let cur = SNAPS.iter().position(|x| (x - s.grid_mm).abs() < 1e-3).unwrap_or(2);
                    if let Some(k) = hub::chip_row(ui, "Snap grid spacing", &["1.25 mm", "2.50 mm", "5.00 mm", "10.0 mm"], cur) {
                        s.grid_mm = SNAPS[k];
                        ch = true;
                    }
                    if let Some(k) = hub::chip_row(ui, "Snap to grid", &["ON", "OFF"], if s.snap { 0 } else { 1 }) {
                        s.snap = k == 0;
                        ch = true;
                    }
                    if let Some(k) = hub::chip_row(ui, "Wire routing", &["ORTHOGONAL", "FREE ANGLE"], if s.ortho { 0 } else { 1 }) {
                        s.ortho = k == 0;
                        ch = true;
                    }
                    if let Some(k) = hub::chip_row(ui, "Junction dots", &["SHOW", "HIDE"], if s.junctions { 0 } else { 1 }) {
                        s.junctions = k == 0;
                        ch = true;
                    }
                    if let Some(k) = hub::chip_row(ui, "Dimension unit", &["METRIC (mm)", "IMPERIAL (inch)"], if s.units_mm { 0 } else { 1 }) {
                        s.units_mm = k == 0;
                        ch = true;
                    }
                    const GAUGES: [f32; 4] = [1.5, 2.5, 4.0, 6.0];
                    let g = GAUGES.iter().position(|x| (x - s.wire_gauge).abs() < 1e-3).unwrap_or(1);
                    if let Some(k) = hub::chip_row(ui, "Default wire gauge", &["1.5 mm²", "2.5 mm²", "4.0 mm²", "6.0 mm²"], g) {
                        s.wire_gauge = GAUGES[k];
                        ch = true;
                    }
                    if let Some(k) = hub::chip_row(ui, "Phase colours", &["IEC 60446", "US / ID", "COLOUR-BLIND SAFE"], s.scheme.min(2) as usize) {
                        s.scheme = k as u8;
                        ch = true;
                    }
                    if let Some(k) = hub::chip_row(ui, "Scroll wheel", &["PANS", "ZOOMS"], if s.scroll_zooms { 1 } else { 0 }) {
                        s.scroll_zooms = k == 1;
                        ch = true;
                    }
                    if let Some(k) = hub::chip_row(ui, "PDF page", &["A3 LANDSCAPE", "A4 LANDSCAPE"], if s.page_a4 { 1 } else { 0 }) {
                        s.page_a4 = k == 1;
                        ch = true;
                    }
                    for (label, v) in [("Drawn by", &mut s.drawn_by), ("Drawing no.", &mut s.drawing_no), ("Revision", &mut s.revision)] {
                        ui.horizontal(|ui| {
                            hub::caption(ui, label);
                            ch |= ui.add(egui::TextEdit::singleline(v).char_limit(60).desired_width(260.0)).changed();
                        });
                    }
                });
            }
            2 => {
                hub::card(ui, 2, "Simulation & rules check", |ui| {
                    let sim = &mut self.project.sim;
                    ui.horizontal(|ui| {
                        hub::caption(ui, "Simulation time step");
                        let mut ms = sim.dt * 1e3;
                        if ui.add(egui::Slider::new(&mut ms, 0.001..=1.0).logarithmic(true).suffix(" ms").max_decimals(3)).changed() {
                            sim.dt = ms * 1e-3;
                        }
                    });
                    let m = if sim.method == crate::project::Method::BackwardEuler { 0 } else { 1 };
                    if let Some(k) = hub::chip_row(ui, "Integration method", &["BACKWARD EULER", "TRAPEZOIDAL"], m) {
                        sim.method = if k == 0 { crate::project::Method::BackwardEuler } else { crate::project::Method::Trapezoidal };
                    }
                    let sp = crate::app::SPEEDS.iter().position(|x| (x - self.speed_mul).abs() < 1e-9).unwrap_or(1);
                    if let Some(k) = hub::chip_row(ui, "Simulation speed", &["0.5x", "1.0x", "2.0x", "5.0x"], sp) {
                        self.speed_mul = crate::app::SPEEDS[k];
                    }
                    let s = &mut self.settings;
                    if let Some(k) = hub::chip_row(ui, "Scope refresh", &["10 Hz", "20 Hz", "30 Hz", "60 Hz"], s.scope_rate.min(3)) {
                        s.scope_rate = k;
                        ch = true;
                    }
                    ui.horizontal_wrapped(|ui| {
                        hub::caption(ui, "Rules check alerts");
                        for (id, label) in crate::settings::ERC_KINDS {
                            let mut on = !s.erc_off.iter().any(|x| x == id);
                            if hub::check_row(ui, &mut on, label) {
                                s.erc_off.retain(|x| x != id);
                                if !on {
                                    s.erc_off.push(id.to_string());
                                }
                                ch = true;
                            }
                        }
                    });
                    ui.label(RichText::new("Time step, method and speed apply from the next PLAY; the time step is saved with the project.").size(11.5).color(dim()));
                });
            }
            3 => {
                hub::card(ui, 3, "Learning", |ui| {
                    let s = &mut self.settings;
                    if let Some(k) = hub::chip_row(ui, "Training difficulty", &["JUNIOR L1", "TECHNICIAN L2", "SENIOR L3"], (s.difficulty.clamp(1, 3) - 1) as usize) {
                        s.difficulty = k as u8 + 1;
                        ch = true;
                    }
                    if let Some(k) = hub::chip_row(ui, "Fault injection rate", &["0%", "25%", "50%", "75%", "100%"], (s.fault_rate as usize / 25).min(4)) {
                        s.fault_rate = (k * 25) as u8;
                        ch = true;
                    }
                    ui.label(RichText::new("0% opens cases without a fault (practice); 75% and above hide a second fault.").size(11.5).color(dim()));
                    ui.horizontal(|ui| {
                        hub::caption(ui, "Progress");
                        ui.label(RichText::new(format!("{} completed, {} case runs", s.completed_lessons.len(), s.case_scores.len())).monospace());
                        if hub::pill(ui, "RESET PROGRESS", true).clicked() {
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
                                ch = true;
                            }
                            if hub::pill(ui, "CANCEL", true).clicked() {
                                self.hub.confirm = None;
                            }
                        });
                    }
                });
            }
            4 => {
                hub::card(ui, 4, "Appearance", |ui| {
                    let s = &mut self.settings;
                    if let Some(k) = hub::chip_row(ui, "Theme", &["DARK", "LIGHT", "SYSTEM"], s.theme.min(2) as usize) {
                        s.theme = k as u8;
                        ch = true;
                    }
                    const SCALES: [f32; 5] = [0.8, 0.9, 1.0, 1.25, 1.5];
                    let k0 = SCALES.iter().position(|x| (x - s.ui_scale).abs() < 0.01).unwrap_or(2);
                    if let Some(k) = hub::chip_row(ui, "Interface scale", &["80%", "90%", "100%", "125%", "150%"], k0) {
                        s.ui_scale = SCALES[k];
                        ch = true;
                    }
                    if let Some(k) = hub::chip_row(ui, "Show Voltå", &["ON", "OFF"], if s.show_mascot { 0 } else { 1 }) {
                        s.show_mascot = k == 0;
                        ch = true;
                    }
                    if let Some(k) = hub::chip_row(ui, "Reduce motion", &["ON", "OFF"], if s.reduce_motion { 0 } else { 1 }) {
                        s.reduce_motion = k == 0;
                        ch = true;
                    }
                });
            }
            5 => self.libraries_card(ui),
            6 => {
                hub::card(ui, 6, "Privacy", |ui| {
                    let s = &mut self.settings;
                    if let Some(k) = hub::chip_row(ui, "Ask AI troubleshooting", &["OFF", "ON"], if s.ai_enabled { 1 } else { 0 }) {
                        s.ai_enabled = k == 1;
                        ch = true;
                    }
                    ui.label(RichText::new("When on and you press ASK AI, the netlist and live state are sent to Anthropic with the key you enter. Nothing is sent otherwise.").size(11.5).color(dim()));
                    let mins = [1u32, 2, 5, 10, 15];
                    let cur = if !s.autosave { 0 } else { mins.iter().position(|m| *m == s.autosave_min).map_or(3, |k| k + 1) };
                    if let Some(k) = hub::chip_row(ui, "Autosave", &["OFF", "1 MIN", "2 MIN", "5 MIN", "10 MIN", "15 MIN"], cur) {
                        s.autosave = k > 0;
                        if k > 0 {
                            s.autosave_min = mins[k - 1];
                        }
                        ch = true;
                    }
                    ui.horizontal(|ui| {
                        hub::caption(ui, "Recent files");
                        ui.label(RichText::new(format!("{} remembered", s.recent.len())).monospace());
                        if hub::pill(ui, "CLEAR", !s.recent.is_empty()).clicked() {
                            s.recent.clear();
                            ch = true;
                        }
                    });
                    ui.horizontal(|ui| {
                        hub::caption(ui, "Feedback folder");
                        if hub::pill(ui, "OPEN FOLDER", true).clicked()
                            && let Some(d) = crate::settings::app_dir().map(|d| d.join("feedback")) {
                                let _ = std::fs::create_dir_all(&d);
                                crate::platform::get().open_url(&d.to_string_lossy());
                            }
                    });
                    ui.label(RichText::new("VoltCAD doesn't check for updates or contact any server on its own.").size(11.5).color(dim()));
                });
            }
            _ => {
                hub::card(ui, 7, "Shortcuts", |ui| {
                    let s = &mut self.settings;
                    if let Some(i) = self.capture_key
                        && let Some(k) = ui.input(|inp| inp.events.iter().find_map(|e| if let egui::Event::Key { key, pressed: true, .. } = e { Some(*key) } else { None })) {
                            let id = crate::settings::ACTIONS[i].0.to_string();
                            s.keys.retain(|x| x.0 != id);
                            s.keys.push((id, k.name().to_string()));
                            self.capture_key = None;
                            ch = true;
                        }
                    egui::Grid::new("keys").num_columns(2).spacing([24.0, 8.0]).show(ui, |ui| {
                        for (i, (id, label, _)) in crate::settings::ACTIONS.iter().enumerate() {
                            ui.label(RichText::new(label.to_uppercase()).monospace());
                            let cur = s.keys.iter().find(|k| k.0 == *id).map(|k| k.1.clone()).unwrap_or_default();
                            let text = if self.capture_key == Some(i) { "PRESS A KEY…".to_string() } else { format!("[ {cur} ]") };
                            if ui.add(egui::Label::new(RichText::new(text).monospace()).sense(Sense::click())).clicked() {
                                self.capture_key = Some(i);
                            }
                            ui.end_row();
                        }
                    });
                    ui.label(RichText::new("Menu shortcuts: ⌘N ⌘O ⌘S, ⌘Z ⌘⇧Z, ⌘C ⌘X ⌘V ⌘D ⌘A, ⌘, settings, ⌘L learning, Esc back.").size(11.5).color(dim()));
                    if hub::pill(ui, "RESTORE SHORTCUTS", true).clicked() {
                        s.keys = crate::settings::Settings::default().keys;
                        ch = true;
                    }
                });
            }
        }
        if ch {
            self.hub.settings_dirty = true;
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

    pub(crate) fn libraries_card(&mut self, ui: &mut Ui) {
        hub::card(ui, 5, "Libraries", |ui| {
            let loaded = crate::library::packs();
            let installed = crate::packs::installed();
            ui.horizontal(|ui| {
                if hub::pill(ui, "INSTALL PACK…", true).on_hover_text("Pick a .voltlib file, or drop one on the window").clicked()
                    && let Some(p) = crate::platform::get().pick_open("VoltCAD library pack", &["voltlib", "json"]) {
                        self.install_pack(p, false);
                    }
                ui.label(RichText::new("or drop a .voltlib file on the window").size(11.5).color(dim()));
            });
            ui.add_space(8.0);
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
                    ui.label(RichText::new(src).monospace().size(12.0));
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
                    self.settings.save();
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
                ui.add_space(8.0);
                egui::ScrollArea::vertical().id_salt("pack_report").max_height(160.0).show(ui, |ui| {
                    for line in &self.hub.pack_report {
                        ui.label(RichText::new(line).monospace().size(12.0));
                    }
                });
            }
            ui.add_space(6.0);
            ui.label(RichText::new("Every entry is checked before a pack is installed (fields, unique ids, pins on the drawing, known primitives and models, at most 5 000 symbols, 20 MB); a pack with any refused entry is not installed. Symbols from a missing pack open as dashed placeholders.").size(11.5).color(dim()));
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
        ui.add_space(20.0);
        hub::card(ui, 2, "Tell us more", |ui| {
            if let Some(k) = hub::chip_row(ui, "Category", &CATEGORIES, self.feedback.category) {
                self.feedback.category = k;
            }
            ui.add(egui::TextEdit::multiline(&mut self.feedback.text).desired_rows(7).desired_width(f32::INFINITY).char_limit(MAX_TEXT).hint_text("What happened, what you expected, or your idea").font(FontId::monospace(13.0)));
            ui.label(RichText::new(format!("{} / {MAX_TEXT}", self.feedback.text.chars().count())).monospace().size(11.0).color(dim()));
            ui.add_space(6.0);
            hub::check_row(ui, &mut self.feedback.screenshot, "Attach a screenshot of the current drawing");
            if self.feedback.screenshot {
                let (rect, _) = ui.allocate_exact_size(vec2(360.0, 200.0), Sense::hover());
                ui.painter().rect_stroke(rect, 8.0, Stroke::new(1.0, dim()), egui::StrokeKind::Inside);
                draw_project(&ui.painter_at(rect.shrink(6.0)), rect.shrink(6.0), &self.project, None);
            }
            ui.horizontal(|ui| {
                hub::caption(ui, "Email (optional)");
                ui.add(egui::TextEdit::singleline(&mut self.feedback.email).char_limit(254).hint_text("only if you'd like a reply").desired_width(280.0));
            });
            if let Err(e) = self.feedback.valid() {
                ui.label(RichText::new(e).size(12.0).color(dim()));
            }
        });
        ui.add_space(20.0);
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
                    ui.label(RichText::new(when).monospace().size(12.0).color(dim()));
                    ui.add(egui::Label::new(RichText::new(line).monospace().size(12.5)).truncate());
                });
            }
        });
    }

    fn feedback_side(&mut self, ui: &mut Ui, now: f64) {
        ui.label(RichText::new("Feedback is saved only on this Mac. Nothing is sent unless you tick the box and press SEND BY EMAIL, which opens a draft in your own mail app. No tracking.").size(12.0).color(dim()));
        ui.add_space(10.0);
        hub::check_row(ui, &mut self.feedback.consent, "I agree to share this feedback");
        ui.add_space(12.0);
        let ok = self.feedback.valid().is_ok();
        let mut save = false;
        let mut send = false;
        ui.horizontal_wrapped(|ui| {
            save |= hub::pill(ui, "SAVE", ok).clicked();
            send |= hub::pill(ui, "SEND BY EMAIL", ok && self.feedback.consent).on_disabled_hover_text("Rate, write something and tick the consent box first").clicked();
            if hub::pill(ui, "OPEN FOLDER", true).clicked()
                && let Some(d) = crate::settings::app_dir().map(|d| d.join("feedback")) {
                    let _ = std::fs::create_dir_all(&d);
                    crate::platform::get().open_url(&d.to_string_lossy());
                }
        });
        if save || send {
            match crate::feedback::Feedback::new_dir().ok_or_else(|| "no home folder".to_string()).and_then(|d| self.feedback.save(&d).map(|_| d).map_err(|e| e.to_string())) {
                Ok(dir) => {
                    if self.feedback.screenshot {
                        let png = dir.join("screenshot.png");
                        ui.ctx().request_screenshot(move |img| {
                            crate::app::save_png(&png, &img);
                        });
                    }
                    self.feedback.status = format!("Saved in {}", dir.display());
                    if send {
                        crate::platform::get().open_url(&self.feedback.mailto());
                        self.feedback.status += " — mail draft opened";
                    }
                    self.hub.previous_loaded = false;
                    self.react(Mood::Celebrate, "ZUSSSHH! FEEDBACK SAVED", now);
                }
                Err(e) => self.feedback.status = format!("Couldn't save feedback: {e}"),
            }
        }
        if !self.feedback.status.is_empty() {
            ui.add(egui::Label::new(RichText::new(&self.feedback.status).size(12.0)).wrap());
        }
    }

    // ---------------------------------------------------------------- Donate

    fn donate_cards(&mut self, ui: &mut Ui) {
        let now = ui.input(|i| i.time);
        let li = usize::from(self.hub.indonesian);
        hub::card(ui, 1, "Support VoltCAD", |ui| {
            if let Some(k) = hub::chip_row(ui, "Language", &["ENGLISH", "BAHASA INDONESIA"], li) {
                self.hub.indonesian = k == 1;
            }
            ui.add(egui::Label::new(RichText::new(DONATE_TEXT[0][li]).monospace().size(14.0)).wrap());
            ui.add_space(6.0);
            ui.add(egui::Label::new(RichText::new(DONATE_TEXT[1][li]).monospace().size(12.5).color(dim())).wrap());
        });
        ui.add_space(20.0);
        hub::card(ui, 2, "Ways to support", |ui| {
            for (name, line, url) in DONATE_LINKS {
                let ready = link_ready(url);
                egui::Frame::NONE.stroke(Stroke::new(1.0, sep())).corner_radius(10).inner_margin(14).show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    ui.horizontal(|ui| {
                        let (r, _) = ui.allocate_exact_size(vec2(36.0, 36.0), Sense::hover());
                        hub::rail_icon(ui.painter(), RailIcon::Heart, r.center(), ink());
                        ui.vertical(|ui| {
                            ui.label(RichText::new(name.to_uppercase()).monospace().size(15.0).strong());
                            ui.label(RichText::new(if ready { line.to_string() } else { format!("{line} (coming soon)") }).monospace().size(12.5).color(dim()));
                        });
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if hub::pill(ui, if ready { "OPEN" } else { "COMING SOON" }, ready).on_hover_text(url).clicked() && crate::platform::get().open_url(url) {
                                self.react(Mood::Celebrate, "TINGTING! THANK YOU", now);
                                self.status = DONATE_TEXT[2][li].into();
                            }
                        });
                    });
                });
                ui.add_space(8.0);
            }
        });
        ui.add_space(20.0);
        hub::card(ui, 3, "Other ways to help", |ui| {
            ui.horizontal_wrapped(|ui| {
                if hub::pill(ui, "STAR THE GITHUB REPO", link_ready(DONATE_LINKS[0].2)).clicked() {
                    crate::platform::get().open_url(DONATE_LINKS[0].2);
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
        ui.label(RichText::new("SUPPORT VOLTCAD").monospace().size(15.0));
        ui.add_space(8.0);
        for (name, _, url) in DONATE_LINKS {
            let mut ready = link_ready(url);
            ui.add_enabled_ui(false, |ui| hub::check_row(ui, &mut ready, &format!("{name}{}", if link_ready(url) { "" } else { " · soon" })));
        }
        ui.add_space(10.0);
        ui.label(RichText::new("Payments happen on each platform's own site. VoltCAD never sees card data or accounts.").size(12.0).color(dim()));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn donate_placeholders_are_disabled() {
        assert!(DONATE_LINKS.iter().all(|(_, _, u)| !link_ready(u)), "placeholders stay disabled until filled in");
        assert!(link_ready("https://ko-fi.com/voltcad"));
        assert!(!link_ready("http://ko-fi.com/voltcad"), "https only");
    }

    #[test]
    fn settings_search_index_points_at_real_cards() {
        for (_, card) in SETTING_INDEX {
            assert!((0..6).any(|t| settings_cards(t).contains(&card)), "card {card} reachable from a tab");
        }
    }
}
