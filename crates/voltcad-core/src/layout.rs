//! Label placement: part tags and ratings go where they cover no symbol line, wire or other label, and
//! the earth rule (a wire ends at the earth symbol's terminal instead of running through its bars).

use crate::components::{label_anchor, normal_closed, strip_head, symbol, xf_local, Component, Kind, Prim};
use crate::geom::{pos2, vec2, Pos2, Rect, Vec2};
use crate::project::Project;
use std::collections::HashMap;

/// Hash cell edge. A label query visits a few cells, not the whole drawing.
const CELL: f32 = 40.0;
/// Items or queries spanning more cells than this per axis are scanned linearly (hostile files, huge text).
const MAX_SPAN: i32 = 64;
/// Monospace text: width per character and glyph height, in em.
const CHAR_W: f32 = 0.6;
const TEXT_H: f32 = 0.7;
/// A label stays within this many units of its part.
pub const NEAR: f32 = 30.0;

#[derive(Clone, Copy)]
enum Item {
    Seg(Pos2, Pos2),
    Box(Rect),
}

impl Item {
    fn bounds(self) -> Rect {
        match self {
            Item::Seg(a, b) => Rect::from_two_pos(a, b),
            Item::Box(r) => r,
        }
    }
    fn hits(self, r: Rect) -> bool {
        match self {
            Item::Seg(a, b) => seg_hits(a, b, r),
            Item::Box(b) => b.intersects(r),
        }
    }
}

/// Liang-Barsky: does the segment touch the rectangle?
pub fn seg_hits(a: Pos2, b: Pos2, r: Rect) -> bool {
    let d = b - a;
    let (mut t0, mut t1) = (0.0f32, 1.0f32);
    for (p, q) in [(-d.x, a.x - r.min.x), (d.x, r.max.x - a.x), (-d.y, a.y - r.min.y), (d.y, r.max.y - a.y)] {
        if p == 0.0 {
            if q < 0.0 {
                return false;
            }
        } else if p < 0.0 {
            t0 = t0.max(q / p);
        } else {
            t1 = t1.min(q / p);
        }
    }
    t0 <= t1
}

/// The rectangle of `chars` monospace characters of `size` at `at` (vertically centred), left-aligned or ending at `at`.
pub fn text_rect(at: Pos2, left: bool, size: f32, chars: usize) -> Rect {
    let w = CHAR_W * size * chars as f32;
    let x = if left { at.x } else { at.x - w };
    Rect::from_min_size(pos2(x, at.y - TEXT_H * size / 2.0), vec2(w, TEXT_H * size))
}

/// A part's drawn lines as world segments and its texts as rectangles (circles as 12-gons, dots ignored).
pub fn geometry(c: &Component) -> (Vec<(Pos2, Pos2)>, Vec<Rect>) {
    let (mut segs, mut texts) = (Vec::new(), Vec::new());
    for prim in symbol(c, normal_closed(c), -std::f32::consts::FRAC_PI_2) {
        match prim {
            Prim::Line(a, z) | Prim::Dash(a, z) => segs.push((c.xf(a), c.xf(z))),
            Prim::Poly(v, closed) => {
                let w: Vec<Pos2> = v.iter().map(|q| c.xf(*q)).collect();
                segs.extend(w.windows(2).map(|s| (s[0], s[1])));
                if closed && w.len() > 2 {
                    segs.push((w[w.len() - 1], w[0]));
                }
            }
            Prim::Circle(q, r) => {
                let ring: Vec<Pos2> = (0..12).map(|k| c.xf(q + vec2((k as f32 / 12.0 * std::f32::consts::TAU).cos(), (k as f32 / 12.0 * std::f32::consts::TAU).sin()) * r)).collect();
                segs.extend((0..12).map(|k| (ring[k], ring[(k + 1) % 12])));
            }
            Prim::Dot(..) => {}
            Prim::Text(q, s, size) => texts.push(Rect::from_center_size(c.xf(q), vec2(CHAR_W * size * s.chars().count() as f32, TEXT_H * size))),
        }
    }
    (segs, texts)
}

