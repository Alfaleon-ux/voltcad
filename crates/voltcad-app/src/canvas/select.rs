//! Multi-selection: box select (window / crossing), selection sets, and group editing (move with
//! rubber-banding wires, rotate, mirror, delete, copy / paste with the wires between selected parts and
//! designators renumbered). Works on world coordinates of the current sheet.

use super::{note_rect, Canvas, Sel, ToEgui};
use crate::components::{Component, Kind};
use crate::project::{Note, Project, Wire};
use egui::{pos2, vec2, Pos2, Rect, Vec2};
use std::collections::{BTreeSet, HashMap, HashSet};

/// The selected items (indices into the project's lists).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SelSet {
    pub comps: BTreeSet<usize>,
    pub wires: BTreeSet<usize>,
    pub notes: BTreeSet<usize>,
}

impl SelSet {
    pub fn len(&self) -> usize {
        self.comps.len() + self.wires.len() + self.notes.len()
    }
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
    pub fn clear(&mut self) {
        *self = SelSet::default();
    }
    pub fn from_sel(s: Sel) -> SelSet {
        let mut out = SelSet::default();
        match s {
            Sel::Comp(i) => {
                out.comps.insert(i);
            }
            Sel::Wire(i) => {
                out.wires.insert(i);
            }
            Sel::Note(i) => {
                out.notes.insert(i);
            }
            Sel::None => {}
        }
        out
    }
    /// Add (or, with `toggle`, flip) one item.
    pub fn add(&mut self, s: Sel, toggle: bool) {
        let flip = |set: &mut BTreeSet<usize>, i: usize| {
            if toggle && set.contains(&i) {
                set.remove(&i);
            } else {
                set.insert(i);
            }
        };
        match s {
            Sel::Comp(i) => flip(&mut self.comps, i),
            Sel::Wire(i) => flip(&mut self.wires, i),
            Sel::Note(i) => flip(&mut self.notes, i),
            Sel::None => {}
        }
    }
    pub fn union(&mut self, o: &SelSet) {
        self.comps.extend(&o.comps);
        self.wires.extend(&o.wires);
        self.notes.extend(&o.notes);
    }
    /// The first item, as the primary selection shown in the inspector.
    pub fn primary(&self) -> Sel {
        if let Some(&c) = self.comps.iter().next() {
            Sel::Comp(c)
        } else if let Some(&w) = self.wires.iter().next() {
            Sel::Wire(w)
        } else if let Some(&n) = self.notes.iter().next() {
            Sel::Note(n)
        } else {
            Sel::None
        }
    }
}

/// Copied items, in world coordinates.
#[derive(Clone, Debug, Default)]
pub struct Clip {
    pub comps: Vec<Component>,
    pub wires: Vec<Wire>,
    pub notes: Vec<Note>,
}

/// How a group moves: parts and notes, wires that move rigidly, wire ends that follow a part's pin.
#[derive(Clone, Debug, Default)]
pub struct Plan {
    comps: Vec<(usize, [f32; 2])>,
    notes: Vec<(usize, [f32; 2])>,
    rigid: Vec<(usize, Vec<[f32; 2]>)>,
    rubber: Vec<Rubber>,
}

/// A wire end that follows a pin: (wire, end is the last point, component, pin, original points).
type Rubber = (usize, bool, usize, usize, Vec<[f32; 2]>);

/// Does segment a-b touch rectangle r?
fn seg_hits(r: Rect, a: Pos2, b: Pos2) -> bool {
    if r.contains(a) || r.contains(b) {
        return true;
    }
    let edges = [(r.left_top(), r.right_top()), (r.right_top(), r.right_bottom()), (r.right_bottom(), r.left_bottom()), (r.left_bottom(), r.left_top())];
    let cross = |p: Pos2, q: Pos2, s: Pos2, t: Pos2| {
        let d = |a: Pos2, b: Pos2, c: Pos2| (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x);
        let (d1, d2, d3, d4) = (d(s, t, p), d(s, t, q), d(p, q, s), d(p, q, t));
        (d1 * d2 <= 0.0) && (d3 * d4 <= 0.0)
    };
    edges.iter().any(|(s, t)| cross(a, b, *s, *t))
}

fn next_free(prefix: &str, taken: &HashSet<String>) -> String {
    (1..).map(|n| format!("{prefix}{n}")).find(|d| !taken.contains(d)).unwrap_or_default()
}

