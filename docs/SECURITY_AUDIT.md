# VoltCAD 1.2.0 — Security audit before public release

Scope: the Rust/egui macOS app in `app/src`. Checked against OWASP MASVS 2 (STORAGE, CRYPTO, NETWORK, PLATFORM, CODE, RESILIENCE, PRIVACY) and the relevant ASVS 4 chapters (V5 input validation, V8 data protection, V9 communications, V14 configuration), plus Apple's guidance on App Sandbox, Hardened Runtime, notarization, entitlements and privacy manifests.

Severity: **High** = fix before release · **Medium** = fix soon · **Low** = hardening · **Info** = already OK.

## Findings

| # | Area | Finding | Severity | Status / fix |
|---|------|---------|----------|--------------|
| S1 | Input (ASVS V5, MASVS-CODE-4) | Projects, recent files and imported symbol libraries were read with no size limit, so a huge or hostile file could exhaust memory. | High | **Fixed.** `settings::read_limited` refuses files over 20 MB; used for Open, Open Recent, symbol import and the user library at start-up. |
| S2 | Input | A loaded project wasn't checked: NaN/huge coordinates, wrong pin lists or a zero time step could crash the editor or the solver. | High | **Fixed.** `Project::validate` (run by `from_text`) limits counts (20 000 parts, 100 000 wires, 10 000 points per wire, 4 KB labels), rejects non-finite coordinates and invalid simulation steps, and rebuilds wrong pin lists from the part definition. Nesting depth is capped by serde_json/ron's built-in recursion limit (128). Test: `project::rejects_hostile_files`. |
| S3 | Data integrity (MASVS-STORAGE) | Saves and autosaves wrote the file in place; a crash or power cut mid-write could leave a truncated project. | High | **Fixed.** `settings::write_atomic` writes a temp file, `fsync`s it and renames it over the target. Used for project save/autosave, settings, feedback and symbol import. Test: `settings::atomic_write_replaces_and_limit_is_enforced`. |
| S4 | Secrets (MASVS-STORAGE-1, CRYPTO) | The Anthropic API key (optional "Ask AI") comes from `ANTHROPIC_API_KEY` or a password field and lives in memory only; it is never written to disk or logs, and no key is bundled. | Info | OK. To remember a key between launches, store it in the **Keychain** (add the `security-framework` crate, service `VoltCAD`, account `anthropic`), never in `settings.json`. |
| S5 | Network (MASVS-NETWORK-1, ASVS V9) | Two network calls, both HTTPS (ureq + rustls, certificate validation on, no redirects): the opt-in "Ask AI" request to `https://api.anthropic.com`, and the download of the glossary and quiz data (`learning.json`, a GET to `raw.githubusercontent.com`, 30 s limit, size limit, status 200 only). The download sends nothing about the person or the drawings; the file is checked before it is used and before it replaces the copy kept on disk. No plain-HTTP endpoints exist. | Info | OK. "Ask AI" sends nothing until the person enters a key and presses the button; it can be turned off in Settings › Privacy. Consider making it off by default for the public release. |
| S6 | Privacy (MASVS-PRIVACY) | Feedback is saved locally under `~/Library/Application Support/VoltCAD/feedback/` and shared only after an explicit consent tick plus Send, which opens a draft in the person's own mail app. No analytics, no tracking, no device identifiers. | Info | OK. Email is optional and validated; feedback text is limited to 5 000 characters. |
| S7 | Privacy manifest | Apple requires a privacy manifest declaring collected data and "required-reason" APIs (file timestamps are read by the file dialog). | Medium | **Added** `packaging/PrivacyInfo.xcprivacy`: no tracking, no collected data, file-timestamp reason `C617.1`. Copy it into `VoltCAD.app/Contents/Resources/`. |
| S8 | Sandbox / entitlements | The app needs only user-selected file access and outgoing network (for opt-in AI). | Medium | **Added** `packaging/VoltCAD.entitlements`: App Sandbox, user-selected read-write files, network client. No camera, microphone, location, contacts or JIT. Note: with the sandbox on, "Open Recent" needs security-scoped bookmarks to reopen files after relaunch. |
| S9 | Hardened Runtime, signing, notarization | Release builds must be signed with a Developer ID, Hardened Runtime on, then notarized and stapled. | High (release step) | See "Release steps" below. No `disable-library-validation` or `allow-unsigned-executable-memory` entitlements are needed. |
| S10 | Process launching | Feedback "Send" runs `/usr/bin/open` with a percent-encoded `mailto:` URL and the feedback folder path as separate arguments — no shell, no injection. | Info | OK. |
| S11 | Error handling (MASVS-CODE) | Parsing paths return errors instead of panicking (`from_text`, `read_limited`, library loading uses `ok()`), shown in the status bar. | Info | OK. Remaining `unwrap`s are on compile-time data or in tests. |
| S12 | Dependencies (MASVS-CODE-3) | 12 direct crates, all widely used: eframe/egui/winit, muda, rfd, petgraph, nalgebra, serde/serde_json, ron, png, ureq. | Low | Run `cargo audit` and `cargo deny check` in CI before each release; keep `Cargo.lock` committed. |
| S13 | Symbol import | Imported symbol JSON is checked to be a JSON array before it is saved; it is data only (no scripts). | Low | Consider a schema check per entry and a maximum entry count (e.g. 5 000). |

## Release steps (signing and notarization)

```sh
cargo build --release
# bundle target/release/voltcad as VoltCAD.app (e.g. with cargo-bundle), then:
cp packaging/PrivacyInfo.xcprivacy VoltCAD.app/Contents/Resources/
codesign --force --options runtime --timestamp \
  --entitlements packaging/VoltCAD.entitlements \
  --sign "Developer ID Application: <Team>" VoltCAD.app
ditto -c -k --keepParent VoltCAD.app VoltCAD.zip
xcrun notarytool submit VoltCAD.zip --keychain-profile <profile> --wait
xcrun stapler staple VoltCAD.app
spctl --assess --type execute -vv VoltCAD.app
```

## Not checked here

- `cargo audit` was not run (needs network access to the advisory database).
- The sandboxed build wasn't tested end to end (needs signing).
- No penetration test of the Anthropic API exchange beyond reviewing the code.
