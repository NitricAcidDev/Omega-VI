# Default keyboard and mouse controls (Runner NG)

These ship from the repository: `scripts/vodka-98-default-controls-map.patch` (runner and F1),
`tools/omega-launcher/ui/catalog.js` (launcher Controls page) and `Web/Backend.F1.cs`
(the file the launcher writes when none exists). A fresh install and "reset to defaults" give
exactly this. Saved bindings.ini files are never rewritten.

| Control | Default |
| --- | --- |
| Move | W A S D |
| Sprint | Shift (sprint only, never crouch, never A / confirm) |
| Sprint mode | Console: press Shift once to jog, again to sprint, a third press stops; standing still starts over (`SprintMode`: console, tap, holda, click, hold) |
| A (confirm) | Enter (Space also confirms in menus and the phone) |
| B (back / reload) | R, Backspace |
| X (jump / item) | Space |
| Y (car in or out) | F |
| LB / RB | Tab / Q |
| Left stick click (crouch on foot, gear) | C |
| Crouch only | Ctrl |
| Block / counter | E |
| Focus (LS+RS) | Caps Lock (toggle) |
| Right stick click | Mouse3 |
| D-pad | arrow keys, T also D-pad right |
| Menu / View | Esc / M |
| Fire / Aim | Mouse1 / Mouse2 |

The game itself puts crouch on the left stick click and sprint on A. Shift is never on the left stick line: a saved file that still has Shift on both `LS` and `Sprint` loses it from `LS` (C takes over, taken off B). `OMEGA_SPRINT_LS_MIGRATE=0` keeps the old line.
