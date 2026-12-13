//! Learning content lives in voltcad-core (lessons.json, cases.json, isometric models) and is shown by the
//! Learning hub (`hubs.rs`). Here: the isometric painter and the component study cards.

pub mod iso;
pub mod lesson;
pub mod online;
pub mod study;

pub use voltcad_core::lessons::*;
