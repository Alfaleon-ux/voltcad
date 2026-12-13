//! Data-driven IEC 60617 symbol library: `symbols.json` holds each symbol's name, IEC 81346-2 letter code,
//! terminal markings, drawing and simulation model. Drawing entries are primitives (line, dash, poly,
//! circle, arc, box, text) or IEC contact macros (no, nc, co, link, push, toggle, rotary, key, roller,
//! proc, xmark, isomark, thermal, tripbox, delay, coil). Add a symbol by adding one JSON entry.

use crate::components::{Category, Prim};
use crate::geom::{vec2, Rect, Vec2};
use serde_json::Value;

/// When a pole is closed / a conditional drawing element is shown.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Cond {
    Act,
    Rest,
    Pos(u8),
}

impl Cond {
    fn parse(s: &str) -> Cond {
        match s {
            "rest" => Cond::Rest,
            s if s.starts_with("pos") => Cond::Pos(s[3..].parse().unwrap_or(1)),
            _ => Cond::Act,
        }
    }
    pub fn eval(self, active: bool, pos: u8) -> bool {
        match self {
            Cond::Act => active,
            Cond::Rest => !active,
            Cond::Pos(n) => pos == n,
        }
    }
}

/// How the user operates a switch.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Op {
    None,
    Toggle,
    Momentary,
    Rotary(u8),
}

/// What drives a contact that the user doesn't operate.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Follow {
    None,
    Coil,
    Timer,
    Own,
}

#[derive(Clone, Debug)]
pub enum Model {
    Switch { op: Op, follow: Follow, poles: Vec<(usize, usize, Cond)>, coil: Option<(usize, usize)> },
    Coil { off_delay: Option<bool> },
    /// Breaker or fuse: thermal + magnetic trip (curve B/C/D), MPCB (M), RCD (R), fuse switch (F).
    Breaker { curve: char, poles: Vec<(usize, usize)> },
    Open,
    DcSupply,
    Xfmr3,
    Bridge,
    Motor { windings: Vec<(usize, usize)> },
    Meter { what: String, ipath: Option<(usize, usize)>, v: Option<(usize, usize)> },
    Short,
    Ground,
    /// Reacts to the real world: `param` (light, temperature, distance...) is set from the environment
    /// popover and saved as the part's test state. `out`: ldr, ntc, ptc, rtd, tc_k, tc_j, ma, v010,
    /// switch, pnp, npn, encoder. Switching outputs close at `set` (rising, or falling when `below`), NC inverts.
    Sensor { param: String, unit: String, min: f64, max: f64, def: f64, set: f64, out: String, below: bool, nc: bool, gain: f64 },
}

/// Electrical output of a sensor at environment value `x`: (value, unit). Switching outputs give 1 / 0.
pub fn sensor_output(m: &Model, x: f64) -> (f64, &'static str) {
    let Model::Sensor { min, max, set, out, below, nc, gain, .. } = m else { return (0.0, "") };
    let frac = ((x - min) / (max - min).max(1e-9)).clamp(0.0, 1.0);
    match out.as_str() {
        "ldr" => ((10e3 * (x.max(0.1) / 10.0).powf(-0.7)).clamp(100.0, 1e6), "Ω"),
        "ntc" => (10e3 * (3950.0 * (1.0 / (x + 273.15) - 1.0 / 298.15)).exp(), "Ω"),
        "ptc" => (100.0 + 1e4 / (1.0 + (-(x - 120.0) / 4.0).exp()), "Ω"),
        "rtd" => (gain * 100.0 * (1.0 + 0.00385 * x), "Ω"),
        "tc_k" => (41e-6 * x, "V"),
        "tc_j" => (52e-6 * x, "V"),
        "ma" => (0.004 + 0.016 * frac, "A"),
        "v010" => (10.0 * frac, "V"),
        "encoder" => (gain * x / 60.0 * 100.0, "Hz"),
        _ => {
            let hit = if *below { x <= *set } else { x >= *set };
            ((hit != *nc) as u8 as f64, "")
        }
    }
}

