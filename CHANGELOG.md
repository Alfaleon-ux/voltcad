# Changelog

## 1.3.0: 2026-12-12

Minor release: new features, and files from 1.2.0 still open unchanged.

### Added
- **Unified hubs.** Learning, Settings, Feedback and Donate are full-window screens inside the main window. They share one layout: numbered cards, a rail of bracket-corner icons, a right panel with tabs, search, checkbox list, pill sliders and buttons. Esc or the back arrow returns to the drawing, which keeps its state and its running simulation. Shortcuts: ⌘, Settings, ⌘L Learning.
- **Interactive Learning Hub.**
  - Component study draws the real IEC symbols with labelled terminals, leader-line callouts, terminal hover and a "try it" coil animation.
  - "Learning from event" cases (LFE-084…091) show symptom, root cause and action next to a live mini-schematic with the fault marked.
  - TEST CIRCUIT opens a case in the simulator with a hidden fault: find it and name the part. Score and time are saved.
  - The quiz shows one question at a time with instant feedback.
  - Difficulty (L1–L3) and fault-rate sliders; bookmarks; a PDF lesson sheet.
  - Lessons and cases are data files (`lessons.json`, `cases.json`).
- **Settings Hub** with GENERAL · DRAFTING · SIMULATION · LIBRARIES · PRIVACY · SHORTCUTS tabs, bracket chips, search that jumps to a setting, RESTORE DEFAULTS (asks first), APPLY, and export/import of a settings profile (checked and clamped). Only settings that really work are shown.
- **Feedback Hub**: dot-matrix star rating, categories (Bug, Idea, Symbol request, Learning content, Other), a drawing preview, and a list of earlier feedback. Feedback is still saved locally and sent only through a mail draft after consent.
- **Donate Hub** with GitHub Sponsors, Ko-fi, Saweria and Trakteer (links in `DONATE_LINKS`; placeholders show "coming soon"). Text in English and Indonesian. Also Help › Support VoltCAD… and a heart in the toolbar.
- **Voltå on the hubs** with moods (thinking, happy, worried, celebrating, sleepy, blinking), electric-sound bubbles and tips on click. Respects Show mascot and Reduce motion.
- **Box select and group editing.**
  - Window and crossing select; Shift adds, ⌘ toggles; ⌘A.
  - Group move with rubber-band wires, group rotate/mirror, delete, and copy/cut/paste/duplicate including the wires between parts, with designators renumbered.
  - Arrow-key nudge, Tab to cycle parts, a keyboard focus ring, and "N items selected" in the inspector.
- **Versioned library packs** (`.voltlib`).
  - The built-in pack `voltcad.builtin`; installed packs live in `~/Library/Application Support/VoltCAD/libraries/<id>/<version>.voltlib`.
  - Install (dialog or drag-and-drop), update, downgrade (asks first), disable, remove and export.
  - Every entry is checked before install; a pack with refused entries is never installed half-way.
  - Pack symbols are namespaced `<pack>:<id>`; built-in symbols keep `lib:<id>`.
  - Symbols from a missing pack open as dashed placeholders with a "Missing library" rules-check warning.
  - The component library gets a pack filter and pack badges.
  - `user_symbols.json` moves once into pack `user.imported`.
- `docs/AUDIT_1.3.0.md`, `docs/VERSIONING.md`, `deny.toml`.

### Changed
- "Ask AI" is off by default.
- Rules-check alert kinds can be switched off in Settings.
- Simulation speed now has 0.5×, 1×, 2× and 5×.
- Light theme: secondary text is darker (5.2:1 contrast).

### Fixed
- Footer typo: "STANDART" is now "STANDARD".
- Large drawings: the netlist is rebuilt only when the drawing changes and uses a spatial grid. 5 000 parts now take 13 ms instead of 465 ms.
- Yanked dependencies updated (serde 1.0.230, owned_ttf_parser 0.25.3).
