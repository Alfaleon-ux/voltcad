//! App preferences, saved as JSON in ~/Library/Application Support/VoltCAD/settings.json.

use serde::{Deserialize, Serialize};
use std::path::PathBuf;

/// Rebindable single-key canvas shortcuts: (action id, label, default key).
pub const ACTIONS: [(&str, &str, &str); 8] = [
    ("wire", "Wire tool", "W"),
    ("bus", "Bus tool", "B"),
    ("text", "Text note", "T"),
    ("rotate", "Rotate 90°", "R"),
    ("mirror_x", "Mirror X", "X"),
    ("mirror_y", "Mirror Y", "Y"),
    ("fit", "Fit to screen", "F"),
    ("play", "Play / pause", "Space"),
];

#[derive(Clone, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Settings {
    pub units_mm: bool,
    pub autosave: bool,
    pub autosave_min: u32,
    pub recent: Vec<String>,
    pub ui_scale: f32,
    /// 0 IEC, 1 US/Indonesian, 2 colour-blind safe.
    pub scheme: u8,
    pub grid_mm: f32,
    pub snap: bool,
    pub ortho: bool,
    pub junctions: bool,
    pub scroll_zooms: bool,
    pub scope_rate: usize,
    pub page_a4: bool,
    pub drawn_by: String,
    pub drawing_no: String,
    pub revision: String,
    /// BOM columns: item, qty, designators, description, value.
    pub bom_cols: [bool; 5],
    pub ai_enabled: bool,
    /// Right panel sections open: schematic, components, layers.
    pub panels: [bool; 3],
    pub favorites: Vec<String>,
    pub recent_parts: Vec<String>,
    pub keys: Vec<(String, String)>,
    /// 0 dark, 1 light, 2 follow the system.
    pub theme: u8,
    pub show_mascot: bool,
    pub reduce_motion: bool,
    pub completed_lessons: Vec<String>,
    /// Learning: 1 Junior, 2 Technician, 3 Senior.
    pub difficulty: u8,
    /// Hidden-fault rate for TEST CIRCUIT, 0..=100 %.
    pub fault_rate: u8,
    pub bookmarks: Vec<String>,
    pub case_scores: Vec<CaseScore>,
    /// Rules-check alert kinds turned off (ids from ERC_KINDS).
    pub erc_off: Vec<String>,
    /// Default gauge for new wires, mm².
    pub wire_gauge: f32,
    /// Library packs switched off (pack ids).
    pub disabled_packs: Vec<String>,
}

/// A solved fault case: how long it took and how many parts were named.
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq)]
pub struct CaseScore {
    pub id: String,
    pub secs: u32,
    pub tries: u32,
}

/// Rules-check alert kinds that can be switched off, matched against the check's messages.
pub const ERC_KINDS: [(&str, &str); 6] = [
    ("short", "Short circuit"),
    ("unconnected", "Floating pin"),
    ("duplicate", "Duplicate designator"),
    ("ground", "Missing PE / ground"),
    ("dangling", "Dangling wire"),
    ("coil", "Contact without coil"),
];

/// Does a rules-check message belong to an alert kind?
pub fn erc_kind(msg: &str) -> &'static str {
    let m = msg.to_lowercase();
    if m.contains("short") {
        "short"
    } else if m.contains("unconnected") {
        "unconnected"
    } else if m.contains("duplicate") {
        "duplicate"
    } else if m.contains("dangling") {
        "dangling"
    } else if m.contains("no coil") || m.contains("no timer") || m.contains("no overload") {
        "coil"
    } else if m.contains("ground") || m.contains("pe") {
        "ground"
    } else {
        ""
    }
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            units_mm: true,
            autosave: false,
            autosave_min: 5,
            recent: Vec::new(),
            ui_scale: 1.0,
            scheme: 0,
            grid_mm: 5.0,
            snap: true,
            ortho: true,
            junctions: true,
            scroll_zooms: false,
            scope_rate: 2,
            page_a4: false,
            drawn_by: String::new(),
            drawing_no: "DWG-001".into(),
            revision: "A".into(),
            bom_cols: [true; 5],
            ai_enabled: false,
            panels: [true, false, false],
            favorites: Vec::new(),
            recent_parts: Vec::new(),
            keys: ACTIONS.iter().map(|a| (a.0.to_string(), a.2.to_string())).collect(),
            theme: 0,
            show_mascot: true,
            reduce_motion: false,
            completed_lessons: Vec::new(),
            difficulty: 2,
            fault_rate: 50,
            bookmarks: Vec::new(),
            case_scores: Vec::new(),
            erc_off: Vec::new(),
            wire_gauge: 2.5,
            disabled_packs: Vec::new(),
        }
    }
}

