//! Exports: vector drawing with a title block (SVG, PDF) and a bill of materials (CSV).

use crate::components::{label_anchor, normal_closed, strip_head, symbol, Kind, Prim};
use crate::netlist::Netlist;
use crate::project::Project;
use crate::geom::{pos2, vec2, Pos2, Rect};
use std::fmt::Write;

enum Item {
    Line(Pos2, Pos2, bool),
    Poly(Vec<Pos2>, bool),
    Circle(Pos2, f32),
    Dot(Pos2, f32),
    /// position, text, size, left-anchored
    Text(Pos2, String, f32, bool),
}

/// Net labels sit at the start of a wire: above a horizontal run, right of a vertical one.
pub fn net_label_pos(pts: &[Pos2]) -> Option<Pos2> {
    let (a, b) = (*pts.first()?, *pts.get(1)?);
    Some(if (b.y - a.y).abs() < 0.1 { a + vec2(if b.x > a.x { 24.0 } else { -40.0 }, -6.0) } else { a + vec2(5.0, if b.y > a.y { 14.0 } else { -14.0 }) })
}

/// The sheet in world coordinates (y down) plus its frame.
/// Export settings (Settings → Export).
#[derive(Clone)]
pub struct ExportOpts {
    pub a4: bool,
    pub drawn_by: String,
    pub drawing_no: String,
    pub revision: String,
    /// item, qty, designators, description, value
    pub bom_cols: [bool; 5],
    /// Sheet drawn by the SVG export (PDF has one page per sheet).
    pub sheet: u16,
}

impl Default for ExportOpts {
    fn default() -> Self {
        Self { a4: false, drawn_by: String::new(), drawing_no: String::new(), revision: String::new(), bom_cols: [true; 5], sheet: 0 }
    }
}

/// Drawing frame of one sheet: the extent of its parts, wires and notes plus margins and the title block.
pub fn sheet_frame(p: &Project, sheet: u16) -> Rect {
    let mut b = Rect::NOTHING;
    for c in p.components.iter().filter(|c| c.sheet == sheet) {
        b = b.union(c.bbox());
        if c.kind != Kind::Ground && c.kind != Kind::Terminal {
            b = b.union(Rect::from_center_size(label_anchor(c).0, vec2(150.0, 30.0)));
        }
    }
    for w in p.wires.iter().filter(|w| w.sheet == sheet) {
        w.pts().into_iter().for_each(|q| b.extend_with(q));
    }
    for n in p.notes.iter().filter(|n| n.sheet == sheet) {
        b.extend_with(pos2(n.pos[0], n.pos[1]));
    }
    if !b.is_positive() {
        b = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));
    }
    let mut frame = b.expand(60.0);
    frame.max.y += 70.0;
    frame.max.x = frame.max.x.max(frame.min.x + 420.0);
    frame
}

/// Zone columns (1..) across and rows (A..) down the frame, IEC 61082 style.
pub const ZONE_COLS: usize = 8;
pub const ZONE_ROWS: usize = 6;
const ZONE_BAND: f32 = 14.0;

/// "sheet.column-row" location of a point, e.g. "1.3B".
pub fn zone(frame: Rect, sheet: u16, q: Pos2) -> String {
    let col = (((q.x - frame.min.x) / frame.width() * ZONE_COLS as f32).floor() as i32).clamp(0, ZONE_COLS as i32 - 1) + 1;
    let row = (((q.y - frame.min.y) / frame.height() * ZONE_ROWS as f32).floor() as i32).clamp(0, ZONE_ROWS as i32 - 1) as u8;
    format!("{}.{}{}", sheet + 1, col, (b'A' + row) as char)
}

/// Coil ↔ contact cross-references: for each coil (or overload / timer coil) the locations of its contacts,
/// and for each contact the location of its coil. Keyed by component index.
pub fn cross_refs(p: &Project) -> std::collections::HashMap<usize, String> {
    let frames: Vec<Rect> = (0..p.sheets.len().max(1) as u16).map(|k| sheet_frame(p, k)).collect();
    let at = |ci: usize| {
        let c = &p.components[ci];
        zone(frames[(c.sheet as usize).min(frames.len() - 1)], c.sheet, c.origin())
    };
    let is_coil = |k: Kind| matches!(k, Kind::ContactorCoil | Kind::TimerCoil | Kind::Overload);
    let mut out = std::collections::HashMap::new();
    for (ci, c) in p.components.iter().enumerate().filter(|(_, c)| is_coil(c.kind)) {
        let contacts: Vec<usize> = p.components.iter().enumerate().filter(|(k, x)| *k != ci && x.designator == c.designator && x.kind.is_linked_contact()).map(|(k, _)| k).collect();
        if contacts.is_empty() {
            continue;
        }
        let list: Vec<String> = contacts.iter().map(|&k| format!("{} {}", p.components[k].pins.join("-"), at(k))).collect();
        out.insert(ci, list.join("  "));
        for k in contacts {
            out.insert(k, format!("↑ {}", at(ci)));
        }
    }
    out
}

