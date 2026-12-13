//! Component catalogue: kinds, pins, IEC-style symbol geometry and value parsing.

use crate::geom::{pos2, vec2, Pos2, Rect, Vec2};
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Kind {
    // Industrial electrical (IEC 60617)
    AcSource3Ph,
    Mcb,
    Mccb,
    ContactorCoil,
    MainContacts,
    AuxNO,
    AuxNC,
    Overload,
    OverloadNC,
    PushNO,
    PushNC,
    EStop,
    PilotLamp,
    Motor3Ph,
    Terminal,
    // Electronics & power
    DcVoltage,
    DcCurrent,
    Ground,
    Resistor,
    Capacitor,
    Inductor,
    Diode,
    Led,
    Npn,
    Nmos,
    OpAmp,
    Voltmeter,
    Ammeter,
    // Control & field devices
    Fuse,
    AcSource1Ph,
    Transformer,
    ToggleSwitch,
    Selector,
    LimitSwitch,
    TimerCoil,
    TimerNO,
    TimerNC,
    Buzzer,
    Solenoid,
    Heater,
    OverloadNO,
    /// A symbol from the JSON library (index into `library::lib()`).
    Lib(u16),
}

// Saved as the variant name ("Mccb") or "lib:<id>" for library symbols, so files survive library reordering.
impl Serialize for Kind {
    fn serialize<S: serde::Serializer>(&self, s: S) -> Result<S::Ok, S::Error> {
        match self {
            // Built-in symbols keep the 1.2 form `lib:<id>`; pack symbols are saved as `<pack>:<id>`.
            Kind::Lib(i) => {
                let def = &crate::library::lib()[*i as usize];
                if def.pack == crate::library::BUILTIN || def.missing && !def.id.contains(':') {
                    s.serialize_str(&format!("lib:{}", def.id))
                } else {
                    s.serialize_str(def.id)
                }
            }
            k => s.serialize_str(&format!("{k:?}")),
        }
    }
}

impl<'de> Deserialize<'de> for Kind {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        let s = String::deserialize(d)?;
        // A symbol from a library that isn't installed opens as a dashed placeholder instead of failing.
        let lib = |id: &str| match crate::library::find(id) {
            Some(i) => Ok(Kind::Lib(i as u16)),
            None if crate::library::can_hold_missing() => Ok(Kind::Lib(crate::library::placeholder(id) as u16)),
            None => Err(serde::de::Error::custom("too many symbols from missing libraries; install the library packs first")),
        };
        if let Some(id) = s.strip_prefix("lib:").filter(|id| id.len() <= 160) {
            return lib(id);
        }
        if s.contains(':') && s.len() <= 160 {
            return lib(&s);
        }
        ALL.iter().copied().find(|k| format!("{k:?}") == s).ok_or_else(|| serde::de::Error::custom(format!("unknown part kind {s}")))
    }
}

/// Built-in kinds followed by every library symbol.
pub fn all_kinds() -> Vec<Kind> {
    ALL.iter().copied().chain((0..crate::library::lib().len()).map(|i| Kind::Lib(i as u16))).collect()
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Category {
    Industrial,
    Field,
    Electronics,
    Switching,
    Relays,
    Protection,
    Power,
    Motors,
    Metering,
    Terminals,
    Sensors,
}

/// Classification for the library's "Classification" view.
pub fn classification(k: Kind) -> &'static str {
    use Kind::*;
    if let Some(d) = k.lib() {
        return match d.category {
            Category::Switching => "SWITCHING",
            Category::Relays => "CONTROL",
            Category::Protection => "PROTECTION",
            Category::Power => "POWER",
            Category::Motors => "MOTORS",
            Category::Metering => "MEASURING",
            Category::Sensors => "SENSORS",
            _ => "TERMINALS",
        };
    }
    match k {
        AcSource3Ph | AcSource1Ph | DcVoltage | DcCurrent | Transformer => "POWER",
        Mcb | Mccb | Fuse | Overload | OverloadNC | OverloadNO => "PROTECTION",
        PushNO | PushNC | EStop | ToggleSwitch | Selector | LimitSwitch => "SWITCHING",
        ContactorCoil | MainContacts | AuxNO | AuxNC | TimerCoil | TimerNO | TimerNC | Solenoid => "CONTROL",
        PilotLamp | Buzzer | Led => "INDICATION",
        Motor3Ph | Heater => "MOTORS",
        Voltmeter | Ammeter => "MEASURING",
        Terminal | Ground => "TERMINALS",
        _ => "ELECTRONICS",
    }
}

/// Device type for the library's "Type" view: the JSON `type`, else a keyword from the name.
pub fn device_type(k: Kind) -> &'static str {
    if let Some(d) = k.lib().filter(|d| !d.typ.is_empty()) {
        return d.typ;
    }
    let name = k.info().name.to_uppercase();
    const KEYS: [(&str, &str); 34] = [
        ("SPST", "SPST"), ("SPDT", "SPDT"), ("DPST", "DPST"), ("DPDT", "DPDT"), ("3PST", "3PST"), ("ROTARY", "SELECTOR"), ("SELECTOR", "SELECTOR"),
        ("KEY", "KEY SWITCH"), ("EMERGENCY", "E-STOP"), ("PUSH", "PUSH BUTTON"), ("LIMIT", "LIMIT SWITCH"), ("TOGGLE", "SPST"), ("TIMER", "TIMER RELAY"),
        ("RELAY COIL", "RELAY"), ("RELAY CONTACT", "RELAY"), ("RELAY CHANGEOVER", "RELAY"), ("OVERLOAD", "OVERLOAD"), ("CONTACTOR", "CONTACTOR"), ("AUXILIARY", "CONTACTOR"),
        ("MPCB", "MPCB"), ("MCCB", "MCCB"), ("MCB", "MCB"), ("RCD", "RCD"), ("FUSE", "FUSE"), ("ISOLATOR", "ISOLATOR"), ("SURGE", "SPD"),
        ("TRANSFORMER", "TRANSFORMER"), ("SOURCE", "SUPPLY"), ("SUPPLY", "SUPPLY"), ("MOTOR", "MOTOR"), ("METER", "METER"), ("LAMP", "LAMP"), ("TERMINAL", "TERMINAL"), ("BUS", "TERMINAL"),
    ];
    KEYS.iter().find(|(kw, _)| name.contains(kw)).map_or("OTHER", |(_, t)| *t)
}

