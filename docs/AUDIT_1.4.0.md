# VoltCAD 1.4.0: bug and privacy audit

Release audit for 1.4.0. It follows `AUDIT_1.3.0.md` and looks at two things: crashes and lost work, and everything that leaves the Mac or is written to disk.

Severity: **High** = crash, freeze or lost work in ordinary use, or a blocked release · **Medium** = needs an unusual file or setting, or exposes little · **Low** = polish.
Status: **Fixed** (in 1.4.0) · **Open**.

## Findings

| ID | Area | Finding | Severity | Status | Test |
|----|------|---------|----------|--------|------|
| B1 | Ask AI | Pressing ASK AI on a drawing with a long netlist cut the text at byte 12 000. If that fell inside a character such as Ω or µ, the app crashed and unsaved work was lost. | High | **Fixed.** Cut at a character boundary. | `finds_planted_faults` (extended) |
| B2 | Simulation | PLAY crashed on a drawing with a symbol from a library pack that isn't installed (its placeholder has no pins), and on an empty drawing. | High | **Fixed.** Both simulate; a pack symbol must also have the pins its model uses. | `a_missing_pack_symbol_simulates_and_an_empty_drawing_too`, `every_part_alone_survives` |
| B3 | Canvas | Undo, delete, cut or opening a file while dragging left the drag pointing at parts that no longer existed: crash on the next mouse move. The same held for a push-button held down while the simulation stopped. | High | **Fixed.** One reset (`Canvas::forget`) for every swap of the drawing. | `undo_and_delete_in_the_middle_of_a_drag`, `random_use_never_panics` |
| B4 | Files, canvas | A wire with no or one point (from a damaged file, or from dropping a part onto its neighbour) crashed the next drag. | High | **Fixed.** Such wires are dropped on opening and at the end of a drag. | `huge_values_and_odd_wires_are_repaired_or_refused` |
| B5 | Simulation | A very large drawing made the solver ask for a huge matrix or froze the window; long diagonal wires made the netlist search visit billions of cells. | High | **Fixed.** Over 3 000 unknowns PLAY says the drawing is too large. Simulation gets 50 ms per frame and a transient run 10 s. The netlist looks only through cells in use. | `long_diagonal_wires_and_large_drawings_stay_quick` |
| B6 | Files | New, Open, examples, lessons, fault cases, a dropped file and Quit replaced an unsaved drawing without asking, and undo was cleared too. | High | **Fixed.** VoltCAD asks Save / Don't Save / Cancel. ⌘Q now goes through the same question. Operating switches doesn't count as a change. | `unsaved_changes_are_asked_about_before_they_are_lost` |
| B7 | Sandbox | Saving writes a temporary file beside the target. The App Sandbox doesn't allow that, so every save in an App Store build would fail. | High | **Fixed.** Falls back to writing the file directly (not crash-safe; noted in the code). Tested with a folder that refuses new files, not in a real sandbox. | `saving_keeps_permissions_links_and_works_without_folder_access` |
| P1 | Feedback | The optional "screenshot of the current drawing" was really a picture of the window: the feedback form with the email address, not the drawing shown in the preview. | Medium | **Fixed.** The drawing alone is saved, as `drawing.svg`. The status line says it has to be added to the mail by hand. | No test; code read |
| P2 | Settings profile | An exported profile contained the recent files list: full paths with the user name and often client names. | Medium | **Fixed.** Left out on export; importing keeps your own list. | `a_shared_profile_has_no_file_paths` |
| P3 | Settings profile | Importing someone else's profile could switch Ask AI on. | Medium | **Fixed.** Import never changes that switch. | No test; code read |
| P4 | File permissions | Saving over a private file (0600) made it readable for other users of the Mac, replaced a symbolic link with a file, and left the temporary file behind after an error. | Medium | **Fixed.** Permissions and links are kept, the temporary file is removed, a read-only file is refused. | `saving_keeps_permissions_links_and_works_without_folder_access` |
| P5 | Ask AI | The request followed redirects, which could carry the API key to another host, and had no time limit (ASKING… for ever). | Medium | **Fixed.** No redirects, 120 s limit, and a request that dies reports it. | No test; needs a server |
| P6 | Library packs | A pack with the id `..` would be written one folder up, and removing `.` would delete every installed pack. | Medium | **Fixed.** Ids can't start with a dot; removal checks it again. | `hostile_packs_are_refused`, `install_upgrade_downgrade_remove_and_reject` (extended) |
| B8 | Library packs | Symbol drawings had no limit on numbers or text: a dashed line to 1e30 would never finish drawing. | Medium | **Fixed.** Coordinates up to 2 000, texts up to 200 bytes. | `hostile_packs_are_refused` |
| B9 | Files | Opened files weren't checked for endless or negative simulation settings, wire gauge, note positions, long names or thousands of sheets. | Medium | **Fixed.** Odd settings return to their defaults, the rest is refused with a message. | `huge_values_and_odd_wires_are_repaired_or_refused`, `damaged_files_never_panic` |
| B10 | Files | Each unknown symbol copied the whole symbol list, so a hostile file could fill the memory; past 65 535 symbols the index wrapped around to a wrong part. | Medium | **Fixed.** At most 300 missing symbols and 60 000 symbols in all. | `a_file_with_endless_missing_symbols_is_refused` |
| B11 | Settings | A damaged settings file was silently replaced by the defaults, learning progress included. `autosave_min: 0` saved on every frame. | Medium | **Fixed.** Values are clamped; a damaged file is kept as `settings.json.bad`. | `a_damaged_settings_file_is_kept_and_odd_values_are_clamped` |
| B12 | Menus | Edit menu commands still changed the hidden drawing while a hub was open (1.4.0 had fixed this for keys only). | Medium | **Fixed.** | `menu_commands_leave_the_drawing_alone_behind_a_hub` |
| B13 | Ask AI | The API key field disappeared after the first typed character, so a key could only be pasted. | Medium | **Fixed.** It stays unless the key comes from the environment. | No test; code read |
| B14 | Export | PDF, SVG and CSV exports could leave half a file over a good one when the disk was full. | Medium | **Fixed.** Same safe write as projects. | Uses `write_atomic` (tested) |
| B15 | Undo | 200 undo steps of a 5 000-part drawing could take more than 1 GB. | Medium | **Fixed.** Also limited to 256 MB. | No test |
| P7 | Sandbox (1.3.0 A7) | With the App Sandbox on, Open Recent needs security-scoped bookmarks. | Medium | **Open.** Needs a signed, sandboxed build to make and to test. Other builds are not affected. | – |
| P8 | BOM CSV | A value such as `=HYPERLINK(…)` in a drawing from someone else ran as a formula in a spreadsheet; a line break split the row. | Low | **Fixed.** Such values get a leading `'`; ratings like `-15V` don't. | `exports_are_safe_to_open_elsewhere` |
| B16 | SVG | Control characters in a text made the SVG unreadable for other programs. | Low | **Fixed.** | `exports_are_safe_to_open_elsewhere` |
| B17 | Files | `.RON` in capitals was read as JSON; a `/` in the project name spoiled the suggested file name; a drawing that couldn't be written out would have been saved as an empty file. | Low | **Fixed.** | No test; code read |
| B18 | Autosave, undo | Autosave ran during a simulation and stored the switch positions of that moment. An undo step that couldn't be read lost its place in the list. | Low | **Fixed.** Autosave waits for editing and for a real change. | No test; code read |
| D1 | Dependencies | Four transitive crates are unmaintained: `ttf-parser` (egui fonts), `zbus_names`, `zvariant`, `zvariant_derive` (Linux part of the file dialogs, not in the Mac build). None has a known vulnerability. | Low | **Open.** Waits for egui and rfd. | `cargo audit` |

