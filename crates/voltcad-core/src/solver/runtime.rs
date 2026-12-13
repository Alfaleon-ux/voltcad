//! Live simulation: turns the project into MNA elements, runs device logic between steps
//! (coils pull in contacts, overloads trip, lamps light, the motor spins) and records scope traces.

use super::{Elem, Sim, Wave};
use crate::components::{parse_all, parse_hz, parse_seconds, parse_si, Kind};
use crate::library::{Cond, Follow, Model};
use crate::netlist::Netlist;
use crate::project::Project;

const WIRE_G: f64 = 1e3; // 1 mΩ per wire segment
const SW_ON: f64 = 1e2;
const SW_OFF: f64 = 1e-8;

#[derive(Clone, Default)]
pub struct CompState {
    /// Contact state per pole (drawn and simulated).
    pub closed: bool,
    pub energized: bool,
    pub ema: f64,
    /// Lamp/LED brightness 0..1.
    pub glow: f32,
    pub angle: f32,
    pub speed: f64,
    /// Meter reading (V or A) or main current for the inspector.
    pub reading: f64,
    pub heat: f64,
    pub tripped: bool,
    pub i_rms2: f64,
    /// Timer relay output (drives its 15-18 / 15-16 contacts).
    pub output: bool,
    pub timer: f64,
    /// Meter RMS over one mains cycle (shown on AC meters).
    pub rms: f64,
    win: Vec<f64>,
    win_i: usize,
    win_sum: f64,
    /// Library meters: [mean p, mean v², mean i², last zero crossing].
    pub extra: [f64; 4],
}

/// One scope channel: every solver step is kept in a ring buffer (time, value); the scope reads it on its
/// own refresh timer, so simulation time is decoupled from the display.
pub struct Trace {
    pub name: String,
    pub unit: &'static str,
    /// Net the channel measures (for its phase colour).
    pub net: Option<usize>,
    pub t: std::collections::VecDeque<f64>,
    pub v: std::collections::VecDeque<f32>,
    src: TraceSrc,
}

const RING: usize = 1 << 17;

enum TraceSrc {
    Comp(usize),
    Point(usize),
}

struct MotorParams {
    r: f64,
    l: f64,
    i_rated: f64,
    r_elems: [usize; 3],
    l_elems: [usize; 3],
}

pub struct Runtime {
    pub sim: Sim,
    pub point_node: Vec<usize>,
    pin_node: Vec<Vec<usize>>,
    comp_elems: Vec<Vec<usize>>,
    /// (component, element) for every switching contact pole.
    switches: Vec<(usize, usize)>,
    /// Coil / overload index a contact follows (same designator).
    link: Vec<Option<usize>>,
    /// Element per netlist segment.
    pub seg_elem: Vec<usize>,
    pub seg_ema: Vec<f64>,
    pub seg_abs: Vec<f64>,
    pub seg_phase: Vec<f32>,
    pub state: Vec<CompState>,
    motors: Vec<(usize, MotorParams)>,
    pub traces: Vec<Trace>,
    pub error: Option<String>,
    /// Trips, blown fuses and other events, newest last (read by the troubleshooter).
    pub events: Vec<String>,
    /// Library switch poles: (component, element, closing condition).
    lib_poles: Vec<(usize, usize, Cond)>,
    /// Coil a library contact follows.
    lib_head: Vec<Option<usize>>,
    /// Smoothed |voltage| per node (≈ one 50 Hz cycle), for energised / dead wire display.
    node_abs: Vec<f64>,
    last_sample: f64,
}

/// Coil pull-in and drop-out as fractions of the rated coil voltage, and their delays (seconds).
pub const PULL_IN: f64 = 0.85;
pub const DROP_OUT: f64 = 0.40;
pub const PICKUP: f64 = 0.020;
pub const DROPOUT: f64 = 0.010;

/// RMS over a sliding window of one 50 Hz cycle (20 ms), so AC readings stay steady.
fn window_rms(s: &mut CompState, x: f64, h: f64, dc: bool) -> f64 {
    let n = ((0.02 / h).round() as usize).max(1);
    if dc || s.win.len() != n {
        s.win = vec![x * x; n];
        s.win_sum = x * x * n as f64;
        s.win_i = 0;
    } else {
        s.win_sum += x * x - s.win[s.win_i];
        s.win[s.win_i] = x * x;
        s.win_i = (s.win_i + 1) % n;
    }
    (s.win_sum / n as f64).max(0.0).sqrt()
}

/// Rated current and trip curve of a built-in breaker from its value: "C16", "3P 16A", "B10", "D25 3P".
pub fn breaker_rating(value: &str, mccb: bool) -> (f64, char) {
    let mut amps = None;
    let mut curve = if mccb { 'M' } else { 'C' };
    for tok in value.split_whitespace() {
        let up = tok.to_ascii_uppercase();
        let first = up.chars().next().unwrap_or(' ');
        if matches!(up.as_str(), "B" | "C" | "D") {
            curve = first;
        } else if matches!(first, 'B' | 'C' | 'D') && up.len() > 1 && up[1..].parse::<f64>().is_ok() {
            curve = first;
            amps = up[1..].parse().ok();
        } else if let Some(n) = up.strip_suffix('A').and_then(|n| n.parse::<f64>().ok()) {
            amps = Some(n);
        }
    }
    (amps.filter(|a| *a > 0.0).unwrap_or(16.0), curve)
}

/// Output of a timer relay: ON-DELAY (A), OFF-DELAY (C), INTERVAL (H) or FLASHER (D, starts with a pause).
fn timer(s: &mut CompState, c: &crate::components::Component, h: f64, delay: f64, t: f64, events: &mut Vec<String>) {
    use crate::config::{FLASHER, INTERVAL, OFF_DELAY};
    let was = s.output;
    let function = crate::config::timer_function(c);
    if function == OFF_DELAY {
        s.timer = if s.energized || !s.output { 0.0 } else { s.timer + h };
        s.output = s.energized || s.output && s.timer < delay;
        if was && !s.output {
            events.push(format!("t={t:.3}s  {} off-delay elapsed", c.designator));
        }
        return;
    }
    s.timer = if s.energized { s.timer + h } else { 0.0 };
    s.output = s.energized
        && match function {
            INTERVAL => s.timer < delay,
            FLASHER => (s.timer / delay.max(1e-3)) as u64 % 2 == 1,
            _ => s.timer >= delay,
        };
    if s.energized && was != s.output && function != FLASHER && (function != INTERVAL || was) {
        events.push(format!("t={t:.3}s  {} timer elapsed ({delay} s)", c.designator));
    }
}

