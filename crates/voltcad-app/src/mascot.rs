//! Dot-matrix lightning-bolt mascot, seen from the side, with a few moods.

use crate::theme::{bg, ink};
use egui::{vec2, Align2, FontId, Painter, Pos2};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Mood {
    Idle,
    Happy,
    Worried,
    Sleepy,
    Thinking,
    Celebrate,
    /// Idle with the eye closed for a moment.
    Blink,
}

/// The bolt, 8 × 10 dots.
const BOLT: [&str; 10] = ["....####", "...####.", "..####..", ".####...", "########", "....###.", "...###..", "..###...", ".##.....", "#......."];

/// Draw the mascot with its top-left at `at`; `cell` is the dot pitch in pixels. `motion` enables the bob.
pub fn draw(p: &Painter, at: Pos2, cell: f32, mood: Mood, t: f64, motion: bool) {
    let bob = if !motion {
        0.0
    } else {
        match mood {
            Mood::Celebrate => -((t * 6.0).sin().abs() as f32) * cell * 2.0,
            Mood::Sleepy => ((t * 0.8).sin() as f32) * cell * 0.3,
            _ => ((t * 2.0).sin() as f32) * cell * 0.4,
        }
    };
    let at = at + vec2(0.0, bob);
    let dot = |r: usize, c: usize| at + vec2(c as f32 * cell + cell / 2.0, r as f32 * cell + cell / 2.0);
    let rad = cell * 0.42;
    for (r, row) in BOLT.iter().enumerate() {
        for (c, ch) in row.chars().enumerate() {
            if ch == '#' {
                p.circle_filled(dot(r, c), rad, ink());
            }
        }
    }
    // Facial features are "holes" punched in the dots (sheet colour).
    let hole = |r: usize, c: usize| {
        p.circle_filled(dot(r, c), rad * 0.9, bg());
    };
    match mood {
        Mood::Happy | Mood::Celebrate => {
            hole(2, 3);
            hole(1, 4);
            hole(2, 5);
            hole(4, 6);
            hole(4, 7);
        }
        Mood::Blink => {}
        Mood::Sleepy => {
            hole(2, 3);
            hole(2, 4);
            hole(2, 5);
        }
        Mood::Worried => {
            hole(2, 4);
            hole(1, 5);
            hole(4, 5);
        }
        _ => {
            hole(2, 4);
        }
    }
    let side = at + vec2(9.0 * cell, 0.0);
    let small = FontId::monospace((cell * 2.6).max(8.0));
    match mood {
        Mood::Sleepy => {
            p.text(side + vec2(0.0, cell), Align2::LEFT_TOP, "z", small.clone(), ink());
            p.text(side + vec2(cell * 2.0, -cell), Align2::LEFT_TOP, "z", small, ink());
        }
        Mood::Worried => {
            p.circle_filled(side + vec2(0.0, cell * 3.0), rad * 0.9, ink());
            p.circle_filled(side + vec2(0.0, cell * 4.0), rad * 1.2, ink());
        }
        Mood::Thinking => {
            let n = if motion { ((t * 2.0) as usize % 3) + 1 } else { 3 };
            for k in 0..n {
                p.circle_filled(side + vec2(k as f32 * cell * 1.4, cell * 2.0), rad * 0.8, ink());
            }
        }
        Mood::Celebrate => {
            for (dx, dy) in [(-2.0f32, -1.0f32), (1.5, -2.5), (3.0, 1.0)] {
                let c = side + vec2(dx * cell, dy * cell);
                p.line_segment([c - vec2(cell, 0.0), c + vec2(cell, 0.0)], egui::Stroke::new(1.2, ink()));
                p.line_segment([c - vec2(0.0, cell), c + vec2(0.0, cell)], egui::Stroke::new(1.2, ink()));
            }
        }
        _ => {}
    }
}

/// Size of the drawing for a given dot pitch (width, height).
pub fn size(cell: f32) -> egui::Vec2 {
    vec2(12.0 * cell, 10.0 * cell)
}

