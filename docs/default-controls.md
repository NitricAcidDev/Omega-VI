# Default keyboard and mouse controls (Runner NG)

These ship from the repository: `scripts/vodka-98-default-controls-map.patch` (runner and F1),
`tools/omega-launcher/ui/catalog.js` (launcher Controls page) and `Web/Backend.F1.cs`
(the file the launcher writes when none exists). A fresh install and "reset to defaults" give
exactly this. Saved bindings.ini files are never rewritten.

| Control | Default |
| --- | --- |
| Move | W A S D |
| Sprint | Left stick click, below (an extra Sprint key that sends A is none by default) |
| Sprint mode | Hold A (only used with that extra key) |
| A (confirm) | Enter (Space also confirms in menus and the phone) |
| B (crouch / reload / back) | Backspace, R, C (Back prompts show Backspace) |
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

In this game B crouches and the left stick click sprints (press once to jog, again to sprint, as on the console). A saved file with C alone on `LS` gets Shift back on `LS` and C on B, and a `Sprint` key equal to an `LS` key is dropped. `OMEGA_LS_SPRINT_MIGRATE=0` keeps the file as written.