impl Canvas {
    /// Items picked by a rubber band from `a` to `b` (world). Left→right selects what is fully inside
    /// (window); right→left selects anything touched (crossing).
    pub fn band_pick(&self, p: &Project, a: Pos2, b: Pos2) -> SelSet {
        let r = Rect::from_two_pos(a, b);
        let window = b.x >= a.x;
        let mut out = SelSet::default();
        for (i, c) in p.components.iter().enumerate().filter(|(_, c)| c.sheet == self.sheet) {
            let bb = c.bbox().e();
            if (window && r.contains_rect(bb)) || (!window && r.intersects(bb)) {
                out.comps.insert(i);
            }
        }
        for (i, w) in p.wires.iter().enumerate().filter(|(_, w)| w.sheet == self.sheet) {
            let pts = w.pts().e();
            let hit = if window { pts.iter().all(|q| r.contains(*q)) } else { pts.windows(2).any(|s| seg_hits(r, s[0], s[1])) };
            if hit {
                out.wires.insert(i);
            }
        }
        for (i, n) in p.notes.iter().enumerate().filter(|(_, n)| n.sheet == self.sheet) {
            let nr = note_rect(n);
            if (window && r.contains_rect(nr)) || (!window && r.intersects(nr)) {
                out.notes.insert(i);
            }
        }
        out
    }

    /// Select every item on the current sheet.
    pub fn select_all(&mut self, p: &Project) {
        let s = SelSet {
            comps: (0..p.components.len()).filter(|&i| p.components[i].sheet == self.sheet).collect(),
            wires: (0..p.wires.len()).filter(|&i| p.wires[i].sheet == self.sheet).collect(),
            notes: (0..p.notes.len()).filter(|&i| p.notes[i].sheet == self.sheet).collect(),
        };
        self.set_selection(s);
    }

    /// Replace the selection set (the primary item follows).
    pub fn set_selection(&mut self, s: SelSet) {
        self.sel = s.primary();
        self.last_sel = self.sel;
        self.set = s;
    }

    /// Keep the set in step with single selections made elsewhere (clicks, inspector, undo).
    pub fn sync_selection(&mut self) {
        if self.sel != self.last_sel {
            self.set = SelSet::from_sel(self.sel);
            self.last_sel = self.sel;
        }
    }

    /// Parts, notes and wires a group move affects, with their current positions.
    pub fn plan(&self, p: &Project) -> Plan {
        let s = &self.set;
        let mut plan = Plan {
            comps: s.comps.iter().filter(|&&i| i < p.components.len()).map(|&i| (i, p.components[i].pos)).collect(),
            notes: s.notes.iter().filter(|&&i| i < p.notes.len()).map(|&i| (i, p.notes[i].pos)).collect(),
            ..Plan::default()
        };
        let pins: Vec<(usize, usize, Pos2)> = plan.comps.iter().flat_map(|&(ci, _)| (0..p.components[ci].pin_count()).map(move |k| (ci, k))).map(|(ci, k)| (ci, k, p.components[ci].pin_pos(k).e())).collect();
        for (wi, w) in p.wires.iter().enumerate().filter(|(_, w)| w.sheet == self.sheet) {
            let pts = w.pts().e();
            let (Some(first), Some(last)) = (pts.first().copied(), pts.last().copied()) else { continue };
            let at = |q: Pos2| pins.iter().find(|(_, _, pp)| pp.distance(q) < 0.5).map(|(c, k, _)| (*c, *k));
            match (s.wires.contains(&wi), at(first), at(last)) {
                (true, _, _) | (false, Some(_), Some(_)) => plan.rigid.push((wi, w.points.clone())),
                (false, Some((c, k)), None) => plan.rubber.push((wi, false, c, k, w.points.clone())),
                (false, None, Some((c, k))) => plan.rubber.push((wi, true, c, k, w.points.clone())),
                _ => {}
            }
        }
        plan
    }

    /// Re-attach a rubber-band wire end to its (moved) pin, keeping the run orthogonal.
    fn follow(&self, p: &mut Project, wi: usize, last: bool, ci: usize, pin: usize, orig: &[[f32; 2]]) {
        let np = p.components[ci].pin_pos(pin).e();
        let mut pts: Vec<Pos2> = orig.iter().map(|q| pos2(q[0], q[1])).collect();
        if last {
            pts.reverse();
        }
        let old_end = pts[0];
        pts[0] = np;
        if self.ortho && pts.len() >= 2 {
            let horiz = (old_end.y - pts[1].y).abs() < 0.01;
            if pts.len() == 2 {
                let far = pts[1];
                let corner = if horiz { pos2(far.x, np.y) } else { pos2(np.x, far.y) };
                if corner.distance(far) > 0.01 && corner.distance(np) > 0.01 {
                    pts.insert(1, corner);
                }
            } else if horiz {
                pts[1].y = np.y;
            } else {
                pts[1].x = np.x;
            }
        }
        if last {
            pts.reverse();
        }
        p.wires[wi].points = pts.iter().map(|q| [q.x, q.y]).collect();
    }

