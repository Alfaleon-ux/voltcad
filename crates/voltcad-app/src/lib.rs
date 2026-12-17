//! VoltCAD's egui application, shared by the desktop binary and the web build.

pub mod app;
pub mod canvas;
pub mod dots;
pub mod feedback;
pub mod home;
pub mod hub;
pub mod hubs;
pub mod learning;
pub mod mascot;
pub mod packs;
pub mod platform;
pub use platform::menu as menubar;
pub mod scope;
pub mod settings;
pub mod theme;
pub mod troubleshoot;

// The UI-free parts live in voltcad-core; re-exported so `crate::project` etc. read naturally here.
pub use voltcad_core::{components, config, examples, export, geom, library, netlist, phase, project, sim, solver};

/// Browser entry (eframe::WebRunner on the `voltcad_canvas` element); web/public/app.js loads it after sign-in.
#[cfg(target_arch = "wasm32")]
pub mod web {
    use wasm_bindgen::JsCast;

    pub fn start() {
        if !crate::platform::web::host_allowed() {
            return;
        }
        wasm_bindgen_futures::spawn_local(async {
            let Some(canvas) = web_sys::window().and_then(|w| w.document()).and_then(|d| d.get_element_by_id("voltcad_canvas")).and_then(|e| e.dyn_into::<web_sys::HtmlCanvasElement>().ok()) else {
                return;
            };
            let _ = eframe::WebRunner::new()
                .start(
                    canvas,
                    eframe::WebOptions::default(),
                    Box::new(|cc| {
                        crate::app::apply_style(&cc.egui_ctx);
                        let mut a = crate::app::VoltApp::new(None);
                        if a.settings.drawn_by.is_empty() {
                            let dn = crate::platform::web::display_name();
                            if !dn.is_empty() {
                                a.settings.drawn_by = dn;
                            }
                        }
                        a.apply_settings(&cc.egui_ctx);
                        crate::platform::web::install(&cc.egui_ctx);
                        if crate::platform::web::public_slug().is_empty() {
                            a.open_hub(crate::hubs::HubKind::Home);
                        }
                        Ok(Box::new(a))
                    }),
                )
                .await;
        });
    }
}
