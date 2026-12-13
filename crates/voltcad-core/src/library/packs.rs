//! Versioned library packs. The built-in symbols are pack `voltcad.builtin` (always present); installed
//! packs are `.voltlib` files with the same manifest (`id`, `name`, `version`, `min_app`, `author`,
//! `description`, `symbols`). Every entry is checked before a pack is accepted, and a pack with any refused
//! entry is never loaded half-way. Symbol ids are `<pack>:<id>`; the built-in pack keeps plain ids
//! (saved as `lib:<id>`, as in VoltCAD 1.2). A symbol whose pack is missing becomes a dashed placeholder.

use super::{f, leak, parse_model, render, LibDef};
use crate::components::{Category, Prim};
use crate::geom::{pos2, vec2, Rect};
use serde_json::Value;
use std::sync::{OnceLock, RwLock};

/// Id of the built-in pack.
pub const BUILTIN: &str = "voltcad.builtin";
/// Most symbols in the whole registry: `Kind::Lib` holds a 16-bit index.
const MAX_REGISTRY: usize = 60_000;
/// Most missing symbols that get a placeholder while the app runs (each one copies the registry).
const MAX_MISSING: usize = 300;
/// Longest text in a symbol, and the farthest a drawing may reach (a dashed line to 1e30 would never finish).
const MAX_TEXT: usize = 200;
const MAX_REACH: f64 = 2000.0;
/// Most symbols one pack may hold.
pub const MAX_SYMBOLS: usize = 5000;
const PRIMITIVES: [&str; 23] = ["arc", "box", "circle", "co", "coil", "dash", "delay", "isomark", "key", "line", "link", "nc", "no", "poly", "proc", "push", "roller", "rotary", "text", "thermal", "toggle", "tripbox", "xmark"];
const MODELS: [&str; 13] = ["", "switch", "coil", "breaker", "dc_supply", "xfmr3", "bridge", "motor", "meter", "sensor", "short", "ground", "open"];
const CATEGORIES: [&str; 8] = ["switching", "relays", "protection", "power", "motors", "metering", "sensors", "terminals"];

/// A pack's manifest (without its symbols).
#[derive(Clone, Debug, PartialEq)]
pub struct PackInfo {
    pub id: String,
    pub name: String,
    pub version: String,
    pub min_app: String,
    pub author: String,
    pub description: String,
    pub symbols: usize,
}

/// A checked pack: its manifest, the entries that passed, and why the others were refused.
#[derive(Debug)]
pub struct PackReport {
    pub info: PackInfo,
    pub accepted: Vec<Value>,
    /// Isometric component studies the pack brings (optional `iso` list).
    pub iso: Vec<crate::iso::Model>,
    pub rejected: Vec<String>,
}

/// "1.4.2" → (1, 4, 2); missing parts are 0.
pub fn semver(v: &str) -> Option<(u32, u32, u32)> {
    let mut it = v.trim().split('.').map(|x| x.parse::<u32>());
    let a = it.next()?.ok()?;
    let b = it.next().unwrap_or(Ok(0)).ok()?;
    let c = it.next().unwrap_or(Ok(0)).ok()?;
    if it.next().is_some() {
        return None;
    }
    Some((a, b, c))
}

fn manifest(v: &Value) -> Result<PackInfo, String> {
    let st = |k: &str| v.get(k).and_then(Value::as_str).map(str::to_string);
    let id = st("id").filter(|s| !s.is_empty() && s.len() <= 64 && !s.starts_with('.') && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c))).ok_or("the pack has no valid id (letters, digits, . _ -)")?; // also a folder name: never ".."
    let version = st("version").filter(|s| semver(s).is_some()).ok_or("the pack has no valid version (like 1.0.0)")?;
    let min_app = st("min_app").unwrap_or_else(|| "1.3.0".into());
    if semver(&min_app).is_none() {
        return Err("min_app is not a version".into());
    }
    let n = v.get("symbols").and_then(Value::as_array).map_or(0, Vec::len);
    Ok(PackInfo { id, name: st("name").unwrap_or_default(), version, min_app, author: st("author").unwrap_or_default(), description: st("description").unwrap_or_default(), symbols: n })
}

