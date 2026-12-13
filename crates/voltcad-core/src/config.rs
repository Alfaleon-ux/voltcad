//! Part settings as found on the device's datasheet: contact form, colour, setting range, trip class, timer
//! function, sensor output... Ratings that were always written in the value text ("24V Green", "C16", "8A")
//! stay there; the rest is kept in `Component::cfg` and only saved when it differs from the default.

use crate::components::{parse_all, parse_seconds, parse_si, Component, Kind};
use crate::library::{find, Model, Op};
use crate::project::Project;
use std::borrow::Cow;

#[derive(Clone, Debug, PartialEq)]
pub enum Ctl {
    Choice(Vec<String>),
    Number { min: f64, max: f64, unit: &'static str },
}

#[derive(Clone, Debug, PartialEq)]
pub struct Field {
    pub key: &'static str,
    pub label: &'static str,
    pub ctl: Ctl,
    /// The setting in force: a choice, or a plain number.
    pub now: String,
}

/// Setting ranges of the Schneider TeSys LRD family (A).
pub const TOR_RANGES: [(&str, f64, f64); 16] = [
    ("LRD01", 0.1, 0.16), ("LRD02", 0.16, 0.25), ("LRD03", 0.25, 0.4), ("LRD04", 0.4, 0.63), ("LRD05", 0.63, 1.0), ("LRD06", 1.0, 1.6), ("LRD07", 1.6, 2.5), ("LRD08", 2.5, 4.0),
    ("LRD10", 4.0, 6.0), ("LRD12", 5.5, 8.0), ("LRD14", 7.0, 10.0), ("LRD16", 9.0, 13.0), ("LRD21", 12.0, 18.0), ("LRD22", 16.0, 24.0), ("LRD32", 23.0, 32.0), ("LRD35", 30.0, 38.0),
];
/// Trip class and the seconds its thermal image needs: heat grows by (r² - 1) / k, so a cold relay trips after
/// k / (r² - 1). Each k lands inside the IEC 60947-4-1 window at both 1.5 × and 7.2 × the setting.
const CLASSES: [(&str, f64); 4] = [("10A", 140.0), ("10", 210.0), ("20", 450.0), ("30", 700.0)];
const COLOURS: [(&str, &str); 6] = [("Green", "GN"), ("Red", "RD"), ("Yellow", "YE"), ("Blue", "BU"), ("White", "WH"), ("Orange", "OG")];
const CAPS: [(&str, &str); 6] = [("Green", "GN"), ("Red", "RD"), ("Black", "BK"), ("White", "WH"), ("Yellow", "YE"), ("Blue", "BU")];
const COIL_V: [&str; 7] = ["24VDC", "24VAC", "48VAC", "110VAC", "230VAC", "400VAC", "12VDC"];
pub const ON_DELAY: &str = "ON-DELAY";
pub const OFF_DELAY: &str = "OFF-DELAY";
pub const INTERVAL: &str = "INTERVAL";
pub const FLASHER: &str = "FLASHER";
const SUPPLIES: [(&str, f64, f64); 2] = [("12-24 VDC", 10.0, 36.0), ("12-48 VDC", 10.0, 58.0)];
/// Telemecanique XS5 (standard range) and XS6 (increased range) barrels, all flush mountable.
const PROX_SIZES: [&str; 8] = ["XS508 M8 1.5 mm", "XS512 M12 2 mm", "XS518 M18 5 mm", "XS530 M30 10 mm", "XS608 M8 2.5 mm", "XS612 M12 4 mm", "XS618 M18 8 mm", "XS630 M30 15 mm"];

/// NO / NC versions of the same contact that are separate symbols.
const TWINS: [(Kind, Kind); 4] = [(Kind::PushNO, Kind::PushNC), (Kind::AuxNO, Kind::AuxNC), (Kind::TimerNO, Kind::TimerNC), (Kind::OverloadNO, Kind::OverloadNC)];
const LIB_TWINS: [(&str, &str); 3] = [("spst_no", "spst_nc"), ("relay_no", "relay_nc"), ("timer_no", "timer_nc")];

fn lib_kind(id: &str) -> Option<Kind> {
    find(id).map(|i| Kind::Lib(i as u16))
}

/// (NO symbol, NC symbol) when the contact form is a choice between two symbols.
fn twins(k: Kind) -> Option<(Kind, Kind)> {
    let hit = |p: &(Kind, Kind)| p.0 == k || p.1 == k;
    TWINS.into_iter().find(hit).or_else(|| Some((Kind::LimitSwitch, lib_kind("limit_nc")?)).filter(hit)).or_else(|| {
        let id = k.lib()?.id;
        let (a, b) = LIB_TWINS.into_iter().find(|t| t.0 == id || t.1 == id)?;
        Some((lib_kind(a)?, lib_kind(b)?))
    })
}

fn lib_id(k: Kind) -> &'static str {
    k.lib().map_or("", |d| d.id)
}

