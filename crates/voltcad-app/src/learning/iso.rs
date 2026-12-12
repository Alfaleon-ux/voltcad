//! Paints `voltcad_core::iso` scenes with egui: faces, edges, skewed text decals, callouts, and hit-testing.

use crate::theme::*;
use egui::epaint::{Mesh, Vertex};
use egui::{pos2, vec2, Align2, Color32, FontId, Painter, Pos2, Rect, Shape, Stroke, Vec2};
use std::sync::Arc;
use voltcad_core::iso::{self, Class, Draw, Label, Model, Scene};

/// The last projected scene, at 1 px per mm (painting scales it).
#[derive(Default)]
pub struct Cache {
    last: Option<(usize, u32, Arc<Scene>)>,
}

impl Cache {
    /// The scene at slider position `t`, quantised to 1/120, and the eased amount it was built for.
    fn scene(&mut self, k: usize, m: &Model, t: f32) -> (Arc<Scene>, f64) {
        let q = (t.clamp(0.0, 1.0) * 120.0).round() as u32;
        let eased = iso::ease(f64::from(q) / 120.0);
        if let Some((a, b, s)) = &self.last
            && (*a, *b) == (k, q) {
                return (s.clone(), eased);
            }
        let s = Arc::new(iso::scene(m, eased, 1.0));
        self.last = Some((k, q, s.clone()));
        (s, eased)
    }
}

pub struct Look {
    pub callouts: bool,
    pub axes: bool,
    /// Highlight every part with this part's name; the rest is dimmed.
    pub hl: Option<usize>,
}

const FONT: f32 = T_CAPTION;
const GAP: f64 = 26.0;
const PAD: f32 = 12.0;

/// Widest callout line on each side over the whole animation, in characters.
fn columns(m: &Model) -> [usize; 2] {
    let bb = iso::bounds(m, 1.0, &[0.0, 1.0]);
    let mut w = [0; 2];
    for l in [0.0, 1.0].into_iter().flat_map(|t| iso::callouts(m, t, 1.0, bb, 0.0)) {
        let n = l.lines.iter().map(|s| s.chars().count()).max().unwrap_or(0);
        w[usize::from(!l.left)] = w[usize::from(!l.left)].max(n);
    }
    w
}

/// Scale and origin that fit the model at both ends of the animation, so it never jumps.
fn fit(m: &Model, rect: Rect, cw: f32, callouts: bool) -> (f32, Vec2) {
    let bb = iso::bounds(m, 1.0, &[0.0, 1.0]);
    let side = columns(m).map(|n| if callouts && n > 0 { n as f32 * cw + GAP as f32 } else { 0.0 });
    let size = vec2((bb.max[0] - bb.min[0]) as f32, (bb.max[1] - bb.min[1]) as f32);
    let room = rect.shrink(PAD);
    let s = ((room.width() - side[0] - side[1]) / size.x).min(room.height() / size.y).max(0.1);
    let mid = pos2((room.left() + side[0] + room.right() - side[1]) / 2.0, room.center().y);
    (s, mid - pos2((bb.min[0] + bb.max[0]) as f32 / 2.0, (bb.min[1] + bb.max[1]) as f32 / 2.0) * s)
}

