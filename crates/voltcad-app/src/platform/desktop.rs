//! Shared desktop pieces (macOS, Windows, Linux): native file dialogs (rfd) and HTTPS (ureq, rustls).

use std::path::PathBuf;

pub fn pick_open(desc: &str, exts: &[&str]) -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter(desc, exts).pick_file()
}

pub fn pick_save(desc: &str, exts: &[&str], name: &str) -> Option<PathBuf> {
    rfd::FileDialog::new().add_filter(desc, exts).set_file_name(name).save_file()
}

pub fn ask_unsaved(name: &str) -> Option<bool> {
    use rfd::{MessageButtons, MessageDialog, MessageDialogResult, MessageLevel};
    let (save, drop) = ("Save", "Don't Save");
    let r = MessageDialog::new()
        .set_level(MessageLevel::Warning)
        .set_title("Save changes?")
        .set_description(format!("\"{name}\" has changes that are not saved. They are lost if you don't save them."))
        .set_buttons(MessageButtons::YesNoCancelCustom(save.into(), drop.into(), "Cancel".into()))
        .show();
    match r {
        MessageDialogResult::Yes => Some(true),
        MessageDialogResult::No => Some(false),
        MessageDialogResult::Custom(b) if b == save => Some(true),
        MessageDialogResult::Custom(b) if b == drop => Some(false),
        _ => None,
    }
}

pub fn post_json(url: &str, headers: &[(&str, &str)], body: &serde_json::Value) -> Result<serde_json::Value, String> {
    if !url.starts_with("https://") {
        return Err("only HTTPS is allowed".into());
    }
    // No redirects: the API key in the headers must not travel to another host. The limit ends a dead connection.
    let mut req = ureq::post(url).config().max_redirects(0).timeout_global(Some(std::time::Duration::from_secs(120))).build();
    for (k, v) in headers {
        req = req.header(*k, *v);
    }
    let mut resp = req.send_json(body).map_err(|e| format!("Request failed: {e}"))?;
    resp.body_mut().read_json().map_err(|e| format!("Bad reply: {e}"))
}

pub fn get_text(url: &str) -> Result<String, String> {
    if !url.starts_with("https://") {
        return Err("only HTTPS is allowed".into());
    }
    let mut resp = ureq::get(url)
        .config()
        .max_redirects(0)
        .timeout_global(Some(std::time::Duration::from_secs(30)))
        // A status other than 200 (a redirect, an error page) is an error, not content.
        .http_status_as_error(false)
        .build()
        .call()
        .map_err(|e| format!("Request failed: {e}"))?;
    if resp.status() != 200 {
        return Err(format!("Server answered {}", resp.status()));
    }
    resp.body_mut().with_config().limit(crate::settings::MAX_OPEN_BYTES).read_to_string().map_err(|e| format!("Bad reply: {e}"))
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
    fn ask_unsaved(&self, name: &str) -> Option<bool> {
        ask_unsaved(name)
    }
    fn open_url(&self, url: &str) -> bool {
        std::process::Command::new("xdg-open").arg(url).spawn().is_ok()
    }
    fn post_json(&self, url: &str, headers: &[(&str, &str)], body: &serde_json::Value) -> Result<serde_json::Value, String> {
        post_json(url, headers, body)
    }
    fn get_text(&self, url: &str) -> Result<String, String> {
        get_text(url)
    }
    fn native_menu(&self) -> bool {
        false
    }
}
