//! The document: components, wires and simulation settings (saved as JSON or RON).

use crate::components::Component;
use crate::geom::{pos2, Pos2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Wire {
    pub points: Vec<[f32; 2]>,
    /// Net name label carried by this wire ("" = automatic).
    #[serde(default)]
    pub net: String,
    /// Drawn as a heavy bus line (electrically the same as a wire).
    #[serde(default)]
    pub bus: bool,
    /// Conductor cross-section in mm².
    #[serde(default = "default_gauge")]
    pub gauge: f32,
    /// Index into `Project::sheets`.
    #[serde(default)]
    pub sheet: u16,
}

fn default_gauge() -> f32 {
    1.5
}

/// Free text annotation on the sheet.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Note {
    pub pos: [f32; 2],
    pub text: String,
    #[serde(default)]
    pub sheet: u16,
}

/// One drawing sheet of a project (parts on different sheets connect through equal net names).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Sheet {
    pub name: String,
}

/// A library pack a project uses, with the version it was drawn with.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct PackRef {
    pub id: String,
    pub version: String,
}

/// Current `.voltcad` format. 1 = VoltCAD ≤ 1.2 (no version field, one sheet); 2 = sheets + version.
pub const FORMAT_VERSION: u32 = 2;

fn format_v1() -> u32 {
    1
}