fn three_wire(m: &Model) -> bool {
    matches!(m, Model::Sensor { out, .. } if out == "pnp" || out == "npn")
}

/// Contact form drawn in the library: true = normally closed.
fn base_nc(m: &Model) -> Option<bool> {
    match m {
        // A "below" contact switch (thermostat) closes at rest and opens above its set-point.
        Model::Sensor { out, nc, below, .. } if out == "switch" => Some(*nc != *below),
        Model::Sensor { nc, .. } if three_wire(m) => Some(*nc),
        _ => None,
    }
}

/// Is the part's contact turned round against its library symbol?
pub fn flipped(c: &Component) -> bool {
    let Some(d) = c.kind.lib() else { return false };
    let base = match &d.model {
        Model::Switch { .. } => d.id == "temp_sw",
        m => match base_nc(m) {
            Some(nc) => nc,
            None => return false,
        },
    };
    c.cfg.get("contact").is_some_and(|v| (v == "NC") != base)
}

/// The library model with the part's own settings applied.
pub fn model(c: &Component) -> Option<Cow<'static, Model>> {
    let d = c.kind.lib()?;
    let Model::Sensor { out, .. } = &d.model else { return Some(Cow::Borrowed(&d.model)) };
    // Scale of an element that comes in several versions: PT1000 is ten times PT100, encoders have their own PPR.
    let scale = match out.as_str() {
        "rtd" if c.value.contains("1000") => 10.0,
        "encoder" => parse_si(&c.value).filter(|v| *v > 0.0).map_or(1.0, |v| v / 100.0),
        _ => 1.0,
    };
    if c.cfg.is_empty() && scale == 1.0 {
        return Some(Cow::Borrowed(&d.model));
    }
    let mut m = d.model.clone();
    if let Model::Sensor { set, out, nc, gain, .. } = &mut m {
        *nc ^= flipped(c);
        *gain = scale;
        if let Some(v) = c.cfg.get("output") {
            *out = v.to_ascii_lowercase();
        }
        if let Some(v) = c.cfg.get("size").and_then(|s| parse_all(s.trim_end_matches(" mm")).last().copied()).or_else(|| c.cfg.get("set").and_then(|s| s.parse().ok())) {
            *set = v;
        }
    }
    Some(Cow::Owned(m))
}

/// The part's name in lists and the BOM: the library name, with the output and contact it is set to.
pub fn name(c: &Component) -> String {
    let mut n = c.kind.info().name.to_string();
    if let Some(v) = c.cfg.get("output") {
        n = n.replace("PNP", v).replace("NPN", v);
    }
    if flipped(c) {
        n = match (n.strip_suffix(" NO"), n.strip_suffix(" NC")) {
            (Some(s), _) => format!("{s} NC"),
            (_, Some(s)) => format!("{s} NO"),
            _ if n.contains("(opens above") => n.replace("(opens above", "(closes above"),
            _ => format!("{n} {}", c.cfg["contact"]),
        };
    }
    n
}

