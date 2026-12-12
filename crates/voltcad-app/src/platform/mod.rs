//! Everything that differs between macOS, Windows and the web lives here: file dialogs, opening URLs and
//! folders, HTTP, and the menu bar. The rest of the app calls `platform::get()` and stays the same.

pub mod menu;

#[cfg(not(target_arch = "wasm32"))]
mod desktop;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(target_arch = "wasm32")]
mod web;
#[cfg(target_os = "windows")]
mod windows;

use std::path::PathBuf;

pub trait Platform: Sync {
    /// Ask for a file to open. `None` if cancelled or not available (web, for now).
    fn pick_open(&self, desc: &str, exts: &[&str]) -> Option<PathBuf>;
    /// Ask where to save, suggesting `name`.
    fn pick_save(&self, desc: &str, exts: &[&str], name: &str) -> Option<PathBuf>;
    /// Open a URL (http, mailto) or a local folder with the system's handler.
    fn open_url(&self, url: &str) -> bool;
    /// POST JSON over HTTPS and return the JSON reply.
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &serde_json::Value) -> Result<serde_json::Value, String>;
    /// Whether menus come from the OS (macOS, Windows) rather than an in-window egui menu.
    fn native_menu(&self) -> bool;
}

/// The platform this build runs on.
pub fn get() -> &'static dyn Platform {
    #[cfg(target_os = "macos")]
    return &macos::MacOs;
    #[cfg(target_os = "windows")]
    return &windows::Windows;
    #[cfg(target_arch = "wasm32")]
    return &web::Web;
    #[cfg(not(any(target_os = "macos", target_os = "windows", target_arch = "wasm32")))]
    return &desktop::Generic;
}
