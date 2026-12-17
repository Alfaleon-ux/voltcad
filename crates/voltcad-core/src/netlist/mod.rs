//! Netlist extraction: connection points, wire segments split at T-junctions, nets via petgraph,
//! junction dots, the netlist report and the Electrical Rules Check.

use crate::components::Kind;
use crate::project::Project;
use crate::geom::Pos2;
use petgraph::algo::kosaraju_scc;
use petgraph::graph::UnGraph;
use std::collections::HashMap;

pub struct Seg {
    pub a: usize,
    pub b: usize,
    pub wire: usize,
}

pub struct Net {
    pub name: String,
    pub pins: Vec<(usize, usize)>,
    pub wires: Vec<usize>,
    pub ground: bool,
}

#[derive(Default)]
pub struct Netlist {
    pub points: Vec<Pos2>,
    /// [component][pin] → point index
    pub pin_point: Vec<Vec<usize>>,
    pub segs: Vec<Seg>,
    pub point_net: Vec<usize>,
    pub nets: Vec<Net>,
    pub junctions: Vec<Pos2>,
    pub dangling: Vec<Pos2>,
    /// Sheet of each point, junction and dangling end (parts on different sheets never touch).
    pub point_sheet: Vec<u16>,
    pub junction_sheet: Vec<u16>,
    pub dangling_sheet: Vec<u16>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Level {
    Error,
    Warning,
    Info,
}

#[derive(Clone)]
pub struct Issue {
    pub level: Level,
    pub msg: String,
    pub comp: Option<usize>,
}

struct PointSet {
    pts: Vec<Pos2>,
    sheet: Vec<u16>,
    map: HashMap<(u16, i64, i64), usize>,
}

impl PointSet {
    fn id(&mut self, sheet: u16, p: Pos2) -> usize {
        let k = (sheet, (p.x * 2.0).round() as i64, (p.y * 2.0).round() as i64);
        *self.map.entry(k).or_insert_with(|| {
            self.pts.push(p);
            self.sheet.push(sheet);
            self.pts.len() - 1
        })
    }
}

/// Parameter t in [0,1] of `p` on segment a-b, if it lies on it.
fn on_segment(p: Pos2, a: Pos2, b: Pos2) -> Option<f32> {
    let ab = b - a;
    let len2 = ab.length_sq();
    if len2 < 1e-6 {
        return None;
    }
    let t = (p - a).dot(ab) / len2;
    if !(-1e-4..=1.0 + 1e-4).contains(&t) {
        return None;
    }
    ((a + ab * t).distance(p) < 0.5).then_some(t)
}

pub fn build(p: &Project) -> Netlist {
    let mut ps = PointSet { pts: Vec::new(), sheet: Vec::new(), map: HashMap::new() };
    let pin_point: Vec<Vec<usize>> = p.components.iter().map(|c| (0..c.pin_count()).map(|i| ps.id(c.sheet, c.pin_pos(i))).collect()).collect();
    for w in &p.wires {
        for q in w.pts() {
            ps.id(w.sheet, q);
        }
    }
    // Split every wire segment at each connection point lying on it (T-junctions, pins on wires).
    let mut segs = Vec::new();
    // Spatial grid of connection points so each segment only tests the points near it (large drawings).
    const CELL: f32 = 80.0;
    let cell = |v: f32| (v / CELL).floor() as i32;
    let mut grid: HashMap<(u16, i32, i32), Vec<usize>> = HashMap::new();
    for (i, q) in ps.pts.iter().enumerate() {
        grid.entry((ps.sheet[i], cell(q.x), cell(q.y))).or_default().push(i);
    }
    for (wi, w) in p.wires.iter().enumerate() {
        let pts = w.pts();
        for s in pts.windows(2) {
            let (x0, x1) = (cell(s[0].x.min(s[1].x) - 1.0), cell(s[0].x.max(s[1].x) + 1.0));
            let (y0, y1) = (cell(s[0].y.min(s[1].y) - 1.0), cell(s[0].y.max(s[1].y) + 1.0));
            let mut near: Vec<usize> = Vec::new();
            if (i64::from(x1 - x0) + 1) * (i64::from(y1 - y0) + 1) > grid.len() as i64 {
                // A long diagonal covers more cells than are in use: look through the used ones instead.
                for (&(sh, cx, cy), v) in &grid {
                    if sh == w.sheet && (x0..=x1).contains(&cx) && (y0..=y1).contains(&cy) {
                        near.extend_from_slice(v);
                    }
                }
            } else {
                for cx in x0..=x1 {
                    for cy in y0..=y1 {
                        if let Some(v) = grid.get(&(w.sheet, cx, cy)) {
                            near.extend_from_slice(v);
                        }
                    }
                }
            }
            let mut on: Vec<(f32, usize)> = near.into_iter().filter_map(|i| on_segment(ps.pts[i], s[0], s[1]).map(|t| (t, i))).collect();
            on.sort_by(|x, y| x.0.total_cmp(&y.0).then(x.1.cmp(&y.1)));
            on.dedup_by_key(|x| x.1);
            for pair in on.windows(2) {
                if pair[0].1 != pair[1].1 {
                    segs.push(Seg { a: pair[0].1, b: pair[1].1, wire: wi });
                }
            }
        }
    }
    let n = ps.pts.len();
    let mut g: UnGraph<(), ()> = UnGraph::with_capacity(n, segs.len());
    let nodes: Vec<_> = (0..n).map(|_| g.add_node(())).collect();
    for s in &segs {
        g.add_edge(nodes[s.a], nodes[s.b], ());
    }
    // Wires carrying the same net name are one net, also across sheets (off-sheet connection by label).
    let mut by_name: HashMap<&str, usize> = HashMap::new();
    for w in p.wires.iter().filter(|w| !w.net.is_empty()) {
        let Some(q) = w.pts().first().copied() else { continue };
        let i = ps.id(w.sheet, q);
        match by_name.get(w.net.as_str()) {
            Some(&j) if j != i => {
                g.add_edge(nodes[i], nodes[j], ());
            }
            Some(_) => {}
            None => {
                by_name.insert(w.net.as_str(), i);
            }
        }
    }
    let groups = kosaraju_scc(&g);
    let mut point_net = vec![0; n];
    for (gi, grp) in groups.iter().enumerate() {
        for ix in grp {
            point_net[ix.index()] = gi;
        }
    }
    // Degree of each point = wire segments + pins touching it.
    let mut degree = vec![0usize; n];
    for s in &segs {
        degree[s.a] += 1;
        degree[s.b] += 1;
    }
    for pp in &pin_point {
        for &i in pp {
            degree[i] += 1;
        }
    }
    let mut on_wire = vec![false; n];
    for s in &segs {
        on_wire[s.a] = true;
        on_wire[s.b] = true;
    }
    let junction_ids: Vec<usize> = (0..n).filter(|&i| degree[i] >= 3 && on_wire[i]).collect();
    let junctions = junction_ids.iter().map(|&i| ps.pts[i]).collect();
    let junction_sheet = junction_ids.iter().map(|&i| ps.sheet[i]).collect();
    let mut dangling = Vec::new();
    let mut dangling_sheet = Vec::new();
    // Named rails (L1, L2, PE...) may run open-ended across the sheet; only unnamed loose ends are flagged.
    for w in p.wires.iter().filter(|w| w.net.is_empty()) {
        let pts = w.pts();
        for q in [pts.first(), pts.last()].into_iter().flatten() {
            let i = ps.id(w.sheet, *q);
            if degree[i] <= 1 {
                dangling.push(*q);
                dangling_sheet.push(w.sheet);
            }
        }
    }

    let mut nets: Vec<Net> = groups.iter().map(|_| Net { name: String::new(), pins: Vec::new(), wires: Vec::new(), ground: false }).collect();
    for (ci, pp) in pin_point.iter().enumerate() {
        for (pi, &pt) in pp.iter().enumerate() {
            let net = &mut nets[point_net[pt]];
            net.pins.push((ci, pi));
            if p.components[ci].kind == Kind::Ground {
                net.ground = true;
            }
        }
    }
    for s in &segs {
        let net = &mut nets[point_net[s.a]];
        if !net.wires.contains(&s.wire) {
            net.wires.push(s.wire);
        }
        if net.name.is_empty() && !p.wires[s.wire].net.is_empty() {
            net.name = p.wires[s.wire].net.clone();
        }
    }
    // Keep only nets that have something on them, ordered by first pin, and name the rest.
    let mut order: Vec<usize> = (0..nets.len()).filter(|&i| !nets[i].pins.is_empty() || !nets[i].wires.is_empty()).collect();
    order.sort_by_key(|&i| nets[i].pins.first().copied().unwrap_or((usize::MAX, 0)));
    let mut remap = vec![usize::MAX; nets.len()];
    let mut out = Vec::new();
    let mut auto = 1;
    let mut old: Vec<Option<Net>> = nets.into_iter().map(Some).collect();
    for i in order {
        let mut net = old[i].take().unwrap();
        if net.name.is_empty() {
            net.name = if net.ground {
                "GND".into()
            } else {
                auto += 1;
                format!("N${}", auto - 1)
            };
        }
        remap[i] = out.len();
        out.push(net);
    }
    let point_net = point_net.iter().map(|&g| remap[g]).collect();
    Netlist { points: ps.pts, pin_point, segs, point_net, nets: out, junctions, dangling, point_sheet: ps.sheet, junction_sheet, dangling_sheet }
}

impl Netlist {
    pub fn pin_net(&self, comp: usize, pin: usize) -> Option<usize> {
        self.pin_point.get(comp).and_then(|pp| pp.get(pin)).map(|&pt| self.point_net[pt]).filter(|&n| n != usize::MAX)
    }

