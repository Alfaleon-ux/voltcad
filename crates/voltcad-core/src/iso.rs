//! Isometric component studies: the model format (`assets/isometric/models/*.json`), a hidden-surface
//! scene builder and an SVG writer. Port of `design/isometric/engine.js`; the tests compare its output
//! with that renderer's SVGs. The app paints the same `Scene` with egui (`learning/iso.rs`).
//!
//! Units are millimetres: x = width (right), y = depth (toward the viewer), z = height (up).

use serde::Deserialize;
use std::fmt::Write;
use std::sync::{OnceLock, RwLock};

pub type V3 = [f64; 3];
pub type V2 = [f64; 2];

#[derive(Deserialize, Debug, Clone, Copy, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Axis {
    X,
    Y,
    Z,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(tag = "t", rename_all = "lowercase")]
pub enum Prim {
    /// A profile in the local (u, v) plane, extruded by `l` along the axis.
    Prism {
        ax: Axis,
        o: V3,
        pts: Vec<V2>,
        l: f64,
        #[serde(default)]
        smooth: bool,
        #[serde(default)]
        ghost: bool,
        #[serde(default)]
        fill: String,
    },
    Poly {
        pts: Vec<V3>,
        #[serde(default)]
        open: bool,
        #[serde(default)]
        nofill: bool,
        #[serde(default)]
        thin: bool,
        #[serde(default)]
        ghost: bool,
        #[serde(default)]
        fill: String,
    },
    Line {
        a: V3,
        b: V3,
        #[serde(default)]
        dash: bool,
        #[serde(default)]
        thin: bool,
        #[serde(default)]
        ghost: bool,
    },
    Text {
        o: V3,
        u: V3,
        v: V3,
        str: String,
        size: f64,
        #[serde(default)]
        anchor: String,
        #[serde(default)]
        fill: String,
    },
}

#[derive(Deserialize, Debug, Clone)]
pub struct Callout {
    pub at: V3,
    pub text: Vec<String>,
}

#[derive(Deserialize, Debug, Clone)]
#[serde(rename_all = "camelCase")]
pub struct Part {
    pub id: String,
    pub name: String,
    pub prims: Vec<Prim>,
    #[serde(default)]
    pub explode: Option<V3>,
    /// Distance the part travels before it has left the housing (it stays behind the walls until then).
    #[serde(default)]
    pub clear: f64,
    #[serde(default)]
    pub bias: f64,
    /// Hidden inside the housing until the view is exploded.
    #[serde(default)]
    pub inner: bool,
    #[serde(default)]
    pub anchor: Option<V3>,
    #[serde(default)]
    pub no_axis: bool,
    #[serde(default)]
    pub callouts: Vec<Callout>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Datasheet {
    #[serde(rename = "ref")]
    pub reference: String,
    pub family: String,
    #[serde(rename = "type")]
    pub typ: String,
    pub specs: Vec<[String; 2]>,
    pub sources: Vec<[String; 2]>,
}

#[derive(Deserialize, Debug, Clone)]
pub struct Model {
    pub id: String,
    pub title: String,
    pub designator: String,
    pub scale: f64,
    pub parts: Vec<Part>,
    pub datasheet: Datasheet,
}

impl Model {
    /// "TeSys Deca LC1D09 — 3P contactor 9 A" → "3P contactor 9 A".
    pub fn short(&self) -> &str {
        self.title.split(" — ").nth(1).unwrap_or(&self.title)
    }
}

/// Largest model file and most primitives a pack may bring.
pub const MAX_BYTES: usize = 2 * 1024 * 1024;
pub const MAX_PRIMS: usize = 2000;
const MAX_TEXT: usize = 200;

/// Parse and check one model (packs come from outside, so nothing in it is trusted).
pub fn parse(text: &str) -> Result<Model, String> {
    if text.len() > MAX_BYTES {
        return Err("the model is larger than 2 MB".into());
    }
    let m: Model = serde_json::from_str(text).map_err(|e| format!("not a component model: {e}"))?;
    let id = |s: &str| !s.is_empty() && s.len() <= 64 && s.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c));
    if !id(&m.id) {
        return Err("the model has no valid id (letters, digits, . _ -)".into());
    }
    let fail = |why: &str| Err(format!("{}: {why}", m.id));
    if m.parts.is_empty() {
        return fail("no parts");
    }
    if m.parts.iter().map(|p| p.prims.len()).sum::<usize>() > MAX_PRIMS {
        return fail("more than 2000 primitives");
    }
    let mut seen = std::collections::HashSet::new();
    let mut nums = vec![m.scale];
    let mut texts: Vec<&str> = vec![&m.title, &m.designator, &m.datasheet.reference, &m.datasheet.family, &m.datasheet.typ];
    texts.extend(m.datasheet.specs.iter().chain(&m.datasheet.sources).flatten().map(String::as_str));
    for p in &m.parts {
        if !id(&p.id) || !seen.insert(&p.id) {
            return fail(&format!("part id \"{}\" is invalid or used twice", p.id));
        }
        texts.push(&p.name);
        nums.extend([p.clear, p.bias]);
        nums.extend(p.explode.iter().chain(&p.anchor).flatten());
        for c in &p.callouts {
            nums.extend(c.at);
            texts.extend(c.text.iter().map(String::as_str));
            if c.text.is_empty() {
                return fail("a callout has no text");
            }
        }
        for q in &p.prims {
            match q {
                Prim::Prism { o, pts, l, .. } => {
                    nums.extend(o);
                    nums.extend(pts.iter().flatten());
                    nums.push(*l);
                    if pts.len() < 3 {
                        return fail("a prism profile needs 3 or more points");
                    }
                }
                Prim::Poly { pts, .. } => {
                    nums.extend(pts.iter().flatten());
                    if pts.len() < 2 {
                        return fail("a polygon needs 2 or more points");
                    }
                }
                Prim::Line { a, b, .. } => nums.extend(a.iter().chain(b)),
                Prim::Text { o, u, v, str, size, .. } => {
                    nums.extend(o.iter().chain(u).chain(v));
                    nums.push(*size);
                    texts.push(str);
                }
            }
        }
    }
    if nums.iter().any(|n| !n.is_finite() || n.abs() > 1e5) || m.scale <= 0.0 {
        return fail("a number is out of range");
    }
    if texts.iter().any(|t| t.chars().count() > MAX_TEXT) {
        return fail("a text is longer than 200 characters");
    }
    // Sources open in the browser.
    if m.datasheet.sources.iter().any(|s| !s[1].starts_with("https://")) {
        return fail("a source link is not https");
    }
    Ok(m)
}