impl Category {
    pub const ALL: [(Category, &'static str); 11] = [
        (Category::Industrial, "INDUSTRIAL // IEC 60617"),
        (Category::Switching, "SWITCHES & SENSORS"),
        (Category::Relays, "RELAYS & TIMERS"),
        (Category::Protection, "PROTECTION & ISOLATION"),
        (Category::Power, "POWER & DRIVES"),
        (Category::Motors, "MOTORS"),
        (Category::Metering, "METERING"),
        (Category::Sensors, "INDUSTRIAL SENSORS"),
        (Category::Terminals, "TERMINALS & BUSES"),
        (Category::Field, "CONTROL & FIELD DEVICES"),
        (Category::Electronics, "ELECTRONICS & POWER"),
    ];
}

pub struct Info {
    pub name: &'static str,
    pub category: Category,
    pub prefix: &'static str,
    pub value: &'static str,
    /// (default pin label, local x, local y)
    pub pins: &'static [(&'static str, f32, f32)],
}

const TWO: [(&str, f32, f32); 2] = [("1", 0.0, -40.0), ("2", 0.0, 40.0)];
// IEC terminal marking for main circuits: 1/L1 in, 2/T1 out, ...
const SIX: [(&str, f32, f32); 6] = [
    ("1/L1", -20.0, -40.0),
    ("2/T1", -20.0, 40.0),
    ("3/L2", 0.0, -40.0),
    ("4/T2", 0.0, 40.0),
    ("5/L3", 20.0, -40.0),
    ("6/T3", 20.0, 40.0),
];

pub const ALL: [Kind; 41] = [
    Kind::OverloadNO,
    Kind::Fuse,
    Kind::AcSource1Ph,
    Kind::Transformer,
    Kind::ToggleSwitch,
    Kind::Selector,
    Kind::LimitSwitch,
    Kind::TimerCoil,
    Kind::TimerNO,
    Kind::TimerNC,
    Kind::Buzzer,
    Kind::Solenoid,
    Kind::Heater,
    Kind::AcSource3Ph,
    Kind::Mcb,
    Kind::Mccb,
    Kind::ContactorCoil,
    Kind::MainContacts,
    Kind::AuxNO,
    Kind::AuxNC,
    Kind::Overload,
    Kind::OverloadNC,
    Kind::PushNO,
    Kind::PushNC,
    Kind::EStop,
    Kind::PilotLamp,
    Kind::Motor3Ph,
    Kind::Terminal,
    Kind::DcVoltage,
    Kind::DcCurrent,
    Kind::Ground,
    Kind::Resistor,
    Kind::Capacitor,
    Kind::Inductor,
    Kind::Diode,
    Kind::Led,
    Kind::Npn,
    Kind::Nmos,
    Kind::OpAmp,
    Kind::Voltmeter,
    Kind::Ammeter,
];

