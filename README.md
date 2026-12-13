# VoltCAD

Electrical CAD, wiring and simulation in pure Rust (egui/eframe). One codebase: macOS now, Windows and the
web prepared.

## Layout

| Path | What |
|------|------|
| `crates/voltcad-core` | No UI, no file system, no network. Model and `.voltcad` format (JSON/RON, `format_version` 2 with migration from 1.2), IEC symbols and library, netlist with ERC (sheet-aware, equal net names connect across sheets), MNA solver and device logic, headless `sim::Sim` API, SVG/PDF/BOM export (one PDF page per sheet, zone grid, coil↔contact cross-references, wire numbers), examples, lesson data. Builds for `wasm32-unknown-unknown`. `geom` has its own `Pos2/Vec2/Rect/Color32`; the `egui` feature adds `From` conversions. |
| `crates/voltcad-app` | The egui app (lib + `voltcad` binary): canvas, panels, scope, settings, Learning, feedback, mascot, themes. `src/platform/` holds everything OS-specific: `macos.rs` (native menu via muda, dialogs, `open`), `windows.rs`, `web.rs` (stubs), `desktop.rs` (rfd, ureq). `index.html` + `Trunk.toml` for the web build. |
| `content/` | `learning.json`: the glossary and the quiz banks. Not compiled in: the app downloads it when the glossary or a quiz is opened and keeps a copy on disk for offline use (refreshed after 7 days). |
| `assets/` | Voltå icon: `VoltCAD.icns`, PNGs (rendered by `voltcad --icons <dir>`). |
| `packaging/` | Entitlements, privacy manifest, Info.plist (document type `com.voltcad.project`). |
| `scripts/` | `check.sh` (all checks), `make-icons.sh`, `release-macos.sh` (universal binary → .app/.dmg → sign → notarize). |
| `archive/swift-attempt/` | The abandoned Swift package, kept for reference; not built. |
| `docs/` | Security and UX audits. |

## Commands

```sh
cargo run -p voltcad-app                      # the desktop app
cargo test --workspace                        # all tests
sh scripts/check.sh                           # tests + wasm + Windows checks + "no egui in core"
sh scripts/release-macos.sh                   # VoltCAD.app + VoltCAD.dmg (needs cargo-packager)
cd crates/voltcad-app && trunk build --release   # web build (prepared; file open/save are stubs)
```

Headless simulation:

```rust
let mut sim = voltcad_core::sim::Sim::new(&voltcad_core::examples::dol_starter())?;
sim.press("S2")?; sim.step(0.06)?; sim.release("S2")?; sim.step(2.0)?;
let motor = sim.reading("M1", voltcad_core::components::Kind::Motor3Ph);
```
