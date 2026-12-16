<div align="center">

<img src="assets/icon/icon_128.png" width="96" alt="VoltCAD Logo">

# VoltCAD

**Electrical CAD, IEC 60617 wiring, real-time MNA circuit simulation, and interactive learning — built in pure Rust for Desktop and WebAssembly.**

[![Rust](https://img.shields.io/badge/Rust-2024%20Edition-000000?style=flat-square&logo=rust)](https://www.rust-lang.org/)
[![WebAssembly](https://img.shields.io/badge/WebAssembly-wasm32-654FF0?style=flat-square&logo=webassembly)](https://webassembly.org/)
[![Cloudflare Workers](https://img.shields.io/badge/Cloudflare-Workers%20%2B%20D1-F38020?style=flat-square&logo=cloudflare)](https://workers.cloudflare.com/)
[![GitHub Sponsors](https://img.shields.io/badge/Sponsor-GitHub%20Sponsors-EA4AAA?style=flat-square&logo=githubsponsors)](https://github.com/sponsors/Alfaleon-ux)
[![Saweria](https://img.shields.io/badge/Donate%20(ID)-Saweria%20QRIS-FAAD14?style=flat-square)](https://saweria.co/Voltcad)

<br>

<img src="shots/1.5.0/simulation.png" alt="VoltCAD Live Simulation Preview" width="900">

</div>

---

## Highlights

VoltCAD is a single-codebase industrial electrical CAD and simulator powered by [`egui`](https://github.com/emilk/egui) / `eframe`. It runs natively on macOS (and Windows) as well as directly in modern browsers via WebAssembly on Cloudflare Workers with multi-tenant Google sign-in and D1 cloud workspaces.

### 1. Electrical CAD & Multi-Sheet Drafting
- **IEC 60617 Symbols & Datasheet-Backed Parts:** Configure push-buttons (NO/NC, spring return/push-push, cap color), pilot lamps (IEC 60757 letter codes), thermal overload relays (LRD range, `Ir` setting, trip class, manual/auto reset), 3-wire proximity/photo sensors (PNP/NPN, NO/NC), timers, breakers, fuses, contactors, and 3-phase motors.
- **Smart Drafting & Group Editing:** Orthogonal wiring, auto-wire, box/crossing selection, group move/rotate/mirror, copy/cut/paste with automatic designator renumbering, and obstacle-aware label placement.
- **Multi-Sheet & Cross-References:** Nets with matching names connect across sheets; electrical rules checks (ERC/DRC) detect shorts, floating pins, duplicate designators, dangling wires, and orphan contacts.
- **Versioned Library Packs (`.voltlib`):** Install, update, downgrade, disable, or export custom symbol and isometric component packs with schema validation before installation.
- **Production Exports:** Multi-page PDF (one page per sheet with zone grid, title block, and coil↔contact cross-references), clean SVG, and formula-injection-safe BOM CSV.

### 2. Real-Time MNA Simulation & Oscilloscope
- **Modified Nodal Analysis (MNA) Solver:** Simulates AC/DC power and control circuits with realistic contactor pickup/dropout delays, thermal overload curves, fuse blowing, timer relays, and 3-phase motor stall/phase-loss behavior.
- **Interactive Live Controls:** Click breakers, emergency stops, push-buttons, fuses, and overload resets directly on the schematic while running at `0.5×`, `1×`, `2×`, or `5×` speed.
- **Phase Colour Schemes & Live Scope:** Switch between IEC, US/Indonesian, and Okabe-Ito color-blind-safe phase schemes (with striped PE earth conductors), inspect live hover readouts, and plot waveforms in the built-in oscilloscope.
- **Headless Rust API:** Automate circuit tests and fault checks in pure Rust with `voltcad_core::sim::Sim`.

### 3. Interactive Learning Hub
- **18 Structured Lessons & Examples:** Includes DOL 3-phase motor starter, Star-Delta starter, Forward/Reverse with interlock, On-delay timer, and RC low-pass filter.
- **Assembled & Exploded Isometric Component Studies:** Interactive 3D-projected isometric breakdowns for 6 industrial Schneider Electric components (`LC1D09` contactor, `iC60N C16` MCB, `LRD10` overload relay, `GV2ME10` motor breaker, `XB5AA31` push-button, `XB5AS8445` emergency stop) with synchronized pin/part highlighting and PDF/SVG export.
- **Fault-Finding Cases (`LFE-084`–`LFE-091`):** Practice diagnosing hidden faults inside the real simulator using meters and oscilloscope traces.
- **Bilingual Glossary & Question Banks (EN / ID):** 160 ANSI/IEEE C37.2 device numbers, 151 electrical terms, 88 industry terms, and 100+ randomized quiz questions per lesson (fetched on demand from `content/learning.json` and cached offline).

### 4. Desktop & Multi-Tenant Cloud Web
- **Native Desktop:** Sandboxed macOS `.app` / `.dmg` with native menu bar, file associations (`.voltcad`), local atomic saves, and offline-first storage.
- **Cloudflare Workers + D1 Web Edition:** Google OAuth2/OIDC (PKCE) authentication, shared team workspaces, email invitations, role-based membership, optimistic revision locking (`x-voltcad-rev`), and CSP-hardened static WASM serving.

### 5. Privacy & Security
- **Zero Telemetry & Offline-First:** No analytics, tracking, or background update checks.
- **Defensive File Handling:** Strict validation (`Project::validate`) and size caps (20 MB) protect against malformed or hostile `.voltcad` and `.voltlib` files; atomic writes prevent truncated saves.
- **Opt-In AI Troubleshooting:** Built-in rule-based diagnostics run completely locally; optional "Ask AI" (Anthropic Claude) is off by default and sends circuit context only when explicitly triggered with your own key.

---

## Screenshots

<table>
  <tr>
    <td align="center" width="50%">
      <img src="shots/1.5.0/home.png" alt="Home Hub" width="100%">
      <br><sub><b>Home Hub</b> — Project templates, recent/workspace projects &amp; learning progress</sub>
    </td>
    <td align="center" width="50%">
      <img src="shots/1.5.0/drawing.png" alt="Schematic Editor" width="100%">
      <br><sub><b>Schematic Editor</b> — Multi-sheet IEC drafting &amp; datasheet properties</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="shots/1.4.0/contactor-exploded-dark.png" alt="Isometric Component Study" width="100%">
      <br><sub><b>Isometric Study</b> — Interactive assembled/exploded Schneider LC1D09</sub>
    </td>
    <td align="center" width="50%">
      <img src="shots/1.4.0/fault-case-dark.png" alt="Fault Finding Case" width="100%">
      <br><sub><b>Fault Cases</b> — Diagnose real circuit faults with live meters</sub>
    </td>
  </tr>
  <tr>
    <td align="center" width="50%">
      <img src="shots/1.7.0/glossary.png" alt="Bilingual Glossary" width="100%">
      <br><sub><b>Bilingual Glossary (EN / ID)</b> — ANSI/IEEE C37.2, electrical &amp; industry terms</sub>
    </td>
    <td align="center" width="50%">
      <img src="shots/1.4.0/lesson-dol-dark.png" alt="Interactive Lesson" width="100%">
      <br><sub><b>Learning Hub</b> — Wiring steps, faults, quizzes &amp; Voltå mascot</sub>
    </td>
  </tr>
</table>

---

## Architecture

```mermaid
flowchart LR
    Core["voltcad-core (no UI / no FS)\nModel, IEC Symbols, Netlist/ERC,\nMNA Solver, PDF/SVG/BOM Export"]
    App["voltcad-app (egui / eframe 0.38)\nCanvas, Scope, Hubs, Learning, Themes"]
    Desktop["Native Desktop\nmacOS (.app / .dmg) & Windows"]
    Wasm["Browser WASM (wasm32)\nAuth Gate + Workspace Bar"]
    Worker["Cloudflare Worker (web/worker.js)\nSecurity Headers + /api/* Router"]
    D1[("Cloudflare D1\nUsers, Workspaces,\nSessions, Projects")]

    Core --> App
    App --> Desktop
    App --> Wasm
    Wasm <-->|HTTPS / JSON| Worker
    Worker <--> D1
```

### Repository Layout

| Path | Description |
|------|-------------|
| [`crates/voltcad-core`](crates/voltcad-core) | UI-free core library: `.voltcad` v2 format (JSON/RON + v1.2 migration), IEC symbols & library packs, sheet-aware netlist & ERC, MNA solver, headless `sim::Sim` API, SVG/PDF/BOM exporters, examples, and lesson/case data. |
| [`crates/voltcad-app`](crates/voltcad-app) | `egui`/`eframe` GUI (`voltcad` binary + `voltcad_app` library): schematic canvas, oscilloscope, Home/Learning/Settings/Feedback/Donate hubs, Voltå mascot, and OS/Web platform adapters (`src/platform/`). |
| [`web/`](web) | Cloudflare Workers + Static Assets (`worker.js`, `wrangler.jsonc`), multi-tenant REST & Google OIDC API (`functions/api/[[path]].js`), D1 schema (`migrations/0001_start.sql`), web shell (`public/`), and SQLite integration tests (`test.mjs`). |
| [`content/`](content) | `learning.json` — bilingual EN/ID glossary and 18 lesson quiz banks served on demand. |
| [`assets/`](assets) | Voltå app icons (`VoltCAD.icns`, PNG icon set) and isometric references. |
| [`packaging/`](packaging) | macOS `Info.plist`, `VoltCAD.entitlements`, and `PrivacyInfo.xcprivacy`. |
| [`scripts/`](scripts) | `check.sh` (workspace tests + wasm + Windows checks), `build-web.sh` (release WASM + `web/dist/`), `make-icons.sh`, and `release-macos.sh`. |
| [`docs/`](docs) | Versioning policy, UX audit, and security/privacy audits. |

---

## Quick Start

### Prerequisites
- **Rust toolchain** (2024 edition) with `cargo`
- For WebAssembly builds:
  ```sh
  rustup target add wasm32-unknown-unknown
  cargo install wasm-bindgen-cli --version 0.2.130
  ```
- For Cloudflare Workers deployment & backend tests: **Node.js 22+** (for `node:sqlite`) and **Wrangler** (`npx wrangler`)

### Run & Test Locally (Desktop)

```sh
# Launch the native desktop app
cargo run -p voltcad-app

# Run all workspace unit & integration tests
cargo test --workspace

# Run full acceptance checks (tests + wasm32 + Windows check + core purity check)
sh scripts/check.sh

# Package macOS .app and .dmg (requires cargo-packager)
sh scripts/release-macos.sh
```

### Build & Deploy to Cloudflare Workers

**Cloudflare Workers Builds (Git Integration):**
- **Root directory:** `/`
- **Build command:** `sh scripts/build-web.sh`
- **Deploy command:** `npx wrangler deploy`

**Manual CLI Deploy (from repository root):**

```sh
# 1. Build the release WASM bundle and assemble web/dist/
sh scripts/build-web.sh

# 2. Run Cloudflare API & tenant-isolation tests
node --test web/test.mjs

# 3. Apply D1 database migrations & deploy
npx wrangler d1 migrations apply voltcad --remote -y
npx wrangler deploy

# 4. Configure Google OAuth credentials (set redirect URI to https://<your-worker-url>/api/callback)
npx wrangler secret put GOOGLE_CLIENT_ID
npx wrangler secret put GOOGLE_CLIENT_SECRET
```

### Headless Simulation API (Rust)

```rust
let mut sim = voltcad_core::sim::Sim::new(&voltcad_core::examples::dol_starter())?;
sim.press("S2")?;
sim.step(0.06)?;
sim.release("S2")?;
sim.step(2.0)?;
let motor = sim.reading("M1", voltcad_core::components::Kind::Motor3Ph);
```

---

## Support VoltCAD

VoltCAD is free and open-source software. If VoltCAD helps your engineering work, classroom teaching, or learning, you can support ongoing development, new IEC symbol libraries, and interactive lessons:

- **International:** [Sponsor on GitHub Sponsors](https://github.com/sponsors/Alfaleon-ux)
- **Indonesia (QRIS, GoPay, OVO, DANA):** [Dukung lewat Saweria](https://saweria.co/Voltcad)

You can also help by starring the repository, sharing VoltCAD, or reporting bugs and symbol requests via the in-app Feedback Hub.
