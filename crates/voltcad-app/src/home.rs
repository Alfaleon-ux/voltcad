//! The home screen: start a project (empty or from an example), reopen a recent one, and see which libraries
//! are registered. It is a hub like the others, so the rail, the side panel and Esc work the same way.

use crate::app::VoltApp;
use crate::dots;
use crate::hub::{self, Mark};
use crate::hubs::{draw_project, HubKind};
use crate::theme::*;
use egui::{pos2, vec2, Align2, FontId, Rect, RichText, Ui};
use std::collections::HashMap;
use std::sync::OnceLock;
#[cfg(not(target_arch = "wasm32"))]
use std::path::{Path, PathBuf};
use voltcad_core::{examples, iso, lessons::lessons, project::Project};

/// Tiles of card 01: example id (empty = a blank drawing) and title.
const TEMPLATES: [(&str, &str); 6] = [("", "Blank drawing"), ("dol", "DOL motor starter"), ("star_delta", "Star-delta starter"), ("fr", "Forward / reverse"), ("timer", "On-delay timer"), ("rc", "RC low-pass filter")];

/// Makers whose parts are in the built-in library, by the prefix of their component models. Names only, no logos.
const BRANDS: [(&str, &str, &str); 1] = [("Schneider Electric", "schneider-", "TeSys · Acti9 · Harmony")];

fn cached_example(id: &str) -> Option<&'static Project> {
    static CACHE: OnceLock<HashMap<&'static str, Project>> = OnceLock::new();
    let map = CACHE.get_or_init(|| {
        let mut m = HashMap::new();
        for (tid, _) in TEMPLATES {
            if !tid.is_empty()
                && let Some(p) = examples::by_id(tid)
            {
                m.insert(tid, p);
            }
        }
        m
    });
    map.get(id)
}

/// One registered library: its name, a line about it, how many entries it has and of what.
fn library_tile(ui: &mut Ui, width: f32, name: &str, line: &str, n: usize, what: &str) -> bool {
    let (r, resp) = hub::tile(ui, width, &format!("{name}: {n} {what}"));
    let r = r.shrink(M);
    let p = ui.painter_at(r);
    dots::text(&p, r.min, 4.0, &format!("{n:02}"), ink());
    p.text(r.right_top(), Align2::RIGHT_TOP, what.to_uppercase(), FontId::monospace(T_CAPTION), caption_ink());
    let sub = p.layout(line.to_string(), FontId::monospace(T_CAPTION), caption_ink(), r.width());
    let head = p.layout(name.to_uppercase(), FontId::monospace(T_BODY), ink(), r.width());
    let y = r.bottom() - sub.size().y;
    p.galley(pos2(r.left(), y - XS - head.size().y), head, ink());
    p.galley(pos2(r.left(), y), sub, caption_ink());
    resp.clicked()
}

#[cfg(not(target_arch = "wasm32"))]
/// The file's name and its folder, for a row of the recent list.
fn names(path: &str) -> (String, String) {
    let p = Path::new(path);
    let text = |s: Option<&std::ffi::OsStr>| s.map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    (text(p.file_stem()), text(p.parent().and_then(Path::file_name)))
}

impl VoltApp {
    pub(crate) fn home_cards(&mut self, ui: &mut Ui, narrow: bool) {
        hub::hero_with(ui, "VOLTCAD", &format!("Electrical CAD, wiring and simulation · v{}", env!("CARGO_PKG_VERSION")), |ui| {
            ui.add_space(M);
            ui.horizontal_wrapped(|ui| {
                if hub::pill_on(ui, "NEW PROJECT", true, true).clicked() {
                    self.new_project();
                }
                if hub::pill(ui, "OPEN PROJECT…", true).clicked() {
                    self.open();
                }
                if hub::pill(ui, "CONTINUE DRAWING", true).on_hover_text(&self.project.name).clicked() {
                    self.close_hub();
                }
            });
            ui.add_space(XS);
            ui.add(egui::Label::new(RichText::new(&self.status).monospace().size(T_CAPTION).color(caption_ink())).truncate());
        });
        ui.add_space(L);
        let aw = ui.available_width();
        let per_row = if aw < 460.0 { 1 } else if aw < 680.0 { 2 } else { 3 };
        hub::card_with(ui, 1, "Start a project", "Blank or from an example", |ui| {
            let w = hub::tile_width(ui, per_row);
            ui.spacing_mut().item_spacing = vec2(M, M);
            for row in TEMPLATES.chunks(per_row) {
                ui.horizontal(|ui| row.iter().for_each(|(id, title)| self.template_tile(ui, w, id, title)));
            }
        });
        ui.add_space(L);
        if narrow {
            hub::card(ui, 2, "Recent projects", |ui| self.recent_list(ui));
            ui.add_space(L);
        }
        hub::card_with(ui, if narrow { 3 } else { 2 }, "Registered libraries", "Ready to place and study", |ui| {
            let w = hub::tile_width(ui, per_row);
            ui.horizontal_wrapped(|ui| {
                ui.spacing_mut().item_spacing = vec2(M, M);
                for (name, prefix, line) in BRANDS {
                    let of: Vec<usize> = iso::models().iter().enumerate().filter(|(_, m)| m.id.starts_with(prefix)).map(|(k, _)| k).collect();
                    if library_tile(ui, w, name, line, of.len(), "parts") && let Some(&k) = of.first() {
                        self.open_study(k, 0.0);
                    }
                }
                for p in crate::library::packs() {
                    if library_tile(ui, w, &p.name, &format!("{} · {}", p.id, p.version), p.symbols, "symbols") {
                        self.open_libraries();
                    }
                }
            });
            ui.add_space(M);
            if hub::pill(ui, "MANAGE LIBRARIES", true).clicked() {
                self.open_libraries();
            }
        });
    }

