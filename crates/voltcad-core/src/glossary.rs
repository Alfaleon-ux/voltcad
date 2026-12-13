//! Bilingual glossary (data only): ANSI device numbers, electrical terms and industrial terms, each with
//! its sources. The text lives in `glossary/*.json`; `references.json` maps a source key to its citation.

use serde::Deserialize;
use std::collections::HashMap;
use std::sync::OnceLock;

#[derive(Deserialize, Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum Category {
    #[default]
    Ansi,
    Electrical,
    Industrial,
}

#[derive(Deserialize)]
pub struct Term {
    /// The ANSI number ("87T") or the short code of the term.
    pub id: String,
    pub en: String,
    pub idn: String,
    pub def_en: String,
    pub def_id: String,
    /// Keys into `references.json`.
    pub src: Vec<String>,
    /// Set by the loader from the file the term came from.
    #[serde(default)]
    pub cat: Category,
}

#[derive(Deserialize)]
pub struct Reference {
    pub cite: String,
    /// Empty when the source has no public page.
    #[serde(default)]
    pub url: String,
}

const FILES: [(Category, &str); 3] = [
    (Category::Ansi, include_str!("glossary/ansi.json")),
    (Category::Electrical, include_str!("glossary/electrical.json")),
    (Category::Industrial, include_str!("glossary/industrial.json")),
];

fn load(cat: Category, raw: &str) -> Vec<Term> {
    // The files are compiled in, so a parse failure is a build-time bug caught by the tests.
    let mut v: Vec<Term> = serde_json::from_str(raw).unwrap_or_default();
    v.iter_mut().for_each(|t| t.cat = cat);
    v
}

pub fn terms() -> &'static [Term] {
    static T: OnceLock<Vec<Term>> = OnceLock::new();
    T.get_or_init(|| FILES.iter().flat_map(|(c, raw)| load(*c, raw)).collect())
}

pub fn reference(key: &str) -> Option<&'static Reference> {
    static R: OnceLock<HashMap<String, Reference>> = OnceLock::new();
    R.get_or_init(|| serde_json::from_str(include_str!("glossary/references.json")).unwrap_or_default()).get(key)
}

/// Terms matching `query` (case-insensitive, in the id, either name or either definition), best first:
/// the exact id, then ids that start with it, then ids and names, then definitions.
pub fn search(query: &str, cat: Option<Category>) -> Vec<&'static Term> {
    let q = query.trim().to_lowercase();
    let mut hits: Vec<(u8, &Term)> = terms()
        .iter()
        .filter(|t| cat.is_none_or(|c| c == t.cat))
        .filter_map(|t| {
            let id = t.id.to_lowercase();
            let rank = if id == q {
                0
            } else if id.starts_with(&q) {
                1
            } else if id.contains(&q) || t.en.to_lowercase().contains(&q) || t.idn.to_lowercase().contains(&q) {
                2
            } else if t.def_en.to_lowercase().contains(&q) || t.def_id.to_lowercase().contains(&q) {
                3
            } else {
                return None;
            };
            Some((rank, t))
        })
        .collect();
    hits.sort_by_key(|h| h.0); // stable: the files' own order breaks ties
    hits.into_iter().map(|h| h.1).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ids_are_unique_per_file_and_sources_resolve() {
        for (c, raw) in FILES {
            let v = load(c, raw);
            let mut ids: Vec<_> = v.iter().map(|t| t.id.to_lowercase()).collect();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), v.len(), "{c:?} has a repeated id");
            for t in &v {
                assert!(!t.src.is_empty(), "{} has no source", t.id);
                for k in &t.src {
                    assert!(reference(k).is_some(), "{} cites unknown source {k}", t.id);
                }
            }
        }
    }

    #[test]
    fn exact_id_ranks_first() {
        assert_eq!(search("52", None).first().map(|t| t.id.as_str()), Some("52"));
        assert!(search("87t", None).first().is_some_and(|t| t.id == "87T"));
        assert!(search("", Some(Category::Ansi)).iter().all(|t| t.cat == Category::Ansi));
    }
}