/// Is a 3-wire sensor's supply (BN to BU) within its limits?
pub fn supply_ok(c: &Component, volts: f64) -> bool {
    let s = c.cfg.get("supply").and_then(|v| SUPPLIES.iter().find(|s| s.0 == v)).unwrap_or(&SUPPLIES[0]);
    (s.1..=s.2).contains(&volts)
}

/// Push-button that springs back (held by the mouse) rather than staying down until the next push.
pub fn momentary(c: &Component) -> bool {
    let spring = matches!(c.kind, Kind::PushNO | Kind::PushNC) || matches!(c.kind.lib().map(|d| &d.model), Some(Model::Switch { op: Op::Momentary, .. }));
    spring && c.cfg.get("action").is_none_or(|a| a != "PUSH-PUSH")
}

/// Colour name (as in COLOURS) of a lamp, LED or push-button cap.
pub fn colour(c: &Component) -> Option<&'static str> {
    let named = |s: &str| COLOURS.iter().chain(&CAPS).find(|k| k.0.eq_ignore_ascii_case(s)).map(|k| k.0);
    match c.kind {
        Kind::PilotLamp | Kind::Led => c.value.split_whitespace().find_map(named),
        _ => c.cfg.get("colour").and_then(|v| named(v)),
    }
}

/// IEC 60757 letter code drawn next to lamps and push-buttons.
pub fn colour_code(c: &Component) -> Option<&'static str> {
    let name = colour(c)?;
    COLOURS.iter().chain(&CAPS).find(|k| k.0 == name).map(|k| k.1)
}

pub fn trip_k(c: &Component) -> f64 {
    let class = c.cfg.get("class").map_or("10", String::as_str);
    CLASSES.iter().find(|k| k.0 == class).map_or(210.0, |k| k.1)
}

pub fn auto_reset(c: &Component) -> bool {
    c.cfg.get("reset").is_some_and(|v| v == "AUTO")
}

pub fn timer_function(c: &Component) -> &str {
    let off = matches!(c.kind.lib().map(|d| &d.model), Some(Model::Coil { off_delay: Some(true) }));
    c.cfg.get("function").map_or(if off { OFF_DELAY } else { ON_DELAY }, String::as_str)
}

fn is_timer(k: Kind) -> bool {
    k == Kind::TimerCoil || matches!(k.lib().map(|d| &d.model), Some(Model::Coil { off_delay: Some(_) }))
}

fn is_timer_contact(k: Kind) -> bool {
    matches!(k, Kind::TimerNO | Kind::TimerNC) || matches!(lib_id(k), "timer_no" | "timer_nc" | "timer_co")
}

// --- tokens of the value text

fn number_with(tok: &str, units: &[&str]) -> Option<f64> {
    let up = tok.to_ascii_uppercase();
    let digits = up.len() - up.trim_start_matches(|c: char| c.is_ascii_digit() || c == '.').len();
    (digits > 0 && units.contains(&&up[digits..])).then(|| up[..digits].parse().ok()).flatten()
}

const VOLTS: [&str; 3] = ["V", "VAC", "VDC"];

/// Put `new` where the matching word is, or at the end.
fn put_token(value: &str, hit: impl Fn(&str) -> bool, new: &str) -> String {
    let mut words: Vec<&str> = value.split_whitespace().collect();
    match words.iter().position(|w| hit(w)) {
        Some(i) => words[i] = new,
        None => words.push(new),
    }
    words.join(" ")
}

fn token<'a>(value: &'a str, units: &[&str]) -> &'a str {
    value.split_whitespace().find(|t| number_with(t, units).is_some()).unwrap_or("")
}

