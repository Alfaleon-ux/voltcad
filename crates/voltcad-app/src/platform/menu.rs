//! The menus (File, Edit, View, Insert, Tools, Help) with the standard shortcuts, listed once in `menus`. macOS and
//! Windows show them in the native menu bar (muda), the web in the window's title row. Clicks become `Cmd`s.

use crate::components::{all_kinds, Category, Kind};
#[cfg(any(target_os = "macos", target_os = "windows"))]
use muda::{AboutMetadata, Menu, MenuEvent, MenuId, MenuItem, PredefinedMenuItem, Submenu};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Cmd {
    Quit,
    New,
    Open,
    Save,
    SaveAs,
    SaveRon,
    ExportPdf,
    ExportSvg,
    ExportBom,
    ExampleDol,
    ExampleRc,
    ExampleStarDelta,
    ExampleFwdRev,
    ExampleTimer,
    Undo,
    Redo,
    Cut,
    Copy,
    Paste,
    Duplicate,
    SelectAll,
    Delete,
    Rotate,
    MirrorX,
    MirrorY,
    ZoomIn,
    ZoomOut,
    Fit,
    Grid,
    Scope,
    Inspector,
    Phases,
    Insert(Kind),
    Text,
    AutoWire,
    Drc,
    Simulate,
    Stop,
    Netlist,
    Troubleshoot,
    DcOp,
    Transient,
    Home,
    Settings,
    LearningHub,
    Donate,
    FeedbackHub,
    Shortcuts,
    /// Collapse / expand a right-panel section (0 schematic, 1 components, 2 layers).
    Section(u8),
}

