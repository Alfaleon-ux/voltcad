# Changelog

## 1.7.1: 2026-12-16

Patch/iterative update (`1.7.1`): fixes side-menu/oscilloscope overlap, replaces multi-tenant workspaces with collaboration & public sharing, encrypts user profile re-registration, adds lazy chunked loading, and adapts the UI for mobile and tablet devices.

### Fixed
- **Side tool rail vs Oscilloscope overlap:** Placed the left tool rail before the bottom diagnostics panel, added vertical scroll/clipping protection, and refined cell sizing so the Settings gear icon and rail border never overlap the `OSCILLOSCOPE` bar on shorter windows.

### Changed
- **Collaboration Workspace & Public Sharing (replaces multi-tenant):** Removed multi-tenant workspace creation (`+ New`); users now have one personal workspace and can invite collaborators (`Owner` / `Editor` / `Viewer` roles), switch to workspaces shared with them, configure per-user workspace preferences as well as owner workspace visibility (`Private`, `Public View & Fork`, `Public Edit`), and generate or revoke public share links (`/s/<slug>`).
- **User Settings & Encrypted Profile Re-Registration:** Added mandatory profile re-onboarding and a dedicated User Profile & Security menu. Personal details (full name, email, role, organization) are encrypted at rest with AES-256-GCM (AAD bound to `user_id`) and HMAC-SHA-256 email blind indexing; UI displays the user's chosen `displayName` instead of email.
- **Lighter Lazy / On-Demand Loading:** Split glossary categories and per-lesson quizzes into chunked JSON files fetched on demand; added paginated `GET /api/projects` loading (`limit`/`offset`/`q`) with `LOAD MORE`; eliminated per-frame JSON serialization in `VoltApp::ui`; cached `phase::analyze`, `erc_issues`, and Home template previews; added `release-wasm` (`opt-level = "z"`) and streaming WASM download progress.
- **Responsive Mobile / Tablet / Desktop UI:** Added `DeviceClass` (`Phone < 720 px`, `Tablet < 1100 px`, `Desktop >= 1100 px`), compact mobile top bar, scrollable bottom tool bar, stacked Oscilloscope plot + controls on narrow screens, multi-touch pinch-to-zoom & pan, and mobile bottom-sheet modals in the web shell while preserving the technical-blueprint design system.

## 1.7.0: 2026-12-13

Minor release: a smaller program, and the glossary and quizzes come from the internet. Files from earlier versions open unchanged.

### Changed
- The **glossary and the quiz banks are downloaded** when you first open the glossary or a quiz, from GitHub over HTTPS. Nothing about you or your drawings is sent. A copy is kept on the Mac, so they work offline; it is refreshed after 7 days, and a download that fails the check never replaces a good copy. While it loads, Voltå shows LOADING; if it fails, TRY AGAIN.
- START QUIZ is always enabled; the lesson page says "TEN QUESTIONS" until the quiz is loaded.
- Settings > Privacy says what the download is.
- The data lives in `content/learning.json` (one file instead of 23 inside the program).
- Smaller release build (link-time optimisation, stripped symbols) and lighter debug builds.

## 1.6.0: 2026-12-13

Minor release: new features, and files from earlier versions open unchanged.

### Added
- **Datasheet settings** in the properties of a part, with the source named below them. They act on the symbol, the simulation and the BOM:
  - push-button: NO or NC, spring return or push-push, cap colour; pilot lamp: lens colour, shown as its IEC 60757 letter code;
  - overload relay: LRD range, setting Ir, trip class, manual or automatic reset;
  - proximity and photo sensors: PNP or NPN, NO or NC, size with its sensing distance, supply; switches and set-point sensors: contact and set-point;
  - timer relay: function and time.
  - breakers, fuses, coils, motors, transformers and supplies: their standard ratings as a list.
- **Glossary** in the Learning hub, in English and Indonesian with search: 160 ANSI / IEEE C37.2 device numbers, 151 electrical terms and 88 industry terms, each with its sources.
- **Question banks** for the quiz: more than 100 questions for each of the 18 lessons. A round draws ten at random and shuffles the answers; 8 of 10 passes.
- `--hub glossary`, `--hub quiz` and `--select <tag>`, for screenshots.

### Changed
- Picking a part on the sheet brings its properties into view.

### Fixed
- The properties of a part no longer sit in a small scroll area of their own.
- The output label of 3-wire sensors (PNP, TB...) no longer covers the BK terminal.

## 1.5.0: 2026-12-13

### Added
- **Home screen** at start (File > Home, ⇧⌘H): new project, open project, continue drawing, examples, recent projects, learning progress and the registered libraries. Schneider Electric is listed by name.
- **Fit to screen** button on the drawing toolbar (also ⌘0 or F). Part tags and notes now stay inside the view.
- `--play` starts the simulation at launch, for screenshots.

