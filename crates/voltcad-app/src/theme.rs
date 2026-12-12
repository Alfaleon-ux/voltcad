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
