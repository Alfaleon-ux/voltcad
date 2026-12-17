//! The glossary and the quiz banks. On desktop they load from `learning.json`; on web they can also be
//! loaded incrementally per category or per lesson quiz (`install_glossary_category`, `install_quiz`,
//! `install_references`) so only the requested slice is fetched over the network.

use crate::glossary::{Category, Reference, Term};
use crate::lessons::{self, Question};
use serde::Deserialize;
use std::collections::HashMap;
use std::sync::{OnceLock, RwLock};

/// The full `learning.json` file's shape.
#[derive(Deserialize)]
struct Raw {
    ansi: Vec<Term>,
    electrical: Vec<Term>,
    industrial: Vec<Term>,
    references: HashMap<String, Reference>,
    quiz: HashMap<String, Vec<Question>>,
}

static REFS: OnceLock<HashMap<String, Reference>> = OnceLock::new();
static ANSI: OnceLock<Vec<Term>> = OnceLock::new();
static ELECTRICAL: OnceLock<Vec<Term>> = OnceLock::new();
static INDUSTRIAL: OnceLock<Vec<Term>> = OnceLock::new();
static QUIZZES: RwLock<Option<HashMap<String, &'static [Question]>>> = RwLock::new(None);

fn cat_slot(cat: Category) -> &'static OnceLock<Vec<Term>> {
    match cat {
        Category::Ansi => &ANSI,
        Category::Electrical => &ELECTRICAL,
        Category::Industrial => &INDUSTRIAL,
    }
}

pub fn has_refs() -> bool {
    REFS.get().is_some()
}

pub fn has_glossary(cat: Option<Category>) -> bool {
    match cat {
        Some(c) => cat_slot(c).get().is_some(),
        None => ANSI.get().is_some() && ELECTRICAL.get().is_some() && INDUSTRIAL.get().is_some(),
    }
}

pub fn has_quiz(lesson_id: &str) -> bool {
    QUIZZES
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .is_some_and(|m| m.contains_key(lesson_id))
}

pub(crate) fn glossary_terms(cat: Category) -> &'static [Term] {
    cat_slot(cat).get().map_or(&[], Vec::as_slice)
}

pub(crate) fn reference(key: &str) -> Option<&'static Reference> {
    REFS.get()?.get(key)
}

pub(crate) fn quiz_bank(lesson_id: &str) -> &'static [Question] {
    QUIZZES
        .read()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .and_then(|m| m.get(lesson_id).copied())
        .unwrap_or(&[])
}

/// Parse and validate full `learning.json`.
fn parse(text: &str) -> Result<Raw, String> {
    let raw: Raw = serde_json::from_str(text).map_err(|e| format!("not valid learning data: {e}"))?;
    let lists = [
        (Category::Ansi, &raw.ansi),
        (Category::Electrical, &raw.electrical),
        (Category::Industrial, &raw.industrial),
    ];
    for (cat, list) in lists {
        if list.is_empty() {
            return Err(format!("no {cat:?} terms"));
        }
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
    Ok(raw)
}

/// Whether `text` is good learning data, without installing it.
pub fn check(text: &str) -> Result<(), String> {
    parse(text).map(drop)
}

/// Install full `learning.json` (glossary + references + all quizzes).
pub fn install(text: &str) -> Result<(), String> {
    let raw = parse(text)?;
    let _ = REFS.set(raw.references);
    let _ = ANSI.set(raw.ansi.into_iter().map(|t| Term { cat: Category::Ansi, ..t }).collect());
    let _ = ELECTRICAL.set(raw.electrical.into_iter().map(|t| Term { cat: Category::Electrical, ..t }).collect());
    let _ = INDUSTRIAL.set(raw.industrial.into_iter().map(|t| Term { cat: Category::Industrial, ..t }).collect());
    let mut guard = QUIZZES.write().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    for (id, qs) in raw.quiz {
        map.entry(id).or_insert_with(|| Box::leak(qs.into_boxed_slice()));
    }
    Ok(())
}

/// Install only the references map (`glossary/refs.json`).
pub fn install_references(text: &str) -> Result<(), String> {
    let refs: HashMap<String, Reference> =
        serde_json::from_str(text).map_err(|e| format!("not valid references: {e}"))?;
    let _ = REFS.set(refs);
    Ok(())
}

/// Install one glossary category chunk (`glossary/ansi.json`, `electrical.json`, `industrial.json`).
pub fn install_glossary_category(cat: Category, text: &str) -> Result<(), String> {
    let list: Vec<Term> = serde_json::from_str(text).map_err(|e| format!("not valid glossary list: {e}"))?;
    if list.is_empty() {
        return Err(format!("no {cat:?} terms"));
    }
    let tagged: Vec<Term> = list.into_iter().map(|t| Term { cat, ..t }).collect();
    let _ = cat_slot(cat).set(tagged);
    Ok(())
}

/// Install one lesson's quiz chunk (`quiz/<lesson_id>.json`).
pub fn install_quiz(lesson_id: &str, text: &str) -> Result<(), String> {
    let qs: Vec<Question> = serde_json::from_str(text).map_err(|e| format!("not valid quiz data: {e}"))?;
    if qs.len() < lessons::ROUND {
        return Err(format!("quiz for {lesson_id} has {} questions", qs.len()));
    }
    if qs.iter().any(|q| q.x.len() != 3) {
        return Err("a question does not have three wrong options".into());
    }
    let mut guard = QUIZZES.write().unwrap_or_else(|e| e.into_inner());
    let map = guard.get_or_insert_with(HashMap::new);
    map.entry(lesson_id.to_string()).or_insert_with(|| Box::leak(qs.into_boxed_slice()));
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
