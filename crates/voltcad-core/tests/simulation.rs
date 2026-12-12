//! Simulation behaviour through the headless `Sim` API (no UI): one test per requested behaviour.

use voltcad_core::components::{Component, Kind};
use voltcad_core::examples;
use voltcad_core::geom::pos2;
use voltcad_core::library;
use voltcad_core::project::{Project, SimSettings, Wire};
use voltcad_core::sim::Sim;

fn part(kind: Kind, x: f32, y: f32, des: &str, value: &str) -> Component {
    let mut c = Component::new(kind, pos2(x, y), des.into());
    c.value = value.into();
    c
}

fn wire(pts: &[(f32, f32)]) -> Wire {
    Wire::new(pts.iter().map(|p| pos2(p.0, p.1)).collect())
}

fn project(components: Vec<Component>, wires: Vec<Wire>, dt: f64) -> Project {
    let mut p = examples::rc_filter();
    p.name = "test".into();
    p.components = components;
    p.wires = wires;
    p.notes.clear();
    p.sim = SimSettings { dt, ..SimSettings::default() };
    p
}

fn energized(sim: &Sim, des: &str) -> bool {
    sim.reading(des, Kind::ContactorCoil).is_some_and(|r| r.energized)
}

#[test]
fn dol_start_stop_estop_and_meter_readings() {
    let mut sim = Sim::new(&examples::dol_starter()).unwrap();
    sim.step(0.1).unwrap();
    assert!(!energized(&sim, "KM1"));
    sim.press("S2").unwrap();
    sim.step(0.06).unwrap();
    sim.release("S2").unwrap();
    sim.step(2.5).unwrap();
    assert!(energized(&sim, "KM1"), "START latches KM1 through 13-14");
    let m = sim.reading("M1", Kind::Motor3Ph).unwrap();
    assert!(m.speed > 0.9, "motor at full speed forward: {}", m.speed);
    assert!((7.0..=9.0).contains(&m.rms), "4 kW 400 V motor current {:.2} A RMS", m.rms);
    let v = sim.reading("P1", Kind::Voltmeter).unwrap();
    assert!((v.rms - 230.9).abs() < 5.0, "L-N voltage {:.1} V RMS", v.rms);

    sim.press("S1").unwrap();
    sim.step(0.1).unwrap();
    sim.release("S1").unwrap();
    assert!(!energized(&sim, "KM1"), "STOP drops KM1");

    sim.press("S0").unwrap(); // E-stop latches
    sim.press("S2").unwrap();
    sim.step(0.1).unwrap();
    sim.release("S2").unwrap();
    sim.step(0.05).unwrap();
    assert!(!energized(&sim, "KM1"), "E-stop keeps KM1 off");
    sim.release("S0").unwrap();
    sim.press("S2").unwrap();
    sim.step(0.1).unwrap();
    sim.release("S2").unwrap();
    assert!(!energized(&sim, "KM1"), "releasing does not unlatch the E-stop");
    sim.reset("S0").unwrap();
    sim.press("S2").unwrap();
    sim.step(0.06).unwrap();
    sim.release("S2").unwrap();
    sim.step(0.05).unwrap();
    assert!(energized(&sim, "KM1"), "after reset START works again");
}

fn dol_with_wires(edit: impl Fn(&mut Vec<Wire>)) -> Project {
    let mut p = examples::dol_starter();
    edit(&mut p.wires);
    p
}

fn start(sim: &mut Sim, secs: f64) {
    sim.press("S2").unwrap();
    sim.step(0.06).unwrap();
    sim.release("S2").unwrap();
    sim.step(secs).unwrap();
}

#[test]
fn motor_reverses_when_two_phases_are_swapped() {
    // Feed Q1's first pole from L3 and its third pole from L1.
    let p = dol_with_wires(|w| {
        for x in w.iter_mut() {
            if x.points == vec![[120.0, 40.0], [120.0, 140.0]] {
                x.points = vec![[120.0, 80.0], [120.0, 140.0]];
            } else if x.points == vec![[160.0, 80.0], [160.0, 140.0]] {
                x.points = vec![[160.0, 40.0], [160.0, 140.0]];
            }
        }
    });
    let mut sim = Sim::new(&p).unwrap();
    start(&mut sim, 2.5);
    let m = sim.reading("M1", Kind::Motor3Ph).unwrap();
    assert!(m.speed < -0.9, "runs in reverse: speed {}", m.speed);
}