    fn open_libraries(&mut self) {
        self.open_hub(HubKind::Settings);
        self.hub.tabs[1] = 3;
    }

    fn template_tile(&mut self, ui: &mut Ui, w: f32, id: &str, title: &str) {
        let (r, resp) = hub::tile(ui, w, &format!("New project: {title}"));
        let r = r.shrink(M);
        let p = ui.painter_at(r);
        p.text(r.left_bottom(), Align2::LEFT_BOTTOM, title.to_uppercase(), FontId::monospace(T_CAPTION), ink());
        let art = Rect::from_min_max(r.min, r.max - vec2(0.0, L));
        match cached_example(id) {
            Some(e) => draw_project(&p, art, e, None),
            None => dots::text(&p, art.center() - dots::size(5.0, "NEW") / 2.0, 5.0, "NEW", ink()),
        }
        if resp.clicked() {
            match cached_example(id) {
                Some(e) => {
                    self.replace(e.clone());
                }
                None => self.new_project(),
            }
        }
    }

    /// The side panel: recent projects and where learning stopped.
    pub(crate) fn home_side(&mut self, ui: &mut Ui) {
        let h = (ui.available_height() - 210.0).max(120.0);
        ui.label(RichText::new(if cfg!(target_arch = "wasm32") { "WORKSPACE PROJECTS" } else { "RECENT PROJECTS" }).monospace().size(T_HEAD));
        ui.add_space(S);
        egui::ScrollArea::vertical().id_salt("recent").max_height(h).auto_shrink([false, true]).show(ui, |ui| self.recent_list(ui));
        ui.add_space(L);
        ui.label(RichText::new("LEARNING").monospace().size(T_HEAD));
        ui.add_space(S);
        let done = |id: &str| self.settings.completed_lessons.iter().any(|x| x == id);
        let next = lessons().iter().position(|l| !done(&l.id)).unwrap_or(0);
        hub::progress(ui, lessons().iter().filter(|l| done(&l.id)).count(), lessons().len());
        ui.add_space(S);
        if let Some(l) = lessons().get(next) {
            hub::text(ui, RichText::new(format!("Next: {}", l.title)).monospace().size(T_BODY).color(ink()));
            if hub::pill(ui, "OPEN LESSON", true).clicked() {
                self.open_lesson(next);
            }
        }
    }

    /// The projects of the workspace, paginated and loaded on demand.
    #[cfg(target_arch = "wasm32")]
    fn recent_list(&mut self, ui: &mut Ui) {
        use crate::platform::web;
        web::ensure_projects_loaded();
        let items = web::projects();
        let loading = web::projects_loading();
        let total = web::projects_total();
        ui.horizontal_wrapped(|ui| {
            if hub::pill(ui, if loading { "LOADING..." } else { "REFRESH" }, !loading).clicked() {
                web::refresh_projects();
            }
            if total > 0 {
                ui.label(RichText::new(format!("{} / {total}", items.len())).monospace().size(T_CAPTION).color(caption_ink()));
            }
        });
        ui.add_space(XS);
        if items.is_empty() && loading {
            ui.label(RichText::new("LOADING PROJECTS…").monospace().size(T_BODY).color(caption_ink()));
            return;
        }
        if items.is_empty() {
            hub::empty(ui, "No projects in this workspace yet");
            return;
        }
        for p in items {
            let line = format!("{} · {}", p.when(), p.by);
            if hub::row(ui, Mark::Dot, &p.name, &line, false, false, &format!("Open {}", p.name)).clicked() {
                web::open_project(p.id);
            }
        }
        if web::projects_has_more() {
            ui.add_space(XS);
            if hub::pill(ui, if loading { "LOADING..." } else { "LOAD MORE" }, !loading).clicked() {
                web::load_more_projects();
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    fn recent_list(&mut self, ui: &mut Ui) {
        if self.settings.recent.is_empty() {
            hub::empty(ui, "No recent projects yet");
        }
        for path in self.settings.recent.clone() {
            let (name, folder) = names(&path);
            if hub::row(ui, Mark::Dot, &name, &folder, false, false, &format!("Open {name}")).on_hover_text(&path).clicked() {
                self.open_recent(path.into());
            }
        }
    }

    #[cfg(not(target_arch = "wasm32"))]
    /// Reopen a file from the list. The sandboxed app may have lost access to it since the last start, and
    /// the file may have moved: then the person picks it in the open dialog.
    fn open_recent(&mut self, path: PathBuf) {
        match std::fs::File::open(&path) {
            Ok(_) => self.open_file(path),
            Err(_) => {
                self.status = format!("{} can't be reached: pick the file to open it", names(&path.to_string_lossy()).0);
                self.open();
            }
        }
    }
}