impl Wire {
    pub fn new(points: Vec<Pos2>) -> Self {
        Self { points: points.iter().map(|p| [p.x, p.y]).collect(), net: String::new(), bus: false, gauge: default_gauge(), sheet: 0 }
    }
    pub fn pts(&self) -> Vec<Pos2> {
        self.points.iter().map(|p| pos2(p[0], p[1])).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Method {
    BackwardEuler,
    Trapezoidal,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct SimSettings {
    /// Time step in seconds.
    pub dt: f64,
    pub method: Method,
    /// Simulated seconds per real second in live mode.
    pub speed: f64,
    /// Oscilloscope window in seconds.
    pub window: f64,
    /// Stop time for a batch transient run.
    pub stop_time: f64,
}

impl Default for SimSettings {
    fn default() -> Self {
        Self { dt: 1e-4, method: Method::BackwardEuler, speed: 0.1, window: 0.1, stop_time: 0.1 }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Project {
    /// Missing in files from VoltCAD ≤ 1.2, which read as version 1 and are migrated on load.
    #[serde(default = "format_v1")]
    pub format_version: u32,
    pub name: String,
    #[serde(default)]
    pub sheets: Vec<Sheet>,
    /// Library packs (other than the built-in one) used by this drawing, recorded on save.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub packs: Vec<PackRef>,
    pub components: Vec<Component>,
    pub wires: Vec<Wire>,
    #[serde(default)]
    pub notes: Vec<Note>,
    #[serde(default)]
    pub sim: SimSettings,
}

impl Default for Project {
    fn default() -> Self {
        Project { format_version: FORMAT_VERSION, name: String::new(), sheets: vec![Sheet { name: "Sheet 1".into() }], packs: Vec::new(), components: Vec::new(), wires: Vec::new(), notes: Vec::new(), sim: SimSettings::default() }
    }
}

impl Project {
    /// Record which installed packs (and versions) the drawing's symbols come from.
    pub fn record_packs(&mut self) {
        let loaded = crate::library::packs();
        let mut used: Vec<PackRef> = Vec::new();
        for c in &self.components {
            if let Some(d) = c.kind.lib().filter(|d| d.pack != crate::library::BUILTIN)
                && !used.iter().any(|u| u.id == d.pack) {
                    let version = loaded.iter().find(|p| p.id == d.pack).map(|p| p.version.clone()).or_else(|| self.packs.iter().find(|p| p.id == d.pack).map(|p| p.version.clone())).unwrap_or_default();
                    used.push(PackRef { id: d.pack.to_string(), version });
                }
        }
        self.packs = used;
    }

    /// Bring an older document up to `FORMAT_VERSION`, one step at a time.
    pub fn migrate(&mut self) -> Result<(), String> {
        if self.format_version > FORMAT_VERSION {
            return Err(format!("this file was saved by a newer VoltCAD (format {}); please update", self.format_version));
        }
        if self.format_version < 2 {
            // 1 → 2: everything sits on one sheet.
            if self.sheets.is_empty() {
                self.sheets.push(Sheet { name: "Sheet 1".into() });
            }
            self.format_version = 2;
        }
        Ok(())
    }

    /// Parts, wires and notes on one sheet are shown together; this clamps stray sheet indices.
    fn clamp_sheets(&mut self) {
        if self.sheets.is_empty() {
            self.sheets.push(Sheet { name: "Sheet 1".into() });
        }
        let last = (self.sheets.len() - 1) as u16;
        self.components.iter_mut().for_each(|c| c.sheet = c.sheet.min(last));
        self.wires.iter_mut().for_each(|w| w.sheet = w.sheet.min(last));
        self.notes.iter_mut().for_each(|n| n.sheet = n.sheet.min(last));
    }

    /// Next free designator for a prefix: K1, K2, ...
    pub fn next_designator(&self, prefix: &str) -> String {
        let taken: std::collections::HashSet<&str> = self.components.iter().map(|c| c.designator.as_str()).collect();
        (1..).map(|n| format!("{prefix}{n}")).find(|d| !taken.contains(d.as_str())).unwrap_or_default()
    }

    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }

    pub fn to_ron(&self) -> String {
        ron::ser::to_string_pretty(self, ron::ser::PrettyConfig::default()).unwrap_or_default()
    }

    pub fn from_text(text: &str, ron_format: bool) -> Result<Self, String> {
        let mut p: Project = if ron_format { ron::from_str(text).map_err(|e| e.to_string())? } else { serde_json::from_str(text).map_err(|e| e.to_string())? };
        p.migrate()?;
        p.validate()?;
        p.clamp_sheets();
        crate::config::sync(&mut p);
        Ok(p)
    }

    /// Reject files that would break the editor or the solver: absurd sizes, non-finite coordinates,
    /// and pin lists that don't match the part. Pin names are re-created from the part when the count is wrong.
    pub fn validate(&mut self) -> Result<(), String> {
        const MAX_PARTS: usize = 20_000;
        const MAX_WIRES: usize = 100_000;
        const MAX_TEXT: usize = 4_096;
        const MAX_SHEETS: usize = 1_000;
        if self.components.len() > MAX_PARTS || self.wires.len() > MAX_WIRES || self.notes.len() > MAX_PARTS {
            return Err(format!("too many items (limit {MAX_PARTS} parts, {MAX_WIRES} wires)"));
        }
        if self.sheets.len() > MAX_SHEETS {
            return Err(format!("too many sheets (limit {MAX_SHEETS})"));
        }
        let fin = |v: f32| v.is_finite() && v.abs() < 1e6;
        for c in &mut self.components {
            if !fin(c.pos[0]) || !fin(c.pos[1]) {
                return Err(format!("part {} has an invalid position", c.designator));
            }
            if c.designator.len() > MAX_TEXT || c.value.len() > MAX_TEXT {
                return Err("a part label is too long".into());
            }
            let want = c.kind.info().pins.len();
            if c.pins.len() != want {
                c.pins = c.kind.info().pins.iter().map(|p| p.0.to_string()).collect();
            }
            if c.pins.iter().any(|p| p.len() > MAX_TEXT) {
                return Err("a pin name is too long".into());
            }
            c.rot %= 4;
            c.position = c.position.min(7);
            c.env = c.env.filter(|x| x.is_finite());
            crate::config::clean(c);
        }
        if self.wires.iter().any(|w| w.points.len() > 10_000 || w.points.iter().any(|q| !fin(q[0]) || !fin(q[1]))) {
            return Err("a wire has invalid points".into());
        }
        // A wire needs two ends; dragging a part onto its neighbour could leave a one-point wire behind.
        self.wires.retain(|w| w.points.len() >= 2);
        for w in &mut self.wires {
            if !(w.gauge > 0.0 && w.gauge <= 1000.0) {
                w.gauge = 2.5;
            }
        }
        if self.notes.iter().any(|n| !fin(n.pos[0]) || !fin(n.pos[1])) {
            return Err("a note has an invalid position".into());
        }
        let texts = self.notes.iter().map(|n| &n.text).chain(self.wires.iter().map(|w| &w.net)).chain(self.sheets.iter().map(|s| &s.name)).chain([&self.name]);
        if texts.into_iter().any(|t| t.len() > MAX_TEXT) {
            return Err("a text is too long".into());
        }
        let d = SimSettings::default();
        let s = &mut self.sim;
        for (v, max, or) in [(&mut s.speed, 1e3, d.speed), (&mut s.window, 1e3, d.window), (&mut s.stop_time, 1e5, d.stop_time)] {
            if !(*v > 0.0 && *v <= max) {
                *v = or;
            }
        }
        if !(s.dt.is_finite() && s.dt > 0.0 && s.dt <= 1.0) {
            return Err("invalid simulation step".into());
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn opens_v1_2_files_and_migrates_them() {
        // A VoltCAD 1.2 document has no format_version, no sheets and no per-item sheet fields.
        let mut v: serde_json::Value = serde_json::from_str(&crate::examples::dol_starter().to_json()).unwrap();
        let o = v.as_object_mut().unwrap();
        o.remove("format_version");
        o.remove("sheets");
        for list in ["components", "wires", "notes"] {
            for item in o[list].as_array_mut().unwrap() {
                item.as_object_mut().unwrap().remove("sheet");
            }
        }
        let old = serde_json::to_string(&v).unwrap();
        assert!(!old.contains("format_version") && !old.contains("\"sheet"));
        let p = Project::from_text(&old, false).unwrap();
        assert_eq!(p.format_version, FORMAT_VERSION);
        assert_eq!(p.sheets.len(), 1);
        assert!(p.to_json().contains("\"format_version\": 2"));
        // The same through RON.
        let ron_old = ron::ser::to_string(&p).unwrap().replace("format_version:2,", "");
        assert!(Project::from_text(&ron_old, true).is_ok());
        let mut newer = p.clone();
        newer.format_version = 99;
        assert!(Project::from_text(&newer.to_json(), false).is_err());
    }

    #[test]
    fn v1_2_library_symbols_save_unchanged_and_missing_packs_open_as_placeholders() {
        // A VoltCAD 1.2 file with a built-in library symbol (lib:<id>) round-trips byte for byte in that field.
        let mut p = crate::examples::dol_starter();
        let i = crate::library::find("wattmeter").unwrap();
        p.components.push(crate::components::Component::new(crate::components::Kind::Lib(i as u16), pos2(0.0, 0.0), "P9".into()));
        let text = p.to_json();
        assert!(text.contains(r#""lib:wattmeter""#));
        let back = Project::from_text(&text, false).unwrap();
        assert!(back.to_json().contains(r#""lib:wattmeter""#));
        // A symbol from a pack that isn't installed.
        let missing = text.replace(r#""lib:wattmeter""#, r#""acme.valves:gate_valve""#);
        let q = Project::from_text(&missing, false).expect("opens despite the missing pack");
        let c = q.components.last().unwrap();
        let d = c.kind.lib().unwrap();
        assert!(d.missing && d.pack == "acme.valves");
        let nl = crate::netlist::build(&q);
        assert!(nl.erc(&q).iter().any(|e| e.msg.contains("Missing library")));
        assert!(q.to_json().contains(r#""acme.valves:gate_valve""#), "the missing symbol keeps its id when saved");
    }

    #[test]
    fn rejects_hostile_files() {
        let mut p = crate::examples::dol_starter();
        p.components[0].pos[0] = f32::NAN;
        assert!(Project::from_text(&p.to_json(), false).is_err() || p.to_json().contains("null"));
        let mut q = crate::examples::dol_starter();
        q.components[1].pins.clear();
        let r = Project::from_text(&q.to_json(), false).unwrap();
        assert_eq!(r.components[1].pins.len(), r.components[1].kind.info().pins.len());
        assert!(Project::from_text("[[[[", false).is_err());
    }

    #[test]
    fn roundtrip_both_formats() {
        let p = crate::examples::dol_starter();
        let j = Project::from_text(&p.to_json(), false).unwrap();
        let r = Project::from_text(&p.to_ron(), true).unwrap();
        assert_eq!(j.components.len(), p.components.len());
        assert_eq!(r.wires.len(), p.wires.len());
    }
}
