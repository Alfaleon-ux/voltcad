//! The glossary and the quiz banks. They are not compiled in: the app downloads `learning.json` (see
//! `content/` in the repo), checks it with [`check`] and hands it to [`install`]. Until then every reader
//! here returns nothing. No network or file system in this crate; the app does the fetching and caching.

use crate::glossary::{Category, Reference, Term};
use crate::lessons::{self, Question};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

pub(crate) struct Content {
    pub terms: Vec<Term>,
    pub references: HashMap<String, Reference>,
    pub quiz: HashMap<String, Vec<Question>>,
}

/// The JSON file's shape.
#[derive(Deserialize)]
struct Raw {
    ansi: Vec<Term>,
    electrical: Vec<Term>,
    industrial: Vec<Term>,
    references: HashMap<String, Reference>,
    quiz: HashMap<String, Vec<Question>>,
}

static CONTENT: OnceLock<Content> = OnceLock::new();

pub(crate) fn get() -> Option<&'static Content> {
    CONTENT.get()
}

/// Parse and validate. Anything that does not fit is an error, never a panic: the text comes from the network.
fn parse(text: &str) -> Result<Content, String> {
    let raw: Raw = serde_json::from_str(text).map_err(|e| format!("not valid learning data: {e}"))?;
    let lists = [(Category::Ansi, raw.ansi), (Category::Electrical, raw.electrical), (Category::Industrial, raw.industrial)];
    let mut terms = Vec::new();
    for (cat, list) in lists {
        if list.is_empty() {
            return Err(format!("no {cat:?} terms"));
        }
        terms.extend(list.into_iter().map(|t| Term { cat, ..t }));
    }
    for l in lessons::lessons() {
        let n = raw.quiz.get(&l.id).map_or(0, Vec::len);
        if n < lessons::ROUND {
            return Err(format!("quiz for {} has {n} questions", l.id));
        }
    }
    if raw.quiz.values().flatten().any(|q| q.x.len() != 3) {
        return Err("a question does not have three wrong options".into());
    }
    Ok(Content { terms, references: raw.references, quiz: raw.quiz })
}

/// Whether `text` is good learning data, without installing it.
pub fn check(text: &str) -> Result<(), String> {
    parse(text).map(drop)
}

/// Make `text` the glossary and quizzes. Already installed: Ok, and the new text applies at the next start.
pub fn install(text: &str) -> Result<(), String> {
    let c = parse(text)?;
    let _ = CONTENT.set(c);
    Ok(())
}

/// The shipped file, installed for the tests of this crate.
#[cfg(test)]
pub(crate) fn install_for_tests() {
    install(include_str!("../../../content/learning.json")).unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bad_data_is_refused() {
        let good: serde_json::Value = serde_json::from_str(include_str!("../../../content/learning.json")).unwrap();
        assert!(check(&good.to_string()).is_ok());
        assert!(check("not json").is_err());
        assert!(check("{}").is_err());
        let mut no_questions = good.clone();
        no_questions["quiz"]["dol"] = serde_json::json!([]);
        assert!(check(&no_questions.to_string()).is_err());
        let mut two_wrong = good;
        two_wrong["quiz"]["dol"][0]["x"].as_array_mut().unwrap().pop();
        assert!(check(&two_wrong.to_string()).is_err());
    }
}