pub struct LibDef {
    /// Plain for the built-in pack, `<pack>:<id>` for installed packs.
    pub id: &'static str,
    /// The pack the symbol comes from.
    pub pack: &'static str,
    /// A placeholder for a symbol whose pack is not installed.
    pub missing: bool,
    pub name: &'static str,
    pub category: Category,
    pub prefix: &'static str,
    pub value: &'static str,
    /// Device type for the library's "Type" view (PROXIMITY, TRANSMITTER...); empty = inferred from the name.
    pub typ: &'static str,
    pub pins: Vec<(&'static str, f32, f32)>,
    pub(crate) draw: &'static [Value],
    pub model: Model,
    pub bbox: Rect,
    /// Isometric study of this device (`iso::find`); empty = none.
    pub iso_model: &'static str,
}

pub(crate) fn leak(s: &str) -> &'static str {
    Box::leak(s.to_string().into_boxed_str())
}

fn f(v: &Value, i: usize) -> f32 {
    v.get(i).and_then(Value::as_f64).unwrap_or(0.0) as f32
}

fn pair(v: &Value) -> Option<(usize, usize)> {
    Some((v.get(0)?.as_u64()? as usize, v.get(1)?.as_u64()? as usize))
}

fn parse_model(m: &Value, npins: usize) -> Model {
    let s = |k: &str| m.get(k).and_then(Value::as_str).unwrap_or("");
    match s("type") {
        "switch" => Model::Switch {
            op: match s("op") {
                "toggle" => Op::Toggle,
                "momentary" => Op::Momentary,
                "rotary2" => Op::Rotary(2),
                "rotary3" => Op::Rotary(3),
                _ => Op::None,
            },
            follow: match s("follow") {
                "coil" => Follow::Coil,
                "timer" => Follow::Timer,
                "own" => Follow::Own,
                _ => Follow::None,
            },
            poles: m["poles"].as_array().map(|a| a.iter().filter_map(|p| pair(p).map(|(x, y)| (x, y, Cond::parse(p.get(2).and_then(Value::as_str).unwrap_or("act"))))).collect()).unwrap_or_default(),
            coil: m.get("coil").and_then(pair),
        },
        "coil" => Model::Coil { off_delay: m.get("timer").and_then(Value::as_str).map(|t| t == "off") },
        "breaker" => Model::Breaker { curve: s("curve").chars().next().unwrap_or('C'), poles: m["poles"].as_array().map(|a| a.iter().filter_map(pair).collect()).unwrap_or_default() },
        "dc_supply" => Model::DcSupply,
        "xfmr3" => Model::Xfmr3,
        "bridge" => Model::Bridge,
        "motor" => Model::Motor { windings: m["windings"].as_array().map(|a| a.iter().filter_map(pair).collect()).unwrap_or_default() },
        "meter" => Model::Meter { what: s("what").to_string(), ipath: m.get("ipath").and_then(pair), v: m.get("v").and_then(pair) },
        "sensor" => {
            let n = |k: &str, d: f64| m.get(k).and_then(Value::as_f64).unwrap_or(d);
            Model::Sensor {
                param: s("param").to_string(),
                unit: s("unit").to_string(),
                min: n("min", 0.0),
                max: n("max", 100.0),
                def: n("def", 0.0),
                set: n("set", 50.0),
                out: s("out").to_string(),
                below: m.get("below").and_then(Value::as_bool).unwrap_or(false),
                nc: m.get("nc").and_then(Value::as_bool).unwrap_or(false),
                gain: 1.0,
            }
        }
        "short" if npins > 1 => Model::Short,
        "ground" => Model::Ground,
        _ => Model::Open,
    }
}

mod packs;
pub use packs::*;