impl Kind {
    pub fn info(self) -> Info {
        use Category::*;
        use Kind::*;
        let i = |name, category, prefix, value, pins| Info { name, category, prefix, value, pins };
        match self {
            AcSource3Ph => i("3-Phase AC Source", Industrial, "G", "400V 50Hz", &[("L1", -20.0, 40.0), ("L2", 0.0, 40.0), ("L3", 20.0, 40.0), ("N", 40.0, 40.0)]),
            Mcb => i("MCB (1-pole)", Industrial, "Q", "2A C", &[("1", 0.0, -40.0), ("2", 0.0, 40.0)]),
            Mccb => i("MCCB (3-pole)", Industrial, "Q", "16A", &SIX),
            ContactorCoil => i("Contactor Coil", Industrial, "K", "24VDC", &[("A1", 0.0, -40.0), ("A2", 0.0, 40.0)]),
            MainContacts => i("Contactor Main Contacts (3P)", Industrial, "K", "AC-3 4kW", &SIX),
            AuxNO => i("Auxiliary Contact NO", Industrial, "K", "NO", &[("13", 0.0, -40.0), ("14", 0.0, 40.0)]),
            AuxNC => i("Auxiliary Contact NC", Industrial, "K", "NC", &[("21", 0.0, -40.0), ("22", 0.0, 40.0)]),
            Overload => i("Thermal Overload Relay", Industrial, "F", "8A", &SIX),
            OverloadNC => i("Overload Trip Contact NC", Industrial, "F", "95-96", &[("95", 0.0, -40.0), ("96", 0.0, 40.0)]),
            PushNO => i("Push Button NO", Industrial, "S", "Start", &[("13", 0.0, -40.0), ("14", 0.0, 40.0)]),
            PushNC => i("Push Button NC", Industrial, "S", "Stop", &[("11", 0.0, -40.0), ("12", 0.0, 40.0)]),
            EStop => i("Emergency Stop", Industrial, "S", "E-Stop", &[("11", 0.0, -40.0), ("12", 0.0, 40.0)]),
            PilotLamp => i("Pilot Lamp", Industrial, "H", "24V Green", &[("X1", 0.0, -40.0), ("X2", 0.0, 40.0)]),
            Motor3Ph => i("3-Phase Induction Motor", Industrial, "M", "4kW 400V", &[("U", -20.0, -40.0), ("V", 0.0, -40.0), ("W", 20.0, -40.0)]),
            Terminal => i("Terminal Block", Industrial, "X", "1", &[("1", 0.0, -20.0), ("2", 0.0, 20.0)]),
            DcVoltage => i("DC Voltage Source", Electronics, "V", "24V", &[("+", 0.0, -40.0), ("-", 0.0, 40.0)]),
            DcCurrent => i("DC Current Source", Electronics, "I", "10mA", &TWO),
            Ground => i("Ground", Electronics, "GND", "0V", &[("GND", 0.0, 0.0)]),
            Resistor => i("Resistor", Electronics, "R", "10k", &TWO),
            Capacitor => i("Capacitor", Electronics, "C", "1u", &TWO),
            Inductor => i("Inductor", Electronics, "L", "10m", &TWO),
            Diode => i("Diode", Electronics, "D", "1N4148", &[("A", 0.0, -40.0), ("K", 0.0, 40.0)]),
            Led => i("LED", Electronics, "D", "Red", &[("A", 0.0, -40.0), ("K", 0.0, 40.0)]),
            Npn => i("BJT (NPN)", Electronics, "Q", "beta=100", &[("C", 20.0, -40.0), ("B", -40.0, 0.0), ("E", 20.0, 40.0)]),
            Nmos => i("MOSFET (N-channel)", Electronics, "Q", "Vth=2V K=0.5", &[("D", 20.0, -40.0), ("G", -40.0, 0.0), ("S", 20.0, 40.0)]),
            OpAmp => i("Op-Amp", Electronics, "U", "±15V", &[("-", -60.0, -20.0), ("+", -60.0, 20.0), ("OUT", 60.0, 0.0)]),
            Voltmeter => i("Voltmeter", Electronics, "VM", "V", &[("+", 0.0, -40.0), ("-", 0.0, 40.0)]),
            Ammeter => i("Ammeter", Electronics, "AM", "A", &[("+", 0.0, -40.0), ("-", 0.0, 40.0)]),
            Fuse => i("Fuse", Field, "F", "10A", &TWO),
            AcSource1Ph => i("1-Phase AC Source", Field, "G", "230V 50Hz", &[("L", 0.0, -40.0), ("N", 0.0, 40.0)]),
            Transformer => i("Control Transformer", Field, "T", "230/24V", &[("1", -20.0, -40.0), ("2", -20.0, 40.0), ("3", 20.0, -40.0), ("4", 20.0, 40.0)]),
            ToggleSwitch => i("Toggle Switch", Field, "S", "ON/OFF", &TWO),
            Selector => i("Selector Switch", Field, "S", "0-1", &[("13", 0.0, -40.0), ("14", 0.0, 40.0)]),
            LimitSwitch => i("Limit Switch NO", Field, "S", "Limit", &[("13", 0.0, -40.0), ("14", 0.0, 40.0)]),
            TimerCoil => i("Timer Relay Coil (on-delay)", Field, "K", "24VDC 3s", &[("A1", 0.0, -40.0), ("A2", 0.0, 40.0)]),
            TimerNO => i("Timer Contact NO", Field, "K", "15-18", &[("15", 0.0, -40.0), ("18", 0.0, 40.0)]),
            TimerNC => i("Timer Contact NC", Field, "K", "15-16", &[("15", 0.0, -40.0), ("16", 0.0, 40.0)]),
            Buzzer => i("Buzzer / Horn", Field, "H", "24V", &[("1", 0.0, -40.0), ("2", 0.0, 40.0)]),
            Solenoid => i("Solenoid Valve", Field, "Y", "24VDC", &[("A1", 0.0, -40.0), ("A2", 0.0, 40.0)]),
            Heater => i("Heater", Field, "E", "2kW 230V", &TWO),
            OverloadNO => i("Overload Alarm Contact NO", Industrial, "F", "97-98", &[("97", 0.0, -40.0), ("98", 0.0, 40.0)]),
            Lib(n) => {
                let d = &crate::library::lib()[n as usize];
                Info { name: d.name, category: d.category, prefix: d.prefix, value: d.value, pins: &d.pins[..] }
            }
        }
    }