/// One line of a menu: text, shortcut and command, a separator, or a submenu.
enum Entry {
    Item(&'static str, &'static str, Cmd),
    Sep,
    Sub(&'static str, Vec<Entry>),
}

/// Every menu except the ones only a native menu bar has (VoltCAD, Window).
fn menus() -> &'static [(&'static str, Vec<Entry>)] {
    use Entry::{Item, Sep, Sub};
    static MENUS: std::sync::OnceLock<Vec<(&'static str, Vec<Entry>)>> = std::sync::OnceLock::new();
    MENUS.get_or_init(|| {
        let mut insert: Vec<Entry> = Category::ALL
            .into_iter()
            .map(|(cat, title)| Sub(title, all_kinds().into_iter().filter(|k| k.info().category == cat).map(|k| Item(k.info().name, "", Cmd::Insert(k))).collect()))
            .collect();
        insert.extend([Sep, Item("Text Note", "", Cmd::Text)]);
        vec![
            ("File", vec![
                Item("Home", "CmdOrCtrl+Shift+H", Cmd::Home),
                Sep,
                Item("New", "CmdOrCtrl+N", Cmd::New),
                Item("Open…", "CmdOrCtrl+O", Cmd::Open),
                Sep,
                Item("Save", "CmdOrCtrl+S", Cmd::Save),
                Item("Save As…", "CmdOrCtrl+Shift+S", Cmd::SaveAs),
                Item("Save As RON…", "", Cmd::SaveRon),
                Sep,
                Item("Export PDF…", "CmdOrCtrl+E", Cmd::ExportPdf),
                Item("Export SVG…", "", Cmd::ExportSvg),
                Item("Export BOM CSV…", "CmdOrCtrl+Shift+E", Cmd::ExportBom),
                Sep,
                Sub("Examples", vec![
                    Item("DOL 3-Phase Motor Starter", "", Cmd::ExampleDol),
                    Item("Star-Delta Starter (control)", "", Cmd::ExampleStarDelta),
                    Item("Forward / Reverse with Interlock", "", Cmd::ExampleFwdRev),
                    Item("On-Delay Timer", "", Cmd::ExampleTimer),
                    Item("RC Low-Pass Filter", "", Cmd::ExampleRc),
                ]),
            ]),
            ("Edit", vec![
                Item("Undo", "CmdOrCtrl+Z", Cmd::Undo),
                Item("Redo", "CmdOrCtrl+Shift+Z", Cmd::Redo),
                Sep,
                Item("Cut", "CmdOrCtrl+X", Cmd::Cut),
                Item("Copy", "CmdOrCtrl+C", Cmd::Copy),
                Item("Paste", "CmdOrCtrl+V", Cmd::Paste),
                Item("Duplicate", "CmdOrCtrl+D", Cmd::Duplicate),
                Item("Select All", "CmdOrCtrl+A", Cmd::SelectAll),
                Item("Delete", "", Cmd::Delete),
                Sep,
                Item("Rotate 90°", "", Cmd::Rotate),
                Item("Mirror X", "", Cmd::MirrorX),
                Item("Mirror Y", "", Cmd::MirrorY),
            ]),
            ("View", vec![
                Item("Zoom In", "CmdOrCtrl+Equal", Cmd::ZoomIn),
                Item("Zoom Out", "CmdOrCtrl+Minus", Cmd::ZoomOut),
                Item("Fit to Screen", "CmdOrCtrl+Digit0", Cmd::Fit),
                Sep,
                Item("Show Grid", "CmdOrCtrl+Quote", Cmd::Grid),
                Item("Show Oscilloscope", "CmdOrCtrl+Alt+O", Cmd::Scope),
                Item("Show Inspector", "CmdOrCtrl+Alt+I", Cmd::Inspector),
                Item("Phase Colours", "CmdOrCtrl+Alt+P", Cmd::Phases),
                Sep,
                Item("Toggle Schematic Panel", "CmdOrCtrl+Digit1", Cmd::Section(0)),
                Item("Toggle Components Panel", "CmdOrCtrl+Digit2", Cmd::Section(1)),
                Item("Toggle Layers Panel", "CmdOrCtrl+Digit3", Cmd::Section(2)),
            ]),
            ("Insert", insert),
            ("Tools", vec![
                Item("Auto-Wire", "", Cmd::AutoWire),
                Item("DRC Check", "CmdOrCtrl+Shift+D", Cmd::Drc),
                Sep,
                Item("Simulate", "CmdOrCtrl+R", Cmd::Simulate),
                Item("Stop Simulation", "CmdOrCtrl+Period", Cmd::Stop),
                Item("DC Operating Point", "", Cmd::DcOp),
                Item("Run Transient to Stop Time", "", Cmd::Transient),
                Sep,
                Item("Netlist", "CmdOrCtrl+Shift+L", Cmd::Netlist),
                Item("Troubleshoot (AI)", "", Cmd::Troubleshoot),
            ]),
            ("Help", vec![
                Item("Learning Hub", "CmdOrCtrl+L", Cmd::LearningHub),
                Item("Rate & Feedback…", "", Cmd::FeedbackHub),
                Item("Support VoltCAD…", "", Cmd::Donate),
                Item("VoltCAD Shortcuts", "", Cmd::Shortcuts),
            ]),
        ]
    })
}

/// "CmdOrCtrl+Shift+S" as egui's shortcut.
fn shortcut(accel: &str) -> Option<egui::KeyboardShortcut> {
    let mut m = egui::Modifiers::COMMAND;
    let key = accel.strip_prefix("CmdOrCtrl+")?.split('+').fold("", |_, part| {
        match part {
            "Shift" => m.shift = true,
            "Alt" => m.alt = true,
            _ => {}
        }
        part
    });
    Some(egui::KeyboardShortcut::new(m, egui::Key::from_name(key)?))
}

/// The menus inside the window, for platforms without a native menu bar. The command clicked, if any.
pub fn draw(ui: &mut egui::Ui) -> Option<Cmd> {
    fn entries(ui: &mut egui::Ui, list: &[Entry], hit: &mut Option<Cmd>) {
        egui::ScrollArea::vertical().show(ui, |ui| {
            for e in list {
                match e {
                    Entry::Sep => drop(ui.separator()),
                    Entry::Sub(title, list) => drop(ui.menu_button(*title, |ui| entries(ui, list, hit))),
                    Entry::Item(text, accel, cmd) => {
                        let keys = shortcut(accel).map(|s| ui.ctx().format_shortcut(&s)).unwrap_or_default();
                        if ui.add(egui::Button::new(*text).shortcut_text(keys)).clicked() {
                            *hit = Some(*cmd);
                            ui.close();
                        }
                    }
                }
            }
        });
    }
    let mut hit = None;
    egui::MenuBar::new().ui(ui, |ui| {
        for (title, list) in menus() {
            ui.menu_button(*title, |ui| entries(ui, list, &mut hit));
        }
    });
    hit
}

/// The menu shortcuts pressed this frame, for platforms without a native menu bar.
pub fn pressed(ctx: &egui::Context) -> Vec<Cmd> {
    let typing = ctx.egui_wants_keyboard_input();
    // Cut, copy and paste arrive as events of their own.
    let mut out: Vec<Cmd> = ctx.input(|i| {
        let clip = |e: &egui::Event| match e {
            egui::Event::Cut => Some(Cmd::Cut),
            egui::Event::Copy => Some(Cmd::Copy),
            egui::Event::Paste(_) => Some(Cmd::Paste),
            _ => None,
        };
        i.events.iter().filter(|_| !typing).filter_map(clip).collect()
    });
    for (_, list) in menus() {
        for e in list {
            let Entry::Item(_, accel, cmd) = e else { continue };
            // A text field keeps its own editing keys.
            if matches!(cmd, Cmd::Cut | Cmd::Copy | Cmd::Paste) || typing && matches!(cmd, Cmd::SelectAll | Cmd::Undo | Cmd::Redo | Cmd::Duplicate) {
                continue;
            }
            // Exact modifiers: ⌘S must not also answer to ⇧⌘S.
            if let Some(s) = shortcut(accel)
                && ctx.input_mut(|i| i.modifiers.shift == s.modifiers.shift && i.modifiers.alt == s.modifiers.alt && i.consume_shortcut(&s)) {
                    out.push(*cmd);
                }
        }
    }
    out
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn append(sub: &Submenu, e: &Entry, items: &mut Vec<(MenuId, Cmd)>) {
    let _ = match e {
        Entry::Sep => sub.append(&PredefinedMenuItem::separator()),
        Entry::Sub(title, list) => sub.append(&submenu(title, list, items)),
        Entry::Item(text, accel, cmd) => {
            let item = MenuItem::new(text, true, if accel.is_empty() { None } else { accel.parse().ok() });
            items.push((item.id().clone(), *cmd));
            sub.append(&item)
        }
    };
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
fn submenu(title: &str, list: &[Entry], items: &mut Vec<(MenuId, Cmd)>) -> Submenu {
    let sub = Submenu::new(title, true);
    list.iter().for_each(|e| append(&sub, e, items));
    sub
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
pub struct MenuBar {
    _menu: Menu,
    items: Vec<(MenuId, Cmd)>,
}

#[cfg(any(target_os = "macos", target_os = "windows"))]
impl MenuBar {
    /// Build the menu bar and hand it to NSApp. Call once the event loop exists (eframe's app creator).
    pub fn install() -> Self {
        let menu = Menu::new();
        let mut items = Vec::new();
        let sep = |sub: &Submenu| {
            let _ = sub.append(&PredefinedMenuItem::separator());
        };

        let app = Submenu::new("VoltCAD", true);
        let about = AboutMetadata { name: Some("VoltCAD".into()), version: Some(env!("CARGO_PKG_VERSION").into()), ..Default::default() };
        let _ = app.append(&PredefinedMenuItem::about(None, Some(about)));
        sep(&app);
        append(&app, &Entry::Item("Settings…", "CmdOrCtrl+,", Cmd::Settings), &mut items);
        sep(&app);
        let _ = app.append(&PredefinedMenuItem::services(None));
        sep(&app);
        let _ = app.append(&PredefinedMenuItem::hide(None));
        let _ = app.append(&PredefinedMenuItem::hide_others(None));
        let _ = app.append(&PredefinedMenuItem::show_all(None));
        sep(&app);
        // Not the predefined item: that one ends the app without asking about unsaved changes.
        append(&app, &Entry::Item("Quit VoltCAD", "CmdOrCtrl+Q", Cmd::Quit), &mut items);

        let mut subs = vec![app];
        subs.extend(menus().iter().map(|(title, list)| submenu(title, list, &mut items)));
        let window = Submenu::new("Window", true);
        let _ = window.append(&PredefinedMenuItem::minimize(None));
        let _ = window.append(&PredefinedMenuItem::maximize(None));
        let _ = window.append(&PredefinedMenuItem::fullscreen(None));
        sep(&window);
        let _ = window.append(&PredefinedMenuItem::bring_all_to_front(None));

        // Help stays last.
        subs.insert(subs.len() - 1, window);

        for sub in &subs {
            let _ = menu.append(sub);
        }
        #[cfg(target_os = "macos")]
        {
            menu.init_for_nsapp();
            if let [.., window, help] = &subs[..] {
                window.set_as_windows_menu_for_nsapp();
                help.set_as_help_menu_for_nsapp();
            }
        }
        Self { _menu: menu, items }
    }

    /// Commands clicked since the last frame.
    pub fn poll(&self) -> Vec<Cmd> {
        let mut out = Vec::new();
        while let Ok(e) = MenuEvent::receiver().try_recv() {
            if let Some((_, c)) = self.items.iter().find(|(id, _)| *id == e.id) {
                out.push(*c);
            }
        }
        out
    }
}

/// Web and other targets: no native menu bar, see `draw` and `pressed`.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub struct MenuBar;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl MenuBar {
    pub fn install() -> Self {
        MenuBar
    }
    pub fn poll(&self) -> Vec<Cmd> {
        Vec::new()
    }
}
