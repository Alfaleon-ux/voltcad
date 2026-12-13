//! Everything that differs between macOS, Windows and the web lives here: file dialogs, opening URLs and
//! folders, HTTP, and the menu bar. The rest of the app calls `platform::get()` and stays the same.

pub mod menu;

#[cfg(not(target_arch = "wasm32"))]
mod desktop;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_arch = "wasm32")]
pub mod web;
#[cfg(target_os = "windows")]
mod windows;

use std::path::PathBuf;

/// Where the app keeps its own files, for texts that say so.
pub const HERE: &str = if cfg!(target_arch = "wasm32") { "in this browser" } else { "on this Mac" };

pub trait Platform: Sync {
    /// Ask for a file to open. `None` if cancelled, and always on the web (see `web::Event::Opened`).
    fn pick_open(&self, desc: &str, exts: &[&str]) -> Option<PathBuf>;
    /// Ask where to save, suggesting `name`.
    fn pick_save(&self, desc: &str, exts: &[&str], name: &str) -> Option<PathBuf>;
    /// Ask what to do with unsaved changes to `name`: save (true), drop them (false) or cancel (None).
    fn ask_unsaved(&self, name: &str) -> Option<bool>;
    /// Open a URL (http, mailto) or a local folder with the system's handler.
    fn open_url(&self, url: &str) -> bool;
    /// POST JSON over HTTPS and return the JSON reply.
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &serde_json::Value) -> Result<serde_json::Value, String>;
    /// GET a text file over HTTPS (status 200 only, at most `settings::MAX_OPEN_BYTES`).
    fn get_text(&self, url: &str) -> Result<String, String>;
    /// Whether menus come from the OS (macOS, Windows) rather than an in-window egui menu.
    fn native_menu(&self) -> bool;
}

/// The platform this build runs on.
pub fn get() -> &'static dyn Platform {
    #[cfg(test)]
    return &Inert;
    #[cfg(not(test))]
    real()
}

#[cfg_attr(test, allow(dead_code))]
fn real() -> &'static dyn Platform {
    #[cfg(target_os = "macos")]
    return &macos::MacOs;
    #[cfg(target_os = "windows")]
    return &windows::Windows;
    #[cfg(target_arch = "wasm32")]
    return &web::Web;
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_arch = "wasm32")))]
    return &desktop::Generic;
}

/// Tests never open a dialog, a browser or a connection.
#[cfg(test)]
struct Inert;

#[cfg(test)]
impl Platform for Inert {
    fn pick_open(&self, _: &str, _: &[&str]) -> Option<PathBuf> {
        None
    }
    fn pick_save(&self, _: &str, _: &[&str], _: &str) -> Option<PathBuf> {
        None
    }
    fn ask_unsaved(&self, _: &str) -> Option<bool> {
        Some(false)
    }
    fn open_url(&self, _: &str) -> bool {
        true
    }
    fn post_json(&self, _: &str, _: &[(&str, &str)], _: &serde_json::Value) -> Result<serde_json::Value, String> {
        Err("offline".into())
    }
    fn get_text(&self, _: &str) -> Result<String, String> {
        Err("offline".into())
    }
    fn native_menu(&self) -> bool {
        false
    }
}