    pub fn lib(self) -> Option<&'static crate::library::LibDef> {
        match self {
            Kind::Lib(n) => crate::library::lib().get(n as usize),
            _ => None,
        }
    }

    /// Operated by clicking during simulation.
    pub fn clickable(self) -> bool {
        use crate::library::{Model, Op};
        match self.lib().map(|d| &d.model) {
            Some(Model::Switch { op, .. }) => *op != Op::None,
            Some(Model::Breaker { .. }) => true,
            Some(_) => false,
            None => matches!(self, Kind::Mcb | Kind::Mccb | Kind::PushNO | Kind::PushNC | Kind::EStop | Kind::OverloadNC | Kind::Fuse | Kind::ToggleSwitch | Kind::Selector | Kind::LimitSwitch),
        }
    }

    /// Contacts that follow a coil/overload/timer of the same designator.
    pub fn is_linked_contact(self) -> bool {
        use crate::library::{Follow, Model};
        match self.lib().map(|d| &d.model) {
            Some(Model::Switch { follow, .. }) => matches!(follow, Follow::Coil | Follow::Timer),
            Some(_) => false,
            None => matches!(self, Kind::MainContacts | Kind::AuxNO | Kind::AuxNC | Kind::OverloadNC | Kind::OverloadNO | Kind::TimerNO | Kind::TimerNC),
        }
    }

    /// A coil that contacts with the same designator follow.
    pub fn is_coil(self) -> bool {
        matches!(self, Kind::ContactorCoil | Kind::TimerCoil) || matches!(self.lib().map(|d| &d.model), Some(crate::library::Model::Coil { .. }))
    }

    /// Symbols that may share a designator with other parts (one device, many symbols).
    pub fn device_symbol(self) -> bool {
        self.is_linked_contact() || self.is_coil() || self == Kind::Overload
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Component {
    pub kind: Kind,
    pub pos: [f32; 2],
    #[serde(default)]
    pub rot: u8,
    #[serde(default)]
    pub mirror_x: bool,
    #[serde(default)]
    pub mirror_y: bool,
    pub designator: String,
    pub value: String,
    pub pins: Vec<String>,
    /// Operated by the user (MCB off, E-stop pressed, push button held, overload tripped by hand).
    #[serde(default)]
    pub actuated: bool,
    /// Rotary selector position.
    #[serde(default)]
    pub position: u8,
    /// Sensor test state: the environment value (lux, °C, mm, bar...) set in the hover popover.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub env: Option<f64>,
    /// Datasheet settings that aren't in `value` (see `config`); missing in files from VoltCAD ≤ 1.5.
    #[serde(default, skip_serializing_if = "std::collections::BTreeMap::is_empty")]
    pub cfg: std::collections::BTreeMap<String, String>,
    /// Index into `Project::sheets` (0 = first sheet).
    #[serde(default)]
    pub sheet: u16,
}

impl Component {
    pub fn new(kind: Kind, pos: Pos2, designator: String) -> Self {
        let info = kind.info();
        Self {
            kind,
            pos: [pos.x, pos.y],
            rot: 0,
            mirror_x: false,
            mirror_y: false,
            designator,
            value: info.value.to_string(),
            pins: info.pins.iter().map(|p| p.0.to_string()).collect(),
            actuated: false,
            position: 0,
            env: None,
            cfg: Default::default(),
            sheet: 0,
        }
    }

    pub fn origin(&self) -> Pos2 {
        pos2(self.pos[0], self.pos[1])
    }

    /// Local symbol coordinates → world coordinates (mirror, then rotate clockwise in 90° steps).
    pub fn xf(&self, p: Vec2) -> Pos2 {
        self.origin() + xf_local(p, self.rot, self.mirror_x, self.mirror_y)
    }

    pub fn pin_count(&self) -> usize {
        self.kind.info().pins.len()
    }

    pub fn pin_pos(&self, i: usize) -> Pos2 {
        let p = self.kind.info().pins[i];
        self.xf(vec2(p.1, p.2))
    }

    pub fn pin_label(&self, i: usize) -> &str {
        self.pins.get(i).map(|s| s.as_str()).unwrap_or("?")
    }

    pub fn bbox(&self) -> Rect {
        let lb = local_bbox(self.kind);
        let a = self.xf(lb.min.to_vec2());
        let b = self.xf(lb.max.to_vec2());
        Rect::from_two_pos(a, b)
    }
}

pub fn xf_local(p: Vec2, rot: u8, mx: bool, my: bool) -> Vec2 {
    let (mut x, mut y) = (p.x, p.y);
    if mx {
        x = -x;
    }
    if my {
        y = -y;
    }
    match rot % 4 {
        0 => vec2(x, y),
        1 => vec2(-y, x),
        2 => vec2(-x, -y),
        _ => vec2(y, -x),
    }
}

pub fn local_bbox(kind: Kind) -> Rect {
    use Kind::*;
    if let Some(d) = kind.lib() {
        return d.bbox;
    }
    let (a, b) = match kind {
        AcSource3Ph => ((-32.0, -26.0), (52.0, 40.0)),
        Mccb | MainContacts => ((-50.0, -40.0), (30.0, 40.0)),
        Overload => ((-32.0, -40.0), (32.0, 40.0)),
        Mcb | PushNO | PushNC | EStop | OverloadNC | OverloadNO | Selector | LimitSwitch | TimerNO | TimerNC => ((-32.0, -40.0), (12.0, 40.0)),
        Transformer => ((-28.0, -40.0), (28.0, 40.0)),
        ToggleSwitch | AuxNO | AuxNC => ((-14.0, -40.0), (12.0, 40.0)),
        Motor3Ph => ((-26.0, -40.0), (26.0, 26.0)),
        Terminal => ((-10.0, -20.0), (10.0, 20.0)),
        Ground => ((-13.0, 0.0), (13.0, 22.0)),
        Npn | Nmos => ((-40.0, -40.0), (28.0, 40.0)),
        OpAmp => ((-60.0, -42.0), (60.0, 42.0)),
        ContactorCoil => ((-18.0, -40.0), (18.0, 40.0)),
        Led => ((-14.0, -40.0), (24.0, 40.0)),
        _ => ((-17.0, -40.0), (17.0, 40.0)),
    };
    Rect::from_min_max(pos2(a.0, a.1), pos2(b.0, b.1))
}

/// Drawing primitive in local symbol space.
#[derive(Clone, Debug)]
pub enum Prim {
    Line(Vec2, Vec2),
    Dash(Vec2, Vec2),
    Poly(Vec<Vec2>, bool),
    Circle(Vec2, f32),
    Dot(Vec2, f32),
    Text(Vec2, String, f32),
}

fn l(x1: f32, y1: f32, x2: f32, y2: f32) -> Prim {
    Prim::Line(vec2(x1, y1), vec2(x2, y2))
}
fn d(x1: f32, y1: f32, x2: f32, y2: f32) -> Prim {
    Prim::Dash(vec2(x1, y1), vec2(x2, y2))
}
fn poly(pts: &[(f32, f32)], closed: bool) -> Prim {
    Prim::Poly(pts.iter().map(|p| vec2(p.0, p.1)).collect(), closed)
}
fn arc(cx: f32, cy: f32, r: f32, a0: f32, a1: f32) -> Prim {
    let n = 10;
    let pts = (0..=n)
        .map(|k| {
            let a = (a0 + (a1 - a0) * k as f32 / n as f32).to_radians();
            vec2(cx + r * a.cos(), cy + r * a.sin())
        })
        .collect();
    Prim::Poly(pts, false)
}
fn text(x: f32, y: f32, s: &str, size: f32) -> Prim {
    Prim::Text(vec2(x, y), s.to_string(), size)
}

fn contact_no(out: &mut Vec<Prim>, x: f32, closed: bool) {
    out.push(l(x, -40.0, x, -14.0));
    out.push(l(x, 14.0, x, 40.0));
    out.push(if closed { l(x, 14.0, x + 1.5, -14.0) } else { l(x, 14.0, x - 12.0, -12.0) });
}

fn contact_nc(out: &mut Vec<Prim>, x: f32, closed: bool) {
    out.push(l(x, -40.0, x, -14.0));
    out.push(l(x, -14.0, x + 9.0, -14.0));
    out.push(l(x, 14.0, x, 40.0));
    out.push(if closed { l(x, 14.0, x + 10.0, -17.0) } else { l(x, 14.0, x - 10.0, -12.0) });
}

/// Turn the delay arc (the last one drawn) the other way: delayed on release instead of on operation.
fn off_delay_mark(o: &mut [Prim]) {
    if let Some(Prim::Poly(pts, _)) = o.last_mut() {
        pts.iter_mut().for_each(|p| p.x = -37.0 - p.x);
    }
}

/// Symbol geometry. `closed` is the electrical state of switching contacts; `angle` turns the motor rotor mark.
pub fn symbol(c: &Component, closed: bool, angle: f32) -> Vec<Prim> {
    use Kind::*;
    if let Some(d) = c.kind.lib() {
        let mut o = crate::library::render(d, closed, c.position, &c.value, crate::config::flipped(c));
        if let Some(code) = crate::config::colour_code(c) {
            o.push(text(-27.0, 14.0, code, 7.0));
        }
        if d.draw.iter().any(|e| e.get(0).and_then(|t| t.as_str()) == Some("delay")) && c.cfg.contains_key("function") {
            off_delay_mark(&mut o);
        }
        // A 3-wire sensor set away from its library version says what its output is now.
        if ["output", "contact"].iter().any(|k| c.cfg.contains_key(*k))
            && let Some(crate::library::Model::Sensor { out, nc, .. }) = crate::config::model(c).as_deref()
            && (out == "pnp" || out == "npn")
        {
            let n = o.len();
            o.retain(|p| !matches!(p, Prim::Text(_, s, _) if s.starts_with("PNP") || s.starts_with("NPN")));
            // Photo sensors keep their TB / RR / DF label there, so the output goes below it.
            o.push(text(32.0, if o.len() < n { 8.0 } else { 17.0 }, &format!("{} {}", out.to_uppercase(), if *nc { "NC" } else { "NO" }), 7.0));
        }
        return o;
    }
    let mut o = Vec::new();
    match c.kind {
        Lib(_) => {}
        AcSource3Ph => {
            o.push(poly(&[(-30.0, -24.0), (50.0, -24.0), (50.0, 20.0), (-30.0, 20.0)], true));
            for x in [-20.0, 0.0, 20.0, 40.0] {
                o.push(l(x, 20.0, x, 40.0));
            }
            o.push(text(-12.0, -10.0, "3~", 11.0));
            let wave: Vec<(f32, f32)> = (0..=16).map(|k| (4.0 + k as f32 * 2.2, -10.0 - 6.0 * (k as f32 / 16.0 * std::f32::consts::TAU).sin())).collect();
            o.push(poly(&wave, false));
            for (x, s) in [(-20.0, "L1"), (0.0, "L2"), (20.0, "L3"), (40.0, "N")] {
                o.push(text(x, 11.0, s, 7.0));
            }
        }
        Mcb => {
            contact_no(&mut o, 0.0, closed);
            o.push(l(-4.0, -18.0, 4.0, -10.0));
            o.push(l(-4.0, -10.0, 4.0, -18.0));
            o.push(d(-6.0, 1.0, -22.0, 1.0));
            o.push(poly(&[(-30.0, -6.0), (-22.0, -6.0), (-22.0, 8.0), (-30.0, 8.0)], true));
        }
        Mccb | MainContacts => {
            for x in [-20.0, 0.0, 20.0] {
                contact_no(&mut o, x, closed);
                if c.kind == Mccb {
                    o.push(l(x - 4.0, -18.0, x + 4.0, -10.0));
                    o.push(l(x - 4.0, -10.0, x + 4.0, -18.0));
                } else {
                    o.push(arc(x, -10.0, 4.0, 180.0, 360.0));
                }
            }
            let tip = if closed { 1.0 } else { -6.0 };
            o.push(d(-40.0, 1.0, 20.0 + tip, 1.0));
            if c.kind == Mccb {
                o.push(poly(&[(-48.0, -6.0), (-40.0, -6.0), (-40.0, 8.0), (-48.0, 8.0)], true));
            }
        }
        Overload => {
            o.push(poly(&[(-30.0, -20.0), (30.0, -20.0), (30.0, 20.0), (-30.0, 20.0)], true));
            for x in [-20.0, 0.0, 20.0] {
                o.push(l(x, -40.0, x, -10.0));
                o.push(poly(&[(x, -10.0), (x + 6.0, -10.0), (x + 6.0, 0.0), (x - 4.0, 0.0), (x - 4.0, 10.0), (x, 10.0)], false));
                o.push(l(x, 10.0, x, 40.0));
            }
            // Trip class and reset mode, between the heaters.
            if let Some(class) = c.cfg.get("class") {
                o.push(text(-10.0, 15.0, class, 6.0));
            }
            if crate::config::auto_reset(c) {
                o.push(text(10.0, 15.0, "AUT", 6.0));
            }
        }
        OverloadNC => {
            contact_nc(&mut o, 0.0, closed);
            o.push(d(-5.0, 1.0, -20.0, 1.0));
            o.push(poly(&[(-20.0, -6.0), (-26.0, -6.0), (-26.0, 1.0), (-20.0, 1.0), (-20.0, 8.0), (-26.0, 8.0)], false));
        }
        AuxNO => contact_no(&mut o, 0.0, closed),
        AuxNC => contact_nc(&mut o, 0.0, closed),
        PushNO | PushNC | EStop => {
            if c.kind == PushNO {
                contact_no(&mut o, 0.0, closed);
            } else {
                contact_nc(&mut o, 0.0, closed);
            }
            let bx = if closed == (c.kind == PushNO) { -4.0 } else { -6.0 };
            let off = if c.actuated { 4.0 } else { 0.0 };
            o.push(d(bx, 1.0, -22.0 + off, 1.0));
            if c.kind == EStop {
                o.push(l(-22.0 + off, -8.0, -22.0 + off, 10.0));
                o.push(arc(-22.0 + off, 1.0, 9.0, 90.0, 270.0));
            } else {
                o.push(poly(&[(-18.0 + off, -6.0), (-22.0 + off, -6.0), (-22.0 + off, 8.0), (-18.0 + off, 8.0)], false));
            }
            if c.cfg.get("action").is_some_and(|a| a == "PUSH-PUSH") {
                // Detent: the button stays where it is pushed.
                o.push(poly(&[(-15.0, 1.0), (-13.0, 5.0), (-11.0, 1.0)], false));
            }
            if let Some(code) = crate::config::colour_code(c) {
                o.push(text(-25.0, 14.0, code, 7.0));
            }
        }
        ContactorCoil => {
            o.push(l(0.0, -40.0, 0.0, -10.0));
            o.push(l(0.0, 10.0, 0.0, 40.0));
            o.push(poly(&[(-16.0, -10.0), (16.0, -10.0), (16.0, 10.0), (-16.0, 10.0)], true));
        }
        PilotLamp => {
            o.push(l(0.0, -40.0, 0.0, -12.0));
            o.push(l(0.0, 12.0, 0.0, 40.0));
            o.push(Prim::Circle(Vec2::ZERO, 12.0));
            o.push(l(-8.5, -8.5, 8.5, 8.5));
            o.push(l(-8.5, 8.5, 8.5, -8.5));
            if let Some(code) = crate::config::colour_code(c) {
                o.push(text(-16.0, 14.0, code, 7.0));
            }
        }
        Motor3Ph => {
            o.push(l(-20.0, -40.0, -20.0, -13.3));
            o.push(l(0.0, -40.0, 0.0, -24.0));
            o.push(l(20.0, -40.0, 20.0, -13.3));
            o.push(Prim::Circle(Vec2::ZERO, 24.0));
            o.push(text(0.0, -3.0, "M", 15.0));
            o.push(text(0.0, 11.0, "3~", 9.0));
            let (s, co) = angle.sin_cos();
            o.push(Prim::Line(vec2(co * 18.0, s * 18.0), vec2(co * 23.0, s * 23.0)));
        }
        Terminal => {
            // Terminal strip cell: numbered box (adjacent terminals form a strip).
            o.push(l(0.0, -20.0, 0.0, -10.0));
            o.push(l(0.0, 10.0, 0.0, 20.0));
            o.push(poly(&[(-10.0, -10.0), (10.0, -10.0), (10.0, 10.0), (-10.0, 10.0)], true));
            o.push(text(0.0, 0.0, &c.value, 10.0));
        }
        OverloadNO => {
            contact_no(&mut o, 0.0, closed);
            o.push(d(-6.0, 1.0, -20.0, 1.0));
            o.push(poly(&[(-20.0, -6.0), (-26.0, -6.0), (-26.0, 1.0), (-20.0, 1.0), (-20.0, 8.0), (-26.0, 8.0)], false));
        }
        DcVoltage => {
            o.push(l(0.0, -40.0, 0.0, -16.0));
            o.push(l(0.0, 16.0, 0.0, 40.0));
            o.push(Prim::Circle(Vec2::ZERO, 16.0));
            let v = c.value.to_ascii_uppercase();
            if v.starts_with("PULSE") {
                o.push(poly(&[(-9.0, 4.0), (-4.0, 4.0), (-4.0, -4.0), (3.0, -4.0), (3.0, 4.0), (9.0, 4.0)], false));
            } else if v.starts_with("SINE") || v.starts_with("AC") {
                o.push(arc(-4.5, 0.0, 4.5, 180.0, 360.0));
                o.push(arc(4.5, 0.0, 4.5, 0.0, 180.0));
            } else {
                o.push(l(-4.0, -8.0, 4.0, -8.0));
                o.push(l(0.0, -12.0, 0.0, -4.0));
                o.push(l(-4.0, 8.0, 4.0, 8.0));
            }
        }
        DcCurrent => {
            o.push(l(0.0, -40.0, 0.0, -16.0));
            o.push(l(0.0, 16.0, 0.0, 40.0));
            o.push(Prim::Circle(Vec2::ZERO, 16.0));
            o.push(l(0.0, 10.0, 0.0, -10.0));
            o.push(poly(&[(-4.0, -4.0), (0.0, -10.0), (4.0, -4.0)], false));
        }
        Ground => {
            o.push(l(0.0, 0.0, 0.0, 10.0));
            o.push(l(-12.0, 10.0, 12.0, 10.0));
            o.push(l(-8.0, 15.0, 8.0, 15.0));
            o.push(l(-4.0, 20.0, 4.0, 20.0));
        }
        Resistor => {
            o.push(l(0.0, -40.0, 0.0, -20.0));
            o.push(l(0.0, 20.0, 0.0, 40.0));
            o.push(poly(&[(-7.0, -20.0), (7.0, -20.0), (7.0, 20.0), (-7.0, 20.0)], true));
        }
        Capacitor => {
            o.push(l(0.0, -40.0, 0.0, -5.0));
            o.push(l(0.0, 5.0, 0.0, 40.0));
            o.push(l(-14.0, -5.0, 14.0, -5.0));
            o.push(l(-14.0, 5.0, 14.0, 5.0));
        }
        Inductor => {
            o.push(l(0.0, -40.0, 0.0, -24.0));
            for k in 0..4 {
                o.push(arc(0.0, -18.0 + 12.0 * k as f32, 6.0, -90.0, 90.0));
            }
            o.push(l(0.0, 24.0, 0.0, 40.0));
        }
        Diode | Led => {
            o.push(l(0.0, -40.0, 0.0, -8.0));
            o.push(poly(&[(-10.0, -8.0), (10.0, -8.0), (0.0, 8.0)], true));
            o.push(l(-10.0, 8.0, 10.0, 8.0));
            o.push(l(0.0, 8.0, 0.0, 40.0));
            if c.kind == Led {
                for dy in [-6.0, 2.0] {
                    o.push(l(12.0, dy, 20.0, dy - 8.0));
                    o.push(poly(&[(16.0, dy - 8.0), (20.0, dy - 8.0), (20.0, dy - 4.0)], false));
                }
            }
        }
        Npn => {
            o.push(Prim::Circle(vec2(6.0, 0.0), 22.0));
            o.push(l(-40.0, 0.0, -6.0, 0.0));
            o.push(l(-6.0, -14.0, -6.0, 14.0));
            o.push(l(-6.0, -6.0, 20.0, -22.0));
            o.push(l(20.0, -22.0, 20.0, -40.0));
            o.push(l(-6.0, 6.0, 20.0, 22.0));
            o.push(l(20.0, 22.0, 20.0, 40.0));
            o.push(poly(&[(10.0, 21.0), (20.0, 22.0), (15.0, 13.0)], true));
        }
        Nmos => {
            o.push(l(-40.0, 0.0, -10.0, 0.0));
            o.push(l(-10.0, -14.0, -10.0, 14.0));
            o.push(l(-4.0, -16.0, -4.0, -8.0));
            o.push(l(-4.0, -4.0, -4.0, 4.0));
            o.push(l(-4.0, 8.0, -4.0, 16.0));
            o.push(l(-4.0, -12.0, 20.0, -12.0));
            o.push(l(20.0, -12.0, 20.0, -40.0));
            o.push(l(-4.0, 12.0, 20.0, 12.0));
            o.push(l(20.0, 12.0, 20.0, 40.0));
            o.push(l(-4.0, 0.0, 20.0, 0.0));
            o.push(l(20.0, 0.0, 20.0, 12.0));
            o.push(poly(&[(3.0, -4.0), (-3.0, 0.0), (3.0, 4.0)], true));
        }
        OpAmp => {
            o.push(poly(&[(-30.0, -40.0), (-30.0, 40.0), (40.0, 0.0)], true));
            o.push(l(-60.0, -20.0, -30.0, -20.0));
            o.push(l(-60.0, 20.0, -30.0, 20.0));
            o.push(l(40.0, 0.0, 60.0, 0.0));
            o.push(text(-21.0, -20.0, "−", 12.0));
            o.push(text(-21.0, 20.0, "+", 12.0));
        }
        Fuse => {
            o.push(poly(&[(-6.0, -18.0), (6.0, -18.0), (6.0, 18.0), (-6.0, 18.0)], true));
            o.push(l(0.0, -40.0, 0.0, -18.0));
            o.push(l(0.0, 18.0, 0.0, 40.0));
            if closed {
                o.push(l(0.0, -18.0, 0.0, 18.0));
            } else {
                o.push(l(0.0, -18.0, 0.0, -5.0));
                o.push(l(0.0, 5.0, 0.0, 18.0));
            }
        }
        AcSource1Ph => {
            o.push(l(0.0, -40.0, 0.0, -16.0));
            o.push(l(0.0, 16.0, 0.0, 40.0));
            o.push(Prim::Circle(Vec2::ZERO, 16.0));
            o.push(arc(-4.5, 0.0, 4.5, 180.0, 360.0));
            o.push(arc(4.5, 0.0, 4.5, 0.0, 180.0));
        }
        Transformer => {
            for (x, side, a0, a1) in [(-20.0f32, -8.0f32, 90.0, 270.0), (20.0, 8.0, -90.0, 90.0)] {
                o.push(poly(&[(x, -40.0), (x, -24.0), (side, -24.0)], false));
                for k in 0..4 {
                    o.push(arc(side, -18.0 + 12.0 * k as f32, 6.0, a0, a1));
                }
                o.push(poly(&[(side, 24.0), (x, 24.0), (x, 40.0)], false));
            }
            o.push(l(-1.5, -24.0, -1.5, 24.0));
            o.push(l(1.5, -24.0, 1.5, 24.0));
        }
        ToggleSwitch => {
            contact_no(&mut o, 0.0, closed);
            o.push(Prim::Circle(vec2(0.0, 14.0), 2.0));
        }
        Selector | LimitSwitch => {
            contact_no(&mut o, 0.0, closed);
            let bx = if closed { -1.0 } else { -6.0 };
            o.push(d(bx, 1.0, -20.0, 1.0));
            if c.kind == Selector {
                o.push(poly(&[(-26.0, -7.0), (-20.0, 1.0), (-26.0, 9.0)], false));
            } else {
                o.push(Prim::Circle(vec2(-25.0, 1.0), 5.0));
            }
        }
        TimerNO | TimerNC => {
            if c.kind == TimerNO {
                contact_no(&mut o, 0.0, closed);
            } else {
                contact_nc(&mut o, 0.0, closed);
            }
            // delayed-action "parachute" mark
            o.push(l(-5.0, 1.0, -16.0, 1.0));
            o.push(arc(-21.0, 1.0, 5.0, -90.0, 90.0));
            if c.cfg.contains_key("function") {
                off_delay_mark(&mut o);
            }
        }
        TimerCoil | Solenoid => {
            o.push(l(0.0, -40.0, 0.0, -10.0));
            o.push(l(0.0, 10.0, 0.0, 40.0));
            o.push(poly(&[(-16.0, -10.0), (16.0, -10.0), (16.0, 10.0), (-16.0, 10.0)], true));
            if c.kind == TimerCoil {
                o.push(l(-8.0, -10.0, -8.0, 10.0));
                let mark = match crate::config::timer_function(c) {
                    crate::config::OFF_DELAY => "OFF",
                    crate::config::INTERVAL => "INT",
                    crate::config::FLASHER => "FL",
                    _ => "T",
                };
                o.push(text(4.0, 0.0, mark, if mark.len() > 1 { 7.0 } else { 9.0 }));
            } else {
                o.push(l(-16.0, 10.0, 16.0, -10.0));
            }
        }
        Buzzer => {
            o.push(l(0.0, -40.0, 0.0, -8.0));
            o.push(arc(0.0, 4.0, 12.0, 180.0, 360.0));
            o.push(l(-12.0, 4.0, 12.0, 4.0));
            o.push(l(0.0, 4.0, 0.0, 40.0));
        }
        Heater => {
            o.push(l(0.0, -40.0, 0.0, -20.0));
            o.push(l(0.0, 20.0, 0.0, 40.0));
            o.push(poly(&[(-8.0, -20.0), (8.0, -20.0), (8.0, 20.0), (-8.0, 20.0)], true));
            for y in [-10.0, 0.0, 10.0] {
                o.push(l(-8.0, y, 8.0, y));
            }
        }
        Voltmeter | Ammeter => {
            o.push(l(0.0, -40.0, 0.0, -16.0));
            o.push(l(0.0, 16.0, 0.0, 40.0));
            o.push(Prim::Circle(Vec2::ZERO, 16.0));
            o.push(text(0.0, 0.0, if c.kind == Voltmeter { "V" } else { "A" }, 15.0));
        }
    }
    o
}

/// Normal (de-energised) contact state used for drawing in schematic mode.
pub fn normal_closed(c: &Component) -> bool {
    use Kind::*;
    match c.kind {
        // Library symbols draw from their "active" flag (operated / energised / switched off).
        Lib(_) => c.actuated,
        Mcb | Mccb => !c.actuated,
        AuxNC | OverloadNC | PushNC | EStop | TimerNC | Fuse => !c.actuated,
        PushNO | ToggleSwitch | Selector | LimitSwitch => c.actuated,
        _ => false,
    }
}

/// Where a part's tag and rating go: right of the symbol, or left (right-aligned) when its pins face right.
/// Returns the anchor and whether text is left-aligned at it.
pub fn label_anchor(c: &Component) -> (Pos2, bool) {
    let bb = c.bbox();
    let pins_right = (0..c.pin_count()).map(|i| c.pin_pos(i)).any(|q| (q.x - bb.max.x).abs() < 0.5 && q.y > bb.min.y + 0.5 && q.y < bb.max.y - 0.5);
    if pins_right {
        (pos2(bb.min.x - 6.0, bb.center().y - 7.0), false)
    } else {
        (pos2(bb.max.x + 6.0, bb.center().y - 7.0), true)
    }
}

/// A terminal that starts a strip (no terminal of the same tag directly to its left): it carries the "X1:" tag.
pub fn strip_head(cs: &[Component], i: usize) -> bool {
    let c = &cs[i];
    !cs.iter().any(|k| k.kind == Kind::Terminal && k.designator == c.designator && (k.pos[1] - c.pos[1]).abs() < 0.5 && (k.pos[0] - (c.pos[0] - 20.0)).abs() < 0.5)
}

/// Time from a token ending in "s" ("24VDC 3s" → 3, "500ms" → 0.5).
pub fn parse_seconds(s: &str) -> Option<f64> {
    s.split_whitespace().find(|t| {
        let l = t.to_ascii_lowercase();
        l.ends_with('s') && l.chars().any(|c| c.is_ascii_digit())
    }).and_then(parse_si)
}

/// Parse the first number in `s`, with an optional SI suffix (p n u µ m k M G).
pub fn parse_si(s: &str) -> Option<f64> {
    let b: Vec<char> = s.chars().collect();
    let mut i = 0;
    while i < b.len() {
        let c = b[i];
        if c.is_ascii_digit() || (c == '.' && i + 1 < b.len() && b[i + 1].is_ascii_digit()) {
            let neg = i > 0 && b[i - 1] == '-';
            let start = i;
            while i < b.len() && (b[i].is_ascii_digit() || b[i] == '.') {
                i += 1;
            }
            let num: String = b[start..i].iter().collect();
            let mut v: f64 = num.parse().ok()?;
            if neg {
                v = -v;
            }
            let mult = match b.get(i) {
                Some('p') => 1e-12,
                Some('n') => 1e-9,
                Some('u') | Some('µ') | Some('μ') => 1e-6,
                Some('m') => 1e-3,
                Some('k') | Some('K') => 1e3,
                Some('M') => 1e6,
                Some('G') => 1e9,
                _ => 1.0,
            };
            return Some(v * mult);
        }
        i += 1;
    }
    None
}

/// All numbers in the string (SI suffixes applied), for multi-parameter values like PULSE.
pub fn parse_all(s: &str) -> Vec<f64> {
    s.split(|c: char| c.is_whitespace() || c == ',').filter_map(parse_si).collect()
}

/// Frequency from a token ending in "Hz" (e.g. "400V 50Hz").
pub fn parse_hz(s: &str) -> Option<f64> {
    s.split_whitespace().find(|t| t.to_ascii_lowercase().ends_with("hz")).and_then(parse_si)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn si_values() {
        assert_eq!(parse_si("10k"), Some(10_000.0));
        assert!((parse_si("1u").unwrap() - 1e-6).abs() < 1e-15);
        assert_eq!(parse_si("24VDC"), Some(24.0));
        assert_eq!(parse_si("400V 50Hz"), Some(400.0));
        assert_eq!(parse_hz("400V 50Hz"), Some(50.0));
        assert_eq!(parse_all("PULSE 0 5 0 10m"), vec![0.0, 5.0, 0.0, 0.01]);
        assert_eq!(parse_si("±15V"), Some(15.0));
    }
    #[test]
    fn rotation_moves_pins() {
        let mut c = Component::new(Kind::Resistor, pos2(100.0, 100.0), "R1".into());
        c.rot = 1;
        assert_eq!(c.pin_pos(0), pos2(140.0, 100.0));
        assert_eq!(c.pin_pos(1), pos2(60.0, 100.0));
    }
}
