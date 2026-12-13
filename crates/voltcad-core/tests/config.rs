//! Part settings from the datasheet: they change the drawing, the simulation and the file, and nothing else.

use voltcad_core::components::{all_kinds, Component, Kind};
use voltcad_core::config::{self, Ctl};
use voltcad_core::examples;
use voltcad_core::geom::pos2;
use voltcad_core::library;
use voltcad_core::project::{Project, Wire};
use voltcad_core::sim::Sim;

fn part(kind: Kind, x: f32, y: f32, des: &str, value: &str) -> Component {
    let mut c = Component::new(kind, pos2(x, y), des.into());
    if !value.is_empty() {
        c.value = value.into();
    }
    c
}

fn lib(id: &str) -> Kind {
    Kind::Lib(library::find(id).unwrap_or_else(|| panic!("{id}")) as u16)
}

fn project(components: Vec<Component>, wires: &[&[(f32, f32)]]) -> Project {
    let mut p = examples::rc_filter();
    p.components = components;
    p.wires = wires.iter().map(|w| Wire::new(w.iter().map(|q| pos2(q.0, q.1)).collect())).collect();
    p.notes.clear();
    p.sim.dt = 1e-3;
    p
}

fn at(p: &Project, des: &str, kind: Kind) -> usize {
    p.components.iter().position(|c| c.designator == des && c.kind == kind).unwrap()
}

fn reload(p: &Project) -> Project {
    Project::from_text(&p.to_json(), false).unwrap()
}

#[test]
fn every_choice_of_every_part_can_be_set_and_survives_a_reload() {
    for kind in all_kinds() {
        let fields = config::fields(&part(kind, 0.0, 0.0, "X1", ""));
        for f in &fields {
            let vals: Vec<String> = match &f.ctl {
                Ctl::Choice(o) => o.clone(),
                Ctl::Number { min, max, .. } => vec![min.to_string(), max.to_string()],
            };
            for v in vals {
                let mut p = project(vec![part(kind, 0.0, 0.0, "X1", "")], &[]);
                config::set(&mut p, 0, f.key, &v);
                let q = reload(&p);
                assert_eq!(q.to_json(), p.to_json(), "{kind:?} {} = {v}", f.key);
                let now = config::fields(&q.components[0]).into_iter().find(|g| g.key == f.key).unwrap_or_else(|| panic!("{kind:?} lost {}", f.key)).now;
                assert_eq!(now, v, "{kind:?} {}", f.key);
            }
        }
    }
}

#[test]
fn files_without_settings_stay_as_they_were() {
    for id in ["dol", "rc", "fr", "timer", "star_delta"] {
        let p = examples::by_id(id).unwrap();
        assert!(!p.to_json().contains("\"cfg\""), "{id}: untouched parts save no settings");
        assert_eq!(reload(&p).to_json(), p.to_json());
    }
}

#[test]
fn settings_a_file_has_no_business_holding_are_dropped() {
    let mut p = project(vec![part(Kind::Overload, 0.0, 0.0, "F1", "8A"), part(Kind::Resistor, 99.0, 0.0, "R1", "1k")], &[]);
    for (k, v) in [("class", "99"), ("reset", "AUTO"), ("evil", "x"), ("function", "OFF-DELAY")] {
        p.components[0].cfg.insert(k.into(), v.into());
        p.components[1].cfg.insert(k.into(), v.into());
    }
    let q = reload(&p);
    assert_eq!(q.components[0].cfg.keys().collect::<Vec<_>>(), ["reset"]);
    assert!(q.components[1].cfg.is_empty());
}

