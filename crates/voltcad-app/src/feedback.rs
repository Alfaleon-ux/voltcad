//! Rating & feedback: saved only on this Mac; shared only when the person ticks consent and presses Send,
//! which opens a draft in their own mail app. Nothing is sent automatically and nothing is tracked.

use serde::Serialize;
use std::path::PathBuf;

pub const CATEGORIES: [&str; 5] = ["Bug", "Idea", "Symbol request", "Learning content", "Other"];
pub const MAX_TEXT: usize = 5000;

#[derive(Default)]
pub struct Feedback {
    pub open: bool,
    pub stars: u8,
    pub category: usize,
    pub text: String,
    pub email: String,
    /// Put a copy of the drawing (only the drawing, not the window) beside it.
    pub drawing: bool,
    pub consent: bool,
    pub status: String,
}

#[derive(Serialize)]
struct Record<'a> {
    stars: u8,
    category: &'a str,
    text: &'a str,
    email: Option<&'a str>,
    app_version: &'a str,
    drawing: Option<String>,
}

/// Empty is fine (email is optional); otherwise a plain local@domain.tld shape, no spaces, sane length.
pub fn email_ok(e: &str) -> bool {
    let e = e.trim();
    if e.is_empty() {
        return true;
    }
    let Some((local, domain)) = e.split_once('@') else { return false };
    e.len() <= 254 && !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.') && !e.contains(char::is_whitespace) && !domain.contains('@')
}

impl Feedback {
    pub fn valid(&self) -> Result<(), &'static str> {
        if !(1..=5).contains(&self.stars) {
            return Err("Choose a rating from 1 to 5 stars.");
        }
        if self.text.trim().is_empty() {
            return Err("Write a few words about your feedback.");
        }
        if !email_ok(&self.email) {
            return Err("The email address doesn't look right (or leave it empty).");
        }
        Ok(())
    }

    /// Folder for one saved item: ~/Library/Application Support/VoltCAD/feedback/<stamp>/.
    pub fn new_dir() -> Option<PathBuf> {
        let stamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0);
        crate::settings::app_dir().map(|d| d.join("feedback").join(stamp.to_string()))
    }

    /// Locally saved feedback, newest first: (folder name, "★★★★ Category: first line").
    pub fn previous() -> Vec<(String, String)> {
        let Some(dir) = crate::settings::app_dir().map(|d| d.join("feedback")) else { return Vec::new() };
        let Ok(rd) = std::fs::read_dir(&dir) else { return Vec::new() };
        let mut out: Vec<(String, String)> = rd
            .filter_map(|e| e.ok())
            .filter_map(|e| {
                let text = crate::settings::read_limited(&e.path().join("feedback.json")).ok()?;
                let v: serde_json::Value = serde_json::from_str(&text).ok()?;
                let stars = v["stars"].as_u64().unwrap_or(0) as usize;
                let first = v["text"].as_str().unwrap_or("").lines().next().unwrap_or("").chars().take(80).collect::<String>();
                Some((e.file_name().to_string_lossy().into_owned(), format!("{} {}: {first}", "★".repeat(stars.min(5)), v["category"].as_str().unwrap_or(""))))
            })
            .collect();
        out.sort_by(|a, b| b.0.cmp(&a.0));
        out.truncate(50);
        out
    }

    /// Write feedback.json into `dir`. The drawing (if wanted) is written beside it by the app.
    pub fn save(&self, dir: &std::path::Path) -> std::io::Result<PathBuf> {
        let rec = Record {
            stars: self.stars,
            category: CATEGORIES[self.category.min(CATEGORIES.len() - 1)],
            text: self.text.trim(),
            email: Some(self.email.trim()).filter(|e| !e.is_empty()),
            app_version: env!("CARGO_PKG_VERSION"),
            drawing: self.drawing.then(|| "drawing.svg".to_string()),
        };
        let path = dir.join("feedback.json");
        crate::settings::write_atomic(&path, serde_json::to_string_pretty(&rec).unwrap_or_default().as_bytes())?;
        Ok(path)
    }

    /// A mailto: draft the person sends themselves from their own mail app.
    pub fn mailto(&self) -> String {
        let body = format!("Rating: {}/5\nCategory: {}\nVersion: {}\n\n{}", self.stars, CATEGORIES[self.category.min(CATEGORIES.len() - 1)], env!("CARGO_PKG_VERSION"), self.text.trim());
        format!("mailto:?subject={}&body={}", enc(&format!("VoltCAD feedback: {}", CATEGORIES[self.category.min(CATEGORIES.len() - 1)])), enc(&body))
    }
}

/// Percent-encode everything but unreserved characters (RFC 3986).
fn enc(s: &str) -> String {
    s.bytes().map(|b| if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) { (b as char).to_string() } else { format!("%{b:02X}") }).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn validates_and_encodes() {
        assert!(email_ok("") && email_ok("a@b.co") && !email_ok("a@b") && !email_ok("a b@c.d") && !email_ok("@x.y") && !email_ok("a@b@c.d"));
        let mut f = Feedback { stars: 4, text: "Nice & fast".into(), ..Default::default() };
        assert!(f.valid().is_ok());
        f.email = "nope".into();
        assert!(f.valid().is_err());
        assert!(f.mailto().contains("Nice%20%26%20fast") && !f.mailto().contains(' '));
        let dir = std::env::temp_dir().join(format!("voltcad_fb_{}", std::process::id()));
        f.email.clear();
        let p = f.save(&dir).unwrap();
        assert!(std::fs::read_to_string(&p).unwrap().contains("\"stars\": 4"));
        let _ = std::fs::remove_dir_all(&dir);
    }
}