fn tor_range(c: &Component) -> (&'static str, f64, f64) {
    let a = parse_si(&c.value).unwrap_or(8.0);
    let name = c.cfg.get("range").map_or("", String::as_str);
    TOR_RANGES.into_iter().find(|r| name.starts_with(r.0)).or_else(|| TOR_RANGES.into_iter().find(|r| a >= r.1 && a <= r.2)).unwrap_or(TOR_RANGES[9])
}

fn range_text(r: (&str, f64, f64)) -> String {
    format!("{} {}-{} A", r.0, r.1, r.2)
}

fn choice(out: &mut Vec<Field>, key: &'static str, label: &'static str, opts: &[&str], now: String) {
    out.push(Field { key, label, ctl: Ctl::Choice(opts.iter().map(|s| s.to_string()).collect()), now });
}

/// Everything that can be set on this part, in inspector order.
pub fn fields(c: &Component) -> Vec<Field> {
    let mut out = Vec::new();
    let cfg = |key: &str, default: &str| c.cfg.get(key).cloned().unwrap_or_else(|| default.to_string());
    let names = |t: &[(&'static str, &'static str)]| t.iter().map(|k| k.0).collect::<Vec<_>>();
    let id = lib_id(c.kind);
    if let Some((_, nc)) = twins(c.kind) {
        choice(&mut out, "contact", "CONTACT", &["NO", "NC"], if c.kind == nc { "NC" } else { "NO" }.into());
    }
    if matches!(id, "pressure_sw" | "level_sw" | "temp_sw" | "key_switch") {
        choice(&mut out, "contact", "CONTACT", &["NO", "NC"], cfg("contact", if id == "temp_sw" { "NC" } else { "NO" }));
    }
    if matches!(c.kind, Kind::PushNO | Kind::PushNC) || id == "push_nonc" {
        choice(&mut out, "action", "ACTION", &["SPRING RETURN", "PUSH-PUSH"], cfg("action", "SPRING RETURN"));
        choice(&mut out, "colour", "CAP COLOUR", &names(&CAPS), cfg("colour", ""));
    }
    if matches!(c.kind, Kind::PilotLamp | Kind::Led) {
        choice(&mut out, "colour", "COLOUR", &names(&COLOURS), colour(c).unwrap_or("").into());
    }
    if c.kind.is_coil() || matches!(c.kind, Kind::PilotLamp | Kind::Solenoid | Kind::Buzzer) {
        choice(&mut out, "volts", "SUPPLY", &COIL_V, token(&c.value, &VOLTS).to_ascii_uppercase());
    }
    if is_timer(c.kind) {
        choice(&mut out, "function", "FUNCTION", &[ON_DELAY, OFF_DELAY, INTERVAL, FLASHER], timer_function(c).into());
        out.push(Field { key: "time", label: "TIME", ctl: Ctl::Number { min: 0.05, max: 36_000.0, unit: "s" }, now: parse_seconds(&c.value).unwrap_or(3.0).to_string() });
        return out;
    }
    if c.kind == Kind::Overload {
        let r = tor_range(c);
        let all: Vec<String> = TOR_RANGES.iter().map(|r| range_text(*r)).collect();
        choice(&mut out, "range", "RANGE", &all.iter().map(String::as_str).collect::<Vec<_>>(), range_text(r));
        choice(&mut out, "class", "TRIP CLASS", &CLASSES.map(|k| k.0), cfg("class", "10"));
        choice(&mut out, "reset", "RESET", &["MANUAL", "AUTO"], cfg("reset", "MANUAL"));
        out.insert(1, Field { key: "setting", label: "SETTING Ir", ctl: Ctl::Number { min: r.1, max: r.2, unit: "A" }, now: parse_si(&c.value).unwrap_or(8.0).to_string() });
        return out;
    }
    let curve_model = matches!(c.kind.lib().map(|d| &d.model), Some(Model::Breaker { curve: 'B' | 'C' | 'D', .. }));
    if c.kind == Kind::Mcb || curve_model {
        let (a, curve) = crate::solver::breaker_rating(&c.value, false);
        choice(&mut out, "curve", "CURVE", &["B", "C", "D"], curve.to_string());
        choice(&mut out, "amps", "RATING In", &["1", "2", "3", "4", "6", "10", "16", "20", "25", "32", "40", "50", "63"], a.to_string());
    }
    let amps = |v: &str| token(v, &["A"]).to_ascii_uppercase();
    match c.kind {
        Kind::Mccb => choice(&mut out, "amps", "RATING In", &["16A", "25A", "32A", "40A", "50A", "63A", "80A", "100A", "125A", "160A", "200A", "250A"], amps(&c.value)),
        Kind::Fuse => {
            choice(&mut out, "amps", "RATING In", &["2A", "4A", "6A", "10A", "16A", "20A", "25A", "32A", "40A", "50A", "63A", "80A", "100A"], amps(&c.value));
            choice(&mut out, "link", "FUSE LINK", &["gG", "aM"], if is_am(&c.value) { "aM" } else { "gG" }.into());
        }
        Kind::MainContacts => choice(&mut out, "power", "AC-3 AT 400 V", &["4kW", "5.5kW", "7.5kW", "11kW", "15kW", "18.5kW"], token(&c.value, &["KW"]).into()),
        Kind::Motor3Ph => {
            choice(&mut out, "power", "POWER", &["0.37kW", "0.75kW", "1.5kW", "2.2kW", "3kW", "4kW", "5.5kW", "7.5kW", "11kW", "15kW", "22kW"], token(&c.value, &["KW"]).into());
            choice(&mut out, "volts", "VOLTAGE", &["230V", "400V", "690V"], token(&c.value, &VOLTS).to_ascii_uppercase());
        }
        Kind::Transformer => choice(&mut out, "ratio", "RATIO", &["230/24V", "230/110V", "400/24V", "400/110V", "400/230V"], c.value.clone()),
        Kind::AcSource3Ph | Kind::AcSource1Ph => {
            choice(&mut out, "volts", "VOLTAGE", if c.kind == Kind::AcSource1Ph { &["110V", "230V"] } else { &["208V", "230V", "380V", "400V", "480V", "690V"] }, token(&c.value, &VOLTS).to_ascii_uppercase());
            choice(&mut out, "hertz", "FREQUENCY", &["50Hz", "60Hz"], token(&c.value, &["HZ"]).into());
        }
        _ => {}
    }
    match id {
        "rccb" => {
            choice(&mut out, "amps", "RATING In", &["25A", "40A", "63A", "80A"], amps(&c.value));
            choice(&mut out, "residual", "SENSITIVITY", &["10mA", "30mA", "100mA", "300mA", "500mA"], token(&c.value, &["MA"]).into());
        }
        "mpcb" => out.push(Field { key: "setting", label: "SETTING Ir", ctl: Ctl::Number { min: 0.1, max: 32.0, unit: "A" }, now: parse_si(&c.value).unwrap_or(8.0).to_string() }),
        "rtd_pt100" => choice(&mut out, "element", "ELEMENT", &["PT100", "PT1000"], if c.value.contains("1000") { "PT1000" } else { "PT100" }.into()),
        "encoder" => out.push(Field { key: "ppr", label: "PULSES / REV", ctl: Ctl::Number { min: 1.0, max: 10_000.0, unit: "PPR" }, now: parse_si(&c.value).unwrap_or(100.0).to_string() }),
        _ => {}
    }
    if let (Some(m), Some(d)) = (model(c), c.kind.lib())
        && let Model::Sensor { param, unit, min, max, set, out: wires, .. } = m.as_ref()
        && let Some(nc) = base_nc(&d.model)
    {
        if three_wire(&d.model) {
            choice(&mut out, "output", "OUTPUT", &["PNP", "NPN"], wires.to_ascii_uppercase());
        }
        choice(&mut out, "contact", "CONTACT", &["NO", "NC"], cfg("contact", if nc { "NC" } else { "NO" }));
        if id.starts_with("prox_ind") {
            choice(&mut out, "size", "SIZE / Sn", &PROX_SIZES, cfg("size", PROX_SIZES[6]));
        } else if param != "OBJECT" {
            out.push(Field { key: "set", label: if three_wire(&d.model) { "RANGE Sn" } else { "SET-POINT" }, ctl: Ctl::Number { min: *min, max: *max, unit: crate::library::leak(unit) }, now: set.to_string() });
        }
        if three_wire(&d.model) {
            out.push(Field { key: "supply", label: "SUPPLY", ctl: Ctl::Choice(SUPPLIES.iter().map(|s| s.0.to_string()).collect()), now: cfg("supply", SUPPLIES[0].0) });
        }
    }
    out
}

