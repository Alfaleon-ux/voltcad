//! Shared desktop pieces (macOS, Windows, Linux): native file dialogs (rfd) and HTTPS (ureq, rustls).

use std::path::PathBuf;

pub fn pick_open(desc: &str, exts: &[&str]) -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter(desc, exts).pick_file()
}

pub fn pick_save(desc: &str, exts: &[&str], name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter(desc, exts).set_file_name(name).save_file()
}

pub fn post_json(url: &str, headers: &[(&str, &str)], body: &serde_json::Value) -> Result<serde_json::Value, String> {
    if !url.starts_with("https://") {
        return Err("only HTTPS is allowed".into());
    }
    let mut req = ureq::post(url);
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let mut resp = req.send_json(body).map_err(|e| format!("Request failed: {e}"))?;
    resp.body_mut().read_json().map_err(|e| format!("Bad reply: {e}"))
}

/// Linux and other desktops: rfd and ureq, `xdg-open` for URLs.
#[cfg(not(any(target_os = "macos", target_os = "windows")))]
pub struct Generic;

#[cfg(not(any(target_os = "macos", target_os = "windows")))]
impl super::Platform for Generic {
    fn pick_open(&self, desc: &str, exts: &[&str]) -> Option<PathBuf> {
        pick_open(desc, exts)
    }
    fn pick_save(&self, desc: &str, exts: &[&str], name: &str) -> Option<PathBuf> {
        pick_save(desc, exts, name)
    }
    fn open_url(&self, url: &str) -> bool {
        std::process::Command::new("xdg-open").arg(url).spawn().is_ok()
    }
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &serde_json::Value) -> Result<serde_json::Value, String> {
        post_json(url, headers, body)
    }
    fn native_menu(&self) -> bool {
        false
    }
}