    pub fn pin_net_name(&self, comp: usize, pin: usize) -> String {
        self.pin_net(comp, pin).map(|n| self.nets[n].name.clone()).unwrap_or_else(|| "?".into())
    }

    pub fn wire_net(&self, wire: usize) -> Option<usize> {
        self.segs.iter().find(|s| s.wire == wire).map(|s| self.point_net[s.a])
    }

    /// Human-readable netlist: one line per net, then one line per component.
    /// `phases` (from `phase::analyze`, may be empty) adds each net's phase.
    pub fn report(&self, p: &Project, phases: &[crate::phase::Phase]) -> String {
        let mut s = String::from("* NETS\n");
        for (k, net) in self.nets.iter().enumerate() {
            let pins: Vec<String> = net.pins.iter().map(|&(c, i)| format!("{}.{}", p.components[c].designator, p.components[c].pin_label(i))).collect();
            let ph = phases.get(k).map(|ph| ph.name()).unwrap_or("");
            s += &format!("{:<10} {:<8} {}\n", net.name, ph, pins.join("  "));
        }
        s += "\n* COMPONENTS\n";
        for (ci, c) in p.components.iter().enumerate() {
            let pins: Vec<String> = (0..c.pin_count()).map(|i| format!("{}={}", c.pin_label(i), self.pin_net_name(ci, i))).collect();
            s += &format!("{:<6} {:<28} {:<14} {}\n", c.designator, crate::config::name(c), c.value, pins.join(" "));
        }
        s
    }