const BUILTIN: [&str; 6] = [
    include_str!("../../../assets/isometric/models/schneider-lc1d09.json"),
    include_str!("../../../assets/isometric/models/schneider-ic60n-c16.json"),
    include_str!("../../../assets/isometric/models/schneider-lrd10.json"),
    include_str!("../../../assets/isometric/models/schneider-gv2me10.json"),
    include_str!("../../../assets/isometric/models/schneider-xb5aa31.json"),
    include_str!("../../../assets/isometric/models/schneider-xb5as8445.json"),
];

/// Models from installed packs; append-only, so an index into `models()` stays valid.
static EXTRA: RwLock<Vec<&'static Model>> = RwLock::new(Vec::new());

/// Built-in studies first, then those from installed packs.
pub fn models() -> Vec<&'static Model> {
    static M: OnceLock<Vec<Model>> = OnceLock::new();
    // Compiled in, so a parse failure is caught by the tests below.
    let mut v: Vec<&'static Model> = M.get_or_init(|| BUILTIN.iter().filter_map(|t| parse(t).ok()).collect()).iter().collect();
    v.extend(EXTRA.read().unwrap_or_else(|e| e.into_inner()).iter());
    v
}

/// Add an installed pack's models; an id that already exists is kept as it is.
pub(crate) fn register(list: Vec<Model>) {
    for m in list {
        if find(&m.id).is_none() {
            EXTRA.write().unwrap_or_else(|e| e.into_inner()).push(Box::leak(Box::new(m)));
        }
    }
}

pub fn find(id: &str) -> Option<usize> {
    models().iter().position(|m| m.id == id)
}

/// The study for a schematic symbol: built-in parts here, library symbols through their `iso_model`.
pub fn model_for(k: crate::components::Kind) -> Option<usize> {
    use crate::components::Kind::*;
    find(match k {
        ContactorCoil | MainContacts | AuxNO | AuxNC => "schneider-lc1d09",
        Overload | OverloadNC | OverloadNO => "schneider-lrd10",
        Mcb => "schneider-ic60n-c16",
        Mccb => "schneider-gv2me10",
        PushNO => "schneider-xb5aa31",
        EStop => "schneider-xb5as8445",
        _ => k.lib()?.iso_model,
    })
}

// ---------------------------------------------------------------- Geometry

