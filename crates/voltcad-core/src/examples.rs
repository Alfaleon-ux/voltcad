//! Built-in example projects.

use crate::components::{Component, Kind};
use crate::project::{Method, Project, SimSettings, Wire};
use crate::geom::pos2;

fn c(kind: Kind, x: f32, y: f32, des: &str, value: &str) -> Component {
    let mut c = Component::new(kind, pos2(x, y), des.into());
    c.value = value.into();
    c
}

fn w(pts: &[(f32, f32)]) -> Wire {
    Wire::new(pts.iter().map(|p| pos2(p.0, p.1)).collect())
}

fn wn(pts: &[(f32, f32)], net: &str) -> Wire {
    let mut x = w(pts);
    x.net = net.into();
    x
}

/// Direct-On-Line starter: L1/L2/L3/PE rails across the top, power circuit Q1–KM1–F4–X1–M1 on the left,
/// 400/24 V control transformer and the control ladder (E-stop, stop, start, seal-in, RUN and FAULT lamps) on the right.
pub fn dol_starter() -> Project {
    let mut source = c(Kind::AcSource3Ph, 0.0, 60.0, "G1", "400V 50Hz");
    source.rot = 3;
    source.mirror_x = true; // pins face right: L1 (40,40), L2 (40,60), L3 (40,80), N (40,100)
    let mut seal = c(Kind::AuxNO, 740.0, 540.0, "KM1", "13-14");
    seal.pins = vec!["13".into(), "14".into()];
    let mut run = c(Kind::AuxNO, 820.0, 540.0, "KM1", "43-44");
    run.pins = vec!["43".into(), "44".into()];
    let mut components = vec![
        source,
        c(Kind::Mccb, 140.0, 180.0, "Q1", "3P 16A"),
        c(Kind::MainContacts, 140.0, 300.0, "KM1", "AC-3 4kW"),
        c(Kind::Overload, 140.0, 420.0, "F4", "8A"),
        c(Kind::Motor3Ph, 140.0, 620.0, "M1", "4kW 400V"),
        c(Kind::Ground, 240.0, 560.0, "PE", "PE"),
        c(Kind::Voltmeter, 860.0, 80.0, "P1", "AC L1-PE"),
        // control
        c(Kind::Fuse, 500.0, 180.0, "F5", "2A"),
        c(Kind::Transformer, 520.0, 300.0, "T1", "400/24V"),
        c(Kind::Ground, 600.0, 760.0, "PE", "PE"),
        c(Kind::EStop, 660.0, 300.0, "S0", "E-STOP"),
        c(Kind::OverloadNC, 660.0, 380.0, "F4", "95-96"),
        c(Kind::PushNC, 660.0, 460.0, "S1", "STOP"),
        c(Kind::PushNO, 660.0, 540.0, "S2", "START"),
        seal,
        c(Kind::ContactorCoil, 660.0, 620.0, "KM1", "24VAC"),
        c(Kind::Voltmeter, 740.0, 620.0, "P2", "AC COIL"),
        run,
        c(Kind::PilotLamp, 820.0, 620.0, "H1", "RUN 24V"),
        c(Kind::OverloadNO, 900.0, 540.0, "F4", "97-98"),
        c(Kind::PilotLamp, 900.0, 620.0, "H2", "FAULT 24V"),
    ];
    // Terminal strip X1:1..12 as numbered boxes; phases pass through 4-5-6, PE through 10.
    for k in 1..=12 {
        components.push(c(Kind::Terminal, 40.0 + 20.0 * k as f32, 520.0, "X1", &k.to_string()));
    }
    let mut wires = vec![
        wn(&[(40.0, 40.0), (860.0, 40.0)], "L1"),
        wn(&[(40.0, 60.0), (820.0, 60.0)], "L2"),
        wn(&[(40.0, 80.0), (820.0, 80.0)], "L3"),
        wn(&[(40.0, 100.0), (840.0, 100.0)], "PE"),
        w(&[(120.0, 40.0), (120.0, 140.0)]),
        w(&[(140.0, 60.0), (140.0, 140.0)]),
        w(&[(160.0, 80.0), (160.0, 140.0)]),
        w(&[(240.0, 100.0), (240.0, 500.0)]),
        w(&[(240.0, 540.0), (240.0, 560.0)]),
        w(&[(860.0, 120.0), (840.0, 120.0), (840.0, 100.0)]),
        // control
        w(&[(500.0, 40.0), (500.0, 140.0)]),
        w(&[(500.0, 220.0), (500.0, 260.0)]),
        w(&[(500.0, 340.0), (480.0, 340.0), (480.0, 60.0)]),
        wn(&[(540.0, 260.0), (900.0, 260.0), (900.0, 500.0)], "24V"),
        wn(&[(540.0, 340.0), (600.0, 340.0), (600.0, 760.0), (900.0, 760.0)], "0V"),
        w(&[(660.0, 500.0), (820.0, 500.0)]),
        w(&[(660.0, 580.0), (740.0, 580.0)]),
        w(&[(660.0, 660.0), (660.0, 760.0)]),
        w(&[(740.0, 660.0), (740.0, 760.0)]),
        w(&[(820.0, 660.0), (820.0, 760.0)]),
        w(&[(900.0, 660.0), (900.0, 760.0)]),
    ];
    for x in [120.0, 140.0, 160.0] {
        wires.push(w(&[(x, 220.0), (x, 260.0)]));
        wires.push(w(&[(x, 340.0), (x, 380.0)]));
        wires.push(w(&[(x, 460.0), (x, 500.0)]));
        wires.push(w(&[(x, 540.0), (x, 580.0)]));
    }
    Project {
        name: "DOL 3-Phase Motor Starter".into(),
        components,
        wires,
        notes: Vec::new(),
        sim: SimSettings { dt: 2e-4, method: Method::BackwardEuler, speed: 0.5, window: 0.2, stop_time: 1.0 },
        ..Default::default()
    }
}

