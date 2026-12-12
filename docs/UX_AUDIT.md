# VoltCAD 1.2.0 — UX and accessibility audit

Checked against Apple's Human Interface Guidelines (macOS), Nielsen's 10 usability heuristics and WCAG 2.2 AA. Severity: **High** blocks a task or fails WCAG AA · **Medium** causes friction · **Low** is polish.

## Findings and fixes

| # | Guideline | Finding | Severity | Status |
|---|-----------|---------|----------|--------|
| U1 | HIG Dark Mode; WCAG 1.4.3 | Dark only, with no light option or system-appearance following. | High | **Fixed.** Dark / Light / System themes, switched from the toolbar (half-circle icon) and Settings › Appearance. Light uses off-white paper with dark grey lines; System follows macOS live. |
| U2 | WCAG 1.4.11 non-text contrast | Phase colours near the sheet colour (IEC L2 black on dark, white or yellow on paper) would disappear. | High | **Fixed.** Wires whose colour is too close to the sheet get a contrasting outline in either theme; legend swatches get a border in the same cases. |
| U3 | WCAG 1.4.3 text contrast | Secondary grey `#808080` on `#0B0B0B` is 5.0:1 (passes); light theme `#76746E` on `#F6F4EE` is 4.6:1 (passes). The search hint and selection colours were dark-only. | Medium | **Fixed.** The search hint and selection colours follow the theme. |
| U4 | Nielsen #6 recognition, legend | Legend markers were thin 16×6 bars, hard to match to their labels. | Medium | **Fixed.** Square swatches slightly taller than the label text, centred on its line; PE shows its yellow band. |
| U5 | Nielsen #10 help and documentation | No way to learn the circuits inside the app. | Medium | **Fixed.** Learning window (mortarboard icon, top right): 11 circuit and 7 component lessons with concept, definition, types, applications, wiring, troubleshooting tables, quiz, "Open example" and saved progress. |
| U6 | Empty states (HIG) | An empty drawing gave no hint what to do. | Medium | **Fixed.** The inspector shows the mascot, "Empty drawing", what to do first, and a link to Learning. |
| U7 | Nielsen #1 visibility of system status | The status was text only. | Low | **Fixed.** The mascot in the canvas corner shows idle, happy (running), worried (fault or trip), sleepy (no input for 60 s), thinking (AI working) and celebrating (quiz passed). It can be hidden in Settings › Appearance. |
| U8 | WCAG 2.3.3 / HIG Reduce Motion | Animated current dots and mascot bobbing had no off switch. | Medium | **Fixed.** Settings › Appearance › Reduce motion stops both. |
| U9 | Nielsen #9 error recovery | Opening a bad or huge file failed silently or could hang. | High | **Fixed.** Clear status messages ("Open failed: file is 31 MB; the limit is 20 MB", "a wire has invalid points"). |
| U10 | WCAG 4.1.2 name, role, value | Custom toolbar icons had no accessible names. | Medium | **Fixed.** Each icon button exposes a VoiceOver label (its tooltip text) and draws a focus ring when focused with the keyboard. |
| U11 | Nielsen #3 user control | Feedback must never be sent by surprise. | High | **Fixed.** Rate & feedback sheet: 1–5 stars, category, text, optional screenshot and email. Saved locally; Send stays disabled until the consent box is ticked and opens a mail draft you send yourself. |
| U12 | Branding consistency | Footer read "(C)" and "CAD-SYSTEM". | Low | **Fixed.** "VOLTCAD // ELECTRICAL INDUSTRIES STANDART CAD © 2026". |
| U13 | HIG keyboard; WCAG 2.1.1 | All tools have rebindable shortcuts, plus ⌘1/2/3 for the panels and Space for play/pause. Canvas editing itself is pointer-driven. | Medium (open) | Next: arrow keys to nudge the selection and Tab to cycle parts. |
| U14 | WCAG 2.4.11 focus not obscured | egui draws focus on standard widgets; the canvas has no keyboard focus model. | Low (open) | Comes with U13. |
| U15 | WCAG 1.4.4 resize text | Settings › Appearance › Interface scale zooms the whole UI (80–150 %). | Info | OK. |
| U16 | Colour-blind users | A colour-blind-safe phase scheme (Okabe-Ito) is selectable; PE also has a stripe pattern, so meaning doesn't rely on colour alone (WCAG 1.4.1). | Info | OK. |

## Still open

U13 and U14 (keyboard editing on the canvas) are the remaining items for full WCAG 2.1.1 compliance.