### Changed
- Lessons style across the app: numbered cards, dot-matrix numbers and headings. Panel splits, spacing and type sizes follow the golden ratio.
- The simulation readout under the pointer updates once per second.

### Fixed
- Oscilloscope controls wrap instead of running past the window edge, and the panel's close button shows its symbol.

## 1.4.0: 2026-12-12

Minor release: new features, and files from 1.3.0 still open unchanged.

### Added
- **Isometric component studies** in the Learning hub for six parts: LC1D09 contactor, iC60N C16 breaker, LRD10 overload relay, GV2ME10 motor breaker, XB5AA31 push-button and XB5AS8445 emergency stop.
  - The IEC symbol sits beside an isometric drawing. ASSEMBLED / EXPLODED and the EXPLODE slider take it apart (0.9 s; instant under Reduce motion).
  - Pointing at a part, a symbol terminal or a row in the PARTS list highlights the same part everywhere.
  - A datasheet card with sources, EXPORT SVG, and an assembled + exploded page in the lesson PDF.
- **Inspector thumbnail** with OPEN IN LEARNING HUB for parts that have a study.
- Library packs can carry isometric models (optional `iso` list, checked before install). Built-in pack is now 1.1.0.
- **Unsaved changes bar** in Settings with DISCARD and APPLY. Changed rows carry a red dot until applied; APPLY answers SAVED, or says when the file could not be written. Leaving Settings still applies the changes.
- **Search marks** in the hubs: matches are underlined in red, Enter goes to the first one, Esc clears the search before it closes the hub.
- Command line: `--study <id>`, `--explode 0..1`, `--size WxH` and `--dark`, for screenshots.

### Changed
- Lessons are laid out as cards: a dot-matrix lesson number, types and applications side by side, wiring as numbered steps with terminal chips, one card per fault with cause and check, and Voltå with the quiz and previous / next buttons.
- A fault case frames only the faulty part in red and puts the fault text in free space, joined by a dashed line.
- Command line: `--lesson <id>`, for screenshots.
- Learning hub: grey card captions, hover / pressed / focus states, a progress line, stepped sliders with labels, a sliding tab underline, empty states with Voltå, and VoiceOver labels on the new controls.
- Settings hub: a row of chips is one Tab stop and the arrow keys change the choice; sliders show their value in brackets and double-click resets them; the time step is a slider; disabled buttons say why.
- RESTORE DEFAULTS also keeps favourite parts.
- Below 1100 px the hub's rail moves to the top and the side panel becomes a PANEL drawer. The window can now be 960 px wide (was 1100).

### Fixed
- Labels no longer cover symbols, wires or each other, on the canvas, in the lessons and in exports: a blocked label moves to a free place beside its part.
- Earth symbols: the wire ends at the top terminal instead of running through the bars (IEC 60617). The timer example is redrawn, and the rule check warns about drawings that still do it.
- Pin names of three-pole parts no longer run into the next pole's wire.
- Zoom to fit keeps the drawing above the status line and follows the window until the view is moved.
- Lesson tables no longer break words in narrow columns; the bookmark and favourite marks are drawn instead of an empty box.
- With a hub open, arrow keys, Delete, Tab and tool keys no longer edit the hidden drawing.
- Rows of pill buttons wrap instead of pushing the hub's side panel out of place.
- A title block text over 60 bytes with accented letters could crash the app when settings were checked.
- Autosave and opening a file no longer save Settings changes that were not applied yet.
- While a new shortcut key is being recorded, the key no longer also runs its old action; Esc cancels.
- Crashes: ASK AI on a long netlist with Ω or µ in it, PLAY with a symbol from a missing library or on an empty drawing, undo / delete / cut in the middle of a drag, and dragging after opening a file with a one-point wire.
- Very large drawings no longer freeze the window: PLAY says when a drawing is too large to simulate.
- Edit menu commands no longer change the hidden drawing while a hub is open.
- The Ask AI key field stays while you type, and a request ends after 2 minutes at most.
- A damaged settings file is kept as `settings.json.bad` instead of being overwritten.
- Autosave waits until the simulation is stopped.

### Security and privacy
- **Unsaved changes are asked about** (Save / Don't Save / Cancel) before New, Open, examples, lessons, a dropped file or Quit replaces the drawing.
- Exported settings profiles no longer contain the recent files list, and importing one never switches Ask AI on.
- Feedback keeps a copy of the drawing (`drawing.svg`) instead of a picture of the window with your email address in it.
- Saving keeps a file's permissions and links. Exports are written as safely as projects.
- Ask AI doesn't follow redirects, so the key can't reach another host.
- Project files and library packs are checked more strictly; BOM values that look like formulas are made harmless.
- Full list: `docs/AUDIT_1.4.0.md`.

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
