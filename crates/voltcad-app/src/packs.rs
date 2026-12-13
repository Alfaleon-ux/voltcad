//! Library packs on disk: `~/Library/Application Support/VoltCAD/libraries/<id>/<version>.voltlib`.
//! Install (with a full check first), update, downgrade (asks), disable, remove, export, and the one-time
//! move of a VoltCAD 1.2 `user_symbols.json` into pack `user.imported`.

use crate::library::{self, check_pack, semver};
use crate::settings::{app_dir, list, read_limited, write_atomic, Settings};
use std::path::{Path, PathBuf};

#[derive(Clone, Debug, PartialEq)]
pub struct Installed {
    pub id: String,
    pub version: String,
    pub path: PathBuf,
}

/// What an install did, or what it needs from the person.
#[derive(Debug, PartialEq)]
pub enum Outcome {
    Installed { id: String, version: String, symbols: usize, live: bool },
    /// An older (or the same) version than the installed one: install only after confirmation.
    NeedsConfirm { id: String, installed: String, offered: String },
}

pub fn root() -> Option<PathBuf> {
    app_dir().map(|d| d.join("libraries"))
}

/// Installed packs, newest version per id.
pub fn installed_in(root: &Path) -> Vec<Installed> {
    let mut out = Vec::new();
    for d in list(root) {
        let id = d.file_name().unwrap_or_default().to_string_lossy().into_owned();
        let best = list(&d)
            .into_iter()
            .filter(|p| p.extension().is_some_and(|e| e == "voltlib"))
            .filter_map(|p| Some((semver(p.file_stem()?.to_str()?)?, p)))
            .max_by_key(|(v, _)| *v);
        if let Some(((a, b, c), path)) = best {
            out.push(Installed { id: id.clone(), version: format!("{a}.{b}.{c}"), path });
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

pub fn installed() -> Vec<Installed> {
    root().map(|r| installed_in(&r)).unwrap_or_default()
}

/// Called once at start: migrate 1.2 imports, then hand the enabled packs to the library.
pub fn startup(settings: &Settings) {
    if let (Some(dir), Some(r)) = (app_dir(), root()) {
        let _ = migrate_user_symbols(&dir, &r);
    }
    let texts = installed().into_iter().filter(|p| !settings.disabled_packs.contains(&p.id)).filter_map(|p| read_limited(&p.path).ok()).collect();
    library::set_installed_packs(texts);
}

/// Move `user_symbols.json` into pack `user.imported` 1.0.0 once; the old file is kept as `.migrated`.
pub fn migrate_user_symbols(app: &Path, root: &Path) -> Result<bool, String> {
    let old = app.join("user_symbols.json");
    if !old.exists() || root.join("user.imported").exists() {
        return Ok(false);
    }
    let text = read_limited(&old)?;
    let pack = library::wrap_user_symbols(&text)?;
    let r = check_pack(&pack, env!("CARGO_PKG_VERSION"))?;
    if !r.rejected.is_empty() {
        return Err(format!("user_symbols.json has {} invalid entries; kept as it was", r.rejected.len()));
    }
    write_atomic(&root.join("user.imported").join("1.0.0.voltlib"), pack.as_bytes()).map_err(|e| e.to_string())?;
    let _ = std::fs::rename(&old, app.join("user_symbols.json.migrated"));
    Ok(true)
}

/// Install a pack file. Refuses invalid packs with the full list of refused entries.
pub fn install_into(root: &Path, file: &Path, force: bool) -> Result<Outcome, String> {
    let text = read_limited(file)?;
    let r = check_pack(&text, env!("CARGO_PKG_VERSION"))?;
    if !r.rejected.is_empty() {
        return Err(format!("{} of {} entries refused, nothing installed:\n{}", r.rejected.len(), r.info.symbols, r.rejected.join("\n")));
    }
    if r.info.id == library::BUILTIN {
        return Err("the built-in library can't be replaced".into());
    }
    let id = r.info.id.clone();
    let version = r.info.version.clone();
    let current = installed_in(root).into_iter().find(|p| p.id == id);
    if let Some(cur) = &current
        && semver(&version) <= semver(&cur.version) && !force {
            return Ok(Outcome::NeedsConfirm { id, installed: cur.version.clone(), offered: version });
        }
    let dir = root.join(&id);
    write_atomic(&dir.join(format!("{version}.voltlib")), text.as_bytes()).map_err(|e| e.to_string())?;
    // Keep only the version just installed.
    for f in list(&dir) {
        if f.extension().is_some_and(|e| e == "voltlib") && f.file_stem().and_then(|s| s.to_str()) != Some(version.as_str()) {
            #[cfg(not(target_arch = "wasm32"))]
            let _ = std::fs::remove_file(f);
            #[cfg(target_arch = "wasm32")]
            crate::platform::web::remove(&f);
        }
    }
    let live = current.is_none() && library::load_pack_now(&text).is_ok_and(|n| n > 0);
    Ok(Outcome::Installed { id, version, symbols: r.accepted.len(), live })
}

pub fn install(file: &Path, force: bool) -> Result<Outcome, String> {
    install_into(&root().ok_or("no home folder")?, file, force)
}

/// Remove an installed pack (never the built-in one).
pub fn remove_from(root: &Path, id: &str) -> Result<(), String> {
    if id == library::BUILTIN || id.is_empty() || id.starts_with('.') || id.contains(['/', '\\']) {
        return Err("this pack can't be removed".into());
    }
    #[cfg(target_arch = "wasm32")]
    {
        list(&root.join(id)).iter().for_each(|f| crate::platform::web::remove(f));
        Ok(())
    }
    #[cfg(not(target_arch = "wasm32"))]
    std::fs::remove_dir_all(root.join(id)).map_err(|e| e.to_string())
}

pub fn remove(id: &str) -> Result<(), String> {
    remove_from(&root().ok_or("no home folder")?, id)
}

/// The pack file's text (the built-in pack from the app itself).
pub fn text_of(id: &str) -> Option<String> {
    if id == library::BUILTIN {
        return Some(library::export_json());
    }
    installed().into_iter().find(|p| p.id == id).and_then(|p| read_limited(&p.path).ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(version: &str, symbols: serde_json::Value) -> String {
        serde_json::json!({"id": "t.lamps", "name": "Test lamps", "version": version, "min_app": "1.3.0", "author": "t", "description": "", "symbols": symbols}).to_string()
    }

    fn lamp(id: &str) -> serde_json::Value {
        serde_json::json!({"id": id, "name": "Lamp", "cat": "metering", "prefix": "H", "value": "24V", "pins": [["X1", 0, -20], ["X2", 0, 20]], "draw": [["circle", 0, 0, 12], ["line", 0, -20, 0, -12], ["line", 0, 12, 0, 20]], "model": {"type": "open"}})
    }

    #[test]
    fn install_upgrade_downgrade_remove_and_reject() {
        let base = std::env::temp_dir().join(format!("voltcad_packs_{}", std::process::id()));
        let root = base.join("libraries");
        let file = |name: &str, text: &str| {
            let p = base.join(name);
            write_atomic(&p, text.as_bytes()).unwrap();
            p
        };
        for id in ["", ".", "..", "a/../.."] {
            assert!(remove_from(&root, id).is_err(), "{id:?} would delete more than one pack");
        }
        let v1 = file("v1.voltlib", &pack("1.0.0", serde_json::json!([lamp("a")])));
        assert!(matches!(install_into(&root, &v1, false).unwrap(), Outcome::Installed { ref version, .. } if version == "1.0.0"));
        let v2 = file("v2.voltlib", &pack("1.1.0", serde_json::json!([lamp("a"), lamp("b")])));
        assert!(matches!(install_into(&root, &v2, false).unwrap(), Outcome::Installed { symbols: 2, .. }));
        let list = installed_in(&root);
        assert_eq!((list.len(), list[0].version.as_str()), (1, "1.1.0"), "the upgrade replaced 1.0.0");
        assert!(matches!(install_into(&root, &v1, false).unwrap(), Outcome::NeedsConfirm { .. }), "a downgrade asks first");
        install_into(&root, &v1, true).unwrap();
        assert_eq!(installed_in(&root)[0].version, "1.0.0");
        let mut broken = lamp("c");
        broken["draw"] = serde_json::json!([["spiral"]]);
        let bad = file("bad.voltlib", &pack("2.0.0", serde_json::json!([lamp("a"), broken])));
        let err = install_into(&root, &bad, false).unwrap_err();
        assert!(err.contains("1 of 2 entries refused") && err.contains("spiral"));
        assert_eq!(installed_in(&root)[0].version, "1.0.0", "nothing installed from an invalid pack");
        assert!(remove_from(&root, "voltcad.builtin").is_err() && remove_from(&root, "../x").is_err());
        remove_from(&root, "t.lamps").unwrap();
        assert!(installed_in(&root).is_empty());
        // 1.2 user_symbols.json → user.imported
        write_atomic(&base.join("user_symbols.json"), serde_json::json!([lamp("mine")]).to_string().as_bytes()).unwrap();
        assert!(migrate_user_symbols(&base, &root).unwrap());
        assert!(installed_in(&root).iter().any(|p| p.id == "user.imported" && p.version == "1.0.0"));
        assert!(base.join("user_symbols.json.migrated").exists() && !migrate_user_symbols(&base, &root).unwrap());
        let _ = std::fs::remove_dir_all(&base);
    }
}