/// RC low-pass filter (1 kΩ, 1 µF, τ = 1 ms) driven by a 0–5 V square wave.
pub fn rc_filter() -> Project {
    let mut r1 = c(Kind::Resistor, 200.0, 100.0, "R1", "1k");
    r1.rot = 1;
    let components = vec![
        c(Kind::DcVoltage, 100.0, 200.0, "V1", "PULSE 0 5 0 10m"),
        r1,
        c(Kind::Capacitor, 320.0, 200.0, "C1", "1u"),
        c(Kind::Ground, 200.0, 300.0, "GND", "0V"),
        c(Kind::Voltmeter, -40.0, 200.0, "VM1", "Vin"),
        c(Kind::Voltmeter, 420.0, 200.0, "VM2", "Vout"),
    ];
    let wires = vec![
        wn(&[(100.0, 160.0), (100.0, 100.0), (160.0, 100.0)], "IN"),
        wn(&[(240.0, 100.0), (320.0, 100.0), (320.0, 160.0)], "OUT"),
        w(&[(100.0, 240.0), (100.0, 300.0), (320.0, 300.0), (320.0, 240.0)]),
        w(&[(-40.0, 160.0), (100.0, 160.0)]),
        w(&[(-40.0, 240.0), (100.0, 240.0)]),
        w(&[(320.0, 100.0), (420.0, 100.0), (420.0, 160.0)]),
        w(&[(420.0, 240.0), (420.0, 300.0), (320.0, 300.0)]),
    ];
    Project {
        name: "RC Low-Pass Filter".into(),
        components,
        wires,
        notes: Vec::new(),
        sim: SimSettings { dt: 2e-5, method: Method::Trapezoidal, speed: 0.005, window: 0.02, stop_time: 0.03 },
        ..Default::default()
    }
}

fn sim_dc() -> SimSettings {
    SimSettings { dt: 1e-3, ..SimSettings::default() }
}

