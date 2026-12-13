//! Rough timing with a large drawing (run with `cargo test --release -p voltcad-core --test perf -- --ignored --nocapture`).

use voltcad_core::components::{Component, Kind};
use voltcad_core::geom::pos2;
use voltcad_core::layout;
use voltcad_core::netlist;
use voltcad_core::project::{Project, Wire};

pub fn big(n: usize) -> Project {
    let mut p = Project::default();
    let cols = 100;
    for i in 0..n {
        let (x, y) = ((i % cols) as f32 * 60.0, (i / cols) as f32 * 120.0);
        p.components.push(Component::new(Kind::Resistor, pos2(x, y), format!("R{i}")));
        if i % cols != 0 {
            // Bottom of the previous resistor to the top of this one.
            p.wires.push(Wire::new(vec![pos2(x - 60.0, y + 40.0), pos2(x - 60.0, y + 60.0), pos2(x, y + 60.0), pos2(x, y - 40.0)]));
        }
    }
    p
}

#[test]
#[ignore]
fn netlist_and_save_with_5000_parts() {
    let p = big(5000);
    let t = std::time::Instant::now();
    let nl = netlist::build(&p);
    let build = t.elapsed();
    let t = std::time::Instant::now();
    let json = p.to_json();
    let save = t.elapsed();
    println!("5000 parts, {} wires: netlist {:?}, {} nets; to_json {:?} ({} KB)", p.wires.len(), build, nl.nets.len(), save, json.len() / 1024);
}

#[test]
#[ignore]
fn label_placement_with_5000_parts() {
    let p = big(5000);
    let rows = layout::canvas_rows(1.0);
    let t = std::time::Instant::now();
    let placed = layout::labels(&p, 0, &rows);
    println!("5000 parts: layout::labels {:?} ({} labels)", t.elapsed(), placed.iter().flatten().count());
}
