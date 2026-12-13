//! macOS: native dialogs, `/usr/bin/open` for URLs and folders, the muda menu bar in the system menu.

use super::{desktop, Platform};
use std::path::PathBuf;

pub struct MacOs;

impl Platform for MacOs {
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
        // Passed as one argument, never through a shell.
        std::process::Command::new("/usr/bin/open").arg(url).spawn().is_ok()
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