impl Settings {
    /// Clamp values from a hand-edited or imported file into their valid ranges.
    pub fn validate(&mut self) {
        self.ui_scale = if self.ui_scale.is_finite() { self.ui_scale.clamp(0.7, 1.6) } else { 1.0 };
        self.autosave_min = self.autosave_min.clamp(1, 60);
        if ![1.25, 2.5, 5.0, 10.0].iter().any(|g| (g - self.grid_mm).abs() < 1e-3) {
            self.grid_mm = 5.0;
        }
        if ![0.5, 0.75, 1.0, 1.5, 2.5, 4.0, 6.0, 10.0, 16.0].iter().any(|g| (g - self.wire_gauge).abs() < 1e-3) {
            self.wire_gauge = 2.5;
        }
        self.scheme = self.scheme.min(2);
        self.theme = self.theme.min(2);
        self.scope_rate = self.scope_rate.min(3);
        self.difficulty = self.difficulty.clamp(1, 3);
        self.fault_rate = self.fault_rate.min(100);
        self.recent.truncate(10);
        for v in [&mut self.drawn_by, &mut self.drawing_no, &mut self.revision] {
            *v = v.chars().take(60).collect();
        }
        self.keys.retain(|(id, k)| ACTIONS.iter().any(|a| a.0 == id) && egui::Key::from_name(k).is_some());
        self.case_scores.truncate(1000);
    }

    /// The settings as a profile file (JSON). Profiles get shared, so the recent files stay out:
    /// their paths name the person and their projects.
    pub fn to_profile(&self) -> String {
        serde_json::to_string_pretty(&Settings { recent: Vec::new(), ..self.clone() }).unwrap_or_default()
    }

    /// Read a profile file: must be a JSON object; unknown fields are ignored, values are clamped.
    pub fn from_profile(text: &str) -> Result<Settings, String> {
        let v: serde_json::Value = serde_json::from_str(text).map_err(|e| format!("not a settings file: {e}"))?;
        if !v.is_object() {
            return Err("not a settings file".into());
        }
        let mut s: Settings = serde_json::from_value(v).map_err(|e| format!("invalid settings: {e}"))?;
        s.validate();
        Ok(s)
    }

    fn path() -> Option<PathBuf> {
        app_dir().map(|d| d.join("settings.json"))
    }

    pub fn load() -> Self {
        Self::path().map(|p| Self::load_from(&p)).unwrap_or_default()
    }

    /// Read and clamp the settings file. A damaged one is kept as `settings.json.bad`, because the next
    /// save would otherwise wipe the learning progress in it.
    fn load_from(path: &std::path::Path) -> Self {
        if !exists(path) {
            return Self::default();
        }
        read_limited(path).and_then(|t| Self::from_profile(&t)).unwrap_or_else(|_| {
            #[cfg(not(target_arch = "wasm32"))]
            let _ = std::fs::copy(path, path.with_extension("json.bad"));
            #[cfg(target_arch = "wasm32")]
            let _ = read_limited(path).map(|t| write_atomic(&path.with_extension("json.bad"), t.as_bytes()));
            Self::default()
        })
    }

    /// False when the file couldn't be written.
    pub fn save(&self) -> bool {
        Self::path().is_some_and(|p| write_atomic(&p, serde_json::to_string_pretty(self).unwrap_or_default().as_bytes()).is_ok())
    }