fn rated_v(value: &str, default: f64) -> f64 {
    parse_si(value).filter(|v| *v > 0.0).unwrap_or(default)
}

pub fn source_wave(value: &str) -> Wave {
    let up = value.trim().to_ascii_uppercase();
    let n = parse_all(value);
    let at = |i: usize, d: f64| n.get(i).copied().unwrap_or(d);
    if up.starts_with("PULSE") {
        Wave::Pulse { v1: at(0, 0.0), v2: at(1, 5.0), delay: at(2, 0.0), period: at(3, 0.01) }
    } else if up.starts_with("STEP") {
        Wave::Pulse { v1: 0.0, v2: at(0, 5.0), delay: at(1, 0.0), period: 0.0 }
    } else if up.starts_with("SINE") {
        Wave::Sine { amp: at(0, 1.0), freq: at(1, 1e3), phase: 0.0 }
    } else if up.starts_with("AC") {
        Wave::Sine { amp: at(0, 230.0) * 2f64.sqrt(), freq: parse_hz(value).unwrap_or(50.0), phase: 0.0 }
    } else {
        Wave::Dc(parse_si(value).unwrap_or(0.0))
    }
}

impl Runtime {
    pub fn new(p: &Project, nl: &Netlist, probes: &[usize]) -> Self {
        // Ground pins pin their point to node 0; everything else gets its own node.
        let mut point_node = vec![usize::MAX; nl.points.len()];
        for (ci, c) in p.components.iter().enumerate() {
            if c.kind == Kind::Ground {
                point_node[nl.pin_point[ci][0]] = 0;
            }
            if matches!(c.kind.lib().map(|d| &d.model), Some(Model::Ground)) {
                for &pt in &nl.pin_point[ci] {
                    point_node[pt] = 0;
                }
            }
        }
        let mut n = 1;
        for v in point_node.iter_mut().filter(|v| **v == usize::MAX) {
            *v = n;
            n += 1;
        }
        let mut elems = Vec::new();
        let mut nb = 0;
        let mut seg_elem = Vec::new();
        for s in &nl.segs {
            seg_elem.push(elems.len());
            elems.push(Elem::R { a: point_node[s.a], b: point_node[s.b], g: WIRE_G });
        }
        let mut comp_elems = vec![Vec::new(); p.components.len()];
        let mut switches = Vec::new();
        let mut lib_poles = Vec::new();
        let mut motors = Vec::new();
        for (ci, c) in p.components.iter().enumerate() {
            let pin = |i: usize| point_node[nl.pin_point[ci][i]];
            let mut add = |e: Elem, elems: &mut Vec<Elem>| {
                comp_elems[ci].push(elems.len());
                elems.push(e);
                elems.len() - 1
            };
            let r = |a, b, ohms: f64| Elem::R { a, b, g: 1.0 / ohms.max(1e-6) };
            match c.kind {
                Kind::Mcb | Kind::AuxNO | Kind::AuxNC | Kind::PushNO | Kind::PushNC | Kind::EStop | Kind::OverloadNC | Kind::OverloadNO | Kind::Fuse | Kind::ToggleSwitch | Kind::Selector | Kind::LimitSwitch | Kind::TimerNO | Kind::TimerNC => {
                    let e = add(Elem::R { a: pin(0), b: pin(1), g: SW_OFF }, &mut elems);
                    switches.push((ci, e));
                }
                Kind::Mccb | Kind::MainContacts => {
                    for k in 0..3 {
                        let e = add(Elem::R { a: pin(2 * k), b: pin(2 * k + 1), g: SW_OFF }, &mut elems);
                        switches.push((ci, e));
                    }
                }
                Kind::ContactorCoil => {
                    add(r(pin(0), pin(1), rated_v(&c.value, 24.0) / 0.1), &mut elems);
                }
                Kind::PilotLamp => {
                    add(r(pin(0), pin(1), rated_v(&c.value, 24.0) / 0.05), &mut elems);
                }
                Kind::Overload => {
                    for k in 0..3 {
                        add(r(pin(2 * k), pin(2 * k + 1), 0.005), &mut elems);
                    }
                }
                Kind::Terminal => {
                    add(r(pin(0), pin(1), 1e-3), &mut elems);
                }
                Kind::Motor3Ph => {
                    let nums = parse_all(&c.value);
                    let pw = nums.first().copied().filter(|v| *v > 0.0).unwrap_or(4000.0);
                    let vll = nums.get(1).copied().filter(|v| *v > 0.0).unwrap_or(400.0);
                    let i_rated = pw / (3f64.sqrt() * vll * 0.8);
                    let z = vll / 3f64.sqrt() / i_rated;
                    let (rr, l) = (z * 0.85, z * 0.527 / (std::f64::consts::TAU * 50.0));
                    let star = n;
                    n += 1;
                    let mut r_elems = [0; 3];
                    let mut l_elems = [0; 3];
                    for k in 0..3 {
                        let mid = n;
                        n += 1;
                        r_elems[k] = add(r(pin(k), mid, rr), &mut elems);
                        l_elems[k] = add(Elem::L { a: mid, b: star, l, v: 0.0, i: 0.0 }, &mut elems);
                    }
                    motors.push((ci, MotorParams { r: rr, l, i_rated, r_elems, l_elems }));
                }
                Kind::AcSource3Ph => {
                    let vll = rated_v(&c.value, 400.0);
                    let amp = vll / 3f64.sqrt() * 2f64.sqrt();
                    let freq = parse_hz(&c.value).unwrap_or(50.0);
                    for k in 0..3 {
                        let phase = -(k as f64) * std::f64::consts::TAU / 3.0;
                        add(Elem::V { a: pin(k), b: pin(3), br: nb, w: Wave::Sine { amp, freq, phase } }, &mut elems);
                        nb += 1;
                    }
                }
                Kind::DcVoltage => {
                    add(Elem::V { a: pin(0), b: pin(1), br: nb, w: source_wave(&c.value) }, &mut elems);
                    nb += 1;
                }
                Kind::DcCurrent => {
                    add(Elem::I { a: pin(0), b: pin(1), w: source_wave(&c.value) }, &mut elems);
                }
                Kind::Ground => {}
                Kind::Resistor => {
                    add(r(pin(0), pin(1), rated_v(&c.value, 1e3)), &mut elems);
                }
                Kind::Capacitor => {
                    add(Elem::C { a: pin(0), b: pin(1), c: rated_v(&c.value, 1e-6), v: 0.0, i: 0.0 }, &mut elems);
                }
                Kind::Inductor => {
                    add(Elem::L { a: pin(0), b: pin(1), l: rated_v(&c.value, 1e-3), v: 0.0, i: 0.0 }, &mut elems);
                }
                Kind::Diode => {
                    add(Elem::D { a: pin(0), k: pin(1), is: 1e-14, n: 1.0 }, &mut elems);
                }
                Kind::Led => {
                    add(Elem::D { a: pin(0), k: pin(1), is: 1e-19, n: 2.0 }, &mut elems);
                }
                Kind::Npn => {
                    add(Elem::Q { c: pin(0), b: pin(1), e: pin(2), is: 1e-14, bf: rated_v(&c.value, 100.0), br: 1.0 }, &mut elems);
                }
                Kind::Nmos => {
                    let v = parse_all(&c.value);
                    add(Elem::M { d: pin(0), g: pin(1), s: pin(2), vth: v.first().copied().unwrap_or(2.0), k: v.get(1).copied().unwrap_or(0.5) }, &mut elems);
                }
                Kind::OpAmp => {
                    add(Elem::Op { n: pin(0), p: pin(1), o: pin(2), br: nb, gain: 1e5, vsat: rated_v(&c.value, 15.0) }, &mut elems);
                    nb += 1;
                }
                Kind::Voltmeter => {
                    add(r(pin(0), pin(1), 1e7), &mut elems);
                }
                Kind::Ammeter => {
                    add(Elem::V { a: pin(0), b: pin(1), br: nb, w: Wave::Dc(0.0) }, &mut elems);
                    nb += 1;
                }
                Kind::AcSource1Ph => {
                    let amp = rated_v(&c.value, 230.0) * 2f64.sqrt();
                    add(Elem::V { a: pin(0), b: pin(1), br: nb, w: Wave::Sine { amp, freq: parse_hz(&c.value).unwrap_or(50.0), phase: 0.0 } }, &mut elems);
                    nb += 1;
                }
                Kind::Transformer => {
                    let v = parse_all(&c.value);
                    let n = match (v.first(), v.get(1)) {
                        (Some(&a), Some(&b)) if a > 0.0 && b > 0.0 => b / a,
                        _ => 24.0 / 230.0,
                    };
                    add(Elem::X { p1: pin(0), p2: pin(1), s1: pin(2), s2: pin(3), br: nb, n }, &mut elems);
                    nb += 1;
                }
                Kind::TimerCoil => {
                    add(r(pin(0), pin(1), rated_v(&c.value, 24.0) / 0.1), &mut elems);
                }
                Kind::Buzzer => {
                    add(r(pin(0), pin(1), rated_v(&c.value, 24.0) / 0.03), &mut elems);
                }
                Kind::Solenoid => {
                    add(r(pin(0), pin(1), rated_v(&c.value, 24.0) / 0.2), &mut elems);
                }
                Kind::Heater => {
                    let v = parse_all(&c.value);
                    let pw = v.first().copied().filter(|x| *x > 0.0).unwrap_or(2000.0);
                    let volts = v.get(1).copied().filter(|x| *x > 0.0).unwrap_or(230.0);
                    add(r(pin(0), pin(1), volts * volts / pw), &mut elems);
                }
                Kind::Lib(_) => {
                    let d = c.kind.lib().unwrap();
                    let rated = rated_v(&c.value, 24.0);
                    match crate::config::model(c).as_deref().unwrap_or(&d.model) {
                        Model::Switch { poles, coil, .. } => {
                            if let Some((a, b)) = coil {
                                add(r(pin(*a), pin(*b), 2400.0), &mut elems); // 24 V control input, 10 mA
                            }
                            for &(a, b, cond) in poles {
                                let e = add(Elem::R { a: pin(a), b: pin(b), g: SW_OFF }, &mut elems);
                                lib_poles.push((ci, e, cond));
                            }
                        }
                        Model::Breaker { poles, .. } => {
                            for &(a, b) in poles {
                                let e = add(Elem::R { a: pin(a), b: pin(b), g: SW_OFF }, &mut elems);
                                lib_poles.push((ci, e, Cond::Rest));
                            }
                        }
                        Model::Coil { .. } => {
                            add(r(pin(0), pin(1), rated / 0.05), &mut elems);
                        }
                        // A placeholder for a missing pack has no pins; a one-pin symbol has nothing to bridge.
                        Model::Open if d.pins.len() < 2 => {}
                        Model::Open => {
                            add(r(pin(0), pin(1), 1e9), &mut elems);
                        }
                        Model::DcSupply => {
                            add(r(pin(0), pin(1), 230.0 * 230.0 / 30.0), &mut elems);
                            let m = n;
                            n += 1;
                            add(Elem::V { a: m, b: pin(3), br: nb, w: Wave::Dc(0.0) }, &mut elems);
                            nb += 1;
                            add(r(m, pin(2), 0.05), &mut elems);
                        }
                        Model::Xfmr3 => {
                            let v = parse_all(&c.value);
                            let ratio = match (v.first(), v.get(1)) {
                                (Some(&a), Some(&b)) if a > 0.0 && b > 0.0 => b / a,
                                _ => 1.0,
                            };
                            let star = n;
                            n += 1;
                            for k in 0..3 {
                                add(Elem::X { p1: pin(k), p2: star, s1: pin(3 + k), s2: pin(6), br: nb, n: ratio }, &mut elems);
                                nb += 1;
                            }
                        }
                        Model::Bridge => {
                            for (a, k) in [(0, 2), (1, 2), (3, 0), (3, 1)] {
                                add(Elem::D { a: pin(a), k: pin(k), is: 1e-12, n: 1.0 }, &mut elems);
                            }
                        }
                        Model::Motor { windings } => {
                            let nums = parse_all(&c.value);
                            let pw = nums.first().copied().filter(|v| *v > 0.0).unwrap_or(750.0);
                            let volts = nums.get(1).copied().filter(|v| *v > 0.0).unwrap_or(230.0);
                            // 1-phase: one winding on V; 6-terminal motor: windings rated for delta at V.
                            let i_w = if windings.len() == 1 { pw / (volts * 0.8) } else { pw / (3.0 * volts * 0.8) };
                            let z = volts / i_w;
                            for &(a, b) in windings {
                                let mid = n;
                                n += 1;
                                add(r(pin(a), mid, z * 0.85), &mut elems);
                                add(Elem::L { a: mid, b: pin(b), l: z * 0.527 / (std::f64::consts::TAU * 50.0), v: 0.0, i: 0.0 }, &mut elems);
                            }
                        }
                        Model::Meter { ipath, v, .. } => {
                            if let Some((a, b)) = ipath {
                                add(Elem::V { a: pin(*a), b: pin(*b), br: nb, w: Wave::Dc(0.0) }, &mut elems);
                                nb += 1;
                            } else if let Some((a, b)) = v {
                                add(r(pin(*a), pin(*b), 1e7), &mut elems);
                            }
                        }
                        Model::Short => {
                            for k in 1..d.pins.len() {
                                add(r(pin(0), pin(k), 1e-3), &mut elems);
                            }
                        }
                        Model::Ground => {}
                        Model::Sensor { out, .. } => match out.as_str() {
                            "ldr" | "ntc" | "ptc" | "rtd" => {
                                add(r(pin(0), pin(1), 1e3), &mut elems);
                            }
                            "tc_k" | "tc_j" | "v010" | "encoder" => {
                                add(Elem::V { a: pin(0), b: pin(1), br: nb, w: Wave::Dc(0.0) }, &mut elems);
                                nb += 1;
                            }
                            // Loop-powered 4-20 mA transmitter: current in at +, out at −.
                            "ma" => {
                                add(Elem::I { a: pin(1), b: pin(0), w: Wave::Dc(0.004) }, &mut elems);
                            }
                            // 3-wire: output switches BK to BN (PNP) or to BU (NPN); the sensor draws 10 mA.
                            "pnp" | "npn" => {
                                let e = add(Elem::R { a: pin(if out == "pnp" { 0 } else { 1 }), b: pin(2), g: SW_OFF }, &mut elems);
                                let _ = e;
                                add(r(pin(0), pin(1), 2400.0), &mut elems);
                            }
                            _ => {
                                add(Elem::R { a: pin(0), b: pin(1), g: SW_OFF }, &mut elems);
                            }
                        },
                    }
                }
            }
        }
        let lib_head: Vec<Option<usize>> = p
            .components
            .iter()
            .map(|c| match c.kind.lib().map(|d| &d.model) {
                Some(Model::Switch { follow: Follow::Coil | Follow::Timer, .. }) => p.components.iter().position(|k| k.kind.is_coil() && k.designator == c.designator),
                _ => None,
            })
            .collect();
        let link = p
            .components
            .iter()
            .map(|c| {
                let target = match c.kind {
                    Kind::MainContacts | Kind::AuxNO | Kind::AuxNC => Kind::ContactorCoil,
                    Kind::OverloadNC | Kind::OverloadNO => Kind::Overload,
                    Kind::TimerNO | Kind::TimerNC => Kind::TimerCoil,
                    _ => return None,
                };
                // Contacts may also sit on a timer relay with the same designator.
                p.components.iter().position(|k| k.kind == target && k.designator == c.designator).or_else(|| {
                    (target == Kind::ContactorCoil).then(|| p.components.iter().position(|k| k.kind == Kind::TimerCoil && k.designator == c.designator)).flatten()
                })
            })
            .collect();
        let mut traces: Vec<Trace> = p
            .components
            .iter()
            .enumerate()
            .filter(|(_, c)| matches!(c.kind, Kind::Voltmeter | Kind::Ammeter))
            .map(|(ci, c)| Trace {
                name: if c.value.len() > 1 { format!("{} {}", c.designator, c.value) } else { c.designator.clone() },
                unit: if c.kind == Kind::Voltmeter { "V" } else { "A" },
                net: nl.pin_net(ci, 0),
                t: Default::default(),
                v: Default::default(),
                src: TraceSrc::Comp(ci),
            })
            .collect();
        for &net in probes {
            if let Some(pt) = nl.point_net.iter().position(|&x| x == net) {
                traces.push(Trace { name: format!("V({})", nl.nets[net].name), unit: "V", net: Some(net), t: Default::default(), v: Default::default(), src: TraceSrc::Point(pt) });
            }
        }
        let nseg = nl.segs.len();
        let mut rt = Self {
            sim: Sim::new(n, nb, elems, p.sim.dt.max(1e-7), p.sim.method),
            pin_node: nl.pin_point.iter().map(|pp| pp.iter().map(|&pt| point_node[pt]).collect()).collect(),
            point_node,
            comp_elems,
            switches,
            link,
            seg_elem,
            seg_ema: vec![0.0; nseg],
            seg_abs: vec![0.0; nseg],
            seg_phase: vec![0.0; nseg],
            state: vec![CompState::default(); p.components.len()],
            motors,
            traces,
            error: None,
            events: Vec::new(),
            lib_poles,
            lib_head,
            node_abs: vec![0.0; n],
            last_sample: -1.0,
        };
        rt.update_switches(p);
        rt
    }