fn add(a: V3, b: V3) -> V3 {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
fn mul(a: V3, k: f64) -> V3 {
    [a[0] * k, a[1] * k, a[2] * k]
}
/// Along the view vector (1, 1, 1): larger is nearer to the viewer.
fn toward(a: V3) -> f64 {
    a[0] + a[1] + a[2]
}

/// Isometric projection seen from (+x, +y, +z); screen y points down.
pub fn proj(p: V3, s: f64) -> V2 {
    [(p[0] - p[1]) * (std::f64::consts::PI / 6.0).cos() * s, ((p[0] + p[1]) * 0.5 - p[2]) * s]
}

/// 0..1 slider position → eased explode amount (cubic in-out).
pub fn ease(x: f64) -> f64 {
    if x < 0.5 { 4.0 * x * x * x } else { 1.0 - (-2.0 * x + 2.0).powi(3) / 2.0 }
}

struct PrismGeo {
    /// Back and front cap outlines.
    b: Vec<V3>,
    f: Vec<V3>,
    /// One flag per side i (from point i to i + 1).
    vis: Vec<bool>,
}

impl PrismGeo {
    fn new(ax: Axis, o: V3, pts: &[V2], l: f64) -> Self {
        // Local frames with u × v = n.
        let (u, v, n): (V3, V3, V3) = match ax {
            Axis::X => ([0., 1., 0.], [0., 0., 1.], [1., 0., 0.]),
            Axis::Y => ([0., 0., 1.], [1., 0., 0.], [0., 1., 0.]),
            Axis::Z => ([1., 0., 0.], [0., 1., 0.], [0., 0., 1.]),
        };
        let k = pts.len();
        let mut pts = pts.to_vec();
        let area: f64 = (0..k).map(|i| pts[i][0] * pts[(i + 1) % k][1] - pts[(i + 1) % k][0] * pts[i][1]).sum();
        if area < 0.0 {
            pts.reverse();
        }
        let at = |q: &V2, w: f64| add(o, add(add(mul(u, q[0]), mul(v, q[1])), mul(n, w)));
        let vis = (0..k)
            .map(|i| {
                let (a, c) = (pts[i], pts[(i + 1) % k]);
                toward(add(mul(u, c[1] - a[1]), mul(v, -(c[0] - a[0])))) > 1e-9
            })
            .collect();
        Self { b: pts.iter().map(|q| at(q, 0.0)).collect(), f: pts.iter().map(|q| at(q, l)).collect(), vis }
    }

    fn side(&self, i: usize) -> [V3; 4] {
        let j = (i + 1) % self.b.len();
        [self.b[i], self.b[j], self.f[j], self.f[i]]
    }
}

/// How a path is painted; the names are the SVG classes of the reference renderer.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Class {
    /// Background-filled face with a line around it.
    Face,
    /// The same, filled with the line colour.
    FaceSolid,
    /// Background fill without an outline (facets of a smooth body).
    Facet,
    FacetSolid,
    Edge,
    Dash,
    Ghost,
    Axis,
}

impl Class {
    fn css(self) -> &'static str {
        match self {
            Class::Face => "f",
            Class::FaceSolid => "fw",
            Class::Facet => "fs",
            Class::FacetSolid => "fws",
            Class::Edge => "e",
            Class::Dash => "d",
            Class::Ghost => "g",
            Class::Axis => "ax",
        }
    }
    pub fn filled(self) -> bool {
        matches!(self, Class::Face | Class::FaceSolid | Class::Facet | Class::FacetSolid)
    }
}

#[derive(Clone, Debug)]
pub enum Draw {
    Path { class: Class, thin: bool, closed: bool, pts: Vec<V2> },
    /// Text on a face: `m` maps text units (y down, baseline at 0) to the screen, as an SVG matrix.
    Text { knockout: bool, m: [f64; 6], size: f64, anchor: String, text: String },
}

/// One exploded state, ready to paint back to front.
#[derive(Clone, Debug)]
pub struct Scene {
    pub axes: Vec<Draw>,
    /// (part index, its drawing).
    pub parts: Vec<(usize, Vec<Draw>)>,
}

fn path(class: Class, thin: bool, closed: bool, pts: &[V3], s: f64) -> Draw {
    Draw::Path { class, thin, closed, pts: pts.iter().map(|p| proj(*p, s)).collect() }
}