/// Every number within reach and every text short, at any depth.
fn sane(v: &Value) -> bool {
    match v {
        Value::Number(n) => n.as_f64().is_some_and(|x| x.abs() <= MAX_REACH),
        Value::String(s) => s.len() <= MAX_TEXT,
        Value::Array(a) => a.iter().all(sane),
        _ => true,
    }
}

/// Fewest pins the simulation of a model touches by position.
fn min_pins(model: &str, out: &str) -> usize {
    match (model, out) {
        ("xfmr3", _) => 7,
        ("dc_supply" | "bridge", _) => 4,
        ("sensor", "pnp" | "npn") => 3,
        ("coil" | "sensor", _) => 2,
        _ => 1,
    }
}

/// Check one symbol entry: its id when accepted, the reason when refused.
fn check_symbol(e: &Value) -> Result<String, String> {
    let id = e.get("id").and_then(Value::as_str).filter(|s| !s.is_empty() && !s.contains(':') && s.len() <= 64).ok_or("missing or invalid id")?;
    for k in ["name", "prefix"] {
        if e.get(k).and_then(Value::as_str).is_none_or(str::is_empty) {
            return Err(format!("{id}: missing {k}"));
        }
    }
    if ["name", "prefix", "value", "type", "iso_model", "draw", "pins"].iter().any(|k| !e.get(k).is_none_or(sane)) {
        return Err(format!("{id}: a number or text is out of range"));
    }
    let cat = e.get("cat").and_then(Value::as_str).unwrap_or("");
    if !CATEGORIES.contains(&cat) {
        return Err(format!("{id}: unknown category \"{cat}\""));
    }
    let pins = e.get("pins").and_then(Value::as_array).ok_or(format!("{id}: no pin list"))?;
    if pins.is_empty() || pins.len() > 64 {
        return Err(format!("{id}: needs 1 to 64 pins"));
    }
    let mut names = std::collections::HashSet::new();
    let mut extent = Rect::NOTHING;
    for p in pins {
        let (Some(n), Some(x), Some(y)) = (p.get(0).and_then(Value::as_str), p.get(1).and_then(Value::as_f64), p.get(2).and_then(Value::as_f64)) else { return Err(format!("{id}: a pin is not [name, x, y]")) };
        if !x.is_finite() || !y.is_finite() || x.abs() > 400.0 || y.abs() > 400.0 {
            return Err(format!("{id}: pin {n} is off the drawing area"));
        }
        names.insert(n);
        extent.extend_with(pos2(x as f32, y as f32));
    }
    let draw = e.get("draw").and_then(Value::as_array).ok_or(format!("{id}: no drawing"))?;
    if draw.is_empty() || draw.len() > 400 {
        return Err(format!("{id}: the drawing needs 1 to 400 primitives"));
    }
    for d in draw {
        let tag = d.get(0).and_then(Value::as_str).unwrap_or("");
        if !PRIMITIVES.contains(&tag) {
            return Err(format!("{id}: unknown drawing primitive \"{tag}\""));
        }
    }
    // The pins must sit on (or right next to) the drawing.
    let def = build_def(e, BUILTIN);
    let mut body = Rect::NOTHING;
    for prim in render(&def, false, 0, "", false) {
        match prim {
            Prim::Line(a, c) | Prim::Dash(a, c) => {
                body.extend_with(a.to_pos2());
                body.extend_with(c.to_pos2());
            }
            Prim::Poly(v, _) => v.iter().for_each(|q| body.extend_with(q.to_pos2())),
            Prim::Circle(c, r) | Prim::Dot(c, r) => body = body.union(Rect::from_center_size(c.to_pos2(), vec2(2.0 * r, 2.0 * r))),
            Prim::Text(c, _, _) => body.extend_with(c.to_pos2()),
        }
    }
    let body = body.expand(24.0);
    if !(body.contains(extent.min) && body.contains(extent.max)) {
        return Err(format!("{id}: the pins don't match the drawing"));
    }
    let m = e.get("model");
    let model = m.and_then(|m| m.get("type")).and_then(Value::as_str).unwrap_or("");
    if !MODELS.contains(&model) {
        return Err(format!("{id}: unknown model \"{model}\""));
    }
    let need = min_pins(model, m.and_then(|m| m.get("out")).and_then(Value::as_str).unwrap_or(""));
    if pins.len() < need {
        return Err(format!("{id}: the {model} model needs {need} pins"));
    }
    // Pin numbers used by the model must exist.
    let mut refs = Vec::new();
    if let Some(m) = m {
        for k in ["poles", "windings"] {
            for p in m.get(k).and_then(Value::as_array).into_iter().flatten() {
                refs.extend([p.get(0), p.get(1)].into_iter().flatten().filter_map(Value::as_u64));
            }
        }
        for k in ["coil", "ipath", "v"] {
            refs.extend(m.get(k).and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_u64));
        }
    }
    if refs.iter().any(|&r| r as usize >= pins.len()) {
        return Err(format!("{id}: the model uses a pin that doesn't exist"));
    }
    Ok(id.to_string())
}