    /// Smoothed magnitude of a point's voltage to ground.
    pub fn point_abs(&self, pt: usize) -> f64 {
        self.node_abs[self.point_node[pt]]
    }

    pub fn point_v(&self, pt: usize) -> f64 {
        self.sim.v(self.point_node[pt])
    }

    pub fn comp_current(&self, ci: usize) -> f64 {
        self.comp_elems[ci].first().map_or(0.0, |&e| self.sim.current(e))
    }

    fn contact_closed(&self, p: &Project, ci: usize) -> bool {
        let c = &p.components[ci];
        let linked = |f: fn(&CompState) -> bool| self.link[ci].is_some_and(|k| f(&self.state[k]));
        match c.kind {
            Kind::Mcb | Kind::Mccb => !c.actuated && !self.state[ci].tripped,
            Kind::PushNC | Kind::EStop => !c.actuated,
            Kind::PushNO => c.actuated,
            Kind::MainContacts | Kind::AuxNO => linked(|s| s.energized),
            Kind::AuxNC => !linked(|s| s.energized),
            Kind::OverloadNC => !(c.actuated || linked(|s| s.tripped)),
            Kind::OverloadNO => linked(|s| s.tripped),
            Kind::TimerNO => linked(|s| s.output),
            Kind::TimerNC => !linked(|s| s.output),
            Kind::Fuse => !self.state[ci].tripped,
            Kind::ToggleSwitch | Kind::Selector | Kind::LimitSwitch => c.actuated,
            _ => false,
        }
    }