fn draw_prim(q: &Prim, off: V3, s: f64, out: &mut Vec<Draw>) {
    match q {
        Prim::Prism { ax, o, pts, l, smooth, ghost, fill } => {
            let g = PrismGeo::new(*ax, add(*o, off), pts, *l);
            let n = g.b.len();
            let edge = |a: V3, b: V3, class| path(class, false, false, &[a, b], s);
            if *ghost {
                for i in 0..n {
                    let q = g.side(i);
                    out.push(edge(q[0], q[1], Class::Ghost));
                    out.push(edge(q[3], q[2], Class::Ghost));
                }
                if !smooth {
                    out.extend((0..n).map(|i| edge(g.b[i], g.f[i], Class::Ghost)));
                }
                return;
            }
            let solid = fill == "w";
            let face = if solid { Class::FaceSolid } else { Class::Face };
            // Every axis points toward the viewer, so the front cap is always the visible one.
            if *smooth {
                let facet = if solid { Class::FacetSolid } else { Class::Facet };
                let vis: Vec<usize> = (0..n).filter(|&i| g.vis[i]).collect();
                out.extend(vis.iter().map(|&i| path(facet, false, true, &g.side(i), s)));
                out.extend(vis.iter().map(|&i| edge(g.side(i)[0], g.side(i)[1], Class::Edge)));
                // Silhouettes: where neighbouring sides flip between hidden and visible.
                out.extend((0..n).filter(|&i| g.vis[(i + n - 1) % n] != g.vis[i]).map(|i| edge(g.b[i], g.f[i], Class::Edge)));
            } else {
                let mut faces: Vec<[V3; 4]> = (0..n).filter(|&i| g.vis[i]).map(|i| g.side(i)).collect();
                let depth = |q: &[V3; 4]| q.iter().map(|p| toward(*p)).sum::<f64>() / 4.0;
                faces.sort_by(|a, b| depth(a).total_cmp(&depth(b)));
                out.extend(faces.iter().map(|q| path(face, false, true, q, s)));
            }
            out.push(path(face, false, true, &g.f, s));
        }
        Prim::Poly { pts, open, nofill, thin, ghost, fill } => {
            let class = match (*ghost, *nofill, fill == "w") {
                (true, ..) => Class::Ghost,
                (_, true, _) => Class::Edge,
                (_, _, true) => Class::FaceSolid,
                _ => Class::Face,
            };
            let p: Vec<V3> = pts.iter().map(|q| add(*q, off)).collect();
            out.push(path(class, *thin, !open, &p, s));
        }
        Prim::Line { a, b, dash, thin, ghost } => {
            let class = if *dash { Class::Dash } else if *ghost { Class::Ghost } else { Class::Edge };
            out.push(path(class, *thin, false, &[add(*a, off), add(*b, off)], s));
        }
        Prim::Text { o, u, v, str, size, anchor, fill } => {
            let (o, pu, pv) = (proj(add(*o, off), s), proj(*u, s), proj(*v, s));
            out.push(Draw::Text { knockout: fill == "k", m: [pu[0], pu[1], -pv[0], -pv[1], o[0], o[1]], size: *size, anchor: if anchor.is_empty() { "middle".into() } else { anchor.clone() }, text: str.clone() });
        }
    }
}

fn offset(p: &Part, t: f64) -> V3 {
    mul(p.explode.unwrap_or_default(), t)
}

/// Painter's key: parts with a larger key are nearer and drawn later.
fn key(p: &Part, t: f64, idx: usize) -> f64 {
    let e = p.explode.unwrap_or_default();
    let l = (e[0] * e[0] + e[1] * e[1] + e[2] * e[2]).sqrt();
    let travel = if l > 0.0 { (l * t - p.clear).max(0.0) / l } else { 0.0 };
    p.bias + toward(mul(e, travel)) + idx as f64 * 1e-3
}

/// Part indices back to front.
pub fn order(m: &Model, t: f64) -> Vec<usize> {
    let mut v: Vec<usize> = (0..m.parts.len()).collect();
    v.sort_by(|&a, &b| key(&m.parts[a], t, a).total_cmp(&key(&m.parts[b], t, b)));
    v
}

/// Project a model at explode amount `t` (already eased) and `s` pixels per millimetre.
pub fn scene(m: &Model, t: f64, s: f64) -> Scene {
    let axes = if t > 0.001 {
        m.parts.iter().filter(|p| p.explode.is_some() && !p.no_axis).filter_map(|p| p.anchor.map(|a| path(Class::Axis, false, false, &[a, add(a, offset(p, t))], s))).collect()
    } else {
        Vec::new()
    };
    let parts = order(m, t)
        .into_iter()
        .map(|i| {
            let mut out = Vec::new();
            m.parts[i].prims.iter().for_each(|q| draw_prim(q, offset(&m.parts[i], t), s, &mut out));
            (i, out)
        })
        .collect();
    Scene { axes, parts }
}

impl Scene {
    /// The topmost part under a point in scene coordinates.
    pub fn hit(&self, q: V2) -> Option<usize> {
        self.parts.iter().rev().find(|(_, d)| d.iter().any(|d| matches!(d, Draw::Path { class, pts, .. } if class.filled() && inside(pts, q)))).map(|(i, _)| *i)
    }
}

