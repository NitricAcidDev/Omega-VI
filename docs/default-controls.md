# Default keyboard and mouse controls (Runner NG)

These ship from the repository: `scripts/vodka-98-default-controls-map.patch` (runner and F1),
`tools/omega-launcher/ui/catalog.js` (launcher Controls page) and `Web/Backend.F1.cs`
(the file the launcher writes when none exists). A fresh install and "reset to defaults" give
exactly this. Saved bindings.ini files are never rewritten.

| Control | Default |
| --- | --- |
| Move | W A S D |
| Sprint | Left stick click (Shift), below; the extra Sprint key that sends A is none |
| Sprint mode | Console: Shift once = jog (stick scaled to 0.6, `OMEGA_JOG_STICK`), twice = sprint (LS held), third press stops, standing still resets |
| A (confirm) | Enter (Space also confirms in menus and the phone) |
| B (crouch / reload / back) | R, Backspace, C (menu and phone Back prompts show Backspace) |
| X (jump / item) | Space |
| Y (car in or out) | F |
| LB / RB | Tab / Q |
| Left stick click (sprint in this game) | Shift |
| Crouch only (B actions off) | Ctrl |
| Block / counter | E |
| Focus (LS+RS) | Caps Lock (toggle) |
| Right stick click | Mouse3 |
| D-pad | arrow keys, T also D-pad right |
| Menu / View | Esc / M |
| Fire / Aim | Mouse1 / Mouse2 |

In this game B crouches and the left stick click sprints A saved file with C alone on `LS` gets Shift back on `LS` and C on B, and a `Sprint` key equal to an `LS` key is dropped (Hold A becomes Console). `OMEGA_LS_SPRINT_MIGRATE=0` keeps the file as written.