/// Everything on one sheet that a label must stay clear of, in a uniform grid hash.
#[derive(Default)]
pub struct Obstacles {
    items: Vec<Item>,
    grid: HashMap<(i32, i32), Vec<u32>>,
    /// Items too big for the grid.
    big: Vec<u32>,
}

fn span(r: Rect) -> Option<((i32, i32), (i32, i32))> {
    if !r.min.is_finite() || !r.max.is_finite() {
        return None;
    }
    let c = |v: f32| (v / CELL).floor().clamp(-1e8, 1e8) as i32;
    let (a, b) = ((c(r.min.x), c(r.min.y)), (c(r.max.x), c(r.max.y)));
    (b.0 - a.0 < MAX_SPAN && b.1 - a.1 < MAX_SPAN).then_some((a, b))
}

impl Obstacles {
    /// Symbol lines and texts, wires, pin labels, net labels, strip tags and notes of `sheet`.
    pub fn new(p: &Project, sheet: u16) -> Self {
        let mut o = Obstacles::default();
        for (ci, c) in p.components.iter().enumerate().filter(|(_, c)| c.sheet == sheet) {
            let (segs, texts) = geometry(c);
            segs.into_iter().for_each(|(a, z)| o.push(Item::Seg(a, z)));
            texts.into_iter().for_each(|r| o.add_rect(r));
            match c.kind {
                Kind::Terminal if strip_head(&p.components, ci) => {
                    let bb = c.bbox();
                    o.add_rect(text_rect(pos2(bb.min.x - 4.0, bb.center().y), false, 11.0, c.designator.chars().count() + 1));
                }
                Kind::Terminal | Kind::Ground => {}
                _ => {
                    for (i, pin) in c.kind.info().pins.iter().enumerate() {
                        // Same spot as the canvas draws pin names.
                        let dir = xf_local(vec2(pin.1, pin.2), c.rot, c.mirror_x, c.mirror_y);
                        let shift = if dir.y.abs() >= dir.x.abs() { vec2(3.0, -dir.y.signum() * 9.0) } else { vec2(-dir.x.signum() * 9.0, -6.0) };
                        o.add_rect(text_rect(c.pin_pos(i) + shift, true, pin_label_size(c), c.pin_label(i).chars().count()));
                    }
                }
            }
        }
        for w in p.wires.iter().filter(|w| w.sheet == sheet) {
            let pts = w.pts();
            pts.windows(2).for_each(|s| o.push(Item::Seg(s[0], s[1])));
            if let (false, Some(at)) = (w.net.is_empty(), crate::export::net_label_pos(&pts)) {
                o.add_rect(text_rect(at, true, 9.5, w.net.chars().count()));
            }
        }
        for n in p.notes.iter().filter(|n| n.sheet == sheet) {
            o.add_rect(text_rect(pos2(n.pos[0], n.pos[1]), true, 10.0, n.text.chars().count()));
        }
        o
    }

    pub fn add_rect(&mut self, r: Rect) {
        self.push(Item::Box(r));
    }

    fn push(&mut self, it: Item) {
        let id = self.items.len() as u32;
        self.items.push(it);
        match span(it.bounds()) {
            Some((a, b)) => (a.0..=b.0).for_each(|i| (a.1..=b.1).for_each(|j| self.grid.entry((i, j)).or_default().push(id))),
            None => self.big.push(id),
        }
    }

    /// How many segments and rectangles the rectangle covers (touching is not covering).
    pub fn hits(&self, r: Rect) -> usize {
        let r = r.expand(-0.05);
        let Some((a, b)) = span(r) else { return self.items.iter().filter(|it| it.hits(r)).count() };
        let mut ids: Vec<u32> = (a.0..=b.0).flat_map(|i| (a.1..=b.1).filter_map(move |j| self.grid.get(&(i, j)))).flatten().copied().collect();
        ids.sort_unstable();
        ids.dedup();
        ids.iter().chain(&self.big).filter(|&&k| self.items[k as usize].hits(r)).count()
    }