fn contact(kind: Kind, x: f32, y: f32, des: &str, pins: [&str; 2]) -> Component {
    let mut k = c(kind, x, y, des, &format!("{}-{}", pins[0], pins[1]));
    k.pins = vec![pins[0].into(), pins[1].into()];
    k
}

/// Forward / reverse control ladder (24 V DC): STOP, FWD and REV push buttons, seal-in contacts and
/// electrical interlocks (KM2 21-22 in the KM1 rung and vice versa), so only one direction can pull in.
pub fn forward_reverse() -> Project {
    let components = vec![
        c(Kind::DcVoltage, 100.0, 200.0, "G1", "24V"),
        c(Kind::Ground, 100.0, 700.0, "PE", "0V"),
        c(Kind::PushNC, 300.0, 180.0, "S1", "STOP"),
        c(Kind::PushNO, 300.0, 300.0, "S2", "FWD"),
        contact(Kind::AuxNO, 380.0, 300.0, "KM1", ["13", "14"]),
        contact(Kind::AuxNC, 300.0, 420.0, "KM2", ["21", "22"]),
        c(Kind::ContactorCoil, 300.0, 540.0, "KM1", "24VDC"),
        c(Kind::PushNO, 540.0, 300.0, "S3", "REV"),
        contact(Kind::AuxNO, 620.0, 300.0, "KM2", ["13", "14"]),
        contact(Kind::AuxNC, 540.0, 420.0, "KM1", ["21", "22"]),
        c(Kind::ContactorCoil, 540.0, 540.0, "KM2", "24VDC"),
    ];
    let wires = vec![
        w(&[(100.0, 160.0), (100.0, 100.0)]),
        wn(&[(100.0, 100.0), (300.0, 100.0), (300.0, 140.0)], "24V"),
        w(&[(300.0, 220.0), (300.0, 260.0)]),
        w(&[(300.0, 260.0), (380.0, 260.0)]),
        w(&[(380.0, 260.0), (540.0, 260.0)]),
        w(&[(540.0, 260.0), (620.0, 260.0)]),
        w(&[(300.0, 340.0), (380.0, 340.0)]),
        w(&[(540.0, 340.0), (620.0, 340.0)]),
        w(&[(300.0, 340.0), (300.0, 380.0)]),
        w(&[(540.0, 340.0), (540.0, 380.0)]),
        w(&[(300.0, 460.0), (300.0, 500.0)]),
        w(&[(540.0, 460.0), (540.0, 500.0)]),
        w(&[(100.0, 240.0), (100.0, 700.0)]),
        wn(&[(100.0, 700.0), (300.0, 700.0)], "0V"),
        w(&[(300.0, 700.0), (540.0, 700.0)]),
        w(&[(300.0, 580.0), (300.0, 700.0)]),
        w(&[(540.0, 580.0), (540.0, 700.0)]),
    ];
    Project { name: "Forward / Reverse with Interlock".into(), components, wires, notes: Vec::new(), sim: sim_dc(), ..Default::default() }
}

/// On-delay timer: the timer coil K1 energises at once, its 15-18 contact closes after 2 s and lights H1.
pub fn timer_delay() -> Project {
    let components = vec![
        c(Kind::DcVoltage, 0.0, 0.0, "G1", "24V"),
        c(Kind::Ground, 0.0, 120.0, "PE", "0V"),
        c(Kind::TimerCoil, 100.0, 0.0, "K1", "24VDC 2s"),
        c(Kind::TimerNO, 200.0, 0.0, "K1", "15-18"),
        c(Kind::PilotLamp, 200.0, 80.0, "H1", "24V"),
    ];
    // The earth hangs below the bottom rail corner: wires end at its terminal, none runs through its bars.
    let wires = vec![w(&[(0.0, -40.0), (200.0, -40.0)]), w(&[(100.0, 40.0), (0.0, 40.0)]), w(&[(0.0, 40.0), (0.0, 120.0)]), w(&[(200.0, 120.0), (0.0, 120.0)])];
    Project { name: "On-Delay Timer".into(), components, wires, notes: Vec::new(), sim: sim_dc(), ..Default::default() }
}

