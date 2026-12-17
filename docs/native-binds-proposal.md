# More native key binds: proposal (nothing here is implemented)

Status: suggestion only, for NitricAcidDev's approval. No default changes are made by this file.

## What already has a direct key

These are real native actions (the game reads the key itself, `NativeActions = 1`), shipped today:

| Action | Key |
| --- | --- |
| Next / previous weapon on foot, and in the weapon wheel | Mouse wheel |
| Vehicle headlights | H |
| Quick throw while aiming, detonate, scoped detonate | G |
| Switch shoulder while aiming | X |
| Dive | Ctrl |
| Vehicle aim (car and boat) | Mouse2 |

Grenade detonate is already on G in the shipped defaults and in the pinned upstream, with no saved override in the
current `bindings.ini`. The runner log of the last session shows both `INPUT_DETONATE` and `INPUT_SCOPED_DETONATE` bound
and active on G. So there is nothing left to port for it.

## Keys that are free today

Used by shipped defaults: W A S D, Shift, Ctrl, Space, C, R, F, E, Q, Tab, X, G, H, T, Caps Lock, Enter, Backspace, Esc, M,
Home, Alt, arrows, I J K L, Backslash, Mouse1 to Mouse3.

Free: V, Z, B, N, Y, U, O, P, comma, period, number row, Mouse4, Mouse5, the numpad.

## Proposed new native binds

Each row is an action that today is only reachable by a pad button the keyboard has to emulate (or by a button
combination). Keys follow GTA V / RDR2 habits where the key is free. "Check" means I have not yet confirmed the game
exposes it as a separate input, so it needs a look at the input list before any code.

| Action | Suggested key | GTA V / RDR2 habit | Check |
| --- | --- | --- | --- |
| Change camera view (first / third person, vehicle camera) | V | V | Which pad control the game reads (View press vs hold) |
| Cinematic camera (hold) | hold V | hold V | Same as above |
| Look behind in vehicles | B | C in GTA V, taken here by crouch | Right stick click in car |
| Radio next / previous | Period / Comma | Q / E in GTA V, taken here | D-pad left / right in car, today the arrow keys |
| Holster / unholster weapon | Z | Not a standard key | Whether the game has a separate input |
| Quick-select previous weapon | Mouse4 | Not standard | Wheel quick-select exists, this would be a tap |
| Phone camera / selfie shortcuts | none suggested | n/a | Leave on the phone's own menu |
| Interaction / pickup | F | F | Already F, no change |

Nothing in the list collides with a locked default (Shift sprint, C crouch and B, Caps Lock Focus, Space jump, R melee,
F interact and choke, Home Meritline).

## How it would be done, once approved

One patch per group, each a native action in `native_actions.rs` with its key in `bindings.ini`, the launcher Controls
page and `docs/default-controls.md`, plus a test that the key is bound, that the prompt for the action shows that key,
and that it does not clash with another action in the same context.

## Decision needed

Which rows, if any, to build, and whether V (camera) and Period / Comma (radio) suit you.