#[test]
fn motor_does_not_run_on_two_phases_and_overload_trips_on_phase_loss() {
    let p = dol_with_wires(|w| w.retain(|x| x.points != vec![[160.0, 80.0], [160.0, 140.0]]));
    let mut sim = Sim::new(&p).unwrap();
    start(&mut sim, 1.0);
    let m = sim.reading("M1", Kind::Motor3Ph).unwrap();
    assert!(m.rms > 1.0 && m.speed.abs() < 0.1, "draws current {:.1} A but doesn't turn (speed {:.2})", m.rms, m.speed);
    sim.step(6.0).unwrap();
    assert!(sim.events().iter().any(|e| e.contains("F4 overload tripped on phase loss")), "{:?}", sim.events());
    assert!(!energized(&sim, "KM1"), "95-96 dropped the contactor");
}

#[test]
fn short_circuit_trips_the_breaker_instead_of_stopping_the_simulation() {
    let p = dol_with_wires(|w| w.push(wire(&[(120.0, 220.0), (140.0, 220.0)])));
    let mut sim = Sim::new(&p).unwrap();
    sim.step(0.05).expect("the breaker clears the fault; the simulation keeps running");
    let q1 = sim.reading("Q1", Kind::Mccb).unwrap();
    assert!(q1.tripped && !q1.closed, "Q1 tripped");
    assert!(sim.events().iter().any(|e| e.contains("Q1 tripped: magnetic trip")), "{:?}", sim.events());
    sim.step(0.05).unwrap();
    assert!(sim.reset("Q1").is_ok());
}

#[test]
fn breaker_curves_parse_from_the_value() {
    use voltcad_core::solver::breaker_rating;
    assert_eq!(breaker_rating("C16", false), (16.0, 'C'));
    assert_eq!(breaker_rating("B10 1P", false), (10.0, 'B'));
    assert_eq!(breaker_rating("3P 16A", true), (16.0, 'M'));
    assert_eq!(breaker_rating("D25 3P", true), (25.0, 'D'));
}

fn coil_circuit(supply: &str) -> Project {
    project(
        vec![
            part(Kind::DcVoltage, 0.0, 0.0, "G1", supply),
            part(Kind::Ground, 0.0, 40.0, "PE", "0V"),
            part(Kind::PushNC, 100.0, 0.0, "S1", "STOP"),
            part(Kind::ContactorCoil, 100.0, 120.0, "K1", "24VDC"),
        ],
        vec![wire(&[(0.0, -40.0), (100.0, -40.0)]), wire(&[(100.0, 40.0), (100.0, 80.0)]), wire(&[(100.0, 160.0), (0.0, 160.0), (0.0, 40.0)])],
        1e-3,
    )
}

#[test]
fn contactor_pulls_in_at_85_percent_after_the_pickup_delay_and_drops_out_late() {
    let mut low = Sim::new(&coil_circuit("19V")).unwrap(); // 79 % of 24 V
    low.step(0.2).unwrap();
    assert!(!energized(&low, "K1"), "below 85 % it never pulls in");

    let mut sim = Sim::new(&coil_circuit("24V")).unwrap();
    sim.step(0.012).unwrap();
    assert!(!energized(&sim, "K1"), "not yet: pickup takes about 20 ms");
    sim.step(0.012).unwrap();
    assert!(energized(&sim, "K1"), "pulled in after the pickup delay");
    sim.press("S1").unwrap();
    sim.step(0.005).unwrap();
    assert!(energized(&sim, "K1"), "drop-out is delayed");
    sim.step(0.04).unwrap();
    assert!(!energized(&sim, "K1"), "dropped out");
}

