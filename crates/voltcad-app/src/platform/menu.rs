//! Native menu bar (via muda; macOS now, Windows later): VoltCAD, File, Edit, View, Insert, Tools, Window, Help with the
//! standard shortcuts. Menu clicks arrive as `Cmd`s that the app handles each frame.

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
        let mut add = |sub: &Submenu, text: &str, accel: &str, cmd: Cmd| {
            let item = MenuItem::new(text, true, if accel.is_empty() { None } else { accel.parse().ok() });
            items.push((item.id().clone(), cmd));
            let _ = sub.append(&item);
        };
        let sep = |sub: &Submenu| {
            let _ = sub.append(&PredefinedMenuItem::separator());
        };

        let app = Submenu::new("VoltCAD", true);
        let about = AboutMetadata { name: Some("VoltCAD".into()), version: Some(env!("CARGO_PKG_VERSION").into()), ..Default::default() };
        let _ = app.append(&PredefinedMenuItem::about(None, Some(about)));
        sep(&app);
        add(&app, "Settings…", "CmdOrCtrl+,", Cmd::Settings);
        sep(&app);
        let _ = app.append(&PredefinedMenuItem::services(None));
        sep(&app);
        let _ = app.append(&PredefinedMenuItem::hide(None));
        let _ = app.append(&PredefinedMenuItem::hide_others(None));
        let _ = app.append(&PredefinedMenuItem::show_all(None));
        sep(&app);
        // Not the predefined item: that one ends the app without asking about unsaved changes.
        add(&app, "Quit VoltCAD", "CmdOrCtrl+Q", Cmd::Quit);

        let file = Submenu::new("File", true);
        add(&file, "Home", "CmdOrCtrl+Shift+H", Cmd::Home);
        sep(&file);
        add(&file, "New", "CmdOrCtrl+N", Cmd::New);
        add(&file, "Open…", "CmdOrCtrl+O", Cmd::Open);
        sep(&file);
        add(&file, "Save", "CmdOrCtrl+S", Cmd::Save);
        add(&file, "Save As…", "CmdOrCtrl+Shift+S", Cmd::SaveAs);
        add(&file, "Save As RON…", "", Cmd::SaveRon);
        sep(&file);
        add(&file, "Export PDF…", "CmdOrCtrl+E", Cmd::ExportPdf);
        add(&file, "Export SVG…", "", Cmd::ExportSvg);
        add(&file, "Export BOM CSV…", "CmdOrCtrl+Shift+E", Cmd::ExportBom);
        sep(&file);
        let examples = Submenu::new("Examples", true);
        add(&examples, "DOL 3-Phase Motor Starter", "", Cmd::ExampleDol);
        add(&examples, "Star-Delta Starter (control)", "", Cmd::ExampleStarDelta);
        add(&examples, "Forward / Reverse with Interlock", "", Cmd::ExampleFwdRev);
        add(&examples, "On-Delay Timer", "", Cmd::ExampleTimer);
        add(&examples, "RC Low-Pass Filter", "", Cmd::ExampleRc);
        let _ = file.append(&examples);

        let edit = Submenu::new("Edit", true);
        add(&edit, "Undo", "CmdOrCtrl+Z", Cmd::Undo);
        add(&edit, "Redo", "CmdOrCtrl+Shift+Z", Cmd::Redo);
        sep(&edit);
        add(&edit, "Cut", "CmdOrCtrl+X", Cmd::Cut);
        add(&edit, "Copy", "CmdOrCtrl+C", Cmd::Copy);
        add(&edit, "Paste", "CmdOrCtrl+V", Cmd::Paste);
        add(&edit, "Duplicate", "CmdOrCtrl+D", Cmd::Duplicate);
        add(&edit, "Select All", "CmdOrCtrl+A", Cmd::SelectAll);
        add(&edit, "Delete", "", Cmd::Delete);
        sep(&edit);
        add(&edit, "Rotate 90°", "", Cmd::Rotate);
        add(&edit, "Mirror X", "", Cmd::MirrorX);
        add(&edit, "Mirror Y", "", Cmd::MirrorY);

        let view = Submenu::new("View", true);
        add(&view, "Zoom In", "CmdOrCtrl+Equal", Cmd::ZoomIn);
        add(&view, "Zoom Out", "CmdOrCtrl+Minus", Cmd::ZoomOut);
        add(&view, "Fit to Screen", "CmdOrCtrl+Digit0", Cmd::Fit);
        sep(&view);
        add(&view, "Show Grid", "CmdOrCtrl+Quote", Cmd::Grid);
        add(&view, "Show Oscilloscope", "CmdOrCtrl+Alt+O", Cmd::Scope);
        add(&view, "Show Inspector", "CmdOrCtrl+Alt+I", Cmd::Inspector);
        add(&view, "Phase Colours", "CmdOrCtrl+Alt+P", Cmd::Phases);
        sep(&view);
        add(&view, "Toggle Schematic Panel", "CmdOrCtrl+Digit1", Cmd::Section(0));
        add(&view, "Toggle Components Panel", "CmdOrCtrl+Digit2", Cmd::Section(1));
        add(&view, "Toggle Layers Panel", "CmdOrCtrl+Digit3", Cmd::Section(2));

        let insert = Submenu::new("Insert", true);
        for (cat, title) in Category::ALL {
            let sub = Submenu::new(title, true);
            for kind in all_kinds().into_iter().filter(|k| k.info().category == cat) {
                add(&sub, kind.info().name, "", Cmd::Insert(kind));
            }
            let _ = insert.append(&sub);
        }
        sep(&insert);
        add(&insert, "Text Note", "", Cmd::Text);

        let tools = Submenu::new("Tools", true);
        add(&tools, "Auto-Wire", "", Cmd::AutoWire);
        add(&tools, "DRC Check", "CmdOrCtrl+Shift+D", Cmd::Drc);
        sep(&tools);
        add(&tools, "Simulate", "CmdOrCtrl+R", Cmd::Simulate);
        add(&tools, "Stop Simulation", "CmdOrCtrl+Period", Cmd::Stop);
        add(&tools, "DC Operating Point", "", Cmd::DcOp);
        add(&tools, "Run Transient to Stop Time", "", Cmd::Transient);
        sep(&tools);
        add(&tools, "Netlist", "CmdOrCtrl+Shift+L", Cmd::Netlist);
        add(&tools, "Troubleshoot (AI)", "", Cmd::Troubleshoot);

        let window = Submenu::new("Window", true);
        let _ = window.append(&PredefinedMenuItem::minimize(None));
        let _ = window.append(&PredefinedMenuItem::maximize(None));
        let _ = window.append(&PredefinedMenuItem::fullscreen(None));
        sep(&window);
        let _ = window.append(&PredefinedMenuItem::bring_all_to_front(None));

        let help = Submenu::new("Help", true);
        add(&help, "Learning Hub", "CmdOrCtrl+L", Cmd::LearningHub);
        add(&help, "Rate & Feedback…", "", Cmd::FeedbackHub);
        add(&help, "Support VoltCAD…", "", Cmd::Donate);
        add(&help, "VoltCAD Shortcuts", "", Cmd::Shortcuts);

        for sub in [&app, &file, &edit, &view, &insert, &tools, &window, &help] {
            let _ = menu.append(sub);
        }
        #[cfg(target_os = "macos")]
        {
            menu.init_for_nsapp();
            window.set_as_windows_menu_for_nsapp();
            help.set_as_help_menu_for_nsapp();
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

/// Web and other targets: no native menu bar (the web build will draw an in-window menu).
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