#[test]
fn push_button_turns_from_no_to_nc() {
    let mut p = project(
        vec![part(Kind::DcVoltage, 0.0, 0.0, "G1", "24V"), part(Kind::Ground, 0.0, 40.0, "PE", "0V"), part(Kind::PushNO, 100.0, 0.0, "S1", ""), part(Kind::ContactorCoil, 100.0, 120.0, "K1", "24VDC")],
        &[&[(0.0, -40.0), (100.0, -40.0)], &[(100.0, 40.0), (100.0, 80.0)], &[(100.0, 160.0), (0.0, 160.0), (0.0, 40.0)]],
    );
    let pulled = |p: &Project| {
        let mut s = Sim::new(p).unwrap();
        s.step(0.1).unwrap();
        s.reading("K1", Kind::ContactorCoil).unwrap().energized
    };
    assert!(!pulled(&p));
    config::set(&mut p, 2, "contact", "NC");
    assert_eq!((p.components[2].kind, p.components[2].pins.join("-")), (Kind::PushNC, "11-12".to_string()));
    assert!(pulled(&p), "the NC button conducts at rest");
    config::set(&mut p, 2, "contact", "NO");
    assert_eq!(p.components[2].pins.join("-"), "13-14");

    config::set(&mut p, 2, "action", "PUSH-PUSH");
    let mut s = Sim::new(&p).unwrap();
    s.press("S1").unwrap();
    s.release("S1").unwrap();
    s.step(0.1).unwrap();
    assert!(s.reading("K1", Kind::ContactorCoil).unwrap().energized, "a push-push button stays down");
}

#[test]
fn lamp_colour_is_kept_in_the_value_and_drawn_as_its_iec_code() {
    let mut p = project(vec![part(Kind::PilotLamp, 0.0, 0.0, "H1", "24V Green")], &[]);
    assert_eq!(config::colour_code(&p.components[0]), Some("GN"));
    config::set(&mut p, 0, "colour", "Red");
    assert_eq!(p.components[0].value, "24V Red");
    assert_eq!(config::colour_code(&p.components[0]), Some("RD"));
    let nl = voltcad_core::netlist::build(&p);
    assert!(voltcad_core::export::svg_with(&p, &nl, &Default::default()).contains(">RD<"), "the code is on the printed drawing");
}

#[test]
fn trip_classes_land_in_the_iec_60947_4_1_windows() {
    // (class, seconds at 7.2 x Ir: more than, at most; at 1.5 x Ir: less than)
    for (class, lo, hi, warm) in [("10A", 2.0, 10.0, 120.0), ("10", 4.0, 10.0, 240.0), ("20", 6.0, 20.0, 480.0), ("30", 9.0, 30.0, 720.0)] {
        let mut p = project(vec![part(Kind::Overload, 0.0, 0.0, "F1", "8A")], &[]);
        config::set(&mut p, 0, "class", class);
        let secs = |r: f64| config::trip_k(&p.components[0]) / (r * r - 1.0);
        assert!(secs(7.2) > lo && secs(7.2) <= hi, "class {class} at 7.2 x: {:.1} s", secs(7.2));
        assert!(secs(1.5) < warm, "class {class} at 1.5 x: {:.0} s", secs(1.5));
    }
}

#[test]
fn overload_range_clamps_the_setting_and_class_and_reset_act_in_the_simulation() {
    let mut p = examples::dol_starter();
    p.sim.dt = 5e-4;
    let f = at(&p, "F4", Kind::Overload);
    config::set(&mut p, f, "range", "LRD05 0.63-1 A");
    assert_eq!(p.components[f].value.split_whitespace().next(), Some("1A"), "8 A does not exist on this relay");
    config::set(&mut p, f, "setting", "5");
    assert!(p.components[f].value.contains("1A"));

    let run = |p: &Project, secs: f64| {
        let mut s = Sim::new(p).unwrap();
        s.press("S2").unwrap();
        s.step(0.06).unwrap();
        s.release("S2").unwrap();
        s.step(secs).unwrap();
        s
    };
    let tripped = |s: &Sim| s.events().iter().any(|e| e.contains("F4 overload tripped"));
    config::set(&mut p, f, "class", "30");
    let slow = run(&p, 2.5);
    config::set(&mut p, f, "class", "10A");
    let quick = run(&p, 2.5);
    assert!(tripped(&quick) && !tripped(&slow), "class 10A trips first: {:?} / {:?}", quick.events(), slow.events());

    let auto = |p: &Project| run(p, 40.0).events().iter().any(|e| e.contains("F4 overload reset by itself"));
    assert!(!auto(&p), "MANUAL stays tripped");
    config::set(&mut p, f, "reset", "AUTO");
    assert!(auto(&p), "AUTO closes again when it has cooled");
}