/// Check a whole pack (manifest and every symbol) for the running app version.
pub fn check_pack(text: &str, app_version: &str) -> Result<PackReport, String> {
    let v: Value = serde_json::from_str(text).map_err(|e| format!("not a library pack: {e}"))?;
    if !v.is_object() {
        return Err("not a library pack (expected a JSON object with a manifest)".into());
    }
    let info = manifest(&v)?;
    if semver(&info.min_app) > semver(app_version) {
        return Err(format!("{} needs VoltCAD {} or newer (this is {app_version})", info.id, info.min_app));
    }
    let syms = v.get("symbols").and_then(Value::as_array).ok_or("the pack has no symbols list")?;
    if syms.is_empty() {
        return Err("the pack has no symbols".into());
    }
    if syms.len() > MAX_SYMBOLS {
        return Err(format!("the pack has {} symbols; the limit is {MAX_SYMBOLS}", syms.len()));
    }
    let mut seen = std::collections::HashSet::new();
    let (mut accepted, mut rejected) = (Vec::new(), Vec::new());
    for (k, e) in syms.iter().enumerate() {
        match check_symbol(e) {
            Ok(id) if seen.insert(id.clone()) => accepted.push(e.clone()),
            Ok(id) => rejected.push(format!("#{k} {id}: id used twice in the pack")),
            Err(why) => rejected.push(format!("#{k} {why}")),
        }
    }
    let mut iso = Vec::new();
    for (k, m) in v.get("iso").and_then(Value::as_array).into_iter().flatten().enumerate() {
        match crate::iso::parse(&m.to_string()) {
            Ok(m) => iso.push(m),
            Err(why) => rejected.push(format!("iso #{k} {why}")),
        }
    }
    Ok(PackReport { info, accepted, iso, rejected })
}

/// Wrap a VoltCAD 1.2 `user_symbols.json` (a bare array) as pack `user.imported` 1.0.0.
pub fn wrap_user_symbols(array_text: &str) -> Result<String, String> {
    let v: Value = serde_json::from_str(array_text).map_err(|e| e.to_string())?;
    let Value::Array(symbols) = v else { return Err("not a list of symbols".into()) };
    let m = serde_json::json!({
        "id": "user.imported", "name": "Imported symbols", "version": "1.0.0", "min_app": "1.3.0",
        "author": "You", "description": "Symbols imported in VoltCAD 1.2, moved into a pack.", "symbols": symbols
    });
    serde_json::to_string_pretty(&m).map_err(|e| e.to_string())
}