    fn update_switches(&mut self, p: &Project) {
        for ci in 0..p.components.len() {
            if p.components[ci].kind.clickable() || p.components[ci].kind.is_linked_contact() {
                self.state[ci].closed = self.contact_closed(p, ci);
            }
        }
        for &(ci, e) in &self.switches {
            if let Elem::R { g, .. } = &mut self.sim.elems[e] {
                *g = if self.state[ci].closed { SW_ON } else { SW_OFF };
            }
        }
        for k in 0..self.lib_poles.len() {
            let (ci, e, cond) = self.lib_poles[k];
            let active = self.lib_active(p, ci);
            self.state[ci].closed = active;
            let on = cond.eval(active, p.components[ci].position) != crate::config::flipped(&p.components[ci]);
            if let Elem::R { g, .. } = &mut self.sim.elems[e] {
                *g = if on { SW_ON } else { SW_OFF };
            }
        }
        // 24 VDC supplies switch on when their mains input is present.
        for (ci, c) in p.components.iter().enumerate() {
            if matches!(c.kind.lib().map(|d| &d.model), Some(Model::DcSupply)) {
                let on = self.state[ci].ema > 80.0;
                let volts = rated_v(&c.value, 24.0);
                if let Elem::V { w, .. } = &mut self.sim.elems[self.comp_elems[ci][1]] {
                    *w = Wave::Dc(if on { volts } else { 0.0 });
                }
                self.state[ci].glow = if on { 1.0 } else { 0.0 };
            }
        }
        // Sensors follow their environment value (the test state set in the hover popover).
        for (ci, c) in p.components.iter().enumerate() {
            if !matches!(c.kind.lib().map(|d| &d.model), Some(Model::Sensor { .. })) {
                continue;
            }
            let model = crate::config::model(c);
            let Some(m @ Model::Sensor { out, def, .. }) = model.as_deref() else { continue };
            let (mut val, _) = crate::library::sensor_output(m, c.env.unwrap_or(*def));
            // A 3-wire sensor's output only works while its supply (BN +, BU -) is within limits.
            if matches!(out.as_str(), "pnp" | "npn") && !crate::config::supply_ok(c, self.state[ci].ema) {
                val = 0.0;
            }
            self.state[ci].reading = val;
            let Some(&e) = self.comp_elems[ci].first() else { continue };
            match (&mut self.sim.elems[e], out.as_str()) {
                (Elem::R { g, .. }, "ldr" | "ntc" | "ptc" | "rtd") => *g = 1.0 / val.max(1e-3),
                (Elem::R { g, .. }, _) => {
                    *g = if val > 0.5 { SW_ON } else { SW_OFF };
                    self.state[ci].closed = val > 0.5;
                }
                (Elem::V { w, .. }, "encoder") => *w = if val > 0.0 { Wave::Pulse { v1: 0.0, v2: 24.0, delay: 0.0, period: 1.0 / val } } else { Wave::Dc(0.0) },
                (Elem::V { w, .. } | Elem::I { w, .. }, _) => *w = Wave::Dc(val),
                _ => {}
            }
        }
        // Motor impedance falls during start (≈6× inrush) and recovers as it reaches speed.
        for (ci, m) in &self.motors {
            let f = 0.17 + 0.83 * self.state[*ci].speed.abs();
            for k in 0..3 {
                if let Elem::R { g, .. } = &mut self.sim.elems[m.r_elems[k]] {
                    *g = 1.0 / (m.r * f);
                }
                if let Elem::L { l, .. } = &mut self.sim.elems[m.l_elems[k]] {
                    *l = m.l * f;
                }
            }
        }
    }