    pub fn erc(&self, p: &Project) -> Vec<Issue> {
        let mut out = Vec::new();
        let mut push = |level, msg: String, comp| out.push(Issue { level, msg, comp });
        for (ci, c) in p.components.iter().enumerate() {
            if let Some(d) = c.kind.lib().filter(|d| d.missing) {
                push(Level::Warning, format!("Missing library: {} uses {} (install the {} pack)", c.designator, d.id, d.pack), Some(ci));
            }
            for i in 0..c.pin_count() {
                if let Some(n) = self.pin_net(ci, i) {
                    let net = &self.nets[n];
                    // Spare terminals in a strip are normal.
                    if net.pins.len() == 1 && c.kind != Kind::Terminal && !(c.kind == Kind::Ground && !net.wires.is_empty()) {
                        push(Level::Error, format!("Unconnected pin {}.{}", c.designator, c.pin_label(i)), Some(ci));
                    }
                }
            }
            let shorted = |a: usize, b: usize| self.pin_net(ci, a).is_some() && self.pin_net(ci, a) == self.pin_net(ci, b);
            match c.kind {
                Kind::TimerNO | Kind::TimerNC if !p.components.iter().any(|k| k.kind == Kind::TimerCoil && k.designator == c.designator) => {
                    push(Level::Warning, format!("Timer contact {} has no timer relay coil with the same designator", c.designator), Some(ci))
                }
                Kind::DcVoltage | Kind::AcSource1Ph if shorted(0, 1) => push(Level::Error, format!("Short circuit: both terminals of {} on one net", c.designator), Some(ci)),
                Kind::AcSource3Ph => {
                    for a in 0..4 {
                        for b in a + 1..4 {
                            if shorted(a, b) {
                                push(Level::Error, format!("Short circuit: {} {}–{} on one net", c.designator, c.pin_label(a), c.pin_label(b)), Some(ci));
                            }
                        }
                    }
                }
                Kind::MainContacts | Kind::AuxNO | Kind::AuxNC if !p.components.iter().any(|k| matches!(k.kind, Kind::ContactorCoil | Kind::TimerCoil) && k.designator == c.designator) => {
                    push(Level::Warning, format!("Contact {} has no coil with the same designator", c.designator), Some(ci))
                }
                Kind::OverloadNC | Kind::OverloadNO if !p.components.iter().any(|k| k.kind == Kind::Overload && k.designator == c.designator) => {
                    push(Level::Warning, format!("Trip contact {} has no overload relay with the same designator", c.designator), Some(ci))
                }
                _ => {}
            }
            let dup = p.components.iter().enumerate().any(|(j, k)| {
                j < ci && k.designator == c.designator && (k.kind == c.kind && matches!(c.kind, Kind::ContactorCoil | Kind::Overload | Kind::TimerCoil) || !k.kind.device_symbol() || !c.kind.device_symbol())
            });
            // Terminals of one strip share its tag (X1:1, X1:2, ...).
            if dup && !matches!(c.kind, Kind::Ground | Kind::Terminal) {
                push(Level::Error, format!("Duplicate designator {}", c.designator), Some(ci));
            }
        }
        for q in &self.dangling {
            push(Level::Warning, format!("Dangling wire end at ({:.0}, {:.0})", q.x, q.y), None);
        }
        for ci in crate::layout::wires_through_earth(p) {
            push(Level::Warning, format!("Wire runs through earth symbol {}: end the wire at its top terminal (IEC 60617)", p.components[ci].designator), Some(ci));
        }
        let needs_ground = p.components.iter().any(|c| matches!(c.kind, Kind::DcVoltage | Kind::DcCurrent | Kind::OpAmp));
        if needs_ground && !self.nets.iter().any(|n| n.ground) {
            push(Level::Warning, "No ground symbol: the solver ties floating nets to 0 V through 1 GΩ".into(), None);
        }
        if out.is_empty() {
            out.push(Issue { level: Level::Info, msg: format!("ERC passed: {} components, {} nets", p.components.len(), self.nets.len()), comp: None });
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sheets_are_separate_and_net_labels_join_them() {
        use crate::components::{Component, Kind};
        use crate::geom::pos2;
        use crate::project::Wire;
        let mut p = Project::default();
        let mut r1 = Component::new(Kind::Resistor, pos2(0.0, 0.0), "R1".into());
        let mut r2 = Component::new(Kind::Resistor, pos2(0.0, 0.0), "R2".into());
        r1.sheet = 0;
        r2.sheet = 1;
        p.components = vec![r1, r2];
        let nl = build(&p);
        assert_ne!(nl.pin_net(0, 0), nl.pin_net(1, 0), "same place on two sheets is not a connection");
        let mut a = Wire::new(vec![pos2(0.0, -40.0), pos2(40.0, -40.0)]);
        a.net = "X".into();
        let mut b = a.clone();
        b.sheet = 1;
        p.wires = vec![a, b];
        let nl = build(&p);
        assert_eq!(nl.pin_net(0, 0), nl.pin_net(1, 0), "equal net names connect across sheets");
    }

    #[test]
    fn examples_pass_erc() {
        for p in [crate::examples::dol_starter(), crate::examples::rc_filter(), crate::examples::forward_reverse(), crate::examples::timer_delay(), crate::examples::star_delta()] {
            let nl = build(&p);
            let errs: Vec<_> = nl.erc(&p).into_iter().filter(|i| i.level != Level::Info).map(|i| i.msg).collect();
            assert!(errs.is_empty(), "{}: {:?}", p.name, errs);
        }
    }
    #[test]
    fn t_junction_joins_nets() {
        let p = crate::examples::rc_filter();
        let nl = build(&p);
        let gnd = nl.nets.iter().filter(|n| n.ground).count();
        assert_eq!(gnd, 1);
        assert!(!nl.junctions.is_empty());
    }
}