fn inside(pts: &[V2], q: V2) -> bool {
    let mut c = false;
    for (i, a) in pts.iter().enumerate() {
        let b = pts[(i + pts.len() - 1) % pts.len()];
        if (a[1] > q[1]) != (b[1] > q[1]) && q[0] < (b[0] - a[0]) * (q[1] - a[1]) / (b[1] - a[1]) + a[0] {
            c = !c;
        }
    }
    c
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min: V2,
    pub max: V2,
}

/// Screen bounds over several explode amounts, so a view fitted to them never jumps while animating.
pub fn bounds(m: &Model, s: f64, ts: &[f64]) -> Bounds {
    let mut b = Bounds { min: [1e9; 2], max: [-1e9; 2] };
    for &t in ts {
        for p in &m.parts {
            for q in &p.prims {
                let pts = match q {
                    Prim::Prism { ax, o, pts, l, .. } => {
                        let mut g = PrismGeo::new(*ax, *o, pts, *l);
                        g.b.append(&mut g.f);
                        g.b
                    }
                    Prim::Poly { pts, .. } => pts.clone(),
                    Prim::Line { a, b, .. } => vec![*a, *b],
                    Prim::Text { o, .. } => vec![*o],
                };
                for r in pts.into_iter().map(|q| proj(add(q, offset(p, t)), s)) {
                    for k in 0..2 {
                        b.min[k] = b.min[k].min(r[k]);
                        b.max[k] = b.max[k].max(r[k]);
                    }
                }
            }
        }
    }
    b
}

/// A placed callout: text column on one side, leader to `p`.
#[derive(Clone, Debug)]
pub struct Label {
    pub part: usize,
    pub lines: Vec<String>,
    pub p: V2,
    pub left: bool,
    pub x: f64,
    /// Baseline of the first line.
    pub y: f64,
}

pub const LINE_H: f64 = 12.5;

impl Label {
    /// The leader: a short horizontal tick beside the text, then straight to the point.
    pub fn leader(&self) -> [V2; 3] {
        let ty = self.y + (self.lines.len() - 1) as f64 * LINE_H / 2.0 - 3.5;
        let d = if self.left { 1.0 } else { -1.0 };
        [[self.x + 4.0 * d, ty], [self.x + 14.0 * d, ty], self.p]
    }
}

/// Callouts in two columns beside `bb`, stacked so they never overlap. Inner parts appear from t = 0.55.
pub fn callouts(m: &Model, t: f64, s: f64, bb: Bounds, gap: f64) -> Vec<Label> {
    let cx = (bb.min[0] + bb.max[0]) / 2.0;
    let mut items = Vec::new();
    for (i, part) in m.parts.iter().enumerate().filter(|(_, p)| !p.inner || t >= 0.55) {
        for c in &part.callouts {
            let p = proj(add(c.at, offset(part, t)), s);
            let left = p[0] < cx;
            items.push(Label { part: i, lines: c.text.clone(), p, left, x: if left { bb.min[0] - gap } else { bb.max[0] + gap }, y: 0.0 });
        }
    }
    for left in [true, false] {
        const PAD: f64 = 9.0;
        let mut v: Vec<&mut Label> = items.iter_mut().filter(|i| i.left == left).collect();
        v.sort_by(|a, b| a.p[1].total_cmp(&b.p[1]));
        let h = |l: &Label| l.lines.len() as f64 * LINE_H;
        let mut y = f64::MIN;
        for it in v.iter_mut() {
            it.y = (it.p[1] - h(it) / 2.0 + LINE_H * 0.75).max(y);
            y = it.y + h(it) + PAD;
        }
        // Shift the group up when it runs past the bottom of the drawing.
        let over = v.last().map_or(0.0, |l| l.y + h(l)) - (bb.max[1] + 10.0);
        if over > 0.0 {
            let mut floor = bb.min[1] - 10.0;
            for it in v.iter_mut() {
                it.y = floor.max(it.y - over);
                floor = it.y + h(it) + PAD;
            }
        }
    }
    items
}