/// A motor back-up (aM) fuse link: short circuits only.
pub fn is_am(value: &str) -> bool {
    value.split_whitespace().any(|t| t.eq_ignore_ascii_case("am"))
}

/// One line on where the choices come from, shown under the fields.
pub fn source(c: &Component) -> &'static str {
    let id = lib_id(c.kind);
    match c.kind {
        Kind::EStop => "Emergency stop contacts are always NC with positive opening (IEC 60947-5-5, ISO 13850), so this one can't be swapped.",
        Kind::PushNO | Kind::PushNC | Kind::PilotLamp => "Schneider Harmony XB5 (XB5AVB3 datasheet); colours per IEC 60204-1, letter codes per IEC 60757.",
        Kind::Overload => "Schneider TeSys LRD setting ranges (LRD is class 10A, LRD15 class 20); trip classes per IEC 60947-4-1.",
        Kind::Mcb => "Curves and preferred ratings per IEC 60898-1.",
        Kind::Fuse => "IEC 60269: gG protects cables, aM only clears short circuits and needs an overload relay.",
        Kind::MainContacts => "AC-3 duty at 400 V: Schneider TeSys LC1D09 to LC1D38.",
        k if is_timer(k) => "Multifunction timer as Schneider RE22R1MYMR: functions A, C, H and D.",
        _ if id == "rccb" => "Rated residual currents per IEC 61008-1.",
        _ if id.starts_with("prox_ind") => "Telemecanique XS5 and XS6 datasheets: 12-24 VDC types work from 10 to 36 V, 12-48 VDC types from 10 to 58 V.",
        _ if id.starts_with("prox") => "Nominal sensing distance Sn and 3-wire output per IEC 60947-5-2.",
        _ => "",
    }
}

