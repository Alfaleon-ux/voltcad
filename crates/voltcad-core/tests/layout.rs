//! Label placement and the earth rule, on the built-in examples and on every symbol.

use voltcad_core::components::{all_kinds, Component, Kind};
use voltcad_core::geom::{pos2, vec2, Pos2, Rect};
use voltcad_core::layout::{self, canvas_rows, geometry, label_rect, seg_hits, Obstacles, Row};
use voltcad_core::project::{Project, Wire};
use voltcad_core::{examples, export};

fn examples() -> Vec<(&'static str, Project)> {
    ["dol", "rc", "fr", "timer", "star_delta"].into_iter().map(|id| (id, examples::by_id(id).unwrap())).collect()
}

/// Labels placed with `rows`, then every label row checked against everything else on the sheet.
fn offenders(p: &Project, rows: &dyn Fn(usize, &Component) -> Vec<Row>) -> Vec<String> {
    let placed = layout::labels(p, 0, rows);
    let all: Vec<(usize, bool, Rect)> = placed
        .iter()
        .enumerate()
        .flat_map(|(ci, l)| l.iter().flat_map(move |&(a, left)| rows(ci, &p.components[ci]).into_iter().filter(|r| r.chars > 0).map(move |r| (ci, r.soft, label_rect(a, left, &[r])))))
        .collect();
    let mut bad = Vec::new();
    for (ci, _, r) in all.iter().filter(|a| !a.1) {
        let mut obs = Obstacles::new(p, 0);
        all.iter().filter(|(cj, soft, _)| cj != ci && !soft).for_each(|(_, _, o)| obs.add_rect(*o));
        // Rows of one part sit apart on purpose; only other parts' rows count.
        if obs.hits(*r) > 0 {
            bad.push(format!("{} {:?}", p.components[*ci].designator, r));
        }
    }
    // The tag itself stays beside its part; cross-references may hang lower.
    for (c, (a, left)) in p.components.iter().zip(&placed).filter_map(|(c, l)| Some((c, (*l)?))) {
        let tag = label_rect(a, left, &[Row { dy: 0.0, size: 11.0, chars: c.designator.chars().count(), soft: false }]);
        if !tag.intersects(c.bbox().expand(layout::NEAR)) {
            bad.push(format!("{} far from its part: {tag:?}", c.designator));
        }
    }
    bad
}

#[test]
fn examples_have_clean_labels_in_export_and_on_canvas() {
    for (id, p) in examples() {
        let xref = export::cross_refs(&p);
        let export_rows = |ci: usize, c: &Component| {
            let mut r = vec![Row { dy: 0.0, size: 11.0, chars: c.designator.chars().count(), soft: false }, Row { dy: 13.0, size: 9.0, chars: c.value.chars().count(), soft: false }];
            r.extend(xref.get(&ci).iter().flat_map(|x| x.split("  ")).enumerate().map(|(i, x)| Row { dy: 24.0 + 8.0 * i as f32, size: 7.0, chars: x.chars().count(), soft: false }));
            r
        };
        assert!(offenders(&p, &export_rows).is_empty(), "{id} export: {:?}", offenders(&p, &export_rows));
        assert!(offenders(&p, &canvas_rows(1.0)).is_empty(), "{id} canvas: {:?}", offenders(&p, &canvas_rows(1.0)));
        // The frame holds every label as placed.
        let frame = export::sheet_frame(&p, 0);
        for (ci, l) in layout::labels(&p, 0, &export_rows).iter().enumerate() {
            if let Some((a, left)) = l {
                let r = label_rect(*a, *left, &export_rows(ci, &p.components[ci]));
                assert!(frame.contains(r.min) && frame.contains(r.max), "{id}: {} outside the frame", p.components[ci].designator);
            }
        }
    }
}

#[test]
fn a_blocked_label_moves_and_a_clear_one_stays() {
    let rows = canvas_rows(1.0);
    let mut p = Project::default();
    p.components.push(Component::new(Kind::Resistor, pos2(0.0, 0.0), "R1".into()));
    let home = voltcad_core::components::label_anchor(&p.components[0]);
    assert_eq!(layout::labels(&p, 0, &rows)[0], Some(home), "nothing in the way");
    // A vertical wire right where the label would be.
    p.wires.push(Wire::new(vec![pos2(30.0, -100.0), pos2(30.0, 100.0)]));
    let moved = layout::labels(&p, 0, &rows)[0].unwrap();
    assert_ne!(moved, home);
    let obs = Obstacles::new(&p, 0);
    assert!(rows(0, &p.components[0]).iter().all(|r| obs.hits(label_rect(moved.0, moved.1, &[Row { dy: r.dy, size: r.size, chars: r.chars, soft: r.soft }])) == 0));
}

#[test]
fn obstacles_hits_counts_only_what_is_covered() {
    let mut o = Obstacles::default();
    o.add_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0)));
    assert_eq!(o.hits(Rect::from_min_size(pos2(5.0, 5.0), vec2(10.0, 10.0))), 1);
    assert_eq!(o.hits(Rect::from_min_size(pos2(10.0, 0.0), vec2(10.0, 10.0))), 0, "touching is not covering");
    assert_eq!(o.hits(Rect::from_min_size(pos2(500.0, 500.0), vec2(10.0, 10.0))), 0);
    let spot = o.free_spot(vec2(10.0, 10.0), Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0)), Rect::from_min_size(pos2(-50.0, -50.0), vec2(100.0, 100.0))).unwrap();
    assert_eq!(o.hits(spot), 0);
    assert!(!spot.intersects(Rect::from_min_size(pos2(0.0, 0.0), vec2(10.0, 10.0))));
}