/// Ear clipping for a simple polygon (caps may be concave). Returns index triples.
pub fn triangulate(p: &[V2]) -> Vec<[usize; 3]> {
    let cross = |a: V2, b: V2, c: V2| (b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0]);
    let mut idx: Vec<usize> = (0..p.len()).collect();
    let area: f64 = (0..p.len()).map(|i| p[i][0] * p[(i + 1) % p.len()][1] - p[(i + 1) % p.len()][0] * p[i][1]).sum();
    if area < 0.0 {
        idx.reverse();
    }
    let mut out = Vec::new();
    while idx.len() > 3 {
        let n = idx.len();
        let ear = (0..n).find(|&i| {
            let t = [idx[(i + n - 1) % n], idx[i], idx[(i + 1) % n]];
            let [a, b, c] = t.map(|k| p[k]);
            cross(a, b, c) > 0.0 && idx.iter().filter(|k| !t.contains(k)).all(|&k| !(cross(a, b, p[k]) >= 0.0 && cross(b, c, p[k]) >= 0.0 && cross(c, a, p[k]) >= 0.0))
        });
        // No ear only happens for collinear or degenerate outlines: drop a point and go on.
        let i = ear.unwrap_or(0);
        if ear.is_some() {
            out.push([idx[(i + n - 1) % n], idx[i], idx[(i + 1) % n]]);
        }
        idx.remove(i);
    }
    if let [a, b, c] = idx[..] {
        out.push([a, b, c]);
    }
    out
}

pub fn convex(p: &[V2]) -> bool {
    let n = p.len();
    let turns = (0..n).map(|i| {
        let (a, b, c) = (p[i], p[(i + 1) % n], p[(i + 2) % n]);
        (b[0] - a[0]) * (c[1] - b[1]) - (b[1] - a[1]) * (c[0] - b[0])
    });
    let (mut pos, mut neg) = (false, false);
    for t in turns {
        pos |= t > 1e-6;
        neg |= t < -1e-6;
    }
    !(pos && neg)
}

// ---------------------------------------------------------------- SVG

/// Rounded to 1/100 like the reference renderer (halves go up).
fn f2(n: f64) -> f64 {
    (n * 100.0 + 0.5).floor() / 100.0 + 0.0
}

fn esc(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;")
}

fn svg_points(pts: &[V2]) -> String {
    pts.iter().map(|q| format!("{},{}", f2(q[0]), f2(q[1]))).collect::<Vec<_>>().join(" ")
}

fn svg_draw(out: &mut String, d: &Draw) {
    let _ = match d {
        Draw::Path { class, thin, closed, pts } => {
            let tag = if *closed { "polygon" } else { "polyline" };
            write!(out, r#"<{tag} class="{}{}" points="{}"/>"#, class.css(), if *thin { " t" } else { "" }, svg_points(pts))
        }
        Draw::Text { knockout, m, size, anchor, text } => {
            let m = m.map(|x| f2(x).to_string()).join(" ");
            write!(out, r#"<text class="{}" transform="matrix({m})" font-size="{size}" text-anchor="{}">{}</text>"#, if *knockout { "tk" } else { "tx" }, esc(anchor).replace('"', ""), esc(text))
        }
    };
}

pub struct SvgOpts<'a> {
    pub callouts: bool,
    pub axes: bool,
    pub bg: &'a str,
    pub fg: &'a str,
    /// Explode amounts the picture is framed for.
    pub frame: &'a [f64],
}

impl Default for SvgOpts<'_> {
    fn default() -> Self {
        Self { callouts: true, axes: true, bg: "#0a0a0a", fg: "#f2f2f2", frame: &[0.0, 1.0] }
    }
}

