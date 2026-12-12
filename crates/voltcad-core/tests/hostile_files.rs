//! Damaged and hostile project files: whatever `from_text` accepts must never panic further on.

use serde_json::{json, Value};
use voltcad_core::{examples, export, netlist, phase, project::Project, solver::Runtime};

/// Everything the app does with an opened drawing.
fn use_it(p: &Project) {
    let nl = netlist::build(p);
    let ph = phase::analyze(p, &nl);
    nl.erc(p);
    nl.report(p, &ph);
    export::svg(p, &nl);
    export::pdf(p, &nl);
    export::bom_csv(p);
    let mut rt = Runtime::new(p, &nl, &[0]);
    rt.dc_op(p);
    for _ in 0..5 {
        if !rt.step(p) {
            break;
        }
    }
    let again = Project::from_text(&p.to_json(), false).expect("what was opened can be saved and opened again");
    assert_eq!(again.to_json(), p.to_json());
    Project::from_text(&p.to_ron(), true).expect("the same through RON");
}

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: usize) -> usize {
        self.0 = self.0.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407);
        (self.0 >> 33) as usize % n.max(1)
    }
}

/// Change one random value somewhere in the document.
fn mutate(v: &mut Value, r: &mut Rng) {
    match v {
        Value::Object(o) if !o.is_empty() && r.below(40) > 0 => {
            let k = o.keys().nth(r.below(o.len())).cloned().unwrap();
            if r.below(30) == 0 {
                o.remove(&k);
            } else {
                mutate(&mut o[&k], r);
            }
        }
        Value::Array(a) if !a.is_empty() && r.below(12) > 0 => {
            let k = r.below(a.len());
            match r.below(12) {
                0 => drop(a.remove(k)),
                1 => a.push(a[k].clone()),
                2 => a.clear(),
                _ => mutate(&mut a[k], r),
            }
        }
        _ => {
            let odd = [
                json!(0), json!(-1), json!(1), json!(255), json!(65535), json!(1e-300), json!(1e300), json!(9.9e5), json!(-9.9e5), json!(0.5),
                json!(""), json!("µΩ é 電"), json!("0"), json!("-5"), json!("1e999"), json!("PULSE 0 0 0 0"), json!("99999999999999999999G"), json!("400V 0Hz"), json!("0.0001 0.0001"), json!("s"), json!("R"), json!("a\nb\",<&>(\\"),
                json!("lib:nope"), json!("gone.pack:x"), json!("lib:wattmeter"), json!("lib:spdt"), json!("Motor3Ph"), json!("Ground"), json!("OpAmp"), json!("Transformer"), json!([]), json!({}), json!(null), json!(true),
            ];
            // Mostly the same type, so that the file still opens.
            let same: Vec<&Value> = odd.iter().filter(|o| std::mem::discriminant(*o) == std::mem::discriminant(v)).collect();
            *v = if same.is_empty() || r.below(20) == 0 { odd[r.below(odd.len())].clone() } else { same[r.below(same.len())].clone() };
        }
    }
}

#[test]
fn damaged_files_never_panic() {
    let mut r = Rng(7);
    let docs: Vec<Value> = [examples::dol_starter(), examples::rc_filter(), examples::star_delta(), examples::forward_reverse(), examples::timer_delay()].iter().map(|p| serde_json::from_str(&p.to_json()).unwrap()).collect();
    let n: usize = std::env::var("FUZZ").ok().and_then(|n| n.parse().ok()).unwrap_or(400);
    let mut opened = 0;
    for i in 0..n {
        let mut d = docs[i % docs.len()].clone();
        for _ in 0..1 + r.below(6) {
            mutate(&mut d, &mut r);
        }
        if let Ok(p) = Project::from_text(&d.to_string(), false) {
            opened += 1;
            use_it(&p);
        }
    }
    assert!(opened > n / 10, "only {opened} of {n} damaged files opened");
}

#[test]
fn a_missing_pack_symbol_simulates_and_an_empty_drawing_too() {
    let mut p = examples::dol_starter();
    let k = voltcad_core::library::placeholder("gone.pack:valve") as u16;
    p.components.push(voltcad_core::components::Component::new(voltcad_core::components::Kind::Lib(k), voltcad_core::geom::pos2(0.0, 0.0), "Y1".into()));
    use_it(&p);
    use_it(&Project::default());
}

#[test]
fn every_part_alone_survives() {
    for k in voltcad_core::components::all_kinds() {
        for value in [None, Some(""), Some("0"), Some("µΩ"), Some("0V 0Hz")] {
            let mut c = voltcad_core::components::Component::new(k, voltcad_core::geom::pos2(0.0, 0.0), "Q1".into());
            if let Some(v) = value {
                c.value = v.into();
            }
            let p = Project { components: vec![c], ..Default::default() };
            use_it(&p);
        }
    }
}

#[test]
fn huge_values_and_odd_wires_are_repaired_or_refused() {
    let mut p = examples::dol_starter();
    p.sim.speed = f64::INFINITY;
    p.sim.stop_time = -1.0;
    p.wires[0].points.truncate(1);
    let n = p.wires.len();
    let q = Project::from_text(&p.to_ron(), true).unwrap();
    assert!(q.sim.speed.is_finite() && q.sim.stop_time > 0.0);
    assert_eq!(q.wires.len(), n - 1, "a wire needs two ends");
    p.notes.push(serde_json::from_value(json!({"pos": [1e9, 0.0], "text": "far"})).unwrap());
    assert!(Project::from_text(&p.to_json(), false).is_err());
}

#[test]
fn long_diagonal_wires_and_large_drawings_stay_quick() {
    let t = std::time::Instant::now();
    let mut p = examples::dol_starter();
    for k in 0..4_000 {
        let y = k as f32 * 10.0;
        p.wires.push(voltcad_core::project::Wire::new(vec![voltcad_core::geom::pos2(-9e5, y), voltcad_core::geom::pos2(9e5, 9e5 + y)]));
    }
    let nl = netlist::build(&p);
    let mut rt = Runtime::new(&p, &nl, &[]);
    rt.dc_op(&p);
    assert!(rt.error.is_some_and(|e| e.contains("too large to simulate")));
    assert!(t.elapsed().as_secs() < 20, "took {:?}", t.elapsed());
}

#[test]
fn a_file_with_endless_missing_symbols_is_refused() {
    let mut d: Value = serde_json::from_str(&examples::dol_starter().to_json()).unwrap();
    let c = d["components"][0].clone();
    for k in 0..2_000 {
        let mut c = c.clone();
        c["kind"] = json!(format!("ghost.pack:s{k}"));
        d["components"].as_array_mut().unwrap().push(c);
    }
    assert!(Project::from_text(&d.to_string(), false).unwrap_err().contains("missing libraries"));
}

#[test]
fn exports_are_safe_to_open_elsewhere() {
    let mut p = examples::dol_starter();
    p.components[0].value = "=HYPERLINK(\"http://x\")\nnext".into();
    p.components[1].value = "-15V".into();
    p.components[2].designator = "Q\u{1}".into();
    let csv = export::bom_csv(&p);
    assert!(csv.contains("'=HYPERLINK") && !csv.contains("\nnext") && csv.contains("-15V") && !csv.contains("'-15V"), "{csv}");
    assert!(!export::svg(&p, &netlist::build(&p)).contains('\u{1}'));
}
