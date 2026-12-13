//! VoltCAD core: everything except the user interface. No UI crate, no file system and no network, so the
//! same code runs in the desktop app, in tests and in the browser (wasm32).

pub mod components;
pub mod config;
pub mod content;
pub mod examples;
pub mod export;
pub mod geom;
pub mod glossary;
pub mod iso;
pub mod layout;
pub mod lessons;
pub mod library;
pub mod netlist;
pub mod phase;
pub mod project;
pub mod sim;
pub mod solver;

/// The document model under one name: project, parts, wires, notes and simulation settings.
pub mod model {
    pub use crate::components::{Component, Kind};
    pub use crate::project::{Note, Project, SimSettings, Wire};
}