/// Star-delta control ladder (24 V DC): START latches KM1 (main) and starts KT1; KM3 (star) runs through
/// KT1 15-16 and KM2 21-22; after 3 s KT1 opens 15-16 and closes 15-18, KM3 drops out and only then
/// KM2 (delta) pulls in through KM3 21-22 — star and delta are interlocked both ways.
/// shortcut: control circuit only; the power circuit needs a six-terminal motor symbol, not in the library yet.
pub fn star_delta() -> Project {
    let components = vec![
        c(Kind::DcVoltage, 100.0, 200.0, "G1", "24V"),
        c(Kind::Ground, 100.0, 700.0, "PE", "0V"),
        c(Kind::PushNC, 300.0, 180.0, "S1", "STOP"),
        c(Kind::PushNO, 300.0, 300.0, "S2", "START"),
        contact(Kind::AuxNO, 380.0, 300.0, "KM1", ["13", "14"]),
        c(Kind::ContactorCoil, 300.0, 540.0, "KM1", "24VDC"),
        c(Kind::TimerCoil, 460.0, 540.0, "KT1", "24VDC 3s"),
        contact(Kind::TimerNC, 620.0, 420.0, "KT1", ["15", "16"]),
        contact(Kind::AuxNC, 620.0, 540.0, "KM2", ["21", "22"]),
        c(Kind::ContactorCoil, 620.0, 660.0, "KM3", "24VDC"),
        contact(Kind::TimerNO, 780.0, 420.0, "KT1", ["15", "18"]),
        contact(Kind::AuxNC, 780.0, 540.0, "KM3", ["21", "22"]),
        c(Kind::ContactorCoil, 780.0, 660.0, "KM2", "24VDC"),
    ];
    let mut wires = vec![
        w(&[(100.0, 160.0), (100.0, 100.0)]),
        wn(&[(100.0, 100.0), (300.0, 100.0), (300.0, 140.0)], "24V"),
        w(&[(300.0, 220.0), (300.0, 260.0)]),
        w(&[(300.0, 260.0), (380.0, 260.0)]),
        w(&[(300.0, 340.0), (380.0, 340.0)]),
        w(&[(300.0, 340.0), (300.0, 380.0)]),
        w(&[(300.0, 380.0), (460.0, 380.0)]),
        w(&[(460.0, 380.0), (620.0, 380.0)]),
        w(&[(620.0, 380.0), (780.0, 380.0)]),
        w(&[(300.0, 380.0), (300.0, 500.0)]),
        w(&[(460.0, 380.0), (460.0, 500.0)]),
        w(&[(100.0, 240.0), (100.0, 700.0)]),
        wn(&[(100.0, 700.0), (300.0, 700.0)], "0V"),
        w(&[(300.0, 700.0), (460.0, 700.0)]),
        w(&[(460.0, 700.0), (620.0, 700.0)]),
        w(&[(620.0, 700.0), (780.0, 700.0)]),
        w(&[(300.0, 580.0), (300.0, 700.0)]),
        w(&[(460.0, 580.0), (460.0, 700.0)]),
    ];
    for x in [620.0, 780.0] {
        wires.push(w(&[(x, 460.0), (x, 500.0)]));
        wires.push(w(&[(x, 580.0), (x, 620.0)]));
    }
    Project { name: "Star-Delta Starter (control)".into(), components, wires, notes: Vec::new(), sim: sim_dc(), ..Default::default() }
}