/// Draw model `k` at slider position `t`. Returns the part under the pointer.
pub fn show(p: &Painter, rect: Rect, cache: &mut Cache, k: usize, t: f32, look: &Look, pointer: Option<Pos2>) -> Option<usize> {
    let m = *iso::models().get(k)?;
    let (scene, eased) = cache.scene(k, m, t);
    let font = FontId::monospace(FONT);
    let cw = p.ctx().fonts_mut(|f| f.glyph_width(&font, 'M'));
    let (s, origin) = fit(m, rect, cw, look.callouts);
    let at = |q: &[f64; 2]| pos2(q[0] as f32 * s, q[1] as f32 * s) + origin;
    let w = 1.15 * (s / m.scale as f32).clamp(0.6, 1.3);
    let (fill, line) = (iso_fill(), iso_line());
    let name = look.hl.and_then(|h| m.parts.get(h)).map(|p| p.name.as_str());
    let marked = |i: usize| name == Some(m.parts[i].name.as_str());

    let mut out = Vec::new();
    if look.axes {
        for d in &scene.axes {
            draw(&mut out, p, d, &at, s, w, fill, line, fill);
        }
    }
    for (i, draws) in &scene.parts {
        // Dimmed parts blend toward the background instead of going see-through.
        let (line, edge, face) = match name {
            Some(_) if marked(*i) => (line, ACCENT, iso_mark()),
            Some(_) => (fill.lerp_to_gamma(line, 0.45), fill.lerp_to_gamma(line, 0.45), fill),
            None => (line, line, fill),
        };
        for d in draws {
            draw(&mut out, p, d, &at, s, w, face, edge, line);
        }
    }
    p.extend(out);

    let local = pointer.filter(|q| rect.contains(*q)).map(|q| (q - origin) / s);
    let mut hit = local.and_then(|q| scene.hit([f64::from(q.x), f64::from(q.y)]));
    if look.callouts {
        let b = iso::bounds(m, f64::from(s), &[0.0, 1.0]);
        for l in iso::callouts(m, eased, f64::from(s), b, GAP) {
            let color = match name {
                Some(_) if marked(l.part) => ACCENT,
                Some(_) => fill.lerp_to_gamma(line, 0.35),
                None => line,
            };
            let r = callout(p, &l, origin, color, &font, name.is_none());
            if pointer.is_some_and(|q| r.contains(q)) {
                hit = Some(l.part);
            }
        }
    }
    hit
}

fn callout(p: &Painter, l: &Label, origin: Vec2, color: Color32, font: &FontId, two_tone: bool) -> Rect {
    let pt = |q: [f64; 2]| pos2(q[0] as f32, q[1] as f32) + origin;
    p.add(Shape::line(l.leader().map(pt).to_vec(), Stroke::new(0.9, color)));
    p.circle_filled(pt(l.p), 1.8, color);
    let mut r = Rect::NOTHING;
    for (k, text) in l.lines.iter().enumerate() {
        let align = if l.left { Align2::RIGHT_BOTTOM } else { Align2::LEFT_BOTTOM };
        let c = if k > 0 && two_tone { caption_ink() } else { color };
        // +3: from the baseline to the bottom of the line.
        r = r.union(p.text(pt([l.x, l.y + k as f64 * iso::LINE_H + 3.0]), align, text, font.clone(), c));
    }
    r
}

