//! The glossary and the quizzes are not part of the program: they are loaded on demand (chunked by
//! category or lesson on the web, or cached as `learning.json` on desktop) so only what the user opens
//! is fetched and parsed.

use crate::app::VoltApp;
use crate::hub;
use crate::mascot::{self, Mood};
use crate::platform;
use crate::settings;
use crate::theme::*;
use egui::{RichText, Sense, Ui};
#[cfg(any(not(target_arch = "wasm32"), test))]
use std::path::Path;
use std::sync::mpsc::{channel, Receiver, TryRecvError};
use std::time::Duration;
use voltcad_core::content;
use voltcad_core::glossary::Category;

const URL: &str = "https://raw.githubusercontent.com/Alfaleon-ux/voltcad-content/main/learning.json";
/// A kept copy older than this is replaced by a fresh download (quietly, for the next start).
#[cfg(any(not(target_arch = "wasm32"), test))]
const MAX_AGE: Duration = Duration::from_secs(7 * 24 * 3600);

/// Where the learning data fetch stands.
#[derive(Default)]
pub enum Fetch {
    #[default]
    Idle,
    Busy(Receiver<Result<(), String>>),
    Ready,
    Failed(String),
}

#[cfg(any(not(target_arch = "wasm32"), test))]
fn keep(cache: Option<&Path>, text: &str) {
    if let Some(p) = cache {
        let _ = settings::write_atomic(p, text.as_bytes());
    }
}

/// Install the kept copy (`cache`) or, without a good one, a download from `get`; tell `done` how it went.
/// A kept copy older than a week is replaced afterwards, and only by a download that passes the same check.
#[cfg(any(not(target_arch = "wasm32"), test))]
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

#[cfg(not(target_arch = "wasm32"))]
fn start_full() -> Fetch {
    let (tx, rx) = channel();
    let cache = settings::app_dir().map(|d| d.join("learning.json"));
    std::thread::spawn(move || load(cache.as_deref(), || platform::get().get_text(URL), |r| drop(tx.send(r))));
    Fetch::Busy(rx)
}

#[cfg(target_arch = "wasm32")]
async fn fetch_asset_or_full(path: &str) -> Result<String, String> {
    match platform::web::fetch("GET", path, &[], None).await {
        Ok((200, text)) => Ok(text),
        _ => Err(format!("Could not fetch {path}")),
    }
}

#[cfg(target_arch = "wasm32")]
fn start_quiz_chunk(lesson_id: String) -> Fetch {
    let (tx, rx) = channel();
    wasm_bindgen_futures::spawn_local(async move {
        let res = async {
            if !content::has_refs()
                && let Ok(refs) = fetch_asset_or_full("/content/glossary/refs.json").await
            {
                let _ = content::install_references(&refs);
            }
            if let Ok(q) = fetch_asset_or_full(&format!("/content/quiz/{lesson_id}.json")).await
                && content::install_quiz(&lesson_id, &q).is_ok()
            {
                return Ok(());
            }
            // Fallback to full learning.json if chunked asset is absent.
            let full = match platform::web::fetch("GET", "/content/learning.json", &[], None).await {
                Ok((200, t)) => Ok(t),
                _ => platform::web::fetch("GET", URL, &[], None).await.and_then(|(s, t)| if s == 200 { Ok(t) } else { Err(format!("Server answered {s}")) }),
            }?;
            content::install(&full)
        }
        .await;
        drop(tx.send(res));
    });
    Fetch::Busy(rx)
}

#[cfg(target_arch = "wasm32")]
fn start_glossary_chunk(cat: Option<Category>) -> Fetch {
    let (tx, rx) = channel();
    wasm_bindgen_futures::spawn_local(async move {
        let res = async {
            if !content::has_refs() {
                let refs = fetch_asset_or_full("/content/glossary/refs.json").await;
                if let Ok(r) = refs {
                    let _ = content::install_references(&r);
                }
            }
            let cats: Vec<Category> = match cat {
                Some(c) => vec![c],
                None => vec![Category::Ansi, Category::Electrical, Category::Industrial],
            };
            let mut fallback = false;
            for c in cats {
                if content::has_glossary(Some(c)) {
                    continue;
                }
                let slug = match c {
                    Category::Ansi => "ansi",
                    Category::Electrical => "electrical",
                    Category::Industrial => "industrial",
                };
                if let Ok(txt) = fetch_asset_or_full(&format!("/content/glossary/{slug}.json")).await
                    && content::install_glossary_category(c, &txt).is_ok()
                {
                    continue;
                }
                fallback = true;
                break;
            }
            if fallback {
                let full = match platform::web::fetch("GET", "/content/learning.json", &[], None).await {
                    Ok((200, t)) => Ok(t),
                    _ => platform::web::fetch("GET", URL, &[], None).await.and_then(|(s, t)| if s == 200 { Ok(t) } else { Err(format!("Server answered {s}")) }),
                }?;
                content::install(&full)?;
            }
            Ok(())
        }
        .await;
        drop(tx.send(res));
    });
    Fetch::Busy(rx)
}

impl VoltApp {
    /// Ensure a lesson's quiz bank is loaded (chunked on web, full cache on desktop).
    pub(crate) fn online_quiz_ready(&mut self, ui: &mut Ui, lesson_id: &str, title: &str, now: f64) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            if !matches!(self.hub.fetch, Fetch::Busy(_) | Fetch::Failed(_)) && content::has_quiz(lesson_id) {
                return true;
            }
            return self.drive_fetch(ui, title, now, || start_quiz_chunk(lesson_id.to_string()));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = lesson_id;
            if matches!(self.hub.fetch, Fetch::Ready) {
                return true;
            }
            self.drive_fetch(ui, title, now, start_full)
        }
    }

    /// Ensure the active glossary category (or all categories) is loaded.
    pub(crate) fn online_glossary_ready(&mut self, ui: &mut Ui, cat: Option<Category>, title: &str, now: f64) -> bool {
        #[cfg(target_arch = "wasm32")]
        {
            if !matches!(self.hub.fetch, Fetch::Busy(_) | Fetch::Failed(_)) && content::has_glossary(cat) && content::has_refs() {
                return true;
            }
            return self.drive_fetch(ui, title, now, || start_glossary_chunk(cat));
        }
        #[cfg(not(target_arch = "wasm32"))]
        {
            let _ = cat;
            if matches!(self.hub.fetch, Fetch::Ready) {
                return true;
            }
            self.drive_fetch(ui, title, now, start_full)
        }
    }

    fn drive_fetch(&mut self, ui: &mut Ui, title: &str, now: f64, start_fn: impl FnOnce() -> Fetch) -> bool {
        if matches!(self.hub.fetch, Fetch::Idle | Fetch::Ready) {
            self.hub.fetch = start_fn();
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
        assert_eq!(run("a", None, Ok(GOOD)), (Ok(()), Some(GOOD.to_string())));
        assert_eq!(run("b", None, Err("offline")), (Err("offline".to_string()), None));
        assert_eq!(run("c", Some((GOOD, 0)), Err("offline")), (Ok(()), Some(GOOD.to_string())));
        assert_eq!(run("d", Some(("{", 0)), Ok(GOOD)), (Ok(()), Some(GOOD.to_string())));
        assert_eq!(run("e", Some((GOOD, 8)), Ok("garbage")), (Ok(()), Some(GOOD.to_string())));
        assert_eq!(run("f", Some((GOOD, 8)), Ok(&newer)), (Ok(()), Some(newer.clone())));
        assert_eq!(run("g", Some((GOOD, 1)), Ok(&newer)), (Ok(()), Some(GOOD.to_string())));
    }
}