pub(super) fn build_def(d: &Value, pack: &'static str) -> LibDef {
    let st = |k: &str| leak(d.get(k).and_then(Value::as_str).unwrap_or(""));
    let pins: Vec<(&'static str, f32, f32)> = d["pins"].as_array().map(|a| a.iter().map(|p| (leak(p[0].as_str().unwrap_or("?")), f(p, 1), f(p, 2))).collect()).unwrap_or_default();
    let category = match d["cat"].as_str().unwrap_or("") {
        "switching" => Category::Switching,
        "relays" => Category::Relays,
        "protection" => Category::Protection,
        "power" => Category::Power,
        "motors" => Category::Motors,
        "metering" => Category::Metering,
        "sensors" => Category::Sensors,
        _ => Category::Terminals,
    };
    let raw = d.get("id").and_then(Value::as_str).unwrap_or("");
    let id = if pack == BUILTIN { leak(raw) } else { leak(&format!("{pack}:{raw}")) };
    let mut def = LibDef {
        id,
        pack,
        missing: false,
        name: st("name"),
        category,
        prefix: st("prefix"),
        value: st("value"),
        typ: st("type"),
        model: parse_model(&d["model"], pins.len()),
        pins,
        draw: d["draw"].as_array().cloned().unwrap_or_default().leak(),
        bbox: Rect::NOTHING,
        iso_model: st("iso_model"),
    };
    let mut b = Rect::NOTHING;
    for p in &def.pins {
        b.extend_with(pos2(p.1, p.2));
    }
    for prim in render(&def, false, 0, "", false) {
        match prim {
            Prim::Line(a, c) | Prim::Dash(a, c) => {
                b.extend_with(a.to_pos2());
                b.extend_with(c.to_pos2());
            }
            Prim::Poly(v, _) => v.iter().for_each(|q| b.extend_with(q.to_pos2())),
            Prim::Circle(c, r) | Prim::Dot(c, r) => b = b.union(Rect::from_center_size(c.to_pos2(), vec2(2.0 * r, 2.0 * r))),
            Prim::Text(c, _, s) => b.extend_with(c.to_pos2() - vec2(s * 0.6, 0.0)),
        }
    }
    def.bbox = if b.is_positive() { b.expand(2.0) } else { Rect::from_center_size(pos2(0.0, 0.0), vec2(60.0, 40.0)) };
    def
}

/// Installed packs' texts, handed in by the app before the library is first used.
static INSTALLED: OnceLock<Vec<String>> = OnceLock::new();
/// The registry: append-only so `Kind::Lib(index)` stays valid; each growth leaks a new slice.
static REG: RwLock<Option<&'static [LibDef]>> = RwLock::new(None);
static PACKS: RwLock<Vec<PackInfo>> = RwLock::new(Vec::new());

/// Give the library the installed packs' texts (call once, before its first use).
pub fn set_installed_packs(texts: Vec<String>) {
    let _ = INSTALLED.set(texts);
}

fn builtin_text() -> &'static str {
    include_str!("symbols.json")
}

fn load_all() -> Vec<LibDef> {
    let mut defs = Vec::new();
    let mut packs: Vec<PackInfo> = Vec::new();
    let texts = std::iter::once(builtin_text()).chain(INSTALLED.get().into_iter().flatten().map(String::as_str));
    for text in texts {
        let Ok(r) = check_pack(text, env!("CARGO_PKG_VERSION")) else { continue };
        // A pack with refused entries isn't loaded at all; the first copy of an id wins.
        if !r.rejected.is_empty() || packs.iter().any(|p| p.id == r.info.id) || defs.len() + r.accepted.len() > MAX_REGISTRY {
            continue;
        }
        let pack = leak(&r.info.id);
        defs.extend(r.accepted.iter().map(|d| build_def(d, pack)));
        crate::iso::register(r.iso);
        packs.push(r.info);
    }
    if let Ok(mut p) = PACKS.write() {
        *p = packs;
    }
    defs
}

/// Every symbol: the built-in pack first, then installed packs, then placeholders for missing ones.
pub fn lib() -> &'static [LibDef] {
    if let Some(l) = *REG.read().unwrap_or_else(|e| e.into_inner()) {
        return l;
    }
    let mut w = REG.write().unwrap_or_else(|e| e.into_inner());
    if let Some(l) = *w {
        return l;
    }
    let l: &'static [LibDef] = Box::leak(load_all().into_boxed_slice());
    *w = Some(l);
    l
}

fn append(more: Vec<LibDef>) -> usize {
    let first = lib().len();
    let mut w = REG.write().unwrap_or_else(|e| e.into_inner());
    let old = w.unwrap_or(&[]);
    let mut all: Vec<LibDef> = old.iter().map(LibDef::duplicate).collect();
    all.extend(more);
    *w = Some(Box::leak(all.into_boxed_slice()));
    first
}