    pub fn key(&self, action: &str) -> Option<egui::Key> {
        let name = self.keys.iter().find(|k| k.0 == action).map(|k| k.1.as_str()).or_else(|| ACTIONS.iter().find(|a| a.0 == action).map(|a| a.2))?;
        egui::Key::from_name(name)
    }

    pub fn add_recent(&mut self, path: &str) {
        self.recent.retain(|r| r != path);
        self.recent.insert(0, path.to_string());
        self.recent.truncate(10);
    }
}

/// VoltCAD's own folder in Application Support.
pub fn app_dir() -> Option<PathBuf> {
    if cfg!(test) {
        // Tests never touch the real settings, nor each other's (each runs on its own thread).
        return Some(std::env::temp_dir().join(format!("voltcad_test_home_{}_{:?}", std::process::id(), std::thread::current().id())));
    }
    if cfg!(target_arch = "wasm32") {
        return Some("/app".into()); // in localStorage, see `platform::web`
    }
    std::env::var_os("HOME").map(|h| PathBuf::from(h).join("Library/Application Support/VoltCAD"))
}

/// Crash-safe write: write a sibling temp file, flush it to disk, then rename over the target, so a crash
/// or power cut leaves either the old file or the new one, never a half-written one.
#[cfg(not(target_arch = "wasm32"))]
pub fn write_atomic(path: &std::path::Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(dir) = path.parent() {
        std::fs::create_dir_all(dir)?;
    }
    // Through a link: replace the file it points to, not the link.
    let path = &std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let old = std::fs::metadata(path).map(|m| m.permissions()).ok();
    if old.as_ref().is_some_and(|p| p.readonly()) {
        return Err(std::io::Error::new(std::io::ErrorKind::PermissionDenied, "the file is read-only"));
    }
    let tmp = path.with_extension(format!("{}.tmp", path.extension().and_then(|e| e.to_str()).unwrap_or("")));
    let mut f = match std::fs::File::create(&tmp) {
        Ok(f) => f,
        // shortcut: the App Sandbox grants only the picked file, not a sibling, so this write isn't crash-safe;
        // use NSFileManager's item replacement folder for the first sandboxed release.
        Err(e) if e.kind() == std::io::ErrorKind::PermissionDenied => {
            let mut f = std::fs::File::create(path)?;
            f.write_all(bytes)?;
            return f.sync_all();
        }
        Err(e) => return Err(e),
    };
    // A private file (0600) stays private.
    let done = old.map_or(Ok(()), |p| f.set_permissions(p)).and_then(|()| f.write_all(bytes)).and_then(|()| f.sync_all()).and_then(|()| std::fs::rename(&tmp, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    done
}

#[cfg(target_arch = "wasm32")]
pub use crate::platform::web::write as write_atomic;

pub fn exists(path: &std::path::Path) -> bool {
    #[cfg(target_arch = "wasm32")]
    return crate::platform::web::read(path).is_some();
    #[cfg(not(target_arch = "wasm32"))]
    path.exists()
}

/// The files and folders directly in `dir`; none when it can't be read.
pub fn list(dir: &std::path::Path) -> Vec<PathBuf> {
    #[cfg(target_arch = "wasm32")]
    return crate::platform::web::list(dir);
    #[cfg(not(target_arch = "wasm32"))]
    std::fs::read_dir(dir).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default()
}

/// A project name as a file name to suggest: no folder separators.
pub fn file_stem(name: &str) -> String {
    name.replace(['/', ':', '\\'], "-")
}

/// Largest project or library file VoltCAD will open (guards against huge or hostile files).
pub const MAX_OPEN_BYTES: u64 = 20 * 1024 * 1024;

/// Read a text file the person picked, refusing anything over MAX_OPEN_BYTES.
#[cfg(target_arch = "wasm32")]
pub fn read_limited(path: &std::path::Path) -> Result<String, String> {
    crate::platform::web::read(path).ok_or_else(|| "file not found".into())
}

/// Read a text file the person picked, refusing anything over MAX_OPEN_BYTES.
#[cfg(not(target_arch = "wasm32"))]
pub fn read_limited(path: &std::path::Path) -> Result<String, String> {
    let len = std::fs::metadata(path).map_err(|e| e.to_string())?.len();
    if len > MAX_OPEN_BYTES {
        return Err(format!("file is {} MB; the limit is {} MB", len / 1_048_576, MAX_OPEN_BYTES / 1_048_576));
    }
    std::fs::read_to_string(path).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn atomic_write_replaces_and_limit_is_enforced() {
        let dir = std::env::temp_dir().join(format!("voltcad_test_{}", std::process::id()));
        let p = dir.join("a.voltcad");
        write_atomic(&p, b"one").unwrap();
        write_atomic(&p, b"two").unwrap();
        assert_eq!(read_limited(&p).unwrap(), "two");
        assert!(!dir.join("a.voltcad.tmp").exists());
        let mut st = Settings { ui_scale: 9.0, grid_mm: 3.0, theme: 1, ..Settings::default() };
        st.bookmarks.push("dol".into());
        let back = Settings::from_profile(&st.to_profile()).unwrap();
        assert_eq!(back.theme, 1);
        assert_eq!(back.bookmarks, vec!["dol".to_string()]);
        assert!(back.ui_scale <= 1.6 && back.grid_mm == 5.0, "imported values are clamped");
        assert!(Settings::from_profile("[1,2]").is_err() && Settings::from_profile("nope").is_err());
        assert!(!Settings::default().ai_enabled, "Ask AI is off by default");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_shared_profile_has_no_file_paths() {
        let st = Settings { recent: vec!["/Users/someone/Client X/plant.voltcad".into()], ..Settings::default() };
        assert!(!st.to_profile().contains("someone"));
    }

    #[test]
    fn a_damaged_settings_file_is_kept_and_odd_values_are_clamped() {
        let dir = std::env::temp_dir().join(format!("voltcad_test_bad_{}", std::process::id()));
        let p = dir.join("settings.json");
        write_atomic(&p, br#"{"autosave": true, "autosave_min": 0, "ui_scale": 50.0}"#).unwrap();
        let s = Settings::load_from(&p);
        assert!(s.autosave && s.autosave_min == 1 && s.ui_scale <= 1.6, "autosave_min 0 would write the file on every frame");
        write_atomic(&p, b"{\"completed_lessons\": [\"dol\"").unwrap();
        assert!(Settings::load_from(&p) == Settings::default());
        assert!(std::fs::read_to_string(dir.join("settings.json.bad")).unwrap().contains("dol"));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[cfg(unix)]
    #[test]
    fn saving_keeps_permissions_links_and_works_without_folder_access() {
        use std::os::unix::fs::PermissionsExt;
        let dir = std::env::temp_dir().join(format!("voltcad_test_perm_{}", std::process::id()));
        let p = dir.join("a.voltcad");
        write_atomic(&p, b"one").unwrap();
        let mode = |m: u32, f: &std::path::Path| std::fs::set_permissions(f, std::fs::Permissions::from_mode(m)).unwrap();
        mode(0o600, &p);
        write_atomic(&p, b"two").unwrap();
        assert_eq!(std::fs::metadata(&p).unwrap().permissions().mode() & 0o777, 0o600, "a private file stays private");
        let link = dir.join("link.voltcad");
        std::os::unix::fs::symlink(&p, &link).unwrap();
        write_atomic(&link, b"three").unwrap();
        assert!(link.is_symlink() && std::fs::read(&p).unwrap() == b"three");
        // Like the App Sandbox: the file may be written, but nothing may be created beside it.
        mode(0o500, &dir);
        let r = write_atomic(&p, b"four");
        mode(0o700, &dir);
        r.unwrap();
        assert_eq!(std::fs::read(&p).unwrap(), b"four");
        mode(0o400, &p);
        assert!(write_atomic(&p, b"five").is_err(), "a read-only file is not replaced");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