/// A standalone SVG of the model at explode amount `t`, laid out like the reference renderer's.
pub fn svg(m: &Model, t: f64, o: &SvgOpts) -> String {
    const PAD: f64 = 24.0;
    const GAP: f64 = 34.0;
    let s = m.scale;
    let sc = scene(m, t, s);
    let bb = bounds(m, s, o.frame);
    let mut body = String::new();
    if o.axes {
        sc.axes.iter().for_each(|d| svg_draw(&mut body, d));
    }
    for (i, draws) in &sc.parts {
        let _ = write!(body, r#"<g class="part" data-part="{}">"#, m.parts[*i].id);
        draws.iter().for_each(|d| svg_draw(&mut body, d));
        body += "</g>";
    }
    let mut room = [0.0f64; 2];
    if o.callouts {
        for l in callouts(m, t, s, bb, GAP) {
            let w = l.lines.iter().map(|x| x.encode_utf16().count()).max().unwrap_or(0) as f64 * 6.4;
            let side = &mut room[usize::from(!l.left)];
            *side = side.max(w);
            let (px, py) = (f2(l.p[0]), f2(l.p[1]));
            let _ = write!(body, r#"<g class="callout" data-part="{}"><polyline class="co" points="{}"/><circle class="cd" cx="{px}" cy="{py}" r="1.8"/>"#, m.parts[l.part].id, svg_points(&l.leader()));
            for (k, line) in l.lines.iter().enumerate() {
                let _ = write!(body, r#"<text class="cl{}" x="{}" y="{}" text-anchor="{}">{}</text>"#, if k == 0 { " h" } else { "" }, f2(l.x), f2(l.y + k as f64 * LINE_H), if l.left { "end" } else { "start" }, esc(line));
            }
            body += "</g>";
        }
        room = room.map(|w| w + GAP);
    }
    let (x0, y0) = (bb.min[0] - PAD - room[0], bb.min[1] - PAD);
    let (w, h) = (bb.max[0] + PAD + room[1] - x0, bb.max[1] + PAD - y0);
    let (bg, fg, sw) = (o.bg, o.fg, 1.15);
    let font = "'JetBrains Mono','SF Mono',Menlo,Consolas,monospace";
    let k = |f: f64| f2(sw * f);
    let style = format!(
        ".f{{fill:{bg};stroke:{fg};stroke-width:{sw};stroke-linejoin:round}}.fw{{fill:{fg};stroke:{fg};stroke-width:{sw};stroke-linejoin:round}}\
.fs{{fill:{bg};stroke:{bg};stroke-width:{a}}}.fws{{fill:{fg};stroke:{fg};stroke-width:{a}}}\
.e{{fill:none;stroke:{fg};stroke-width:{sw};stroke-linecap:round;stroke-linejoin:round}}.t{{stroke-width:{b}}}\
.d{{fill:none;stroke:{fg};stroke-width:{c};stroke-dasharray:{} {d}}}.g{{fill:none;stroke:{fg};stroke-width:{c};stroke-dasharray:{d} {d};opacity:.55}}\
.tx{{fill:{fg};font-family:{font};font-weight:500}}.tk{{fill:{bg};font-family:{font};font-weight:600}}\
.ax{{fill:none;stroke:{fg};stroke-width:{b};stroke-dasharray:{} {e} {} {e};opacity:.5}}\
.co{{fill:none;stroke:{fg};stroke-width:{}}}.cd{{fill:{fg}}}.cl{{fill:{fg};font-family:{font};font-size:10.5px;letter-spacing:.4px}}.cl.h{{font-weight:700}}",
        k(5.0), k(8.0), k(1.5), k(0.8), a = k(0.9), b = k(0.6), c = k(0.7), d = k(3.0), e = k(2.5)
    );
    let view = format!("{} {} {} {}", f2(x0), f2(y0), f2(w), f2(h));
    format!(
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{view}" width="{}" height="{}"><style>{style}</style><rect x="{}" y="{}" width="{}" height="{}" fill="{bg}"/>{body}</svg>"#,
        (w + 0.5).floor(), (h + 0.5).floor(), f2(x0), f2(y0), f2(w), f2(h)
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn near(a: V2, b: V2) -> bool {
        (a[0] - b[0]).abs() < 1e-9 && (a[1] - b[1]).abs() < 1e-9
    }

    fn draws(json: &str) -> Vec<Draw> {
        let mut out = Vec::new();
        draw_prim(&serde_json::from_str(json).unwrap(), [0.0; 3], 1.0, &mut out);
        out
    }

    fn count(d: &[Draw], c: Class) -> usize {
        d.iter().filter(|d| matches!(d, Draw::Path { class, .. } if *class == c)).count()
    }

    #[test]
    fn projection_of_the_axes() {
        let c = 3f64.sqrt() / 2.0;
        assert!(near(proj([1., 0., 0.], 1.0), [c, 0.5]));
        assert!(near(proj([0., 1., 0.], 1.0), [-c, 0.5]));
        assert!(near(proj([0., 0., 1.], 1.0), [0.0, -1.0]));
        assert!((ease(0.0), ease(0.5), ease(1.0)) == (0.0, 0.5, 1.0));
    }

    #[test]
    fn culling_shows_three_faces_of_a_box_in_either_winding() {
        for pts in ["[[0,0],[1,0],[1,1],[0,1]]", "[[0,0],[0,1],[1,1],[1,0]]"] {
            for ax in ["x", "y", "z"] {
                let d = draws(&format!(r#"{{"t":"prism","ax":"{ax}","o":[0,0,0],"pts":{pts},"l":1}}"#));
                assert_eq!((d.len(), count(&d, Class::Face)), (3, 3));
            }
        }
    }

    #[test]
    fn smooth_cylinder_has_one_cap_and_two_silhouettes() {
        let pts: Vec<V2> = (0..32).map(|k| f64::from(k) / 32.0 * std::f64::consts::TAU).map(|a| [a.cos(), a.sin()]).collect();
        let d = draws(&serde_json::json!({"t": "prism", "ax": "y", "o": [0, 0, 0], "pts": pts, "l": 5, "smooth": true}).to_string());
        assert_eq!(count(&d, Class::Face), 1, "one cap");
        assert_eq!(count(&d, Class::Edge) - count(&d, Class::Facet), 2, "two silhouettes beside the hidden cap's arc");
    }

    #[test]
    fn ear_clipping_covers_a_concave_outline() {
        let l = [[0., 0.], [4., 0.], [4., 1.], [1., 1.], [1., 4.], [0., 4.]];
        for p in [l.to_vec(), l.iter().rev().copied().collect::<Vec<V2>>()] {
            assert!(!convex(&p));
            let area: f64 = triangulate(&p).iter().map(|t| {
                let [a, b, c] = t.map(|k| p[k]);
                ((b[0] - a[0]) * (c[1] - a[1]) - (b[1] - a[1]) * (c[0] - a[0])).abs() / 2.0
            }).sum();
            assert!((area - 7.0).abs() < 1e-9, "{area}");
        }
    }

    /// The drawing itself: after the style block, before the reference files' content-credentials tag.
    fn body(svg: &str) -> &str {
        let b = svg.split_once("</style>").map_or("", |x| x.1);
        b.split_once("<metadata").or(b.split_once("</svg")).map_or(b, |x| x.0)
    }

    #[test]
    fn drawings_match_the_reference_renderer() {
        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/isometric/svg");
        for m in BUILTIN.map(|t| parse(t).unwrap()) {
            let m = &m;
            for (t, name) in [(0.0, "assembled"), (1.0, "exploded")] {
                let want = std::fs::read_to_string(dir.join(format!("{}-{name}.svg", m.id))).unwrap();
                let got = svg(m, t, &SvgOpts { frame: &[t], ..Default::default() });
                let ids = |s: &str| s.split(r#"<g class="part" data-part=""#).skip(1).map(|x| x.split('"').next().unwrap_or("").to_string()).collect::<Vec<_>>();
                assert_eq!(ids(&got), ids(&want), "{} {name}: part order", m.id);
                for (k, (a, b)) in body(&got).split('>').zip(body(&want).split('>')).enumerate() {
                    assert_eq!(a, b, "{} {name}: element {k}", m.id);
                }
                assert_eq!(body(&got).len(), body(&want).len(), "{} {name}", m.id);
            }
        }
    }

    #[test]
    fn callouts_are_finite_and_never_overlap() {
        for m in models() {
            let bb = bounds(m, 2.0, &[0.0, 1.0]);
            for t in [0.0, 0.6, 1.0] {
                let l = callouts(m, t, 2.0, bb, 34.0);
                assert!(l.iter().all(|l| l.p.iter().all(|x| x.is_finite()) && l.y.is_finite()));
                for (i, a) in l.iter().enumerate() {
                    for b in &l[i + 1..] {
                        let apart = a.y + a.lines.len() as f64 * LINE_H <= b.y || b.y + b.lines.len() as f64 * LINE_H <= a.y;
                        assert!(a.left != b.left || apart, "{} t={t}: {:?} over {:?}", m.id, a.lines, b.lines);
                    }
                }
            }
        }
    }

    #[test]
    fn hit_testing_finds_the_front_part() {
        let m = models()[find("schneider-lc1d09").unwrap()];
        for t in [0.0, 1.0] {
            let cover = m.parts.iter().position(|p| p.id == "cover").unwrap();
            let a = m.parts[cover].anchor.unwrap();
            assert_eq!(scene(m, t, 2.0).hit(proj(add(a, offset(&m.parts[cover], t)), 2.0)), Some(cover));
        }
        assert_eq!(scene(m, 0.0, 2.0).hit([1e4, 1e4]), None);
    }

    #[test]
    fn untrusted_models_are_checked() {
        let good: serde_json::Value = serde_json::from_str(BUILTIN[0]).unwrap();
        let err = |edit: &dyn Fn(&mut serde_json::Value)| {
            let mut v = good.clone();
            edit(&mut v);
            parse(&v.to_string()).unwrap_err()
        };
        assert!(err(&|v| v["parts"][1]["id"] = v["parts"][0]["id"].clone()).contains("used twice"));
        assert!(err(&|v| v["title"] = "x".repeat(201).into()).contains("200 characters"));
        assert!(err(&|v| v["scale"] = 1e9.into()).contains("out of range"));
        assert!(err(&|v| v["datasheet"]["sources"][0][1] = "file:///etc/passwd".into()).contains("https"));
        assert!(err(&|v| v["id"] = "../x".into()).contains("valid id"));
        let prim = good["parts"][0]["prims"][0].clone();
        assert!(err(&|v| v["parts"][0]["prims"] = vec![prim.clone(); MAX_PRIMS + 1].into()).contains("2000"));
        assert!(parse(&" ".repeat(MAX_BYTES + 1)).unwrap_err().contains("2 MB"));
    }
}