/// The packs loaded now (built-in first).
pub fn packs() -> Vec<PackInfo> {
    lib();
    PACKS.read().map(|p| p.clone()).unwrap_or_default()
}

/// Load a newly installed pack's symbols right away. A pack id that's already loaded (an update)
/// takes effect at the next start. Returns how many symbols were added.
pub fn load_pack_now(text: &str) -> Result<usize, String> {
    let r = check_pack(text, env!("CARGO_PKG_VERSION"))?;
    if !r.rejected.is_empty() {
        return Err(format!("{} entries refused", r.rejected.len()));
    }
    if packs().iter().any(|p| p.id == r.info.id) {
        return Ok(0);
    }
    if lib().len() + r.accepted.len() > MAX_REGISTRY {
        return Err("too many symbols are loaded".into());
    }
    let pack = leak(&r.info.id);
    let n = r.accepted.len();
    crate::iso::register(r.iso);
    append(r.accepted.iter().map(|d| build_def(d, pack)).collect());
    if let Ok(mut p) = PACKS.write() {
        p.push(r.info);
    }
    Ok(n)
}

/// May another missing symbol get a placeholder? (A hostile file could name endless ones.)
pub(crate) fn can_hold_missing() -> bool {
    lib().iter().filter(|d| d.missing).count() < MAX_MISSING
}

/// A dashed placeholder for a symbol whose pack isn't installed, so the drawing still opens.
pub fn placeholder(full_id: &str) -> usize {
    if let Some(i) = find(full_id) {
        return i;
    }
    let short = full_id.rsplit(':').next().unwrap_or(full_id);
    let d = serde_json::json!({
        "id": short, "name": format!("Missing symbol {short}"), "cat": "terminals", "prefix": "?", "value": full_id,
        "pins": [], "draw": [["dash", -30, -20, 30, -20], ["dash", 30, -20, 30, 20], ["dash", 30, 20, -30, 20], ["dash", -30, 20, -30, -20], ["text", 0, 0, short, 8]],
        "model": {"type": "open"}
    });
    let pack = leak(if full_id.contains(':') { full_id.split(':').next().unwrap_or("unknown") } else { "unknown" });
    let mut def = build_def(&d, BUILTIN);
    def.id = leak(full_id);
    def.pack = pack;
    def.missing = true;
    append(vec![def])
}

/// The built-in pack as a `.voltlib` file, for export.
pub fn export_json() -> String {
    builtin_text().to_string()
}

/// Find a symbol: plain ids are the built-in pack (also `voltcad.builtin:<id>`), others `<pack>:<id>`.
pub fn find(id: &str) -> Option<usize> {
    let id = id.strip_prefix("voltcad.builtin:").unwrap_or(id);
    lib().iter().position(|d| d.id == id)
}

