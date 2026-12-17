//! Bilingual glossary (data only): ANSI device numbers, electrical terms and industrial terms, each with
//! its sources. The text is downloaded (see `content.rs`); empty until then.

use serde::Deserialize;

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
    /// Keys into the references.
    pub src: Vec<String>,
    /// Set by the loader from the list the term came from.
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

pub fn terms_for(cat: Category) -> &'static [Term] {
    crate::content::glossary_terms(cat)
}

pub fn reference(key: &str) -> Option<&'static Reference> {
    crate::content::reference(key)
}

/// Terms matching `query` (case-insensitive, in the id, either name or either definition), best first:
/// the exact id, then ids that start with it, then ids and names, then definitions.
pub fn search(query: &str, cat: Option<Category>) -> Vec<&'static Term> {
    let q = query.trim().to_lowercase();
    let cats: &[Category] = match cat {
        Some(Category::Ansi) => &[Category::Ansi],
        Some(Category::Electrical) => &[Category::Electrical],
        Some(Category::Industrial) => &[Category::Industrial],
        None => &[Category::Ansi, Category::Electrical, Category::Industrial],
    };
    let mut hits: Vec<(u8, &Term)> = cats
        .iter()
        .flat_map(|&c| terms_for(c).iter())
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
    fn ids_are_unique_per_category_and_sources_resolve() {
        crate::content::install_for_tests();
        for c in [Category::Ansi, Category::Electrical, Category::Industrial] {
            let v = terms_for(c);
            let mut ids: Vec<_> = v.iter().map(|t| t.id.to_lowercase()).collect();
            ids.sort();
            ids.dedup();
            assert_eq!(ids.len(), v.len(), "{c:?} has a repeated id");
            for t in v {
                assert!(!t.src.is_empty(), "{} has no source", t.id);
                for k in &t.src {
                    assert!(reference(k).is_some(), "{} cites unknown source {k}", t.id);
                }
            }
        }
    }

    #[test]
    fn exact_id_ranks_first() {
        crate::content::install_for_tests();
        assert_eq!(search("52", None).first().map(|t| t.id.as_str()), Some("52"));
        assert!(search("87t", None).first().is_some_and(|t| t.id == "87T"));
        assert!(search("", Some(Category::Ansi)).iter().all(|t| t.cat == Category::Ansi));
    }
}
