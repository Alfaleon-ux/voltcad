//! Plain 2-D geometry and colour types for the model, symbols, netlist and export, so the core needs no UI
//! crate. The API mirrors the small subset of egui's that VoltCAD uses; with the `egui` feature the types
//! convert to and from egui's with `From`/`Into`.

use serde::{Deserialize, Serialize};
use std::ops::{Add, AddAssign, Mul, Neg, Sub, SubAssign};

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Pos2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Vec2 {
    pub x: f32,
    pub y: f32,
}

#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Rect {
    pub min: Pos2,
    pub max: Pos2,
}

/// sRGB colour, opaque.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Color32(pub [u8; 3]);

pub const fn pos2(x: f32, y: f32) -> Pos2 {
    Pos2 { x, y }
}

pub const fn vec2(x: f32, y: f32) -> Vec2 {
    Vec2 { x, y }
}

impl Pos2 {
    pub const ZERO: Pos2 = pos2(0.0, 0.0);
    pub fn to_vec2(self) -> Vec2 {
        vec2(self.x, self.y)
    }
    pub fn distance(self, o: Pos2) -> f32 {
        (self - o).length()
    }
    pub fn distance_sq(self, o: Pos2) -> f32 {
        (self - o).length_sq()
    }
    pub fn is_finite(self) -> bool {
        self.x.is_finite() && self.y.is_finite()
    }
}

impl Vec2 {
    pub const ZERO: Vec2 = vec2(0.0, 0.0);
    pub fn to_pos2(self) -> Pos2 {
        pos2(self.x, self.y)
    }
    pub fn length_sq(self) -> f32 {
        self.x * self.x + self.y * self.y
    }
    pub fn length(self) -> f32 {
        self.length_sq().sqrt()
    }
    pub fn dot(self, o: Vec2) -> f32 {
        self.x * o.x + self.y * o.y
    }
    pub fn normalized(self) -> Vec2 {
        let l = self.length();
        if l > 0.0 { self * (1.0 / l) } else { self }
    }
    pub fn abs(self) -> Vec2 {
        vec2(self.x.abs(), self.y.abs())
    }
}

impl Add<Vec2> for Pos2 {
    type Output = Pos2;
    fn add(self, v: Vec2) -> Pos2 {
        pos2(self.x + v.x, self.y + v.y)
    }
}
impl AddAssign<Vec2> for Pos2 {
    fn add_assign(&mut self, v: Vec2) {
        *self = *self + v;
    }
}
impl Sub<Vec2> for Pos2 {
    type Output = Pos2;
    fn sub(self, v: Vec2) -> Pos2 {
        pos2(self.x - v.x, self.y - v.y)
    }
}
impl SubAssign<Vec2> for Pos2 {
    fn sub_assign(&mut self, v: Vec2) {
        *self = *self - v;
    }
}
impl Sub for Pos2 {
    type Output = Vec2;
    fn sub(self, o: Pos2) -> Vec2 {
        vec2(self.x - o.x, self.y - o.y)
    }
}
impl Add for Vec2 {
    type Output = Vec2;
    fn add(self, o: Vec2) -> Vec2 {
        vec2(self.x + o.x, self.y + o.y)
    }
}
impl AddAssign for Vec2 {
    fn add_assign(&mut self, o: Vec2) {
        *self = *self + o;
    }
}
impl Sub for Vec2 {
    type Output = Vec2;
    fn sub(self, o: Vec2) -> Vec2 {
        vec2(self.x - o.x, self.y - o.y)
    }
}
impl Mul<f32> for Vec2 {
    type Output = Vec2;
    fn mul(self, k: f32) -> Vec2 {
        vec2(self.x * k, self.y * k)
    }
}
impl Mul<Vec2> for f32 {
    type Output = Vec2;
    fn mul(self, v: Vec2) -> Vec2 {
        v * self
    }
}
impl Neg for Vec2 {
    type Output = Vec2;
    fn neg(self) -> Vec2 {
        vec2(-self.x, -self.y)
    }
}