    /// Move a planned group by `d` from its planned positions.
    pub fn apply_move(&self, p: &mut Project, plan: &Plan, d: Vec2) {
        for &(ci, pos) in &plan.comps {
            p.components[ci].pos = [pos[0] + d.x, pos[1] + d.y];
        }
        for &(ni, pos) in &plan.notes {
            p.notes[ni].pos = [pos[0] + d.x, pos[1] + d.y];
        }
        for (wi, pts) in &plan.rigid {
            p.wires[*wi].points = pts.iter().map(|q| [q[0] + d.x, q[1] + d.y]).collect();
        }
        for (wi, last, ci, pin, orig) in &plan.rubber {
            self.follow(p, *wi, *last, *ci, *pin, orig);
        }
    }

    /// Arrow-key nudge of the selection.
    pub fn nudge(&mut self, p: &mut Project, d: Vec2) -> bool {
        if self.set.is_empty() {
            return false;
        }
        let plan = self.plan(p);
        self.apply_move(p, &plan, d);
        true
    }

    /// Centre of the selection, on the grid.
    fn group_centre(&self, p: &Project) -> Pos2 {
        let mut b = Rect::NOTHING;
        for &ci in &self.set.comps {
            b = b.union(p.components[ci].bbox().e());
        }
        for &wi in &self.set.wires {
            p.wires[wi].pts().e().into_iter().for_each(|q| b.extend_with(q));
        }
        for &ni in &self.set.notes {
            b = b.union(note_rect(&p.notes[ni]));
        }
        let g = self.grid.max(1.0);
        let c = b.center();
        pos2((c.x / g).round() * g, (c.y / g).round() * g)
    }

    /// Rotate (90° clockwise) or mirror the group about its centre. `how`: 0 rotate, 1 mirror x, 2 mirror y.
    pub fn transform_group(&mut self, p: &mut Project, how: u8) -> bool {
        if self.set.len() < 2 {
            return false;
        }
        let c = self.group_centre(p);
        let f = |q: [f32; 2]| -> [f32; 2] {
            let (x, y) = (q[0] - c.x, q[1] - c.y);
            let (nx, ny) = match how {
                0 => (-y, x),
                1 => (-x, y),
                _ => (x, -y),
            };
            [nx + c.x, ny + c.y]
        };
        let plan = self.plan(p);
        for &(ci, pos) in &plan.comps {
            let comp = &mut p.components[ci];
            comp.pos = f(pos);
            match how {
                0 => comp.rot = (comp.rot + 1) % 4,
                1 => comp.mirror_x = !comp.mirror_x,
                _ => comp.mirror_y = !comp.mirror_y,
            }
        }
        for &(ni, pos) in &plan.notes {
            p.notes[ni].pos = f(pos);
        }
        for (wi, pts) in &plan.rigid {
            p.wires[*wi].points = pts.iter().map(|q| f(*q)).collect();
        }
        for (wi, last, ci, pin, orig) in &plan.rubber {
            self.follow(p, *wi, *last, *ci, *pin, orig);
        }
        true
    }

    /// Delete everything selected (highest index first so the others stay valid).
    pub fn delete_set(&mut self, p: &mut Project) -> bool {
        if self.set.is_empty() {
            return false;
        }
        self.cancel();
        let n = p.components.len();
        for &i in self.set.comps.iter().rev().filter(|&&i| i < n) {
            p.components.remove(i);
        }
        let n = p.wires.len();
        for &i in self.set.wires.iter().rev().filter(|&&i| i < n) {
            p.wires.remove(i);
        }
        let n = p.notes.len();
        for &i in self.set.notes.iter().rev().filter(|&&i| i < n) {
            p.notes.remove(i);
        }
        self.highlight.clear();
        self.set_selection(SelSet::default());
        true
    }

    /// Copy the selection plus every wire running only between selected parts.
    pub fn copy_set(&self, p: &Project) -> Option<Clip> {
        if self.set.is_empty() {
            return None;
        }
        let plan = self.plan(p);
        let comps = plan.comps.iter().map(|&(ci, _)| p.components[ci].clone()).collect();
        let wires = plan.rigid.iter().map(|(wi, _)| p.wires[*wi].clone()).collect();
        let notes = plan.notes.iter().map(|&(ni, _)| p.notes[ni].clone()).collect();
        Some(Clip { comps, wires, notes })
    }

