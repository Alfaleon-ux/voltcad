//! Web (prepared, not shipped yet). File open/save and HTTP are stubs for now; links open in a new tab.

use super::Platform;
use std::path::PathBuf;

pub struct Web;

impl Platform for Web {
    fn pick_open(&self, _desc: &str, _exts: &[&str]) -> Option<PathBuf> {
        None // shortcut: no file access on the web yet; upgrade with an <input type=file> bridge.
    }
    fn pick_save(&self, _desc: &str, _exts: &[&str], _name: &str) -> Option<PathBuf> {
        None // shortcut: no downloads yet; upgrade with a Blob + <a download> bridge.
    }
    fn ask_unsaved(&self, _name: &str) -> Option<bool> {
        Some(false) // shortcut: nothing can be saved on the web yet, so there is nothing to ask.
    }
    fn open_url(&self, url: &str) -> bool {
        web_sys::window().and_then(|w| w.open_with_url_and_target(url, "_blank").ok()).is_some()
    }
    fn post_json(&self, _url: &str, _headers: &[(&str, &str)], _body: &serde_json::Value) -> Result<serde_json::Value, String> {
        Err("not available in the web version yet".into())
    }
    fn get_text(&self, _url: &str) -> Result<String, String> {
        Err("not available in the web version yet".into())
    }
    fn native_menu(&self) -> bool {
        false
    }
}
