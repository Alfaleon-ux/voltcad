//! Export (sheets, zones, cross-references, wire numbers) and file round-trips.

use voltcad_core::components::Kind;
use voltcad_core::examples;
use voltcad_core::export::{self, cross_refs, wire_numbers, ExportOpts};
use voltcad_core::netlist;
use voltcad_core::project::{Project, Sheet};

#[test]
fn pdf_has_one_page_per_sheet_with_zones_and_title() {
    let mut p = examples::dol_starter();
    p.sheets.push(Sheet { name: "Control".into() });
    // Move the control circuit (everything right of x = 450) to sheet 2.
    for c in p.components.iter_mut().filter(|c| c.pos[0] > 450.0) {
        c.sheet = 1;
    }
    let nl = netlist::build(&p);
    let pdf = String::from_utf8_lossy(&export::pdf_with(&p, &nl, &ExportOpts::default())).into_owned();
    assert!(pdf.contains("/Count 2"), "two pages");
    assert!(pdf.contains("(Sheet 2 / 2)") && pdf.contains("Control"));
    let svg = export::svg_with(&p, &nl, &ExportOpts { sheet: 1, ..ExportOpts::default() });
    assert!(svg.contains("Sheet 2 / 2") && svg.contains(">8<") && svg.contains(">F<"), "zone columns 1-8 and rows A-F");
}

#[test]
fn coils_and_contacts_cross_reference_each_other() {
    let p = examples::dol_starter();
    let x = cross_refs(&p);
    let coil = p.components.iter().position(|c| c.kind == Kind::ContactorCoil && c.designator == "KM1").unwrap();
    let refs = &x[&coil];
    assert!(refs.contains("13-14 1.") && refs.contains("43-44 1."), "coil lists its contacts with zones: {refs}");
    let seal = p.components.iter().position(|c| c.kind == Kind::AuxNO && c.pins == ["13", "14"]).unwrap();
    assert!(x[&seal].starts_with("↑ 1."), "contact points back to its coil: {}", x[&seal]);
}

#[test]
fn wire_numbers_follow_nets() {
    let p = examples::dol_starter();
    let nl = netlist::build(&p);
    let n = wire_numbers(&p, &nl);
    assert_eq!(n.len(), p.wires.len());
    assert_eq!(n[0], "L1", "named nets keep their name");
    let numbered: Vec<&String> = n.iter().filter(|s| s.parse::<u32>().is_ok()).collect();
    assert!(!numbered.is_empty(), "unnamed nets get numbers");
    // Wires on the same net share a number.
    for (a, b) in (0..p.wires.len()).flat_map(|a| (0..p.wires.len()).map(move |b| (a, b))) {
        if nl.wire_net(a).is_some() && nl.wire_net(a) == nl.wire_net(b) {
            assert_eq!(n[a], n[b]);
        }
    }
}

#[test]
fn every_example_round_trips_through_json_and_ron() {
    for id in ["dol", "rc", "fr", "timer", "star_delta"] {
        let p = examples::by_id(id).unwrap_or_else(|| panic!("example {id}"));
        let j = Project::from_text(&p.to_json(), false).unwrap();
        let r = Project::from_text(&p.to_ron(), true).unwrap();
        assert_eq!(j.to_json(), p.to_json(), "{id} JSON");
        assert_eq!(r.to_json(), p.to_json(), "{id} RON");
    }
}
