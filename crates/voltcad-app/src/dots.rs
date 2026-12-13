//! Dot-matrix lettering and halftone, the look of everything important: page titles, card numbers, readings.

use crate::theme::*;
use egui::{pos2, vec2, Color32, Painter, Pos2, Rect, Sense, Shape, Ui, Vec2};

/// 5 x 7 dot-matrix digits, one byte per row (the left dot is bit 4).
const DIGITS: [[u8; 7]; 10] = [
    [0b01110, 0b10001, 0b10011, 0b10101, 0b11001, 0b10001, 0b01110],
    [0b00100, 0b01100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
    [0b01110, 0b10001, 0b00001, 0b00010, 0b00100, 0b01000, 0b11111],
    [0b11110, 0b00001, 0b00001, 0b01110, 0b00001, 0b00001, 0b11110],
    [0b00010, 0b00110, 0b01010, 0b10010, 0b11111, 0b00010, 0b00010],
    [0b11111, 0b10000, 0b11110, 0b00001, 0b00001, 0b10001, 0b01110],
    [0b00110, 0b01000, 0b10000, 0b11110, 0b10001, 0b10001, 0b01110],
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b01000, 0b01000],
    [0b01110, 0b10001, 0b10001, 0b01110, 0b10001, 0b10001, 0b01110],
    [0b01110, 0b10001, 0b10001, 0b01111, 0b00001, 0b00010, 0b01100],
];

/// A to Z in the same cells.
const LETTERS: [[u8; 7]; 26] = [
    [0b01110, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
    [0b11110, 0b10001, 0b10001, 0b11110, 0b10001, 0b10001, 0b11110],
    [0b01110, 0b10001, 0b10000, 0b10000, 0b10000, 0b10001, 0b01110],
    [0b11110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b11110],
    [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b11111],
    [0b11111, 0b10000, 0b10000, 0b11110, 0b10000, 0b10000, 0b10000],
    [0b01110, 0b10001, 0b10000, 0b10111, 0b10001, 0b10001, 0b01110],
    [0b10001, 0b10001, 0b10001, 0b11111, 0b10001, 0b10001, 0b10001],
    [0b01110, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b01110],
    [0b00111, 0b00010, 0b00010, 0b00010, 0b00010, 0b10010, 0b01100],
    [0b10001, 0b10010, 0b10100, 0b11000, 0b10100, 0b10010, 0b10001],
    [0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b10000, 0b11111],
    [0b10001, 0b11011, 0b10101, 0b10101, 0b10001, 0b10001, 0b10001],
    [0b10001, 0b11001, 0b10101, 0b10011, 0b10001, 0b10001, 0b10001],
    [0b01110, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
    [0b11110, 0b10001, 0b10001, 0b11110, 0b10000, 0b10000, 0b10000],
    [0b01110, 0b10001, 0b10001, 0b10001, 0b10101, 0b10010, 0b01101],
    [0b11110, 0b10001, 0b10001, 0b11110, 0b10100, 0b10010, 0b10001],
    [0b01111, 0b10000, 0b10000, 0b01110, 0b00001, 0b00001, 0b11110],
    [0b11111, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100, 0b00100],
    [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01110],
    [0b10001, 0b10001, 0b10001, 0b10001, 0b10001, 0b01010, 0b00100],
    [0b10001, 0b10001, 0b10001, 0b10101, 0b10101, 0b11011, 0b10001],
    [0b10001, 0b10001, 0b01010, 0b00100, 0b01010, 0b10001, 0b10001],
    [0b10001, 0b10001, 0b01010, 0b00100, 0b00100, 0b00100, 0b00100],
    [0b11111, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0b11111],
];

fn glyph(c: char) -> [u8; 7] {
    match c.to_ascii_uppercase() {
        c @ '0'..='9' => DIGITS[c as usize - '0' as usize],
        c @ 'A'..='Z' => LETTERS[c as usize - 'A' as usize],
        '.' => [0, 0, 0, 0, 0, 0b01100, 0b01100],
        ':' => [0, 0b01100, 0b01100, 0, 0b01100, 0b01100, 0],
        '-' => [0, 0, 0, 0b11111, 0, 0, 0],
        '/' => [0, 0b00001, 0b00010, 0b00100, 0b01000, 0b10000, 0],
        '%' => [0b11000, 0b11001, 0b00010, 0b00100, 0b01000, 0b10011, 0b00011],
        '&' => [0b01100, 0b10010, 0b10100, 0b01000, 0b10101, 0b10010, 0b01101],
        _ => [0; 7],
    }
}

/// Size of `s` with `pitch` pixels from dot to dot.
pub fn size(pitch: f32, s: &str) -> Vec2 {
    vec2((s.chars().count() * 6).saturating_sub(1) as f32, 7.0) * pitch
}

/// Draw `s` with its top-left at `at`. Large letters also show their unlit dots.
pub fn text(p: &Painter, at: Pos2, pitch: f32, s: &str, color: Color32) {
    let off = faint().gamma_multiply(0.7);
    for (k, ch) in s.chars().enumerate() {
        let rows = glyph(ch);
        for (r, bits) in rows.iter().enumerate() {
            for c in 0..5 {
                let lit = bits >> (4 - c) & 1 == 1;
                if lit || (pitch >= 5.0 && ch != ' ') {
                    let centre = at + vec2(((k * 6 + c) as f32 + 0.5) * pitch, (r as f32 + 0.5) * pitch);
                    p.circle_filled(centre, pitch * if pitch < 5.0 { 0.45 } else { 0.36 }, if lit { color } else { off });
                }
            }
        }
    }
}

/// Dot-matrix text as a widget; `spoken` is what VoiceOver reads.
pub fn label(ui: &mut Ui, pitch: f32, s: &str, spoken: &str) -> egui::Response {
    let (r, resp) = ui.allocate_exact_size(size(pitch, s), Sense::hover());
    resp.widget_info(|| egui::WidgetInfo::labeled(egui::Role::Label, true, spoken));
    text(ui.painter(), r.min, pitch, s, ink());
    resp
}

/// Halftone dots that fade out to the left of the hero's right edge.
pub fn halftone(rect: Rect) -> Shape {
    let (pitch, span) = (10.0, (rect.width() * 0.5).min(380.0));
    let mut dots = Vec::new();
    let mut row = 0;
    let mut y = rect.top() + 12.0;
    while y < rect.bottom() - 8.0 {
        let mut x = rect.right() - 12.0 - if row % 2 == 1 { pitch / 2.0 } else { 0.0 };
        while x > rect.right() - span {
            let k = ((x - (rect.right() - span)) / span).clamp(0.0, 1.0);
            dots.push(Shape::circle_filled(pos2(x, y), 3.6 * k * k, faint().gamma_multiply(0.55)));
            x -= pitch;
        }
        y += pitch / 2.0;
        row += 1;
    }
    Shape::Vec(dots)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_title_character_has_dots() {
        for c in ('A'..='Z').chain('0'..='9').chain(".:-/%&".chars()) {
            assert!(glyph(c).iter().any(|r| *r != 0) && glyph(c).iter().all(|r| *r < 32), "{c}");
        }
        assert_eq!(glyph('v'), glyph('V'));
        assert_eq!(size(2.0, "01"), vec2(22.0, 14.0));
    }
}
