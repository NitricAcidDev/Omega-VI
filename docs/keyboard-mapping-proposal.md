# Keyboard mapping proposal (GTA V / RDR2 style)

Status: proposal only. No default changes. The locked map in `docs/default-controls.md` stands until NitricAcidDev approves any row here. Written 17 Dec 2026 from the 16 Dec key audit (what each key presses alone per context) and from memory of the two games' PC defaults, so check the right-hand column against the games before relying on it.

## What the audit found about the shipped map

- Conflicts inside one context were two: C pressed the left stick click (horn) in cars and boats, and the weapon wheel's B prompt showed R while R was RB. Both fixed in `scripts/vodka-126`.
- Deliberate overlaps that remain: C is both B and the left stick click on foot (crouch and Back prompts), Space is jump on foot, handbrake in cars and confirm in menus, E is block on foot, horn in cars and yaw right flying, Q is RB on foot and yaw left flying. Each is one key per context.
- Keys with no prompt cap (cannot be shown as a glyph): punctuation keys, the Windows key, numpad operators. The defaults use none of them.

## Where Omega already matches GTA V / RDR2

| Action | Omega | GTA V / RDR2 PC |
| --- | --- | --- |
| Move, sprint, jump | WASD, Shift, Space | same |
| Reload, melee | R, R | R reload; melee differs |
| Weapon wheel | Tab | Tab |
| Fire, aim | Mouse1, Mouse2 | same |
| Enter and exit vehicle, interact | F | F |
| Horn, handbrake | E, Space | E, Space |
| Headlights | H | H |
| Mouse look | mouse | same |

## Differences worth a decision

1. Crouch is C (and Ctrl) in Omega. GTA V uses Ctrl for stealth and C for look-behind in vehicles; RDR2 uses Ctrl to crouch and C for cover or look-behind. Moving crouch to Ctrl only would match both, but C is locked because the game's crouch button also acts as B in menus and prompts.
2. Cover and block: Omega's E block is not in either game. RDR2 and GTA V use Q for cover. Q is RB here (weapon swap), so a switch means moving RB, which is a bigger change.
3. Phone and map: GTA V opens the phone with the Up arrow and the interaction menu with M. Omega keeps the arrows as the D-pad and M as View. Matches for the phone, differs for the menu.
4. Radio: GTA V uses Q/E or the wheel on R while driving. Omega uses the mouse wheel through LT/RT. No change proposed.
5. Photo mode and Focus (Caps Lock) have no equivalent in either game and stay as they are.

## Suggested next step

Nothing to change before NitricAcidDev plays the 126 build. If a swap is wanted, the lowest-risk one is moving cover/block to Q only if RB can live elsewhere in the weapon wheel (it is already RB only when no wheel is open). Any change goes through `vodka-98-default-controls-map.patch`, `catalog.js`, `Backend.F1.cs` and the `shipped_default_controls_are_the_15_december_map` test together.