#[test]
fn star_delta_changes_over_after_the_timer_with_interlock() {
    let mut sim = Sim::new(&examples::star_delta()).unwrap();
    sim.press("S2").unwrap();
    sim.step(0.06).unwrap();
    sim.release("S2").unwrap();
    sim.step(0.1).unwrap();
    assert!(energized(&sim, "KM1") && energized(&sim, "KM3") && !energized(&sim, "KM2"), "starts in star");
    sim.step(3.2).unwrap();
    assert!(energized(&sim, "KM1") && !energized(&sim, "KM3") && energized(&sim, "KM2"), "runs in delta after 3 s");
    sim.press("S1").unwrap();
    sim.step(0.1).unwrap();
    assert!(!energized(&sim, "KM1") && !energized(&sim, "KM2") && !energized(&sim, "KM3"), "STOP drops everything");
}

#[test]
fn timers_run_on_simulated_time() {
    let mut sim = Sim::new(&examples::timer_delay()).unwrap();
    sim.step(1.9).unwrap();
    assert!(!sim.reading("K1", Kind::TimerNO).unwrap().closed, "2 s timer still open at 1.9 s");
    sim.step(0.2).unwrap();
    assert!(sim.reading("K1", Kind::TimerNO).unwrap().closed, "closed after 2 s of simulated time");
}

#[test]
fn push_buttons_are_momentary() {
    let mut sim = Sim::new(&coil_circuit("24V")).unwrap();
    sim.press("S1").unwrap();
    sim.release("S1").unwrap();
    assert!(!sim.project().components.iter().any(|c| c.actuated), "released push button springs back");
    assert!(sim.press("NOPE").is_err());
}

fn wattmeter_circuit(with_inductor: bool) -> Project {
    let w = library::find("wattmeter").unwrap() as u16;
    let mut parts = vec![
        part(Kind::AcSource1Ph, 0.0, 0.0, "G1", "230V 50Hz"),
        part(Kind::Ground, 0.0, 40.0, "PE", "0V"),
        part(Kind::Lib(w), 100.0, 0.0, "P1", "W"),
    ];
    let mut wires = vec![wire(&[(0.0, -40.0), (100.0, -40.0)]), wire(&[(100.0, 40.0), (100.0, 80.0)])];
    if with_inductor {
        // 40 Ω + j30 Ω at 50 Hz: |Z| = 50 Ω, cos φ = 0.8.
        parts.push(part(Kind::Resistor, 100.0, 120.0, "R1", "40"));
        parts.push(part(Kind::Inductor, 100.0, 200.0, "L1", "95.49m"));
        wires.push(wire(&[(100.0, 240.0), (0.0, 240.0), (0.0, 40.0)]));
        wires.push(wire(&[(140.0, 0.0), (140.0, 240.0), (100.0, 240.0)]));
    } else {
        parts.push(part(Kind::Resistor, 100.0, 120.0, "R1", "52.9"));
        wires.push(wire(&[(100.0, 160.0), (0.0, 160.0), (0.0, 40.0)]));
        wires.push(wire(&[(140.0, 0.0), (140.0, 160.0), (100.0, 160.0)]));
    }
    project(parts, wires, 1e-4)
}

#[test]
fn wattmeter_reads_active_apparent_power_and_cos_phi() {
    let mut r = Sim::new(&wattmeter_circuit(false)).unwrap();
    r.step(0.3).unwrap();
    let pw = r.power("P1").unwrap();
    assert!((pw.p - 1000.0).abs() < 40.0 && (pw.cos_phi - 1.0).abs() < 0.03, "resistive: {pw:?}");

    let mut rl = Sim::new(&wattmeter_circuit(true)).unwrap();
    rl.step(0.3).unwrap();
    let pw = rl.power("P1").unwrap();
    assert!((pw.cos_phi - 0.8).abs() < 0.04, "inductive cos φ {pw:?}");
    assert!((pw.s - 1058.0).abs() < 60.0 && (pw.p - 846.0).abs() < 50.0, "S and P {pw:?}");
}