#[allow(clippy::too_many_arguments)]
fn draw(out: &mut Vec<Shape>, p: &Painter, d: &Draw, at: &impl Fn(&[f64; 2]) -> Pos2, s: f32, w: f32, fill: Color32, edge: Color32, line: Color32) {
    match d {
        Draw::Path { class, thin, closed, pts } => {
            let w = if *thin { w * 0.6 } else { w };
            let v: Vec<Pos2> = pts.iter().map(at).collect();
            match class {
                Class::Face => face(out, pts, v, *closed, fill, Stroke::new(w, edge)),
                Class::FaceSolid => face(out, pts, v, *closed, line, Stroke::new(w, edge)),
                // The same-coloured outline closes the seams between facets.
                Class::Facet => face(out, pts, v, *closed, fill, Stroke::new(w * 0.9, fill)),
                Class::FacetSolid => face(out, pts, v, *closed, line, Stroke::new(w * 0.9, line)),
                Class::Edge if *closed => out.push(Shape::closed_line(v, Stroke::new(w, edge))),
                Class::Edge => out.push(Shape::line(v, Stroke::new(w, edge))),
                Class::Dash => Shape::dashed_line_many(&v, Stroke::new(w * 0.7, edge), w * 5.0, w * 3.0, out),
                Class::Ghost => Shape::dashed_line_many(&v, Stroke::new(w * 0.7, edge.gamma_multiply(0.55)), w * 3.0, w * 3.0, out),
                Class::Axis => Shape::dashed_line_many_with_offset(&v, Stroke::new(w * 0.6, line.gamma_multiply(0.5)), &[w * 8.0, w * 1.5], &[w * 2.5, w * 2.5], 0.0, out),
            }
        }
        Draw::Text { knockout, m, size, anchor, text } => {
            let m = m.map(|x| x as f32);
            let unit = *size as f32 * s;
            // Laid out near its final size, then skewed onto the face.
            let px = (unit * 1.25).round().clamp(5.0, 48.0);
            let color = if *knockout { fill } else { line };
            let (g, tex) = p.ctx().fonts_mut(|f| {
                let g = f.layout_no_wrap(text.clone(), FontId::monospace(px), color);
                (g, f.font_image_resolution())
            });
            let k = unit / px;
            let dx = match anchor.as_str() {
                "start" => 0.0,
                "end" => -g.rect.width(),
                _ => -g.rect.width() / 2.0,
            };
            let o = at(&[f64::from(m[4]), f64::from(m[5])]);
            let mut mesh = Mesh::default();
            for row in &g.rows {
                let Some(base) = row.row.glyphs.first().map(|g| g.pos.y) else { continue };
                let first = mesh.vertices.len() as u32;
                mesh.indices.extend(row.row.visuals.mesh.indices.iter().map(|i| i + first));
                mesh.vertices.extend(row.row.visuals.mesh.vertices.iter().map(|v| {
                    let q = vec2(v.pos.x + row.pos.x + dx, v.pos.y - base) * k;
                    Vertex { pos: o + vec2(m[0] * q.x + m[2] * q.y, m[1] * q.x + m[3] * q.y), uv: pos2(v.uv.x / tex[0] as f32, v.uv.y / tex[1] as f32), color: v.color }
                }));
            }
            out.push(Shape::mesh(mesh));
        }
    }
}

fn face(out: &mut Vec<Shape>, raw: &[[f64; 2]], v: Vec<Pos2>, closed: bool, fill: Color32, stroke: Stroke) {
    if closed && iso::convex(raw) {
        out.push(Shape::convex_polygon(v, fill, stroke));
        return;
    }
    let mut mesh = Mesh::default();
    v.iter().for_each(|q| mesh.colored_vertex(*q, fill));
    iso::triangulate(raw).iter().for_each(|t| mesh.add_triangle(t[0] as u32, t[1] as u32, t[2] as u32));
    out.push(Shape::mesh(mesh));
    out.push(if closed { Shape::closed_line(v, stroke) } else { Shape::line(v, stroke) });
}

/// Bounds helper for tests: the fitted drawing in screen space.
#[cfg(test)]
fn fitted(m: &Model, rect: Rect, callouts: bool) -> Rect {
    let (s, o) = fit(m, rect, 6.4, callouts);
    let iso::Bounds { min, max } = iso::bounds(m, f64::from(s), &[0.0, 1.0]);
    Rect::from_min_max(pos2(min[0] as f32, min[1] as f32) + o, pos2(max[0] as f32, max[1] as f32) + o)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_model_fits_its_card_at_both_ends() {
        let card = Rect::from_min_size(pos2(40.0, 30.0), vec2(640.0, 460.0));
        for m in iso::models() {
            for c in [true, false] {
                assert!(card.contains_rect(fitted(m, card, c)), "{}", m.id);
            }
        }
    }

    #[test]
    fn scenes_are_cached_per_step() {
        let mut c = Cache::default();
        let m = iso::models()[0];
        let a = c.scene(0, m, 0.5).0;
        assert!(Arc::ptr_eq(&a, &c.scene(0, m, 0.501).0), "same 1/120 step");
        assert!(!Arc::ptr_eq(&a, &c.scene(0, m, 0.6).0));
    }
}