/// Automatic wire numbers: named nets keep their name, every other net gets the next number, in netlist order.
pub fn wire_numbers(p: &Project, nl: &Netlist) -> Vec<String> {
    let mut numbers = vec![String::new(); nl.nets.len()];
    let mut n = 0;
    for (k, net) in nl.nets.iter().enumerate() {
        numbers[k] = if net.name.starts_with("N$") {
            n += 1;
            n.to_string()
        } else {
            net.name.clone()
        };
    }
    (0..p.wires.len()).map(|wi| nl.wire_net(wi).map(|k| numbers[k].clone()).unwrap_or_default()).collect()
}

fn drawing(p: &Project, nl: &Netlist, o: &ExportOpts, sheet: u16) -> (Vec<Item>, Rect) {
    let mut out = Vec::new();
    let xref = cross_refs(p);
    let numbers = wire_numbers(p, nl);
    for (ci, c) in p.components.iter().enumerate().filter(|(_, c)| c.sheet == sheet) {
        for prim in symbol(c, normal_closed(c), -std::f32::consts::FRAC_PI_2) {
            out.push(match prim {
                Prim::Line(a, z) => Item::Line(c.xf(a), c.xf(z), false),
                Prim::Dash(a, z) => Item::Line(c.xf(a), c.xf(z), true),
                Prim::Poly(v, closed) => Item::Poly(v.iter().map(|q| c.xf(*q)).collect(), closed),
                Prim::Circle(q, r) => Item::Circle(c.xf(q), r),
                Prim::Dot(q, r) => Item::Dot(c.xf(q), r),
                Prim::Text(q, s, size) => Item::Text(c.xf(q), s, size, false),
            });
        }
        // Left-side labels are placed by an estimated width (monospace ≈ 0.6 em per character).
        let place = |at: Pos2, left: bool, s: &str, size: f32| if left { at } else { at - vec2(0.6 * size * s.chars().count() as f32, 0.0) };
        if c.kind == Kind::Terminal {
            if strip_head(&p.components, ci) {
                let bb = c.bbox();
                let tag = format!("{}:", c.designator);
                out.push(Item::Text(place(pos2(bb.min.x - 4.0, bb.center().y), false, &tag, 11.0), tag, 11.0, true));
            }
        } else if c.kind != Kind::Ground {
            let (at, left) = label_anchor(c);
            out.push(Item::Text(place(at, left, &c.designator, 11.0), c.designator.clone(), 11.0, true));
            let v = at + vec2(0.0, 13.0);
            out.push(Item::Text(place(v, left, &c.value, 9.0), c.value.clone(), 9.0, true));
            if let Some(x) = xref.get(&ci) {
                let v = v + vec2(0.0, 11.0);
                out.push(Item::Text(place(v, left, x, 7.0), x.clone(), 7.0, true));
            }
        }
        for i in 0..c.pin_count() {
            out.push(Item::Dot(c.pin_pos(i), 1.5));
        }
    }
    for (wi, w) in p.wires.iter().enumerate().filter(|(_, w)| w.sheet == sheet) {
        let pts = w.pts();
        if let (false, Some(at)) = (w.net.is_empty(), net_label_pos(&pts)) {
            out.push(Item::Text(at, w.net.clone(), 8.0, true));
        } else if let (Some(num), true) = (numbers.get(wi).filter(|n| !n.is_empty()), pts.len() >= 2) {
            // Wire number at the middle of the first segment.
            let m = pos2((pts[0].x + pts[1].x) / 2.0, (pts[0].y + pts[1].y) / 2.0) + vec2(3.0, -3.0);
            out.push(Item::Text(m, num.clone(), 6.5, true));
        }
        out.push(Item::Poly(pts, false));
    }
    for n in p.notes.iter().filter(|n| n.sheet == sheet) {
        out.push(Item::Text(pos2(n.pos[0], n.pos[1]), n.text.clone(), 10.0, true));
    }
    for (j, _) in nl.junctions.iter().zip(&nl.junction_sheet).filter(|(_, sh)| **sh == sheet) {
        out.push(Item::Dot(*j, 4.0));
    }
    // Frame with zone bands (columns 1.., rows A..) and the title block (bottom right).
    let frame = sheet_frame(p, sheet);
    let r = |a: Pos2, z: Pos2| Item::Poly(vec![a, pos2(z.x, a.y), z, pos2(a.x, z.y)], true);
    out.push(r(frame.min - vec2(ZONE_BAND, ZONE_BAND), frame.max + vec2(ZONE_BAND, ZONE_BAND)));
    out.push(r(frame.min, frame.max));
    for k in 0..ZONE_COLS {
        let x0 = frame.min.x + frame.width() * k as f32 / ZONE_COLS as f32;
        let xm = x0 + frame.width() / ZONE_COLS as f32 / 2.0;
        if k > 0 {
            out.push(Item::Line(pos2(x0, frame.min.y - ZONE_BAND), pos2(x0, frame.min.y), false));
            out.push(Item::Line(pos2(x0, frame.max.y), pos2(x0, frame.max.y + ZONE_BAND), false));
        }
        for y in [frame.min.y - ZONE_BAND / 2.0, frame.max.y + ZONE_BAND / 2.0] {
            out.push(Item::Text(pos2(xm, y), (k + 1).to_string(), 8.0, false));
        }
    }
    for k in 0..ZONE_ROWS {
        let y0 = frame.min.y + frame.height() * k as f32 / ZONE_ROWS as f32;
        let ym = y0 + frame.height() / ZONE_ROWS as f32 / 2.0;
        if k > 0 {
            out.push(Item::Line(pos2(frame.min.x - ZONE_BAND, y0), pos2(frame.min.x, y0), false));
            out.push(Item::Line(pos2(frame.max.x, y0), pos2(frame.max.x + ZONE_BAND, y0), false));
        }
        let l = ((b'A' + k as u8) as char).to_string();
        out.push(Item::Text(pos2(frame.min.x - ZONE_BAND / 2.0 - 2.5, ym), l.clone(), 8.0, true));
        out.push(Item::Text(pos2(frame.max.x + ZONE_BAND / 2.0 - 2.5, ym), l, 8.0, true));
    }
    let tb = Rect::from_min_max(pos2(frame.max.x - 300.0, frame.max.y - 60.0), frame.max);
    out.push(r(tb.min, tb.max));
    out.push(Item::Line(pos2(tb.min.x, tb.min.y + 30.0), pos2(tb.max.x, tb.min.y + 30.0), false));
    out.push(Item::Line(pos2(tb.max.x - 90.0, tb.min.y + 30.0), pos2(tb.max.x - 90.0, tb.max.y), false));
    out.push(Item::Text(tb.min + vec2(8.0, 15.0), p.name.clone(), 13.0, true));
    let sheet_name = p.sheets.get(sheet as usize).map(|s| s.name.clone()).unwrap_or_default();
    let count = p.components.iter().filter(|c| c.sheet == sheet).count();
    out.push(Item::Text(tb.min + vec2(8.0, 45.0), format!("{sheet_name} · {count} components · {} nets", nl.nets.len()), 9.0, true));
    out.push(Item::Text(pos2(tb.max.x - 82.0, tb.min.y + 45.0), format!("Sheet {} / {}", sheet + 1, p.sheets.len().max(1)), 9.0, true));
    let meta = format!("DWG {}  REV {}  BY {}", o.drawing_no, o.revision, o.drawn_by);
    out.push(Item::Text(pos2(tb.max.x - 82.0, tb.min.y + 15.0), meta, 7.0, true));
    (out, frame.expand(ZONE_BAND))
}