    /// The nearest free rectangle of `size` inside `within` and outside `around`, on a 10-unit step.
    pub fn free_spot(&self, size: Vec2, around: Rect, within: Rect) -> Option<Rect> {
        const STEP: f32 = 10.0;
        let c = around.center();
        let reach = ((within.width().max(within.height()) / STEP).ceil() as i32).clamp(0, 100);
        for ring in 0..=reach {
            let mut best: Option<(f32, Rect)> = None;
            for i in -ring..=ring {
                let step = if i.abs() == ring { 1 } else { (2 * ring).max(1) };
                let mut j = -ring;
                while j <= ring {
                    let off = vec2(i as f32 * STEP, j as f32 * STEP);
                    let r = Rect::from_center_size(c + off, size);
                    let d = off.length_sq();
                    let inside = r.min.x >= within.min.x && r.min.y >= within.min.y && r.max.x <= within.max.x && r.max.y <= within.max.y;
                    if inside && !r.intersects(around) && best.is_none_or(|b| d < b.0) && self.hits(r) == 0 {
                        best = Some((d, r));
                    }
                    j += step;
                }
            }
            if best.is_some() {
                return best.map(|b| b.1);
            }
        }
        None
    }
}

/// One line of a part's label: `dy` below the anchor line, text size and character count.
pub struct Row {
    pub dy: f32,
    pub size: f32,
    pub chars: usize,
    /// Kept clear when there is room, but never a reason to cover something or to leave the part.
    pub soft: bool,
}

fn row_rect(anchor: Pos2, left: bool, r: &Row) -> Rect {
    text_rect(anchor + vec2(0.0, r.dy), left, r.size, r.chars)
}

/// The rectangle a label covers when placed at `anchor` (`left`: text starts there, else ends there).
pub fn label_rect(anchor: Pos2, left: bool, rows: &[Row]) -> Rect {
    rows.iter().fold(Rect::NOTHING, |b, r| b.union(row_rect(anchor, left, r)))
}

/// Parts that show a simulation readout (value, RMS, ON, TRIPPED) in a box under their rating.
pub fn has_readout(c: &Component) -> bool {
    use crate::library::Model;
    match c.kind {
        Kind::Voltmeter | Kind::Ammeter | Kind::Motor3Ph | Kind::Overload | Kind::Fuse | Kind::ContactorCoil | Kind::TimerCoil => true,
        Kind::Lib(_) => matches!(c.kind.lib().map(|d| &d.model), Some(Model::Meter { .. } | Model::Breaker { .. } | Model::DcSupply | Model::Motor { .. } | Model::Coil { .. })),
        _ => false,
    }
}

/// Pin name size: smaller on parts with three poles side by side, so a name ends before the next pole's wire.
pub fn pin_label_size(c: &Component) -> f32 {
    if c.pin_count() >= 6 { 5.8 } else { 7.0 }
}

/// Label rows as the canvas draws them; `k` scales text and spacing (1 at zoom 1). The readout row is reserved
/// for the parts that show one, so pressing PLAY moves nothing.
pub fn canvas_rows(k: f32) -> impl Fn(usize, &Component) -> Vec<Row> {
    move |_, c| {
        let n = |s: &str| s.chars().count();
        // Meters add their phase "[L1]" after the tag.
        let meter = matches!(c.kind, Kind::Voltmeter | Kind::Ammeter) || matches!(c.kind.lib().map(|d| &d.model), Some(crate::library::Model::Meter { .. }));
        let mut r = vec![Row { dy: 0.0, size: 10.5 * k, chars: n(&c.designator) + if meter { 5 } else { 0 }, soft: false }, Row { dy: 13.0 * k, size: 8.5 * k, chars: n(&c.value), soft: false }];
        if has_readout(c) {
            r.push(Row { dy: 30.0 * k, size: 9.5 * k, chars: 14, soft: true });
        }
        r
    }
}