    /// "Active" state of a library part: operated, energised, or (breakers) switched off / tripped.
    fn lib_active(&self, p: &Project, ci: usize) -> bool {
        let c = &p.components[ci];
        match c.kind.lib().map(|d| &d.model) {
            Some(Model::Switch { follow, .. }) => match follow {
                Follow::None => c.actuated,
                Follow::Coil => self.lib_head[ci].is_some_and(|h| self.state[h].energized),
                Follow::Timer => self.lib_head[ci].is_some_and(|h| self.state[h].output),
                Follow::Own => self.state[ci].energized,
            },
            Some(Model::Breaker { .. }) => c.actuated || self.state[ci].tripped,
            Some(Model::Coil { .. }) => self.state[ci].energized,
            _ => false,
        }
    }

    /// Reset a tripped library breaker / blown fuse switch (clicking it).
    pub fn reset_breaker(&mut self, p: &Project, ci: usize) {
        self.state[ci].tripped = false;
        self.state[ci].heat = 0.0;
        self.events.push(format!("t={:.3}s  {} reset", self.sim.t, p.components[ci].designator));
        self.update_switches(p);
    }

    /// Built-in MCB / MCCB: thermal image (IEC 60898 B/C/D; MCCB magnetic at 10 x In) and magnetic trip.
    fn builtin_breaker(&mut self, p: &Project, ci: usize, h: f64, dc: bool, events: &mut Vec<String>) {
        let c = &p.components[ci];
        let (rated, curve) = breaker_rating(&c.value, c.kind == Kind::Mccb);
        let peak = self.comp_elems[ci].iter().map(|&e| self.sim.current(e).abs()).fold(0.0, f64::max);
        let t = self.sim.t;
        let s = &mut self.state[ci];
        s.i_rms2 += (peak * peak / 2.0 - s.i_rms2) * (h / 0.02).min(1.0);
        s.reading = s.i_rms2.sqrt();
        if s.tripped || c.actuated || dc {
            return;
        }
        let r = s.reading / rated;
        let mult = match curve {
            'B' => 4.0,
            'D' => 15.0,
            'M' => 10.0,
            _ => 7.5,
        };
        // shortcut: thermal image about 60 s at 1.45 x In (scaled from the 1 h test), cools in about 2 min.
        let rate = if r > 1.13 { (r * r - 1.2769) / 49.5 } else { -1.0 / 120.0 };
        s.heat = (s.heat + h * rate).max(0.0);
        let why = if peak > mult * rated * 2f64.sqrt() {
            Some(format!("magnetic trip at {peak:.0} A (short circuit)"))
        } else {
            (s.heat >= 1.0).then(|| format!("thermal trip at {:.1} A", s.reading))
        };
        if let Some(w) = why {
            s.tripped = true;
            events.push(format!("t={t:.3}s  {} tripped: {w}", c.designator));
        }
    }