/// Change one setting. Coils pass their timer function on to the contacts drawn for them.
pub fn set(p: &mut Project, ci: usize, key: &str, val: &str) {
    if let Some(c) = p.components.get_mut(ci) {
        apply(c, key, val);
        sync(p);
    }
}

fn apply(c: &mut Component, key: &str, val: &str) {
    let Some(f) = fields(c).into_iter().find(|f| f.key == key) else { return };
    let num = match &f.ctl {
        Ctl::Choice(o) if !o.iter().any(|x| x == val) => return,
        Ctl::Choice(_) => 0.0,
        Ctl::Number { min, max, .. } => match val.parse::<f64>() {
            Ok(v) if v.is_finite() => v.clamp(*min, *max),
            _ => return,
        },
    };
    let is = |units: &'static [&'static str]| move |t: &str| number_with(t, units).is_some();
    let keep = |c: &mut Component| drop(c.cfg.insert(key.to_string(), if num != 0.0 { num.to_string() } else { val.to_string() }));
    match key {
        "contact" => match twins(c.kind) {
            Some((no, nc)) => swap_kind(c, if val == "NC" { nc } else { no }),
            None => keep(c),
        },
        "colour" if matches!(c.kind, Kind::PilotLamp | Kind::Led) => c.value = put_token(&c.value, |t| COLOURS.iter().any(|k| k.0.eq_ignore_ascii_case(t)), val),
        "volts" => c.value = put_token(&c.value, is(&VOLTS), val),
        "time" => c.value = put_token(&c.value, |t| parse_seconds(t).is_some(), &format!("{num}s")),
        "setting" => c.value = put_token(&c.value, is(&["A"]), &format!("{num}A")),
        "range" => {
            keep(c);
            let (_, lo, hi) = tor_range(c);
            let a = parse_si(&c.value).unwrap_or(lo).clamp(lo, hi);
            c.value = put_token(&c.value, is(&["A"]), &format!("{a}A"));
        }
        "curve" | "amps" if c.kind == Kind::Mcb || c.kind.lib().is_some_and(|d| d.id.starts_with("mcb_")) => {
            let (a, curve) = crate::solver::breaker_rating(&c.value, false);
            c.value = if key == "curve" { format!("{val}{a}") } else { format!("{curve}{val}") };
        }
        "amps" => c.value = put_token(&c.value, is(&["A"]), val),
        "link" => c.value = put_token(&c.value, |t| t.eq_ignore_ascii_case("gg") || t.eq_ignore_ascii_case("am"), val),
        "residual" => c.value = put_token(&c.value, is(&["MA"]), val),
        "power" => c.value = put_token(&c.value, is(&["KW"]), val),
        "hertz" => c.value = put_token(&c.value, is(&["HZ"]), val),
        "ratio" | "element" => c.value = val.into(),
        "ppr" => c.value = format!("{} PPR", num.round()),
        // The label on the drawing follows the sensing range or set-point.
        "size" | "set" => {
            c.cfg.insert(key.to_string(), if key == "size" { val.to_string() } else { num.to_string() });
            if let Some(Model::Sensor { set, unit, .. }) = model(c).as_deref() {
                let sn = key == "size" || c.kind.lib().is_some_and(|d| three_wire(&d.model));
                c.value = if sn { format!("SN {set}mm") } else { format!("{set} {}", unit.to_uppercase()) };
            }
        }
        _ => keep(c),
    }
}