fn esc_xml(s: &str) -> String {
    s.replace('&', "&amp;").replace('<', "&lt;").replace('>', "&gt;")
}

pub fn svg(p: &Project, nl: &Netlist) -> String {
    svg_with(p, nl, &ExportOpts::default())
}

pub fn svg_with(p: &Project, nl: &Netlist, o: &ExportOpts) -> String {
    let (items, f) = drawing(p, nl, o, o.sheet);
    let mut s = String::new();
    let _ = writeln!(
        s,
        r#"<svg xmlns="http://www.w3.org/2000/svg" viewBox="{} {} {} {}" width="{}" height="{}" font-family="Helvetica, Arial, sans-serif">"#,
        f.min.x, f.min.y, f.width(), f.height(), f.width(), f.height()
    );
    let _ = writeln!(s, r#"<rect x="{}" y="{}" width="{}" height="{}" fill="white"/>"#, f.min.x, f.min.y, f.width(), f.height());
    let _ = writeln!(s, r#"<g stroke="black" stroke-width="1.2" fill="none" stroke-linecap="round" stroke-linejoin="round">"#);
    for it in &items {
        match it {
            Item::Line(a, z, dash) => {
                let d = if *dash { r#" stroke-dasharray="4 3""# } else { "" };
                let _ = writeln!(s, r#"<line x1="{}" y1="{}" x2="{}" y2="{}"{d}/>"#, a.x, a.y, z.x, z.y);
            }
            Item::Poly(v, closed) => {
                let pts: Vec<String> = v.iter().map(|q| format!("{},{}", q.x, q.y)).collect();
                let tag = if *closed { "polygon" } else { "polyline" };
                let _ = writeln!(s, r#"<{tag} points="{}"/>"#, pts.join(" "));
            }
            Item::Circle(c, r) => {
                let _ = writeln!(s, r#"<circle cx="{}" cy="{}" r="{r}"/>"#, c.x, c.y);
            }
            Item::Dot(c, r) => {
                let _ = writeln!(s, r#"<circle cx="{}" cy="{}" r="{r}" fill="black" stroke="none"/>"#, c.x, c.y);
            }
            Item::Text(at, t, size, left) => {
                let anchor = if *left { "start" } else { "middle" };
                let _ = writeln!(s, r#"<text x="{}" y="{}" font-size="{size}" text-anchor="{anchor}" dominant-baseline="middle" fill="black" stroke="none">{}</text>"#, at.x, at.y, esc_xml(t));
            }
        }
    }
    s += "</g>\n</svg>\n";
    s
}

/// PDF string literal in WinAnsi encoding.
fn pdf_str(s: &str) -> String {
    let mut o = String::new();
    for ch in s.chars() {
        match ch {
            '(' | ')' | '\\' => {
                o.push('\\');
                o.push(ch);
            }
            '−' => o.push('-'),
            'µ' => o.push_str("\\265"),
            '±' => o.push_str("\\261"),
            '·' => o.push_str("\\267"),
            'Ω' => o.push_str("Ohm"),
            c if c.is_ascii() => o.push(c),
            _ => o.push('?'),
        }
    }
    o
}

/// PDF, A3 landscape, one page per sheet.
pub fn pdf(p: &Project, nl: &Netlist) -> Vec<u8> {
    pdf_with(p, nl, &ExportOpts::default())
}

/// PDF, A3 or A4 landscape, one page per sheet, each sheet scaled to fit its page.
pub fn pdf_with(p: &Project, nl: &Netlist, o: &ExportOpts) -> Vec<u8> {
    let (pw, ph) = if o.a4 { (841.89f32, 595.28f32) } else { (1190.55f32, 841.89f32) };
    let mut streams = Vec::new();
    for sheet in 0..p.sheets.len().max(1) as u16 {
        let (items, f) = drawing(p, nl, o, sheet);
        let s = (pw / f.width()).min(ph / f.height()) * 0.95;
        let (mx, my) = ((pw - f.width() * s) / 2.0, (ph - f.height() * s) / 2.0);
        let t = |q: &Pos2| ((q.x - f.min.x) * s + mx, ph - ((q.y - f.min.y) * s + my));
        let mut c = String::from("1 J 1 j 0.9 w 0 0 0 RG 0 0 0 rg\n");
        let path = |c: &mut String, v: &[Pos2], close: bool, op: &str| {
            for (k, q) in v.iter().enumerate() {
                let (x, y) = t(q);
                let _ = write!(c, "{x:.2} {y:.2} {} ", if k == 0 { "m" } else { "l" });
            }
            let _ = writeln!(c, "{}{op}", if close { "h " } else { "" });
        };
        let circle = |q: &Pos2, r: f32| -> Vec<Pos2> { (0..24).map(|k| *q + vec2((k as f32 / 24.0 * std::f32::consts::TAU).cos(), (k as f32 / 24.0 * std::f32::consts::TAU).sin()) * r).collect() };
        for it in &items {
            match it {
                Item::Line(a, z, dash) => {
                    if *dash {
                        c += "[3 2] 0 d\n";
                    }
                    path(&mut c, &[*a, *z], false, "S");
                    if *dash {
                        c += "[] 0 d\n";
                    }
                }
                Item::Poly(v, closed) => path(&mut c, v, *closed, "S"),
                Item::Circle(q, r) => path(&mut c, &circle(q, *r), true, "S"),
                Item::Dot(q, r) => path(&mut c, &circle(q, *r), true, "f"),
                Item::Text(at, txt, size, left) => {
                    let fs = size * s;
                    let (mut x, y) = t(at);
                    if !left {
                        x -= 0.27 * fs * txt.chars().count() as f32;
                    }
                    let _ = writeln!(c, "BT /F1 {fs:.2} Tf {x:.2} {:.2} Td ({}) Tj ET", y - fs * 0.35, pdf_str(txt));
                }
            }
        }
        streams.push(c);
    }
    let n = streams.len();
    // Objects: 1 catalog, 2 pages, 3 font, then page k at 4 + 2k and its content at 5 + 2k.
    let kids: Vec<String> = (0..n).map(|k| format!("{} 0 R", 4 + 2 * k)).collect();
    let mut objs = vec![
        "<< /Type /Catalog /Pages 2 0 R >>".to_string(),
        format!("<< /Type /Pages /Kids [{}] /Count {n} >>", kids.join(" ")),
        "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>".to_string(),
    ];
    for (k, c) in streams.iter().enumerate() {
        objs.push(format!("<< /Type /Page /Parent 2 0 R /MediaBox [0 0 {pw} {ph}] /Contents {} 0 R /Resources << /Font << /F1 3 0 R >> >> >>", 5 + 2 * k));
        objs.push(format!("<< /Length {} >>\nstream\n{}endstream", c.len(), c));
    }
    let mut out = String::from("%PDF-1.4\n");
    let mut offsets = Vec::new();
    for (i, o) in objs.iter().enumerate() {
        offsets.push(out.len());
        let _ = write!(out, "{} 0 obj\n{}\nendobj\n", i + 1, o);
    }
    let xref = out.len();
    let _ = write!(out, "xref\n0 {}\n0000000000 65535 f \n", objs.len() + 1);
    for off in offsets {
        let _ = writeln!(out, "{off:010} 00000 n ");
    }
    let _ = write!(out, "trailer\n<< /Size {} /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n", objs.len() + 1);
    out.into_bytes()
}

fn csv_field(s: &str) -> String {
    if s.contains([',', '"', '\n']) {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s.to_string()
    }
}

/// Bill of materials grouped by part type and value. Contacts are part of their coil/overload device.
pub fn bom_csv(p: &Project) -> String {
    bom_csv_with(p, [true; 5])
}

/// BOM with a chosen set of columns (item, qty, designators, description, value).
pub fn bom_csv_with(p: &Project, cols: [bool; 5]) -> String {
    let full = bom_full(p);
    full.lines().map(|l| {
        // Re-split respecting quoted fields.
        let mut fields = Vec::new();
        let (mut cur, mut q) = (String::new(), false);
        for ch in l.chars() {
            match ch {
                '"' => {
                    q = !q;
                    cur.push(ch);
                }
                ',' if !q => fields.push(std::mem::take(&mut cur)),
                _ => cur.push(ch),
            }
        }
        fields.push(cur);
        fields.into_iter().zip(cols).filter(|(_, on)| *on).map(|(f, _)| f).collect::<Vec<_>>().join(",") + "\n"
    }).collect()
}

fn bom_full(p: &Project) -> String {
    let mut rows: Vec<(String, String, Vec<String>)> = Vec::new();
    for c in p.components.iter().filter(|c| c.kind != Kind::Ground && !c.kind.is_linked_contact()) {
        let name = c.kind.info().name.to_string();
        // Strip terminals share a tag; list them as X1:1, X1:2 ... on one row.
        let (des, value) = if c.kind == Kind::Terminal { (format!("{}:{}", c.designator, c.value), String::new()) } else { (c.designator.clone(), c.value.clone()) };
        match rows.iter_mut().find(|r| r.0 == name && r.1 == value) {
            Some(r) => r.2.push(des),
            None => rows.push((name, value, vec![des])),
        }
    }
    let mut s = String::from("Item,Qty,Designators,Description,Value\n");
    for (i, (name, value, des)) in rows.iter().enumerate() {
        let _ = writeln!(s, "{},{},{},{},{}", i + 1, des.len(), csv_field(&des.join(" ")), csv_field(name), csv_field(value));
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exports_are_well_formed() {
        let p = crate::examples::dol_starter();
        let nl = crate::netlist::build(&p);
        let pdf = String::from_utf8(pdf(&p, &nl)).unwrap();
        assert!(pdf.starts_with("%PDF-1.4") && pdf.contains("startxref") && pdf.ends_with("%%EOF\n"));
        let svg = svg(&p, &nl);
        assert!(svg.contains("<svg") && svg.trim_end().ends_with("</svg>"));
        let bom = bom_csv(&p);
        assert_eq!(bom.lines().filter(|l| l.contains("KM1")).count(), 1, "{bom}");
        assert!(bom.contains("X1:1 X1:2"), "terminal strip on one row: {bom}");
        assert!(bom.contains("Thermal Overload Relay"));
    }
}