    /// Device logic for library symbols after a solver step.
    fn lib_after(&mut self, p: &Project, ci: usize, h: f64, dc: bool, events: &mut Vec<String>) {
        let c = &p.components[ci];
        let Some(d) = c.kind.lib() else { return };
        let t = self.sim.t;
        let k = |tau: f64| if dc { 1.0 } else { (h / tau).min(1.0) };
        let vdiff = |rt: &Runtime, a: usize, b: usize| rt.pin_v(ci, a) - rt.pin_v(ci, b);
        // Coil pick-up / drop-out on the averaged coil voltage (60 % / 30 % of rating).
        let coil = |s: &mut CompState, v: f64, rated: f64| {
            s.ema += (v.abs() - s.ema) * k(0.01);
            s.reading = v.abs();
            if !s.energized && s.ema > 0.6 * rated {
                s.energized = true;
            } else if s.energized && s.ema < 0.3 * rated {
                s.energized = false;
            }
        };
        match &d.model {
            Model::Sensor { out, .. } if matches!(out.as_str(), "pnp" | "npn") => {
                let v = vdiff(self, 0, 1);
                let s = &mut self.state[ci];
                s.ema += (v - s.ema) * k(0.005);
            }
            Model::Coil { off_delay } => {
                let v = vdiff(self, 0, 1);
                let rated = rated_v(&c.value, 24.0);
                let delay = parse_seconds(&c.value).unwrap_or(3.0);
                let s = &mut self.state[ci];
                coil(s, v, rated);
                if off_delay.is_none() {
                    s.output = s.energized;
                } else {
                    timer(s, c, h, delay, t, events);
                }
            }
            Model::Switch { coil: Some((a, b)), .. } => {
                let v = vdiff(self, *a, *b);
                coil(&mut self.state[ci], v, 24.0);
            }
            Model::Breaker { curve, .. } => {
                let currents: Vec<f64> = self.comp_elems[ci].iter().map(|&e| self.sim.current(e)).collect();
                let peak = currents.iter().fold(0.0f64, |m, i| m.max(i.abs()));
                let residual: f64 = currents.iter().sum();
                let rated = rated_v(&c.value, 16.0);
                let curve = &if matches!(curve, 'B' | 'C' | 'D') { breaker_rating(&c.value, false).1 } else { *curve };
                let s = &mut self.state[ci];
                s.i_rms2 += (currents.iter().map(|i| i * i).fold(0.0, f64::max) - s.i_rms2) * k(0.02);
                s.extra[2] += (residual * residual - s.extra[2]) * k(0.02);
                s.reading = s.i_rms2.sqrt();
                if s.tripped || c.actuated || dc {
                    return;
                }
                let r = s.reading / rated;
                let why = if *curve == 'R' {
                    let idn = parse_all(&c.value).get(1).copied().unwrap_or(0.03);
                    (s.extra[2].sqrt() > 0.75 * idn).then(|| format!("residual current {:.0} mA", s.extra[2].sqrt() * 1e3))
                } else {
                    let mult = match curve {
                        'B' => 4.0,
                        'D' => 15.0,
                        'M' => 12.0,
                        'F' => 10.0,
                        _ => 7.5,
                    };
                    // shortcut: thermal images — MCB (≈60 s at 1.45×In, scaled from 1 h), MPCB class 10, fuse gG.
                    let rate = match curve {
                        'F' if r > 1.25 => (r * r - 1.5625) / 12.2,
                        'M' if r > 1.05 => (r * r - 1.1025) / 355.0,
                        'B' | 'C' | 'D' if r > 1.13 => (r * r - 1.2769) / 49.5,
                        _ => -1.0 / 120.0,
                    };
                    s.heat = (s.heat + h * rate).max(0.0);
                    if peak > mult * rated * 2f64.sqrt() {
                        Some(format!("magnetic trip at {peak:.0} A (short circuit)"))
                    } else {
                        (s.heat >= 1.0).then(|| format!("thermal trip at {:.1} A", s.reading))
                    }
                };
                if let Some(w) = why {
                    s.tripped = true;
                    events.push(format!("t={t:.3}s  {} tripped: {w}", c.designator));
                }
            }
            Model::DcSupply => {
                let v = vdiff(self, 0, 1).abs();
                let out = vdiff(self, 2, 3);
                let s = &mut self.state[ci];
                s.ema += (v - s.ema) * k(0.02);
                s.reading = out;
                s.rms = out;
            }
            Model::Motor { windings } => {
                let n = windings.len().max(1) as f64;
                let i2 = self.comp_elems[ci].iter().step_by(2).map(|&e| self.sim.current(e).powi(2)).sum::<f64>() / n;
                let s = &mut self.state[ci];
                s.i_rms2 += (i2 - s.i_rms2) * k(0.05);
                s.reading = s.i_rms2.sqrt();
                if !dc {
                    s.speed += if s.reading > 0.2 { (1.0 - s.speed) * (h / 0.6).min(1.0) } else { -s.speed * (h / 1.5).min(1.0) };
                    s.angle = (s.angle + (s.speed * h * std::f64::consts::TAU * 3.0) as f32) % std::f32::consts::TAU;
                }
            }
            Model::Meter { what, ipath, v } => {
                let i = if ipath.is_some() { self.sim.current(self.comp_elems[ci][0]) } else { 0.0 };
                let vv = v.map_or(0.0, |(a, b)| vdiff(self, a, b));
                let s = &mut self.state[ci];
                s.extra[1] += (vv * vv - s.extra[1]) * k(0.02);
                s.extra[2] += (i * i - s.extra[2]) * k(0.02);
                match what.as_str() {
                    "Hz" => {
                        if s.extra[0] < 0.0 && vv >= 0.0 {
                            if s.extra[3] > 0.0 {
                                s.rms = 1.0 / (t - s.extra[3]);
                            }
                            s.extra[3] = t;
                        }
                        s.extra[0] = vv;
                        s.reading = vv;
                    }
                    "W" | "kWh" | "PF" => {
                        s.extra[0] += (vv * i - s.extra[0]) * k(0.02);
                        if !dc {
                            s.extra[3] += vv * i * h;
                        }
                        let app = s.extra[1].sqrt() * s.extra[2].sqrt();
                        s.reading = s.extra[0];
                        s.rms = match what.as_str() {
                            "kWh" => s.extra[3] / 3.6e6,
                            "PF" if app > 1e-9 => s.extra[0] / app,
                            "PF" => 0.0,
                            _ => s.extra[0],
                        };
                    }
                    _ => {
                        s.reading = i;
                        s.rms = s.extra[2].sqrt();
                    }
                }
            }
            _ => {}
        }
    }

