//! Desktop entry point (macOS now, Windows later). The web entry lives in `lib.rs` (`web::start`).

#[cfg(not(target_arch = "wasm32"))]
fn main() -> eframe::Result {
    let args: Vec<String> = std::env::args().collect();
    let screenshot = args.iter().position(|a| a == "--screenshot").and_then(|i| args.get(i + 1)).map(std::path::PathBuf::from);
    let dark_preview = args.iter().any(|a| a == "--dark");
    let light_preview = args.iter().any(|a| a == "--light");
    let value = |flag: &str| args.iter().position(|a| a == flag).and_then(|i| args.get(i + 1));
    // --study <model id> [--explode 0..1]: open a component study. --size 1000x800: the window's size.
    let study = value("--study").cloned();
    // --lesson <id>: open the Learning hub on that lesson's page.
    let lesson = value("--lesson").cloned();
    let explode: f32 = value("--explode").and_then(|v| v.parse().ok()).unwrap_or(0.0);
    let size = value("--size").and_then(|v| v.split_once('x')).and_then(|(w, h)| Some([w.parse().ok()?, h.parse().ok()?])).unwrap_or([1600.0f32, 900.0]);
    let select = value("--select").cloned();
    let play = args.iter().any(|a| a == "--play");
    let hub = args.iter().position(|a| a == "--hub").and_then(|i| args.get(i + 1)).cloned();
    // A project passed on the command line (Windows double-click, `open VoltCAD.app --args file.voltcad`).
    let file = args.iter().skip(1).enumerate().find(|(k, a)| !a.starts_with("--") && (*k == 0 || !matches!(args[*k].as_str(), "--screenshot" | "--icons" | "--hub" | "--study" | "--lesson" | "--explode" | "--size" | "--select")) && [".voltcad", ".json", ".ron"].iter().any(|e| a.to_lowercase().ends_with(e))).map(|(_, a)| std::path::PathBuf::from(a));
    // --icons <folder>: write the Voltå icon PNGs (used by scripts/make-icons.sh), then quit.
    if let Some(dir) = args.iter().position(|a| a == "--icons").and_then(|i| args.get(i + 1)) {
        for size in [16u32, 32, 64, 128, 256, 512, 1024] {
            let path = std::path::Path::new(dir).join(format!("icon_{size}.png"));
            let img = egui::ColorImage::from_rgba_unmultiplied([size as usize, size as usize], &voltcad_app::mascot::icon_rgba(size));
            if !voltcad_app::app::save_png_rgba(&path, &img) {
                eprintln!("could not write {}", path.display());
                std::process::exit(1);
            }
        }
        return Ok(());
    }
    let mut viewport = egui::ViewportBuilder::default()
        .with_title("VoltCAD")
        .with_icon(egui::IconData { rgba: voltcad_app::mascot::icon_rgba(256), width: 256, height: 256 })
        .with_inner_size(size)
        .with_min_inner_size([960.0, 640.0])
        // Our own centred title row replaces the native title bar (the window buttons stay).
        .with_fullsize_content_view(true)
        .with_titlebar_shown(false)
        .with_title_shown(false);
    let mut options = eframe::NativeOptions::default();
    if screenshot.is_some() {
        // Open quietly in the background so an automated check never steals focus.
        viewport = viewport.with_active(false);
        #[cfg(target_os = "windows")]
        {
            viewport = viewport.with_window_level(egui::WindowLevel::AlwaysOnBottom);
        }
        #[cfg(target_os = "macos")]
        {
            options.event_loop_builder = Some(Box::new(|b| {
                use winit::platform::macos::EventLoopBuilderExtMacOS;
                b.with_activate_ignoring_other_apps(false);
            }));
        }
    }
    options.viewport = viewport;
    // Started plainly: the home screen.
    let home = screenshot.is_none() && file.is_none() && hub.is_none() && study.is_none() && lesson.is_none();
    let hub = hub.or(home.then(|| "home".into()));
    eframe::run_native("VoltCAD", options, Box::new(move |cc| {
        voltcad_app::app::apply_style(&cc.egui_ctx);
        let mut a = voltcad_app::app::VoltApp::new(screenshot);
        a.install_menu();
        a.apply_settings(&cc.egui_ctx);
        if let Some(f) = file {
            a.open_file(f);
        }
        // --hub home|learning|glossary|quiz|settings|feedback|donate: open a hub (for screenshots and links).
        if let Some(h) = hub {
            use voltcad_app::hubs::HubKind::*;
            let k = match h.as_str() {
                "home" => Some(Home),
                "settings" => Some(Settings),
                "feedback" => Some(Feedback),
                "donate" => Some(Donate),
                "learning" | "glossary" | "quiz" => Some(Learning),
                _ => None,
            };
            if let Some(k) = k {
                a.open_hub(k);
                a.show_learn_view(&h);
            }
        }
        if let Some(k) = study.and_then(|id| voltcad_core::iso::find(&id)) {
            a.open_study(k, explode);
        }
        if let Some(i) = lesson.and_then(|id| voltcad_core::lessons::lessons().iter().position(|l| l.id == id)) {
            a.open_lesson(i);
        }
        // --select <tag>: select a part, so its settings are in view (for screenshots).
        if let Some(tag) = select {
            a.select_tag(&tag);
        }
        // --play: start the simulation (for screenshots).
        if play {
            a.play();
        }
        if light_preview || dark_preview {
            a.preview_theme(light_preview); // --light / --dark: preview a theme without touching saved settings
            voltcad_app::app::apply_style(&cc.egui_ctx);
        }
        Ok(Box::new(a))
    }))
}

/// Web build (prepared, not shipped): Trunk loads this; `index.html` provides the canvas.
#[cfg(target_arch = "wasm32")]
fn main() {
    voltcad_app::web::start();
}
