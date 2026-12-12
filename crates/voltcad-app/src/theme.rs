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
/// Text sizes: card header, body, caption.
pub const T_HEAD: f32 = 15.0;
pub const T_BODY: f32 = 12.5;
pub const T_CAPTION: f32 = 10.5;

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