fn crosses(a: (Pos2, Pos2), b: (Pos2, Pos2)) -> bool {
    let o = |p: Pos2, q: Pos2, r: Pos2| (q.x - p.x) * (r.y - p.y) - (q.y - p.y) * (r.x - p.x);
    let (d1, d2, d3, d4) = (o(a.0, a.1, b.0), o(a.0, a.1, b.1), o(b.0, b.1, a.0), o(b.0, b.1, a.1));
    if d1 * d2 < -1e-3 && d3 * d4 < -1e-3 {
        return true;
    }
    // Collinear and sharing more than a point.
    let len = (a.1 - a.0).length().max(1e-3);
    if d1.abs() < 1e-3 * len && d2.abs() < 1e-3 * len {
        let u = (a.1 - a.0) * (1.0 / len);
        let t = |p: Pos2| (p - a.0).dot(u);
        let (lo, hi) = (t(b.0).min(t(b.1)).max(0.0), t(b.0).max(t(b.1)).min(len));
        return hi - lo > 0.5;
    }
    false
}

#[test]
fn no_example_draws_two_parts_over_each_other() {
    let mut bad = Vec::new();
    for (id, p) in examples() {
        let g: Vec<_> = p.components.iter().map(geometry).collect();
        for i in 0..g.len() {
            for j in i + 1..g.len() {
                let strip = p.components[i].kind == Kind::Terminal && p.components[j].kind == Kind::Terminal;
                let lines = !strip && g[i].0.iter().any(|&a| g[j].0.iter().any(|&b| crosses(a, b)));
                let text = g[i].1.iter().any(|r| g[j].0.iter().any(|s| seg_hits(s.0, s.1, r.expand(-0.05)))) || g[j].1.iter().any(|r| g[i].0.iter().any(|s| seg_hits(s.0, s.1, r.expand(-0.05))));
                if lines || text {
                    bad.push(format!("{id}: {} and {}", p.components[i].designator, p.components[j].designator));
                }
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}

#[test]
fn earth_wires_end_at_the_terminal() {
    for (id, p) in examples() {
        assert!(layout::wires_through_earth(&p).is_empty(), "{id}");
    }
    let mut p = Project::default();
    let mut g = Component::new(Kind::Ground, pos2(0.0, 40.0), "PE".into());
    p.components.push(g.clone());
    // From above, sideways through the terminal and from below: only the last runs through the bars.
    p.wires = vec![Wire::new(vec![pos2(0.0, -40.0), pos2(0.0, 40.0)]), Wire::new(vec![pos2(-60.0, 40.0), pos2(60.0, 40.0)])];
    assert!(layout::wires_through_earth(&p).is_empty());
    p.wires.push(Wire::new(vec![pos2(0.0, 120.0), pos2(0.0, 40.0)]));
    assert_eq!(layout::wires_through_earth(&p), vec![0]);
    let nl = voltcad_core::netlist::build(&p);
    assert!(nl.erc(&p).iter().any(|i| i.msg.contains("runs through earth symbol PE") && i.comp == Some(0)));
    // Turned upside down the bars point up: the same wire is now clear.
    g.rot = 2;
    p.components[0] = g;
    p.wires = vec![Wire::new(vec![pos2(0.0, 120.0), pos2(0.0, 40.0)])];
    assert!(layout::wires_through_earth(&p).is_empty());
}

#[test]
fn symbol_text_stays_clear_of_its_own_lines_and_other_text() {
    let mut bad = Vec::new();
    for kind in all_kinds() {
        for active in [false, true] {
            let mut c = Component::new(kind, pos2(0.0, 0.0), "X".into());
            c.actuated = active;
            let (segs, texts) = geometry(&c);
            let line = texts.iter().any(|r| segs.iter().any(|s| seg_hits(s.0, s.1, r.expand(-0.05))));
            let text = texts.iter().enumerate().any(|(i, a)| texts[i + 1..].iter().any(|b| a.expand(-0.05).intersects(*b)));
            if line || text {
                bad.push(format!("{} (active {active}): {}", kind.info().name, if line { "text on a line" } else { "texts overlap" }));
            }
        }
    }
    bad.dedup();
    assert!(bad.is_empty(), "{} offenders: {bad:#?}", bad.len());
}

#[test]
fn pin_names_stop_before_the_next_pole() {
    let mut bad = Vec::new();
    for kind in all_kinds().into_iter().filter(|k| !matches!(k, Kind::Ground | Kind::Terminal)) {
        let c = Component::new(kind, pos2(0.0, 0.0), "X".into());
        for i in 0..c.pin_count() {
            let x = c.pin_pos(i).x;
            let end = x + 3.0 + 0.6 * layout::pin_label_size(&c) * c.pin_label(i).chars().count() as f32;
            let level = (0..c.pin_count()).filter(|&j| c.pin_pos(j).y == c.pin_pos(i).y && c.pin_pos(j).x > x);
            if level.into_iter().any(|j| end > c.pin_pos(j).x - 1.0) {
                bad.push(format!("{} {}", kind.info().name, c.pin_label(i)));
            }
        }
    }
    assert!(bad.is_empty(), "{bad:?}");
}