    /// Clear a tripped overload (clicking its trip contact).
    /// Replace a blown fuse (clicking it).
    pub fn reset_fuse(&mut self, p: &Project, ci: usize) {
        self.state[ci].tripped = false;
        self.state[ci].heat = 0.0;
        self.events.push(format!("t={:.3}s  {} fuse replaced", self.sim.t, p.components[ci].designator));
        self.update_switches(p);
    }

    pub fn reset_overload(&mut self, p: &Project, ci: usize) {
        if let Some(k) = self.link[ci] {
            self.state[k].tripped = false;
            self.state[k].heat = 0.0;
        }
        self.update_switches(p);
    }

    pub fn dc_op(&mut self, p: &Project) {
        self.update_switches(p);
        if let Err(e) = self.sim.dc_op() {
            self.error = Some(e);
        }
        self.after_step(p, true);
    }

    /// Advance one time step. Returns false when the solver failed.
    pub fn step(&mut self, p: &Project) -> bool {
        self.update_switches(p);
        if let Err(e) = self.sim.step() {
            self.error = Some(e);
            return false;
        }
        self.after_step(p, false);
        self.error.is_none()
    }

    fn after_step(&mut self, p: &Project, dc: bool) {
        let h = if dc { 1.0 } else { self.sim.h };
        let k_fast = (h / 0.01).min(1.0);
        let mut events = Vec::new();
        let mut short: Option<String> = None;
        let t = self.sim.t;
        for ci in 0..p.components.len() {
            let c = &p.components[ci];
            let pv = |i: usize, rt: &Runtime| rt.pin_v(ci, i);
            match c.kind {
                Kind::ContactorCoil | Kind::PilotLamp | Kind::TimerCoil | Kind::Solenoid | Kind::Buzzer | Kind::Heater => {
                    let v = (pv(0, self) - pv(1, self)).abs();
                    let vr = if c.kind == Kind::Heater { parse_all(&c.value).get(1).copied().unwrap_or(230.0) } else { rated_v(&c.value, 24.0) };
                    let s = &mut self.state[ci];
                    s.ema += (v - s.ema) * if dc { 1.0 } else { k_fast };
                    s.reading = v;
                    if matches!(c.kind, Kind::ContactorCoil | Kind::TimerCoil | Kind::Solenoid) {
                        // Coil RMS over one mains cycle: pull in at >= 85 % after PICKUP, drop out at <= 40 % after DROPOUT.
                        let rms = window_rms(s, v, h, dc);
                        s.rms = rms;
                        if dc {
                            s.energized = rms >= PULL_IN * vr;
                            s.extra[0] = 0.0;
                            s.extra[1] = 0.0;
                        } else if !s.energized {
                            s.extra[0] = if rms >= PULL_IN * vr { s.extra[0] + h } else { 0.0 };
                            if s.extra[0] >= PICKUP - 1e-9 {
                                s.energized = true;
                                s.extra[0] = 0.0;
                            }
                        } else {
                            s.extra[1] = if rms <= DROP_OUT * vr { s.extra[1] + h } else { 0.0 };
                            if s.extra[1] >= DROPOUT - 1e-9 {
                                s.energized = false;
                                s.extra[1] = 0.0;
                            }
                        }
                        s.glow = if s.energized { 1.0 } else { 0.0 };
                    } else {
                        // Lamps and buzzers come on at 80 % of their rating.
                        let ratio = (s.ema / vr).clamp(0.0, 1.0) as f32;
                        s.glow = if c.kind == Kind::Heater || ratio >= 0.8 { ratio } else { 0.0 };
                    }
                    if c.kind == Kind::TimerCoil && !dc {
                        let delay = parse_seconds(&c.value).unwrap_or(3.0);
                        timer(s, c, h, delay, t, &mut events);
                    }
                }
                Kind::Fuse => {
                    let i = self.comp_current(ci);
                    let rated = rated_v(&c.value, 10.0);
                    let s = &mut self.state[ci];
                    s.i_rms2 += (i * i - s.i_rms2) * (h / 0.02).min(1.0);
                    s.reading = s.i_rms2.sqrt();
                    if !s.tripped && !dc {
                        // shortcut: gG-like melting — instant above 10×In, else I²t from 1.25×In (≈5 s at 2×In).
                        let ratio = s.reading / rated;
                        let am = crate::config::is_am(&c.value);
                        if i.abs() > if am { 19.0 } else { 10.0 } * rated * 2f64.sqrt() {
                            s.heat = 1.0;
                        } else if am {
                            // aM link: holds motor starting currents, melts adiabatically above about 5 × In.
                            s.heat = if ratio > 5.0 { s.heat + h * ratio * ratio / 62.0 } else { (s.heat - h / 60.0).max(0.0) };
                        } else if ratio > 1.25 {
                            s.heat += h * (ratio * ratio - 1.5625) / 12.2;
                        } else {
                            s.heat = (s.heat - h / 60.0).max(0.0);
                        }
                        if s.heat >= 1.0 {
                            s.tripped = true;
                            events.push(format!("t={t:.3}s  {} fuse blew at {:.1} A (rated {rated} A)", c.designator, i.abs()));
                        }
                    }
                }
                Kind::Led => {
                    let i = self.comp_current(ci);
                    self.state[ci].reading = i;
                    self.state[ci].glow = (i / 0.01).clamp(0.0, 1.0) as f32;
                }
                Kind::Overload => {
                    let setting = rated_v(&c.value, 8.0);
                    let ph: Vec<f64> = self.comp_elems[ci].iter().map(|&e| self.sim.current(e).powi(2)).collect();
                    let i2 = ph.iter().sum::<f64>() / 3.0;
                    let s = &mut self.state[ci];
                    s.i_rms2 += (i2 - s.i_rms2) * (h / 0.05).min(1.0);
                    for (k, x) in ph.iter().enumerate().take(3) {
                        s.extra[k] += (x - s.extra[k]) * (h / 0.05).min(1.0);
                    }
                    let lo = s.extra[..3].iter().cloned().fold(f64::MAX, f64::min).sqrt();
                    let hi = s.extra[..3].iter().cloned().fold(0.0, f64::max).sqrt();
                    let ratio = s.i_rms2.sqrt() / setting;
                    s.reading = s.i_rms2.sqrt();
                    // Phase-loss sensitive: one phase under 10 % of the others while loaded trips in about 4 s.
                    if !dc && ph.len() == 3 && hi > 0.5 * setting && lo < 0.1 * hi {
                        s.heat += h / 4.0;
                        if s.heat >= 1.0 && !s.tripped {
                            s.tripped = true;
                            events.push(format!("t={t:.3}s  {} overload tripped on phase loss ({:.1} A / {:.1} A)", c.designator, hi, lo));
                        }
                    } else if !dc {
                        // shortcut: one-body thermal image scaled to the trip class, no ambient compensation.
                        if ratio > 1.05 {
                            s.heat += h * (ratio * ratio - 1.0) / crate::config::trip_k(c);
                        } else {
                            s.heat = (s.heat - h / 60.0).max(0.0);
                        }
                        if s.heat >= 1.0 && !s.tripped {
                            s.tripped = true;
                            events.push(format!("t={t:.3}s  {} overload tripped at {:.1} A (setting {setting} A)", c.designator, s.reading));
                        }
                        // The bimetals need no more than their trip temperature; half-cooled, an automatic relay resets.
                        s.heat = s.heat.min(1.0);
                        if s.tripped && s.heat < 0.5 && crate::config::auto_reset(c) {
                            s.tripped = false;
                            events.push(format!("t={t:.3}s  {} overload reset by itself", c.designator));
                        }
                    }
                }
                Kind::Voltmeter | Kind::Ammeter => {
                    let x = if c.kind == Kind::Voltmeter { pv(0, self) - pv(1, self) } else { self.comp_current(ci) };
                    let s = &mut self.state[ci];
                    s.reading = x;
                    s.rms = window_rms(s, x, h, dc);
                }
                Kind::DcVoltage | Kind::AcSource3Ph | Kind::AcSource1Ph => {
                    let worst = self.comp_elems[ci].iter().map(|&e| self.sim.current(e).abs()).fold(0.0, f64::max);
                    self.state[ci].reading = -self.comp_current(ci);
                    if worst > 5e3 && short.is_none() {
                        short = Some(format!("Short circuit: {:.0} A through {} at t = {:.4} s", worst, c.designator, self.sim.t));
                    }
                }
                Kind::Mcb | Kind::Mccb => self.builtin_breaker(p, ci, h, dc, &mut events),
                Kind::Lib(_) => self.lib_after(p, ci, h, dc, &mut events),
                _ => self.state[ci].reading = self.comp_current(ci),
            }
        }
        // A short only stops the simulation when no breaker or fuse cleared it in this step.
        if let Some(msg) = short
            && self.error.is_none() && !events.iter().any(|e: &String| e.contains("tripped") || e.contains("blew")) {
                self.error = Some(msg);
            }
        self.events.extend(events);
        let a = if dc { 1.0 } else { (h / 0.02).min(1.0) };
        for i in 1..self.node_abs.len() {
            self.node_abs[i] += (self.sim.v(i).abs() - self.node_abs[i]) * a;
        }
        if self.events.len() > 200 {
            self.events.drain(..self.events.len() - 200);
        }
        for (ci, m) in &self.motors {
            let [ia, ib, ic] = m.r_elems.map(|e| self.sim.current(e));
            let i2 = (ia * ia + ib * ib + ic * ic) / 3.0;
            let s = &mut self.state[*ci];
            s.i_rms2 += (i2 - s.i_rms2) * (h / 0.05).min(1.0);
            s.reading = s.i_rms2.sqrt();
            if !dc {
                // Rotating field from the Clarke transform of the winding currents: +1 for L1-L2-L3,
                // -1 with two phases swapped, about 0 on two phases (a pulsating field gives no starting torque).
                let (al, be) = ((2.0 * ia - ib - ic) / 3.0, (ib - ic) / 3f64.sqrt());
                let (pa, pb) = (s.extra[0], s.extra[1]);
                let norm = (al.hypot(be) * pa.hypot(pb)).max(1e-12) * (std::f64::consts::TAU * 50.0 * h).max(1e-9);
                let spin = ((pa * be - pb * al) / norm).clamp(-2.0, 2.0);
                s.extra[0] = al;
                s.extra[1] = be;
                s.extra[3] += (spin - s.extra[3]) * (h / 0.04).min(1.0);
                let field = s.extra[3];
                if s.reading > 0.1 * m.i_rated && field.abs() > 0.5 {
                    s.speed += (field.signum() - s.speed) * (h / 0.6).min(1.0);
                } else {
                    s.speed -= s.speed * (h / 1.5).min(1.0);
                }
                s.angle = (s.angle + (s.speed * h * std::f64::consts::TAU * 3.0) as f32) % std::f32::consts::TAU;
            }
        }
        for (k, &e) in self.seg_elem.iter().enumerate() {
            let i = self.sim.current(e);
            let a = (h / 0.02).min(1.0);
            self.seg_ema[k] += (i - self.seg_ema[k]) * a;
            self.seg_abs[k] += (i.abs() - self.seg_abs[k]) * a;
        }
        // Scope: every step into each channel's ring buffer.
        let t = self.sim.t;
        if t > self.last_sample || dc {
            self.last_sample = t;
            for tr in &mut self.traces {
                let v = match tr.src {
                    TraceSrc::Comp(ci) => self.state[ci].reading,
                    TraceSrc::Point(pt) => self.sim.v(self.point_node[pt]),
                };
                if tr.t.len() == RING {
                    tr.t.pop_front();
                    tr.v.pop_front();
                }
                tr.t.push_back(t);
                tr.v.push_back(v as f32);
            }
        }
    }

    pub fn pin_v(&self, ci: usize, pin: usize) -> f64 {
        self.sim.v(self.pin_node[ci][pin])
    }
}