impl Rect {
    /// Empty rectangle that any `extend_with` / `union` replaces.
    pub const NOTHING: Rect = Rect { min: pos2(f32::INFINITY, f32::INFINITY), max: pos2(f32::NEG_INFINITY, f32::NEG_INFINITY) };
    pub fn from_min_max(min: Pos2, max: Pos2) -> Rect {
        Rect { min, max }
    }
    pub fn from_min_size(min: Pos2, size: Vec2) -> Rect {
        Rect { min, max: min + size }
    }
    pub fn from_center_size(c: Pos2, size: Vec2) -> Rect {
        Rect { min: c - size * 0.5, max: c + size * 0.5 }
    }
    pub fn from_two_pos(a: Pos2, b: Pos2) -> Rect {
        Rect { min: pos2(a.x.min(b.x), a.y.min(b.y)), max: pos2(a.x.max(b.x), a.y.max(b.y)) }
    }
    pub fn extend_with(&mut self, p: Pos2) {
        self.min = pos2(self.min.x.min(p.x), self.min.y.min(p.y));
        self.max = pos2(self.max.x.max(p.x), self.max.y.max(p.y));
    }
    pub fn union(self, o: Rect) -> Rect {
        Rect { min: pos2(self.min.x.min(o.min.x), self.min.y.min(o.min.y)), max: pos2(self.max.x.max(o.max.x), self.max.y.max(o.max.y)) }
    }
    pub fn center(&self) -> Pos2 {
        pos2((self.min.x + self.max.x) * 0.5, (self.min.y + self.max.y) * 0.5)
    }
    pub fn width(&self) -> f32 {
        self.max.x - self.min.x
    }
    pub fn height(&self) -> f32 {
        self.max.y - self.min.y
    }
    pub fn size(&self) -> Vec2 {
        self.max - self.min
    }
    pub fn contains(&self, p: Pos2) -> bool {
        p.x >= self.min.x && p.x <= self.max.x && p.y >= self.min.y && p.y <= self.max.y
    }
    pub fn intersects(&self, o: Rect) -> bool {
        self.min.x <= o.max.x && o.min.x <= self.max.x && self.min.y <= o.max.y && o.min.y <= self.max.y
    }
    pub fn expand(self, m: f32) -> Rect {
        Rect { min: self.min - vec2(m, m), max: self.max + vec2(m, m) }
    }
    pub fn is_positive(&self) -> bool {
        self.width() > 0.0 && self.height() > 0.0
    }
    pub fn is_finite(&self) -> bool {
        self.min.is_finite() && self.max.is_finite()
    }
    pub fn left(&self) -> f32 {
        self.min.x
    }
    pub fn right(&self) -> f32 {
        self.max.x
    }
    pub fn top(&self) -> f32 {
        self.min.y
    }
    pub fn bottom(&self) -> f32 {
        self.max.y
    }
}

impl Color32 {
    pub const fn from_rgb(r: u8, g: u8, b: u8) -> Color32 {
        Color32([r, g, b])
    }
    pub fn r(&self) -> u8 {
        self.0[0]
    }
    pub fn g(&self) -> u8 {
        self.0[1]
    }
    pub fn b(&self) -> u8 {
        self.0[2]
    }
    /// `#rrggbb`, for SVG export.
    pub fn hex(&self) -> String {
        format!("#{:02x}{:02x}{:02x}", self.0[0], self.0[1], self.0[2])
    }
}

#[cfg(feature = "egui")]
mod egui_conv {
    use super::*;
    impl From<Pos2> for egui::Pos2 {
        fn from(p: Pos2) -> Self {
            egui::pos2(p.x, p.y)
        }
    }
    impl From<egui::Pos2> for Pos2 {
        fn from(p: egui::Pos2) -> Self {
            pos2(p.x, p.y)
        }
    }
    impl From<Vec2> for egui::Vec2 {
        fn from(v: Vec2) -> Self {
            egui::vec2(v.x, v.y)
        }
    }
    impl From<egui::Vec2> for Vec2 {
        fn from(v: egui::Vec2) -> Self {
            vec2(v.x, v.y)
        }
    }
    impl From<Rect> for egui::Rect {
        fn from(r: Rect) -> Self {
            egui::Rect::from_min_max(r.min.into(), r.max.into())
        }
    }
    impl From<egui::Rect> for Rect {
        fn from(r: egui::Rect) -> Self {
            Rect::from_min_max(r.min.into(), r.max.into())
        }
    }
    impl From<Color32> for egui::Color32 {
        fn from(c: Color32) -> Self {
            egui::Color32::from_rgb(c.0[0], c.0[1], c.0[2])
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn rect_and_vector_maths() {
        let mut r = Rect::NOTHING;
        r.extend_with(pos2(1.0, 2.0));
        r.extend_with(pos2(-1.0, 4.0));
        assert_eq!(r, Rect::from_two_pos(pos2(1.0, 4.0), pos2(-1.0, 2.0)));
        assert_eq!(r.center(), pos2(0.0, 3.0));
        assert!(r.contains(pos2(0.0, 3.0)) && !r.contains(pos2(2.0, 3.0)));
        assert_eq!((pos2(3.0, 4.0) - Pos2::ZERO).length(), 5.0);
        assert_eq!(Rect::NOTHING.union(r), r);
    }
}