/// Drawing primitives for a library symbol in its current state. `flip` swaps its NO and NC contacts.
pub fn render(def: &LibDef, active: bool, pos: u8, value: &str, flip: bool) -> Vec<Prim> {
    let mut o = Vec::new();
    let l = |o: &mut Vec<Prim>, x1: f32, y1: f32, x2: f32, y2: f32| o.push(Prim::Line(vec2(x1, y1), vec2(x2, y2)));
    let d = |o: &mut Vec<Prim>, x1: f32, y1: f32, x2: f32, y2: f32| o.push(Prim::Dash(vec2(x1, y1), vec2(x2, y2)));
    let bx = |o: &mut Vec<Prim>, x1: f32, y1: f32, x2: f32, y2: f32| o.push(Prim::Poly(vec![vec2(x1, y1), vec2(x2, y1), vec2(x2, y2), vec2(x1, y2)], true));
    let arc = |o: &mut Vec<Prim>, cx: f32, cy: f32, r: f32, a0: f32, a1: f32| {
        o.push(Prim::Poly((0..=10).map(|k| {
            let a = (a0 + (a1 - a0) * k as f32 / 10.0).to_radians();
            vec2(cx + r * a.cos(), cy + r * a.sin())
        }).collect(), false))
    };
    for e in def.draw {
        let tag = e.get(0).and_then(Value::as_str).unwrap_or("");
        let x = f(e, 1);
        // Optional trailing condition string on primitives and contact macros.
        let cond_at = |i: usize, default: &str| Cond::parse(e.get(i).and_then(Value::as_str).unwrap_or(default));
        let shown = |i: usize| e.get(i).and_then(Value::as_str).is_none_or(|c| Cond::parse(c).eval(active, pos));
        let tag = match tag {
            "no" if flip => "nc",
            "nc" if flip => "no",
            t => t,
        };
        match tag {
            "no" => {
                let closed = cond_at(2, "act").eval(active, pos);
                l(&mut o, x, -40.0, x, -14.0);
                l(&mut o, x, 14.0, x, 40.0);
                if closed { l(&mut o, x, 14.0, x + 1.5, -14.0) } else { l(&mut o, x, 14.0, x - 12.0, -12.0) }
            }
            "nc" => {
                let closed = cond_at(2, "rest").eval(active, pos);
                l(&mut o, x, -40.0, x, -14.0);
                l(&mut o, x, -14.0, x + 9.0, -14.0);
                l(&mut o, x, 14.0, x, 40.0);
                if closed { l(&mut o, x, 14.0, x + 10.0, -17.0) } else { l(&mut o, x, 14.0, x - 10.0, -12.0) }
            }
            "co" => {
                let on = cond_at(2, "act").eval(active, pos);
                l(&mut o, x, 14.0, x, 40.0);
                l(&mut o, x, -40.0, x, -14.0);
                l(&mut o, x, -14.0, x + 7.0, -14.0);
                l(&mut o, x + 20.0, -40.0, x + 20.0, -14.0);
                l(&mut o, x + 20.0, -14.0, x + 13.0, -14.0);
                if on { l(&mut o, x, 14.0, x + 15.0, -15.0) } else { l(&mut o, x, 14.0, x + 8.0, -17.0) }
            }
            "link" => d(&mut o, x, 1.0, f(e, 2), 1.0),
            "push" => {
                d(&mut o, x - 6.0, 1.0, x - 22.0, 1.0);
                o.push(Prim::Poly(vec![vec2(x - 18.0, -6.0), vec2(x - 22.0, -6.0), vec2(x - 22.0, 8.0), vec2(x - 18.0, 8.0)], false));
            }
            "toggle" => {
                d(&mut o, x - 6.0, 1.0, x - 20.0, 1.0);
                l(&mut o, x - 20.0, 1.0, x - 27.0, -7.0);
            }
            "rotary" => {
                d(&mut o, x - 6.0, 1.0, x - 20.0, 1.0);
                o.push(Prim::Poly(vec![vec2(x - 27.0, -7.0), vec2(x - 20.0, 1.0), vec2(x - 27.0, 9.0)], false));
            }
            "key" => {
                d(&mut o, x - 6.0, 1.0, x - 18.0, 1.0);
                o.push(Prim::Circle(vec2(x - 23.0, 1.0), 4.5));
                l(&mut o, x - 27.5, 1.0, x - 35.0, 1.0);
                l(&mut o, x - 33.0, 1.0, x - 33.0, 5.0);
            }
            "roller" => {
                d(&mut o, x - 6.0, 1.0, x - 20.0, 1.0);
                o.push(Prim::Circle(vec2(x - 25.0, 1.0), 5.0));
            }
            "proc" => {
                d(&mut o, x - 6.0, 1.0, x - 18.0, 1.0);
                bx(&mut o, x - 34.0, -7.0, x - 18.0, 9.0);
                o.push(Prim::Text(vec2(x - 26.0, 1.0), e.get(2).and_then(Value::as_str).unwrap_or("").to_string(), 9.0));
            }
            "xmark" => {
                l(&mut o, x - 4.0, -18.0, x + 4.0, -10.0);
                l(&mut o, x - 4.0, -10.0, x + 4.0, -18.0);
            }
            "isomark" => l(&mut o, x - 5.0, -14.0, x + 5.0, -14.0),
            "thermal" => o.push(Prim::Poly(vec![vec2(x, 18.0), vec2(x + 5.0, 18.0), vec2(x + 5.0, 26.0), vec2(x, 26.0)], false)),
            "tripbox" => bx(&mut o, x - 8.0, -6.0, x, 8.0),
            "delay" => {
                l(&mut o, x - 5.0, 1.0, x - 16.0, 1.0);
                arc(&mut o, x - 21.0, 1.0, 5.0, -90.0, 90.0);
            }
            "coil" => {
                l(&mut o, 0.0, -40.0, 0.0, -10.0);
                l(&mut o, 0.0, 10.0, 0.0, 40.0);
                bx(&mut o, -16.0, -10.0, 16.0, 10.0);
            }
            "line" if shown(5) => l(&mut o, x, f(e, 2), f(e, 3), f(e, 4)),
            "dash" if shown(5) => d(&mut o, x, f(e, 2), f(e, 3), f(e, 4)),
            "box" if shown(5) => bx(&mut o, x, f(e, 2), f(e, 3), f(e, 4)),
            "circle" if shown(4) => o.push(Prim::Circle(vec2(x, f(e, 2)), f(e, 3))),
            "arc" if shown(6) => arc(&mut o, x, f(e, 2), f(e, 3), f(e, 4), f(e, 5)),
            "poly" if shown(3) => {
                let pts: Vec<Vec2> = e[1].as_array().map(|a| a.iter().map(|p| vec2(f(p, 0), f(p, 1))).collect()).unwrap_or_default();
                o.push(Prim::Poly(pts, e.get(2).and_then(Value::as_bool).unwrap_or(false)));
            }
            "text" if shown(5) => {
                let s = e.get(3).and_then(Value::as_str).unwrap_or("");
                o.push(Prim::Text(vec2(x, f(e, 2)), if s == "$value" { value.to_string() } else { s.to_string() }, f(e, 4)));
            }
            _ => {}
        }
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn library_loads_with_valid_pins_and_models() {
        let l = lib();
        assert!(l.len() >= 40, "{} symbols", l.len());
        // Placeholders made by other tests (missing packs) have no pins by design.
        for d in l.iter().filter(|d| !d.missing) {
            assert!(!d.pins.is_empty() && d.bbox.is_positive(), "{}", d.id);
            let poles: Vec<(usize, usize)> = match &d.model {
                Model::Switch { poles, .. } => poles.iter().map(|p| (p.0, p.1)).collect(),
                Model::Breaker { poles, .. } => poles.clone(),
                Model::Motor { windings } => windings.clone(),
                _ => vec![],
            };
            for (a, b) in poles {
                assert!(a < d.pins.len() && b < d.pins.len(), "{} pole out of range", d.id);
            }
        }
        assert!(find("spdt").is_some() && find("mpcb").is_some());
    }

    fn part(id: &str, x: f32, y: f32, des: &str, value: &str) -> crate::components::Component {
        let mut c = crate::components::Component::new(crate::components::Kind::Lib(find(id).unwrap() as u16), crate::geom::pos2(x, y), des.into());
        c.value = value.into();
        c
    }

    fn circuit(parts: Vec<crate::components::Component>, wires: &[&[(f32, f32)]]) -> crate::project::Project {
        use crate::components::{Component, Kind};
        let mut v = Component::new(Kind::DcVoltage, crate::geom::pos2(0.0, 0.0), "G1".into());
        v.value = "24V".into();
        let mut comps = vec![v, Component::new(Kind::Ground, crate::geom::pos2(0.0, 40.0), "PE".into())];
        comps.extend(parts);
        let wires = wires.iter().map(|w| crate::project::Wire::new(w.iter().map(|p| crate::geom::pos2(p.0, p.1)).collect())).collect();
        crate::project::Project { name: "t".into(), components: comps, wires, notes: vec![], sim: crate::project::SimSettings { dt: 1e-3, ..Default::default() }, ..Default::default() }
    }

    #[test]
    fn sensor_outputs_follow_the_environment() {
        let m = |id: &str| &lib()[find(id).unwrap()].model;
        let (dark, _) = sensor_output(m("ldr"), 1.0);
        let (bright, _) = sensor_output(m("ldr"), 1000.0);
        assert!(dark > 10.0 * bright, "LDR resistance falls with light: {dark} vs {bright}");
        assert!((sensor_output(m("rtd_pt100"), 0.0).0 - 100.0).abs() < 1e-9);
        assert!((sensor_output(m("pressure_tx"), 5.0).0 - 0.012).abs() < 1e-9, "half scale = 12 mA");
        assert_eq!(sensor_output(m("prox_ind_pnp_no"), 5.0).0, 1.0, "target inside 8 mm switches on");
        assert_eq!(sensor_output(m("prox_ind_pnp_nc"), 5.0).0, 0.0, "NC variant inverts");
        assert_eq!(sensor_output(m("thermostat"), 80.0).0, 0.0, "thermostat opens above 60 °C");
        assert!(lib().iter().filter(|d| d.category == crate::components::Category::Sensors).count() >= 29);
    }

    #[test]
    fn relay_contact_follows_its_coil() {
        let mut lamp = crate::components::Component::new(crate::components::Kind::PilotLamp, crate::geom::pos2(200.0, 80.0), "H1".into());
        lamp.value = "24V".into();
        let p = circuit(vec![part("relay_coil", 100.0, 0.0, "K1", "24VDC"), part("relay_no", 200.0, 0.0, "K1", "13-14"), lamp], &[&[(0.0, -40.0), (200.0, -40.0)], &[(100.0, 40.0), (0.0, 40.0)], &[(200.0, 120.0), (0.0, 120.0), (0.0, 40.0)]]);
        let nl = crate::netlist::build(&p);
        let mut rt = crate::solver::Runtime::new(&p, &nl, &[]);
        for _ in 0..100 {
            rt.step(&p);
        }
        assert!(rt.state[2].energized && rt.state[3].closed && rt.state[4].glow > 0.9, "coil pulls in, NO closes, lamp lights");
    }

    #[test]
    fn mcb_2p_trips_magnetically_on_a_short() {
        let mut r = crate::components::Component::new(crate::components::Kind::Resistor, crate::geom::pos2(100.0, 80.0), "R1".into());
        r.value = "0.1".into();
        let p = circuit(vec![part("mcb_2p", 100.0, 0.0, "Q1", "C1"), r], &[&[(0.0, -40.0), (100.0, -40.0)], &[(100.0, 120.0), (0.0, 120.0), (0.0, 40.0)]]);
        let nl = crate::netlist::build(&p);
        let mut rt = crate::solver::Runtime::new(&p, &nl, &[]);
        for _ in 0..5 {
            rt.step(&p);
        }
        assert!(rt.state[2].tripped && rt.events.iter().any(|e| e.contains("magnetic")), "{:?}", rt.events);
        rt.reset_breaker(&p, 2);
        assert!(!rt.state[2].tripped);
    }
}