#[test]
fn timer_functions_follow_their_diagrams() {
    // Output at 1 s and at 2.5 s of a 2 s timer energised from the start.
    for (function, early, late) in [("ON-DELAY", false, true), ("OFF-DELAY", true, true), ("INTERVAL", true, false), ("FLASHER", false, true)] {
        let mut p = examples::timer_delay();
        let coil = at(&p, "K1", Kind::TimerCoil);
        config::set(&mut p, coil, "function", function);
        let contact = &p.components[at(&p, "K1", Kind::TimerNO)];
        assert_eq!(contact.cfg.contains_key("function"), function == "OFF-DELAY", "the contact symbol shows its delay");
        let mut s = Sim::new(&p).unwrap();
        s.step(1.0).unwrap();
        let a = s.reading("K1", Kind::TimerNO).unwrap().closed;
        s.step(1.5).unwrap();
        assert_eq!((a, s.reading("K1", Kind::TimerNO).unwrap().closed), (early, late), "{function}");
    }
}

#[test]
fn proximity_sensor_output_contact_range_and_supply() {
    // Load from BK to 0 V (PNP) or from + to BK (NPN), target at 5 mm.
    let circuit = |npn: bool, volts: &str| {
        let mut b = part(lib("prox_ind_pnp_no"), 200.0, 0.0, "B1", "");
        b.env = Some(5.0);
        let y = if npn { -40.0 } else { 40.0 };
        let load: &[(f32, f32)] = if npn { &[(300.0, -80.0), (200.0, -80.0), (200.0, -40.0)] } else { &[(300.0, 80.0), (200.0, 80.0), (200.0, 40.0)] };
        project(
            vec![part(Kind::DcVoltage, 0.0, 0.0, "G1", volts), part(Kind::Ground, 0.0, 40.0, "PE", "0V"), b, part(Kind::ContactorCoil, 300.0, y, "K1", "24VDC")],
            &[&[(0.0, -40.0), (200.0, -40.0)], &[(0.0, 40.0), (200.0, 40.0)], &[(240.0, 0.0), (300.0, 0.0)], load],
        )
    };
    let on = |p: &Project| {
        let mut s = Sim::new(p).unwrap();
        s.step(0.2).unwrap();
        s.reading("K1", Kind::ContactorCoil).unwrap().energized
    };
    let mut p = circuit(false, "24V");
    assert!(on(&p), "target inside 8 mm");
    config::set(&mut p, 2, "contact", "NC");
    assert!(!on(&p), "NC output opens on a target");
    config::set(&mut p, 2, "contact", "NO");
    config::set(&mut p, 2, "size", "XS512 M12 2 mm");
    assert!(!on(&p), "5 mm is out of reach of a 2 mm sensor");
    assert_eq!(p.components[2].value, "SN 2mm");
    config::set(&mut p, 2, "size", "XS618 M18 8 mm");
    config::set(&mut p, 2, "output", "NPN");
    assert!(!on(&p), "an NPN output can't feed a load to 0 V");
    let mut n = circuit(true, "24V");
    assert!(!on(&n), "a PNP output can't sink a load from +");
    config::set(&mut n, 2, "output", "NPN");
    assert!(on(&n));
    let mut high = circuit(false, "48V");
    assert!(!on(&high), "48 V is too much for a 12-24 V sensor");
    config::set(&mut high, 2, "supply", "12-48 VDC");
    assert!(on(&high));
}

#[test]
fn a_sensor_is_named_after_its_settings() {
    let mut p = project(vec![part(lib("prox_ind_pnp_no"), 0.0, 0.0, "B1", "")], &[]);
    assert_eq!(config::name(&p.components[0]), "Inductive Proximity PNP NO");
    config::set(&mut p, 0, "output", "NPN");
    config::set(&mut p, 0, "contact", "NC");
    assert_eq!(config::name(&p.components[0]), "Inductive Proximity NPN NC");
}