## What leaves the Mac or is written to disk

Read in the code; nothing to fix beyond the table.

| What | Finding |
|------|---------|
| Network | One call in the whole app: Ask AI, over HTTPS to `api.anthropic.com`. Off by default, and only when ASK AI is pressed. It sends the project name, netlist with tags and values, findings, live readings and the question. Not sent: notes, the title block, file paths, email. |
| API key | From the `ANTHROPIC_API_KEY` variable or the field. Kept in memory only, never in settings, profile or files. |
| Feedback | Saved in `~/Library/Application Support/VoltCAD/feedback`. The mail draft needs the consent tick, has no attachment, and you send it yourself. |
| Logs, crash reports, update checks, analytics | None in the app. macOS keeps its own crash reports. |
| Recent files | Paths in `settings.json`, with a CLEAR button. |
| Autosave | Writes only the project's own file. Examples and fault cases have no file, so they never overwrite one. |
| PDF and SVG | Only what is in the drawing and its title block; no user name, path or other metadata. |
| Settings profile | Contains your own settings: the DRAWN BY name, learning scores and bookmarks. No key, no paths. |
| Clipboard | Only the SHARE VOLTCAD sentence. Copied parts stay inside the app. |
| Donate links | Plain `https` links without tracking parameters; placeholders stay disabled. |
| Entitlements | App Sandbox, files the user picks, outgoing connections (Ask AI). Nothing else. |

## Tool results (Dec 13 2026)

| Check | Result |
|-------|--------|
| `cargo clippy --workspace --all-targets -- -D warnings` | Pass (0 warnings). |
| `cargo test --workspace` | Pass: 28 app + 43 core unit + 4 export/files + 7 hostile files + 10 simulation tests; 1 performance test is run by hand. |
| Damaged files (`FUZZ=20000`, `damaged_files_never_panic`) | 20 000 files with random changes, no crash. Those that open go through netlist, rules check, export, simulation, save and open again. |
| Random use (`FUZZ=40000`, `random_use_never_panics`) | 40 000 random clicks, drags, keys and menu commands in the whole app, no crash. The old code failed this test. |
| wasm32 and Windows checks (`scripts/check.sh`) | Pass (compile only). |
| `cargo audit` (529 crates) | No vulnerabilities; 4 unmaintained crates (D1). |
| `cargo deny check` | advisories, bans, licenses, sources ok. |
| Extra lints `unwrap_used`, `indexing_slicing` | Report only: 572 index/slice and 14 `unwrap` warnings outside tests. The code that handles opened files, packs and pointer input was read and runs in the two random tests; the rest was not proven line by line. |

## Not checked

- A signed, sandboxed build (no certificate on this Mac).
- The Save / Don't Save / Cancel dialog and ⌘Q by hand: the Mac was locked. The decision behind them is tested.
- A real Ask AI request, VoiceOver, and the Windows app at run time.
