//! The glossary and the quizzes are not part of the program: they are downloaded once, kept on disk and
//! shown from there, so they also work offline. `load` does the work on a thread; `online_ready` is what
//! the hubs call every frame, and draws the loading and failed states.

use crate::app::VoltApp;
use crate::hub;
use crate::mascot::{self, Mood};
use crate::platform;
use crate::settings;
use crate::theme::*;
use egui::{RichText, Sense, Ui};
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;
use voltcad_core::content;

const URL: &str = "https://raw.githubusercontent.com/Alfaleon-ux/voltcad-content/main/learning.json";
/// A kept copy older than this is replaced by a fresh download (quietly, for the next start).
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);

/// Where the learning data stands.
#[derive(Default)]
pub enum Fetch {
    #[default]
    Idle,
    Busy(Receiver<Result<(), String>>),
    Ready,
    Failed(String),
}

fn keep(cache: Option<&Path>, text: &str) {
    // Not being able to keep the copy only costs a download next time.
    if let Some(p) = cache {
        let _ = settings::write_atomic(p, text.as_bytes());
    }
}

/// Install the kept copy (`cache`) or, without a good one, a download from `get`; tell `done` how it went.
/// A kept copy older than a week is replaced afterwards, and only by a download that passes the same check.
fn load(cache: Option<&Path>, get: impl Fn() -> Result<String, String>, done: impl FnOnce(Result<(), String>)) {
    let kept = cache.and_then(|p| settings::read_limited(p).ok()).filter(|t| content::check(t).is_ok());
    if let Some(text) = kept {
        done(content::install(&text));
        let old = cache.and_then(|p| p.metadata().ok()?.modified().ok()?.elapsed().ok()).is_none_or(|age| age > MAX_AGE);
        if old && let Ok(new) = get() && content::check(&new).is_ok() {
            keep(cache, &new);
        }
        return;
    }
    done(get().and_then(|text| {
        content::install(&text).map_err(|_| "The downloaded data is not usable.".to_string())?;
        keep(cache, &text);
        Ok(())
    }));
}

fn start() -> Fetch {
    let (tx, rx) = channel();
    #[cfg(target_arch = "wasm32")]
    wasm_bindgen_futures::spawn_local(async move {
        // Prefer same-origin Cloudflare static asset; fall back to GitHub raw URL if unavailable.
        let got = match platform::web::fetch("GET", "/content/learning.json", &[], None).await {
            Ok((200, text)) => Ok(text),
            _ => platform::web::fetch("GET", URL, &[], None).await.and_then(|(status, text)| if status == 200 { Ok(text) } else { Err(format!("Server answered {status}")) }),
        };
        load(None, || got.clone(), |r| drop(tx.send(r)));
    });
    #[cfg(not(target_arch = "wasm32"))]
    {
        // Worked out here: in tests the folder depends on the thread.
        let cache = settings::app_dir().map(|d| d.join("learning.json"));
        std::thread::spawn(move || load(cache.as_deref(), || platform::get().get_text(URL), |r| drop(tx.send(r))));
    }
    Fetch::Busy(rx)
}

impl VoltApp {
    /// Whether the glossary and quiz data can be used now. If not, draws why (loading, or failed with TRY AGAIN)
    /// in a card called `title`; the first call starts the download.
    pub(crate) fn online_ready(&mut self, ui: &mut Ui, title: &str, now: f64) -> bool {
        if matches!(self.hub.fetch, Fetch::Idle) {
            self.hub.fetch = start();
        }
        if let Fetch::Busy(rx) = &self.hub.fetch {
            self.hub.fetch = match rx.try_recv() {
                Ok(Ok(())) => Fetch::Ready,
                Ok(Err(e)) => Fetch::Failed(e),
                Err(TryRecvError::Disconnected) => Fetch::Failed("The download stopped unexpectedly.".into()),
                Err(TryRecvError::Empty) => return self.loading_card(ui, title, now),
            };
        }
        if let Fetch::Failed(why) = &self.hub.fetch {
            let why = why.clone();
            let retry = hub::card(ui, 1, title, |ui| {
                ui.horizontal(|ui| {
                    self.mascot_cell(ui, Mood::Worried, now);
                    ui.vertical(|ui| {
                        hub::text(ui, RichText::new("Could not load the glossary and quizzes. Check your internet connection.").monospace().size(T_HEAD).color(ink()));
                        hub::text(ui, RichText::new(why).monospace().size(T_CAPTION).color(caption_ink()));
                        ui.add_space(S);
                        hub::pill(ui, "TRY AGAIN", true).clicked()
                    })
                    .inner
                })
                .inner
            });
            if retry {
                self.hub.fetch = Fetch::Idle;
            }
            return false;
        }
        true
    }