/// Example by id, for the Learning lessons' "Open example".
pub fn by_id(id: &str) -> Option<Project> {
    Some(match id {
        "dol" => dol_starter(),
        "rc" => rc_filter(),
        "fr" => forward_reverse(),
        "timer" => timer_delay(),
        "star_delta" => star_delta(),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::netlist;
    use crate::solver::Runtime;

    #[test]
    fn dol_start_stop_sequence() {
        let mut p = dol_starter();
        let nl = netlist::build(&p);
        let mut rt = Runtime::new(&p, &nl, &[]);
        let idx = |p: &Project, k: Kind, d: &str| p.components.iter().position(|c| c.kind == k && c.designator == d).unwrap();
        let coil = idx(&p, Kind::ContactorCoil, "KM1");
        let start = idx(&p, Kind::PushNO, "S2");
        let stop = idx(&p, Kind::PushNC, "S1");
        let motor = idx(&p, Kind::Motor3Ph, "M1");
        let h1 = idx(&p, Kind::PilotLamp, "H1");
        let h2 = idx(&p, Kind::PilotLamp, "H2");
        let p1 = idx(&p, Kind::Voltmeter, "P1");
        for _ in 0..300 {
            assert!(rt.step(&p), "{:?}", rt.error);
        }
        assert!(!rt.state[coil].energized);
        assert!(rt.state[h1].glow == 0.0 && rt.state[h2].glow == 0.0, "no RUN, no FAULT");
        assert!((rt.state[p1].rms - 230.9).abs() < 5.0, "L1-PE RMS {}", rt.state[p1].rms);
        p.components[start].actuated = true;
        for _ in 0..200 {
            assert!(rt.step(&p), "{:?}", rt.error);
        }
        p.components[start].actuated = false;
        for _ in 0..15000 {
            assert!(rt.step(&p), "{:?}", rt.error);
        }
        assert!(rt.state[coil].energized, "seal-in holds the contactor");
        assert!(rt.state[h1].glow > 0.85 && rt.state[h2].glow == 0.0, "RUN lit, FAULT dark");
        let i = rt.state[motor].reading;
        assert!(i > 5.0 && i < 12.0, "motor current {i}");
        p.components[stop].actuated = true;
        for _ in 0..200 {
            rt.step(&p);
        }
        assert!(!rt.state[coil].energized, "stop drops the contactor");
    }

    #[test]
    fn dol_overload_trip_lights_fault_lamp() {
        let mut p = dol_starter();
        let f4 = p.components.iter().position(|c| c.kind == Kind::Overload).unwrap();
        p.components[f4].value = "1A".into(); // far below the motor current: trips within a few seconds
        let nl = netlist::build(&p);
        let mut rt = Runtime::new(&p, &nl, &[]);
        let start = p.components.iter().position(|c| c.kind == Kind::PushNO).unwrap();
        p.components[start].actuated = true;
        for _ in 0..200 {
            rt.step(&p);
        }
        p.components[start].actuated = false;
        for _ in 0..25000 {
            rt.step(&p);
        }
        let h2 = p.components.iter().position(|c| c.designator == "H2").unwrap();
        assert!(rt.state[f4].tripped && rt.state[h2].glow > 0.85, "97-98 lights the FAULT lamp: tripped={} heat={} glow={} v={} ema={}", rt.state[f4].tripped, rt.state[f4].heat, rt.state[h2].glow, rt.state[h2].reading, rt.state[h2].ema);
    }

    fn small(parts: Vec<Component>, wires: Vec<Wire>) -> Project {
        let mut comps = vec![c(Kind::DcVoltage, 0.0, 0.0, "V1", "24V"), c(Kind::Ground, 0.0, 40.0, "GND", "0V")];
        comps.extend(parts);
        Project { name: "t".into(), components: comps, wires, notes: Vec::new(), sim: SimSettings { dt: 1e-3, ..SimSettings::default() }, ..Default::default() }
    }

    #[test]
    fn timer_relay_switches_after_delay() {
        let p = small(
            vec![c(Kind::TimerCoil, 100.0, 0.0, "K1", "24VDC 0.5s"), c(Kind::TimerNO, 200.0, 0.0, "K1", ""), c(Kind::PilotLamp, 200.0, 80.0, "H1", "24V")],
            vec![w(&[(0.0, -40.0), (200.0, -40.0)]), w(&[(100.0, 40.0), (0.0, 40.0)]), w(&[(200.0, 120.0), (0.0, 120.0), (0.0, 40.0)])],
        );
        let nl = netlist::build(&p);
        let mut rt = Runtime::new(&p, &nl, &[]);
        for _ in 0..300 {
            rt.step(&p);
        }
        // components: 0 V1, 1 GND, 2 timer coil, 3 timer contact, 4 lamp
        assert!(rt.state[2].energized && !rt.state[3].closed && rt.state[4].glow == 0.0, "before the delay");
        for _ in 0..400 {
            rt.step(&p);
        }
        assert!(rt.state[3].closed && rt.state[4].glow > 0.9, "after the delay");
    }

    #[test]
    fn timer_example_lights_the_lamp_after_the_delay() {
        let p = timer_delay();
        let nl = netlist::build(&p);
        let mut rt = Runtime::new(&p, &nl, &[]);
        for _ in 0..1500 {
            rt.step(&p);
        }
        // components: 0 G1, 1 PE, 2 K1 coil (2 s), 3 K1 contact, 4 H1
        assert!(rt.state[2].energized && !rt.state[3].closed && rt.state[4].glow == 0.0, "before 2 s");
        for _ in 0..1000 {
            rt.step(&p);
        }
        assert!(rt.state[3].closed && rt.state[4].glow > 0.9, "after 2 s");
    }

    #[test]
    fn fuse_blows_on_overcurrent_and_can_be_replaced() {
        let p = small(
            vec![c(Kind::Fuse, 100.0, 0.0, "F1", "1A"), c(Kind::Resistor, 100.0, 80.0, "R1", "1")],
            vec![w(&[(0.0, -40.0), (100.0, -40.0)]), w(&[(100.0, 120.0), (0.0, 120.0), (0.0, 40.0)])],
        );
        let nl = netlist::build(&p);
        let mut rt = Runtime::new(&p, &nl, &[]);
        for _ in 0..20 {
            rt.step(&p);
        }
        assert!(rt.state[2].tripped && rt.events.iter().any(|e| e.contains("F1 fuse blew")));
        rt.reset_fuse(&p, 2);
        assert!(!rt.state[2].tripped);
    }

    #[test]
    fn rc_charges_to_one_tau() {
        let mut p = rc_filter();
        p.components[0].value = "5V".into();
        let nl = netlist::build(&p);
        let mut rt = Runtime::new(&p, &nl, &[]);
        for _ in 0..50 {
            rt.step(&p); // 50 × 20 µs = 1 ms = τ
        }
        let vout = rt.state[5].reading;
        assert!((vout - 3.16).abs() < 0.1, "vout {vout}");
    }
    #[test]
    fn forward_reverse_interlock_blocks_the_other_direction() {
        let mut p = forward_reverse();
        let nl = netlist::build(&p);
        let mut rt = Runtime::new(&p, &nl, &[]);
        let idx = |d: &str, k: Kind| p.components.iter().position(|c| c.designator == d && c.kind == k).unwrap();
        let (fwd, rev, km1, km2) = (idx("S2", Kind::PushNO), idx("S3", Kind::PushNO), idx("KM1", Kind::ContactorCoil), idx("KM2", Kind::ContactorCoil));
        p.components[fwd].actuated = true;
        for _ in 0..100 { assert!(rt.step(&p), "{:?}", rt.error); }
        p.components[fwd].actuated = false;
        for _ in 0..100 { rt.step(&p); }
        assert!(rt.state[km1].energized, "seal-in holds KM1");
        p.components[rev].actuated = true;
        for _ in 0..100 { rt.step(&p); }
        assert!(rt.state[km1].energized && !rt.state[km2].energized, "interlock keeps KM2 out");
        assert!(by_id("timer").is_some() && by_id("x").is_none());
    }
}