/// The Voltå app icon (reference/picture-4.png), 17 × 20 dots: `#` white, `r` the red spark, `.` empty.
const ICON: [&str; 20] = [
    ".......##########",
    ".......##########",
    "......##########.",
    "......#####..###.",
    ".....#####.##.#..",
    ".....###.###.#r..",
    "....#####...##...",
    "....##########...",
    ".################",
    "################.",
    "........#######..",
    ".......######....",
    "......######.....",
    ".....#####.......",
    "....#####........",
    "...####..........",
    "..####...........",
    ".###.............",
    "###..............",
    "#................",
];

/// The Voltå app icon as RGBA pixels (`size` × `size`): the dot-matrix bolt with its face and red spark on a
/// near-black rounded square with a faint dot grid, inset like macOS app icons. Used for the window icon and
/// the .icns/.png files in assets/.
pub fn icon_rgba(size: u32) -> Vec<u8> {
    let s = size as f32;
    let inset = s * 100.0 / 1024.0;
    let side = s - 2.0 * inset;
    let radius = side * 0.225;
    let pitch = s * 24.0 / 1024.0;
    let dot_r = s * 11.0 / 1024.0;
    let (x0, y0) = (s * 316.0 / 1024.0, s * 290.0 / 1024.0);
    let grid = s * 41.0 / 1024.0;
    let mut dots: Vec<(f32, f32, [u8; 3])> = Vec::new();
    for (r, row) in ICON.iter().enumerate() {
        for (c, ch) in row.chars().enumerate() {
            let col = match ch {
                '#' => [244, 244, 240],
                'r' => [214, 30, 38],
                _ => continue,
            };
            dots.push((x0 + c as f32 * pitch, y0 + r as f32 * pitch, col));
        }
    }
    let bg = [11.0f32, 11.0, 11.0];
    let faint = [38.0f32, 38.0, 38.0];
    let mut out = vec![0u8; (size * size * 4) as usize];
    for y in 0..size {
        for x in 0..size {
            let (px, py) = (x as f32 + 0.5, y as f32 + 0.5);
            let (cx, cy) = (px - s / 2.0, py - s / 2.0);
            let qx = cx.abs() - (side / 2.0 - radius);
            let qy = cy.abs() - (side / 2.0 - radius);
            let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - radius;
            let a = (0.5 - d).clamp(0.0, 1.0);
            // Faint background dot grid.
            let gx = (px - inset).rem_euclid(grid) - grid / 2.0;
            let gy = (py - inset).rem_euclid(grid) - grid / 2.0;
            let g = (s * 4.0 / 1024.0 + 0.5 - gx.hypot(gy)).clamp(0.0, 1.0);
            let mut col = [0.0f32; 3];
            for k in 0..3 {
                col[k] = bg[k] + (faint[k] - bg[k]) * g;
            }
            for &(dx, dy, c) in &dots {
                let cov = (dot_r + 0.5 - (px - dx).hypot(py - dy)).clamp(0.0, 1.0);
                if cov > 0.0 {
                    for k in 0..3 {
                        col[k] += (c[k] as f32 - col[k]) * cov;
                    }
                }
            }
            let i = ((y * size + x) * 4) as usize;
            for k in 0..3 {
                out[i + k] = col[k].round() as u8;
            }
            out[i + 3] = (a * 255.0).round() as u8;
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #[test]
    fn icon_has_transparent_corners_and_light_dots() {
        let px = super::icon_rgba(64);
        assert_eq!(px.len(), 64 * 64 * 4);
        assert_eq!(px[3], 0, "corner is transparent");
        assert!(px.chunks(4).any(|p| p[0] > 200 && p[1] > 200 && p[3] == 255), "bolt dots are drawn");
        assert!(super::icon_rgba(256).chunks(4).any(|p| p[0] > 180 && p[1] < 80), "red spark");
        assert!(super::ICON.iter().all(|r| r.len() == 17));
    }
}