    /// Paste a clip offset by `off` onto the current sheet, renumbering designators that are taken
    /// (a coil and its contacts keep sharing their new tag). The pasted items become the selection.
    pub fn paste_clip(&mut self, p: &mut Project, clip: &Clip, off: Vec2) {
        let mut taken: HashSet<String> = p.components.iter().map(|c| c.designator.clone()).collect();
        let mut renamed: HashMap<String, String> = HashMap::new();
        let mut sel = SelSet::default();
        for c in &clip.comps {
            let mut n = c.clone();
            n.pos = [c.pos[0] + off.x, c.pos[1] + off.y];
            n.sheet = self.sheet;
            if n.kind != Kind::Ground && taken.contains(&n.designator) {
                let new = renamed.entry(n.designator.clone()).or_insert_with(|| {
                    let d = next_free(n.kind.info().prefix, &taken);
                    taken.insert(d.clone());
                    d
                });
                n.designator = new.clone();
            }
            sel.comps.insert(p.components.len());
            p.components.push(n);
        }
        for w in &clip.wires {
            let mut n = w.clone();
            n.points = w.points.iter().map(|q| [q[0] + off.x, q[1] + off.y]).collect();
            n.sheet = self.sheet;
            sel.wires.insert(p.wires.len());
            p.wires.push(n);
        }
        for t in &clip.notes {
            let mut n = t.clone();
            n.pos = [t.pos[0] + off.x, t.pos[1] + off.y];
            n.sheet = self.sheet;
            sel.notes.insert(p.notes.len());
            p.notes.push(n);
        }
        self.set_selection(sel);
    }

    /// Tab / Shift-Tab: move keyboard focus (and the selection) to the next part on the sheet.
    pub fn cycle_focus(&mut self, p: &Project, back: bool) {
        let parts: Vec<usize> = (0..p.components.len()).filter(|&i| p.components[i].sheet == self.sheet).collect();
        if parts.is_empty() {
            return;
        }
        let cur = match self.sel {
            Sel::Comp(i) => parts.iter().position(|&x| x == i),
            _ => None,
        };
        let k = match (cur, back) {
            (Some(k), false) => (k + 1) % parts.len(),
            (Some(k), true) => (k + parts.len() - 1) % parts.len(),
            (None, false) => 0,
            (None, true) => parts.len() - 1,
        };
        self.set_selection(SelSet::from_sel(Sel::Comp(parts[k])));
        self.keyboard_focus = true;
    }
}

/// Group-move helper for the pointer drag: snapped delta between two world points.
pub fn snapped(c: &Canvas, a: Pos2, b: Pos2) -> Vec2 {
    let g = c.grid.max(1.0);
    let d = b - a;
    vec2((d.x / g).round() * g, (d.y / g).round() * g)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::examples;

    fn canvas() -> Canvas {
        Canvas::default()
    }

    #[test]
    fn window_and_crossing_select_differ() {
        let p = examples::dol_starter();
        let c = canvas();
        let m = p.components.iter().position(|x| x.designator == "M1").unwrap();
        let bb = p.components[m].bbox().e();
        // A band that only covers the left half of the motor.
        let a = bb.left_top() - vec2(5.0, 5.0);
        let b = pos2(bb.center().x, bb.bottom() + 5.0);
        assert!(!c.band_pick(&p, a, b).comps.contains(&m), "window select needs the whole part inside");
        assert!(c.band_pick(&p, b, a).comps.contains(&m), "crossing select takes anything touched");
        let whole = c.band_pick(&p, bb.left_top() - vec2(5.0, 5.0), bb.right_bottom() + vec2(5.0, 5.0));
        assert!(whole.comps.contains(&m));
    }

    #[test]
    fn group_move_keeps_wires_connected_and_paste_renumbers() {
        let mut p = examples::forward_reverse();
        let mut c = canvas();
        let s1 = p.components.iter().position(|x| x.designator == "S1").unwrap();
        let s2 = p.components.iter().position(|x| x.designator == "S2").unwrap();
        let mut set = SelSet::default();
        set.comps.extend([s1, s2]);
        c.set_selection(set);
        let before = crate::netlist::build(&p);
        let nets_before = before.nets.len();
        c.nudge(&mut p, vec2(40.0, 0.0));
        let after = crate::netlist::build(&p);
        assert_eq!(after.nets.len(), nets_before, "rubber-band wires keep every connection");
        assert_eq!(after.pin_net(s1, 1), after.pin_net(s2, 0), "S1 still feeds S2");
        assert!(c.transform_group(&mut p, 0));
        let clip = c.copy_set(&p).unwrap();
        let n = p.components.len();
        c.paste_clip(&mut p, &clip, vec2(400.0, 0.0));
        assert_eq!(p.components.len(), n + 2);
        let new: Vec<&str> = p.components[n..].iter().map(|x| x.designator.as_str()).collect();
        assert!(!new.contains(&"S1") && !new.contains(&"S2"), "pasted parts renumbered: {new:?}");
        assert_eq!(c.set.comps.len(), 2, "pasted items are selected");
        assert!(c.delete_set(&mut p));
        assert_eq!(p.components.len(), n);
    }
}