/// Where each part's label goes, indexed like `p.components`: `None` for earth, terminals, other sheets and parts
/// without rows; else the anchor on the first row's centre line and whether the text is left-aligned there.
/// The usual spot (`label_anchor`) is kept when it is clear, so clean drawings do not change.
pub fn labels(p: &Project, sheet: u16, rows: &dyn Fn(usize, &Component) -> Vec<Row>) -> Vec<Option<(Pos2, bool)>> {
    let mut obs = Obstacles::new(p, sheet);
    p.components
        .iter()
        .enumerate()
        .map(|(ci, c)| {
            if c.sheet != sheet || matches!(c.kind, Kind::Ground | Kind::Terminal) {
                return None;
            }
            let rows: Vec<Row> = rows(ci, c).into_iter().filter(|r| r.chars > 0).collect();
            if rows.is_empty() {
                return None;
            }
            // Covering something counts most, then standing too tight, then the soft rows.
            let cost = |(a, left): (Pos2, bool)| {
                let one = |r: &Row| {
                    let q = row_rect(a, left, r);
                    if r.soft { obs.hits(q) } else { 10_000 * obs.hits(q) + 100 * obs.hits(q.expand((0.2 * r.size).max(1.0))) }
                };
                rows.iter().map(one).sum::<usize>()
            };
            let home = label_anchor(c);
            let mut best = (cost(home), home);
            if best.0 > 0 {
                for cand in candidates(c.bbox(), home, &rows) {
                    let n = cost(cand);
                    if n < best.0 {
                        best = (n, cand);
                    }
                    if n == 0 {
                        break;
                    }
                }
            }
            if best.0 >= 10_000 {
                // Last resort: any free patch beside the part. Further off, the label would seem to name another part.
                let bb = c.bbox();
                let hard: Vec<Row> = rows.iter().filter(|r| !r.soft).map(|r| Row { ..*r }).collect();
                let all = label_rect(Pos2::ZERO, true, &hard);
                let (size, origin) = (all.size() + vec2(2.0, 2.0), all.min - vec2(1.0, 1.0));
                if let Some(r) = obs.free_spot(size, bb, Rect::from_center_size(bb.center(), bb.size() + (size + vec2(NEAR, NEAR) * 0.7) * 2.0)) {
                    best = (0, (r.min - origin.to_vec2(), true));
                }
            }
            let (a, left) = best.1;
            rows.iter().for_each(|r| obs.add_rect(row_rect(a, left, r)));
            Some((a, left))
        })
        .collect()
}

/// After the usual spot: the same side shifted up and down, the other side, then above and below the part.
fn candidates(bb: Rect, home: (Pos2, bool), rows: &[Row]) -> Vec<(Pos2, bool)> {
    const SHIFTS: [f32; 13] = [0.0, -8.0, 8.0, -16.0, 16.0, -24.0, 24.0, -32.0, 32.0, -40.0, 40.0, -56.0, 56.0];
    let mut v = Vec::new();
    for left in [home.1, !home.1] {
        let x = if left { bb.max.x + 6.0 } else { bb.min.x - 6.0 };
        v.extend(SHIFTS.iter().map(|s| (pos2(x, home.0.y + s), left)));
    }
    let top = rows.iter().map(|r| r.dy - TEXT_H * r.size / 2.0).fold(f32::MAX, f32::min);
    // A soft row above the part would push the tag away from it.
    let bot = rows.iter().filter(|r| !r.soft).map(|r| r.dy + TEXT_H * r.size / 2.0).fold(f32::MIN, f32::max);
    for (y, left, x) in [(bb.min.y - 4.0 - bot, true, bb.min.x), (bb.max.y + 4.0 - top, true, bb.min.x), (bb.min.y - 4.0 - bot, false, bb.max.x), (bb.max.y + 4.0 - top, false, bb.max.x)] {
        v.push((pos2(x, y), left));
    }
    v
}

/// Earth symbols (component indices) that a wire on their sheet runs through: across or along the stem and bars
/// below the terminal. A wire that ends at the terminal or passes it sideways is fine (IEC 60617).
pub fn wires_through_earth(p: &Project) -> Vec<usize> {
    p.components
        .iter()
        .enumerate()
        .filter(|(_, c)| c.kind == Kind::Ground)
        .filter(|(_, c)| {
            let area = Rect::from_two_pos(c.xf(vec2(-12.0, 2.0)), c.xf(vec2(12.0, 21.0))).expand(-0.05);
            p.wires.iter().filter(|w| w.sheet == c.sheet).any(|w| w.pts().windows(2).any(|s| seg_hits(s[0], s[1], area)))
        })
        .map(|(ci, _)| ci)
        .collect()
}