impl LibDef {
    fn duplicate(&self) -> LibDef {
        LibDef { id: self.id, pack: self.pack, missing: self.missing, name: self.name, category: self.category, prefix: self.prefix, value: self.value, typ: self.typ, pins: self.pins.clone(), draw: self.draw, model: self.model.clone(), bbox: self.bbox, iso_model: self.iso_model }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pack(id: &str, version: &str, min_app: &str, symbols: Value) -> String {
        serde_json::json!({"id": id, "name": "Test", "version": version, "min_app": min_app, "author": "t", "description": "", "symbols": symbols}).to_string()
    }

    fn lamp(id: &str) -> Value {
        serde_json::json!({"id": id, "name": "Test lamp", "cat": "metering", "prefix": "H", "value": "24V", "pins": [["X1", 0, -20], ["X2", 0, 20]], "draw": [["circle", 0, 0, 12], ["line", 0, -20, 0, -12], ["line", 0, 12, 0, 20]], "model": {"type": "open"}})
    }

    #[test]
    fn builtin_is_a_valid_pack() {
        let r = check_pack(builtin_text(), env!("CARGO_PKG_VERSION")).unwrap();
        assert_eq!(r.info.id, BUILTIN);
        assert!(r.rejected.is_empty(), "built-in entries refused: {:?}", r.rejected);
        assert!(packs().iter().any(|p| p.id == BUILTIN));
    }

    #[test]
    fn invalid_entries_are_reported_and_min_app_is_enforced() {
        let mut bad = lamp("bad");
        bad["draw"] = serde_json::json!([["spiral", 0]]);
        let mut off = lamp("off");
        off["pins"] = serde_json::json!([["1", 0, -300], ["2", 0, 20]]);
        let mut model = lamp("model");
        model["model"] = serde_json::json!({"type": "meter", "ipath": [0, 7]});
        let r = check_pack(&pack("t.pack", "1.0.0", "1.3.0", serde_json::json!([lamp("ok"), lamp("ok"), bad, off, model])), "1.3.0").unwrap();
        assert_eq!(r.accepted.len(), 1);
        assert_eq!(r.rejected.len(), 4, "{:?}", r.rejected);
        assert!(r.rejected.iter().any(|x| x.contains("used twice")) && r.rejected.iter().any(|x| x.contains("primitive")) && r.rejected.iter().any(|x| x.contains("don't match")) && r.rejected.iter().any(|x| x.contains("doesn't exist")));
        assert!(check_pack(&pack("t.future", "1.0.0", "9.0.0", serde_json::json!([lamp("a")])), "1.3.0").unwrap_err().contains("needs VoltCAD 9.0.0"));
        assert!(check_pack("[1]", "1.3.0").is_err());
        assert!(check_pack(&pack("bad id!", "1.0.0", "1.3.0", serde_json::json!([lamp("a")])), "1.3.0").is_err());
    }

    #[test]
    fn hostile_packs_are_refused() {
        for id in ["..", ".", ".hidden"] {
            assert!(check_pack(&pack(id, "1.0.0", "1.3.0", serde_json::json!([lamp("a")])), "1.3.0").is_err(), "{id} is a folder name");
        }
        let mut far = lamp("far");
        far["draw"] = serde_json::json!([["dash", 0, 0, 1e30, 0]]);
        let mut long = lamp("long");
        long["name"] = serde_json::json!("x".repeat(10_000));
        let mut coil = lamp("coil");
        coil["pins"] = serde_json::json!([["A1", 0, -20]]);
        coil["model"] = serde_json::json!({"type": "coil"});
        let r = check_pack(&pack("t.hostile", "1.0.0", "1.3.0", serde_json::json!([far, long, coil])), "1.3.0").unwrap();
        assert_eq!((r.accepted.len(), r.rejected.len()), (0, 3), "{:?}", r.rejected);
    }

    #[test]
    fn installed_pack_symbols_are_namespaced_and_missing_ones_get_placeholders() {
        let n = load_pack_now(&pack("acme.lamps", "1.0.0", "1.3.0", serde_json::json!([lamp("red")]))).unwrap();
        assert_eq!(n, 1);
        let i = find("acme.lamps:red").expect("namespaced id");
        assert_eq!(lib()[i].pack, "acme.lamps");
        assert!(find("red").is_none(), "pack symbols aren't plain ids");
        let k = placeholder("gone.pack:valve");
        assert!(lib()[k].missing && lib()[k].pack == "gone.pack");
        assert_eq!(placeholder("gone.pack:valve"), k, "one placeholder per id");
        assert_eq!(semver("1.10.2"), Some((1, 10, 2)));
        assert!(semver("1.2.3.4").is_none());
        let wrapped = wrap_user_symbols(&serde_json::json!([lamp("x")]).to_string()).unwrap();
        assert_eq!(check_pack(&wrapped, "1.3.0").unwrap().info.id, "user.imported");
    }

    #[test]
    fn packs_can_bring_component_studies() {
        let mut study: Value = serde_json::from_str(include_str!("../../../../assets/isometric/models/schneider-xb5aa31.json")).unwrap();
        study["id"] = "acme-button".into();
        let mut p: Value = serde_json::from_str(&pack("acme.iso", "1.0.0", "1.3.0", serde_json::json!([lamp("b")]))).unwrap();
        p["iso"] = serde_json::json!([study, {"id": "broken"}]);
        assert!(check_pack(&p.to_string(), "1.4.0").unwrap().rejected[0].starts_with("iso #1"));
        p["iso"] = serde_json::json!([study]);
        load_pack_now(&p.to_string()).unwrap();
        assert!(crate::iso::find("acme-button").is_some());
    }
}
