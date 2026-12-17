//! "Technical blueprint" palettes. Dark: near-black sheet, light lines. Light: off-white paper, dark grey
//! lines. Every colour is read through these functions so the whole app follows the active theme.

use egui::Color32;
use std::sync::atomic::{AtomicBool, Ordering};

static LIGHT: AtomicBool = AtomicBool::new(false);

pub fn set_light(on: bool) {
    LIGHT.store(on, Ordering::Relaxed);
}

pub fn is_light() -> bool {
    LIGHT.load(Ordering::Relaxed)
}

fn pick(dark: (u8, u8, u8), light: (u8, u8, u8)) -> Color32 {
    let (r, g, b) = if is_light() { light } else { dark };
    Color32::from_rgb(r, g, b)
}

/// Sheet / window background.
pub fn bg() -> Color32 {
    pick((11, 11, 11), (246, 244, 238))
}
pub fn deep() -> Color32 {
    pick((6, 6, 6), (236, 233, 225))
}
/// Strong lines and primary text.
pub fn ink() -> Color32 {
    pick((236, 236, 236), (38, 38, 40))
}
/// Secondary text and inactive states.
pub fn dim() -> Color32 {
    pick((128, 128, 128), (104, 102, 96))
}
/// Faint structure and de-energised wires.
pub fn faint() -> Color32 {
    pick((70, 70, 70), (196, 192, 182))
}
pub fn grid() -> Color32 {
    pick((52, 52, 52), (214, 210, 200))
}
pub fn hover() -> Color32 {
    pick((38, 38, 38), (228, 224, 214))
}
/// Thin inner separators between panels.
pub fn sep() -> Color32 {
    pick((40, 40, 40), (210, 206, 196))
}

/// World units per millimetre (one 20-unit grid step = 5 mm).
pub const UNITS_PER_MM: f32 = 4.0;

/// Phase colour as an egui colour (the core keeps colours UI-free).
pub fn phase_color(p: crate::phase::Phase, s: crate::phase::Scheme) -> Option<Color32> {
    crate::phase::color(p, s).map(Into::into)
}

pub fn pe_stripe(s: crate::phase::Scheme) -> Color32 {
    crate::phase::pe_stripe(s).into()
}

// ---- Hub design tokens
/// Card corner radius and the hairline used for card borders and rules.
pub const CARD_RADIUS: u8 = 14;
pub const HAIRLINE: f32 = 1.5;
/// The golden ratio: panel splits, tile shapes, and both scales below.
pub const PHI: f32 = 1.618_034;
/// Spacing scale (Fibonacci: each step is about PHI times the one before).
pub const XS: f32 = 5.0;
pub const S: f32 = 8.0;
pub const M: f32 = 13.0;
pub const L: f32 = 21.0;
pub const XL: f32 = 34.0;
/// Text sizes, two steps to a factor PHI: caption (rounded up to stay legible), body, card header, title.
pub const T_CAPTION: f32 = 10.5;
pub const T_BODY: f32 = 13.0;
pub const T_HEAD: f32 = 16.5;
pub const T_TITLE: f32 = 27.0;
/// Width of the icon rails.
pub const RAIL_W: f32 = 86.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DeviceClass {
    Phone,
    Tablet,
    Desktop,
}

pub fn device_class(width: f32) -> DeviceClass {
    if width < 720.0 {
        DeviceClass::Phone
    } else if width < 1100.0 {
        DeviceClass::Tablet
    } else {
        DeviceClass::Desktop
    }
}

/// Width of the side panel in a window `w` wide: with the rail it is the smaller part of a golden section,
/// within the limits its content needs.
pub fn side_panel(w: f32) -> f32 {
    (w * (1.0 - 1.0 / PHI) - RAIL_W).clamp(400.0, 540.0).round()
}

/// The one accent: focus rings and the highlighted part.
pub const ACCENT: Color32 = Color32::from_rgb(0xD7, 0x19, 0x21);

/// Caption text, WCAG AA on the hub background in both themes.
pub fn caption_ink() -> Color32 {
    pick((0x8A, 0x8A, 0x8A), (0x66, 0x64, 0x5E))
}
/// Hovered row background.
pub fn row_hover() -> Color32 {
    pick((0x1A, 0x1A, 0x1A), (0xE6, 0xE3, 0xDA))
}
/// Isometric drawings: face fill, line, and the fill of a highlighted part.
pub fn iso_fill() -> Color32 {
    pick((0x0A, 0x0A, 0x0A), (0xFF, 0xFF, 0xFF))
}
pub fn iso_line() -> Color32 {
    pick((0xF2, 0xF2, 0xF2), (0x0A, 0x0A, 0x0A))
}
pub fn iso_mark() -> Color32 {
    pick((0x2A, 0x08, 0x0A), (0xFD, 0xE7, 0xE8))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn panels_split_the_window_at_the_golden_section() {
        for w in [1470.0, 1600.0] {
            let side = side_panel(w) + RAIL_W;
            assert!(((w - side) / side - PHI).abs() < 0.01, "{w}: {side}");
        }
        assert_eq!((side_panel(960.0), side_panel(4000.0)), (400.0, 540.0));
    }
}

/// Light of a pilot lamp or LED by its colour name (`voltcad_core::config::colour`).
pub fn lens_color(name: &str) -> Color32 {
    match name {
        "Green" => Color32::from_rgb(40, 170, 80),
        "Red" => Color32::from_rgb(215, 45, 45),
        "Yellow" => Color32::from_rgb(235, 190, 30),
        "Blue" => Color32::from_rgb(45, 110, 220),
        "Orange" => Color32::from_rgb(240, 130, 30),
        // White has to show on paper too.
        _ => Color32::from_rgb(200, 200, 200),
    }
}
