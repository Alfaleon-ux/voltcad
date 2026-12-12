# VoltCAD 1.3.0: audit

Release audit for 1.3.0, which adds the hubs, box select and library packs. It builds on `SECURITY_AUDIT.md` and `UX_AUDIT.md` (1.2.0).

Severity: **High** = fix in this release · **Medium** = fix soon · **Low** = polish.
Status: **Fixed** (in 1.3.0) · **Open** (planned) · **Info**.

## Findings

| ID | Area | Finding | Severity | Status |
|----|------|---------|----------|--------|
| A1 | Editing | Selection was single-item only. `Select All` only highlighted parts. Copy/paste took one part and no wires. | High | **Fixed.** The selection is now a set of parts, wires and notes (`canvas/select.rs`). Box select works left→right (window) and right→left (crossing). Shift adds, ⌘ toggles, a click on empty canvas or Esc clears, and ⌘A selects everything on the sheet. Group move keeps wires attached to unselected parts (rubber-band). Group rotate/mirror turn about the group's centre. Delete, ⌘C/⌘X/⌘V/⌘D copy the wires between selected parts and renumber designators on paste. The inspector shows "N items selected" with shared fields. Each action is one undo step. Tests: `window_and_crossing_select_differ`, `group_move_keeps_wires_connected_and_paste_renumbers`. |
| A2 | UI consistency | Learning, Settings and Feedback were floating windows that didn't match the main window. | Medium | **Fixed.** All four hubs (Learning, Settings, Feedback, Donate) replace the canvas area. They are built from one shared layout (`hub.rs`): numbered cards, rail, tabs, search, checkbox list, pill sliders, pill buttons and footer. |
| A3 | Branding | Footer read "STANDART". | Low | **Fixed.** Now "ELECTRICAL INDUSTRIES STANDARD CAD". |
| A4 | Privacy | "Ask AI" was on by default. | Medium | **Fixed.** `ai_enabled` now defaults to false (test in `settings.rs`). Settings files that already exist keep the choice saved in them. |
| A5 | Security (S13) | Imported symbols had no version, no identity and no per-entry checks. | Medium | **Fixed.** Libraries are now versioned packs (`library/packs.rs`, `packs.rs`). The manifest needs an id, a version and `min_app`. Every entry is checked before install: required fields, unique ids, pins on the drawing, model pins that exist, known primitives and models. Limits: 5 000 symbols and 20 MB per pack. A pack with any refused entry is not installed, and you get the full list of refused entries. Packs that need a newer app are refused. Downgrades ask first. 1.2 imports move once into `user.imported`. |
| A6 | Accessibility (U13/U14) | No keyboard editing on the canvas. | Medium | **Fixed.** Arrow keys nudge one grid step (Shift: five). Tab and Shift-Tab cycle through parts. A dashed focus ring shows the keyboard focus. Rail, chip and checkbox widgets expose VoiceOver roles and labels. |
| A7 | Sandbox (S8) | With App Sandbox on, Open Recent needs security-scoped bookmarks. | Medium | **Open.** Unsigned and unsandboxed builds are not affected. Planned for the first sandboxed release: `NSURL bookmarkData(options: .withSecurityScope)`. |
| A8 | Model | Multiple sheets per project. | Info | **Done in 1.3.0** (workspace release). The format version is 2 and migrates 1.2 files. |
| A9 | Performance | The netlist was rebuilt every frame, and connection search was O(points × segments). With 5 000 parts that took 465 ms per frame. | High | **Fixed.** The connection search uses a spatial grid, junction detection is linear, and the netlist is rebuilt only when the drawing changes. 5 000 parts: netlist 13 ms, save 4–9 ms (`tests/perf.rs`, release build). Box selection is a linear scan done once, when the band is released. |
| A10 | Contrast (WCAG 2.2 AA 1.4.3) | Light-theme secondary text `#76746E` on `#F6F4EE` measured 4.25:1. | High | **Fixed.** Now `#68665F`: 5.22:1. Other measured pairs: dark ink 16.7:1, dark secondary 4.98:1, light ink 13.7:1. The new hub screens use only these colours, with `faint` reserved for disabled controls. |
| A11 | Menus | Every menu item must do something. | Info | Checked by script: every `Cmd` has a handler in `run_cmd`, and every menu entry maps to a `Cmd`. New entries: Help › Learning Hub (⌘L), Rate & Feedback…, Support VoltCAD…. |
| A12 | Settings | Only settings that really work are shown. | Info | Settings Hub cards only show settings that VoltCAD reads. Not added because they would do nothing yet: grid frequency (sources carry their own frequency), audible alarms and chimes (no audio output), sync and developer toggles. |
| A13 | Data handling | No `unwrap()` on user data. | Info | Profile import goes through `Settings::from_profile`: object check, typed parse, clamped values, `read_limited` 20 MB. Packs and projects return errors. The remaining `unwrap`s are in tests or on compiled-in data. |
| A14 | Donate | The app must never handle payments. | Info | Donate links live in the `DONATE_LINKS` table and open in the browser through the platform layer (`/usr/bin/open`, one argument, no shell). Placeholder links stay disabled ("coming soon"); test `donate_placeholders_are_disabled`. |
| A15 | Feedback | Nothing is sent automatically. | Info | Unchanged rules, now inside the hub. Feedback is saved locally. SEND BY EMAIL is enabled only after the consent tick and opens a draft in the user's own mail app. |

## Tool results (Dec 12 2026)

| Check | Result |
|-------|--------|
| `cargo clippy --workspace --all-targets -- -D warnings` | Pass (0 warnings). |
| `cargo test --workspace` | Pass: 10 app + 33 core unit + 4 export/files + 10 simulation tests. |
| `cargo build -p voltcad-core --target wasm32-unknown-unknown` | Pass. |
| `cargo check -p voltcad-app --target wasm32-unknown-unknown` / `x86_64-pc-windows-msvc` | Pass. |
| `cargo audit` (529 crates) | No vulnerabilities. Four yanked crates (serde 1.0.229 ×3, owned_ttf_parser 0.25.1) were updated. Four transitive crates are flagged as unmaintained: `ttf-parser` (egui fonts) and `zbus_names`/`zvariant`/`zvariant_derive` (rfd's Linux backend). They are reported, not fatal; re-check each release. |
| `cargo deny check` (`deny.toml`) | advisories ok, bans ok, licenses ok, sources ok. 25 duplicate-version warnings, all transitive (objc2, windows, syn…). |

## Not checked

- VoiceOver was not run end to end. Roles and labels were set and checked in code only.
- A sandboxed, signed build was not tested (no certificate on this machine).
