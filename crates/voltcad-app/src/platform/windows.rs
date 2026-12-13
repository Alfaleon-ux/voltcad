//! Windows (prepared, not shipped yet): native dialogs and HTTPS as on macOS; URLs open through
//! `explorer.exe`. The muda menu is built but still needs `init_for_hwnd` on the window (to do).

use super::{desktop, Platform};
use std::path::PathBuf;

pub struct Windows;

impl Platform for Windows {
    fn pick_open(&self, desc: &str, exts: &[&str]) -> Option<PathBuf> {
        desktop::pick_open(desc, exts)
    }
    fn pick_save(&self, desc: &str, exts: &[&str], name: &str) -> Option<PathBuf> {
        desktop::pick_save(desc, exts, name)
    }
    fn ask_unsaved(&self, name: &str) -> Option<bool> {
        desktop::ask_unsaved(name)
    }
    fn open_url(&self, url: &str) -> bool {
        std::process::Command::new("explorer.exe").arg(url).spawn().is_ok()
    }
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &serde_json::Value) -> Result<serde_json::Value, String> {
        desktop::post_json(url, headers, body)
    }
    fn get_text(&self, url: &str) -> Result<String, String> {
        desktop::get_text(url)
    }
    fn native_menu(&self) -> bool {
        true
    }
}