    fn loading_card(&self, ui: &mut Ui, title: &str, now: f64) -> bool {
        let motion = !self.settings.reduce_motion;
        // The channel does not wake egui, so keep asking for frames while the download runs.
        ui.ctx().request_repaint_after(Duration::from_millis(90));
        hub::card(ui, 1, title, |ui| {
            ui.horizontal(|ui| {
                self.mascot_cell(ui, Mood::Thinking, now);
                let dots = if motion { 1 + (now * 3.0) as usize % 3 } else { 3 };
                hub::text(ui, RichText::new(format!("LOADING{}", ".".repeat(dots))).monospace().size(T_HEAD).strong().color(ink()));
            });
        });
        false
    }

    /// Voltå beside a message, still when motion is reduced.
    fn mascot_cell(&self, ui: &mut Ui, mood: Mood, now: f64) {
        if self.settings.show_mascot {
            let cell = 3.5;
            let (r, _) = ui.allocate_exact_size(mascot::size(cell), Sense::hover());
            mascot::draw(ui.painter(), r.min, cell, mood, now, !self.settings.reduce_motion);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const GOOD: &str = include_str!("../../../../content/learning.json");

    /// Runs `load` on a cache file holding `cache` (aged `days`) and a download answering `get`.
    fn run(name: &str, cache: Option<(&str, u64)>, get: Result<&str, &str>) -> (Result<(), String>, Option<String>) {
        let dir = std::env::temp_dir().join(format!("voltcad_test_online_{}_{name}", std::process::id()));
        let path = dir.join("learning.json");
        let _ = std::fs::remove_dir_all(&dir);
        if let Some((text, days)) = cache {
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(&path, text).unwrap();
            let old = std::time::SystemTime::now() - Duration::from_secs(days * 24 * 3600);
            std::fs::File::options().write(true).open(&path).unwrap().set_modified(old).unwrap();
        }
        let mut out = None;
        load(Some(&path), || get.map(String::from).map_err(String::from), |r| out = Some(r));
        let kept = std::fs::read_to_string(&path).ok();
        let _ = std::fs::remove_dir_all(&dir);
        (out.unwrap(), kept)
    }

    #[test]
    fn load_uses_the_kept_copy_and_only_good_downloads_replace_it() {
        let newer = format!("{GOOD}\n");
        // No copy: a good download is installed and kept; a failed one is an error and keeps nothing.
        assert_eq!(run("a", None, Ok(GOOD)), (Ok(()), Some(GOOD.to_string())));
        assert_eq!(run("b", None, Err("offline")), (Err("offline".to_string()), None));
        // A good copy works without the network.
        assert_eq!(run("c", Some((GOOD, 0)), Err("offline")), (Ok(()), Some(GOOD.to_string())));
        // A damaged copy is repaired by a download.
        assert_eq!(run("d", Some(("{", 0)), Ok(GOOD)), (Ok(()), Some(GOOD.to_string())));
        // An old copy is refreshed quietly, but not by garbage.
        assert_eq!(run("e", Some((GOOD, 8)), Ok("garbage")), (Ok(()), Some(GOOD.to_string())));
        assert_eq!(run("f", Some((GOOD, 8)), Ok(&newer)), (Ok(()), Some(newer.clone())));
        // A fresh copy is left alone.
        assert_eq!(run("g", Some((GOOD, 1)), Ok(&newer)), (Ok(()), Some(GOOD.to_string())));
    }
}