/// The same contact in its other form: new symbol, and new terminal numbers and label where they were the stock ones.
fn swap_kind(c: &mut Component, to: Kind) {
    let (old, new) = (c.kind.info(), to.info());
    if c.value == old.value {
        c.value = new.value.into();
    }
    for (k, pin) in c.pins.iter_mut().enumerate() {
        if let (Some(a), Some(b)) = (old.pins.get(k), new.pins.get(k))
            && pin == a.0
        {
            *pin = b.0.into();
        }
    }
    c.kind = to;
}

/// Timer contacts carry their coil's function, because the delay mark on the contact depends on it.
pub fn sync(p: &mut Project) {
    for i in 0..p.components.len() {
        if is_timer_contact(p.components[i].kind) {
            let off = p.components.iter().any(|k| is_timer(k.kind) && k.designator == p.components[i].designator && timer_function(k) == OFF_DELAY);
            let cfg = &mut p.components[i].cfg;
            if off {
                cfg.insert("function".into(), OFF_DELAY.into());
            } else {
                cfg.remove("function");
            }
        }
    }
}

/// Drop settings a file has no business holding: unknown names, choices that don't exist, numbers out of range.
pub fn clean(c: &mut Component) {
    if c.cfg.is_empty() {
        return;
    }
    let known = fields(c);
    c.cfg.retain(|k, v| {
        known.iter().find(|f| f.key == k).is_some_and(|f| match &f.ctl {
            Ctl::Choice(o) => o.contains(v),
            Ctl::Number { min, max, .. } => v.parse::<f64>().is_ok_and(|x| x >= *min && x <= *max),
        })
    });
}
