# Older keyboard and mouse controls (being phased out)

Keyboard and mouse players use [Omega native keys](native-keyboard-mouse.md), on by default from
Stable 4.0.0. The controls below apply with native keys switched off and in VI-MP and ReVIvedMP.

These ship from the repository: the runner source under `runner/source` (runner and F1),
`tools/omega-launcher/ui/catalog.js` (launcher Controls page) and `Web/Backend.F1.cs`
(the file the launcher writes when none exists). A fresh install and "reset to defaults" give
exactly this. Saved bindings.ini files are never rewritten. Older notes named
`runner/patches/310-controls-and-prompts.patch`; that file is gone.

| Control | Default |
| --- | --- |
| Move | W A S D |
| Sprint | Shift (sprint only, never crouch). Sprint mode console: once = jog (stick at 0.6, `OMEGA_JOG_STICK`), twice = sprint (the game's own sprint, the left stick click on the pad), a third press stops, standing still resets |
| A (confirm) | Enter (Space also confirms in menus and the phone) |
| B (reload / back) | R, Backspace, C (menu and phone Back prompts show Backspace) |
| X (jump / item) | Space |
| Y (car in or out) | F |
| LB / RB | Tab / Q |
| Crouch and B (the LS line, C also acts as B) | C |
| Crouch only | Ctrl |
| Block / counter | E |
| Choke (hold LMB to grab, then F) | F: while left click is held with no gun out, F presses the jump button, which the game reads as the choke while you hold someone; the prompt shows F. Otherwise F is Y (pick up, car in or out). `OMEGA_CONTEXT_F=0` off |
| Focus (LS+RS) | Caps Lock (toggle) |
| Right stick click | Mouse3 |
| D-pad | Arrow keys. T also sends D-pad Right. Hold Right Arrow and tap Q to switch characters when available. |
| Menu / View | Esc / M |
| Fire / Aim | Mouse1 / Mouse2 |
| Button layout | follows the game's own layout setting (`AutoPadLayout = 1`): the target is gta6controls.com Xbox Default layout 1/3 (A jump, left stick click run, B crouch, X melee); Classic 2/3 also works |

Shift is the Sprint key and never sits on the LS (crouch) line: a saved file that has it there loses it from that line (C takes over, taken off B). `OMEGA_SPRINT_LS_MIGRATE=0` keeps the file as written. The test `shipped_default_controls_are_the_15_december_map` in `mnk.rs` fails if these defaults change.

In Default 1/3 every key presses its whole pad button, so a prompt's key always does what it names (`patch 119`): Space presses the jump button (jump, block, the A prompts), C the crouch button (crouch and the B prompts) and R the melee button. C no longer also presses the melee button there (in menus it is still Back). The left stick click prompt (sprint) shows Shift. The test `every_on_foot_prompt_names_a_key_that_presses_its_button` in `mnk.rs` checks every on-foot prompt's key in Classic and Default 1/3, plain, with a contextual X action and while grabbing.

Seated (cars, bikes, boats, work vehicles such as the bulldozer's arm, and aircraft whose pitch keys are Shift and Ctrl), W and S are the pedals, so prompts for the left stick's up and down show Shift and Ctrl, the keys that move it there (`patch 120`). The test `every_driving_prompt_names_a_key_that_does_its_control` checks each driving prompt's key in a car and a boat.

In Default 1/3 the B button's prompts on foot show C, also while aiming a throwable (Plant), and Backspace presses B there too (Back on the phone), never the melee button (`patch 122`). Menus still show Backspace for Back.

Home opens Meritline, the achievements mod (`patch 124`). Its release build only stores F-keys and Ctrl/Shift/Alt chords, so the runner answers only that mod's own key reads: while Home is down it sees its stored shortcut (Ctrl+Shift+F8 by default) held. The game and the other mods never see F8, so the open key no longer clashes with the ReVIvedMP mod menu, 4 Players Co-op or Kerosene Multiplayer. Nothing else in the runner or the mods uses Home. `OMEGA_MERITLINE_HOME=0` turns it off.

Leaving the game window (alt-tab, a click elsewhere) lets Focus go, and coming back never counts as a Caps Lock press, even with the key still down; only a real press in the window switches Focus (`patch 125`).

On the pause map Recenter (left stick click) shows and is C, and 2D view (right stick click) shows and is Caps Lock; C does not also leave the map there (Backspace and R do). The map's two stick-click prompts are no longer taken for the Focus pair. The test `every_map_prompt_names_a_key_that_presses_its_button` checks every map prompt.

Photo mode captures the mouse: it turns the camera through the right stick, its buttons zoom (LT, RT), and the keys are the menu keys, with C Reset camera alone (not also Back). The runner knows photo mode by its zoom prompts on screen while paused, kept while Hide UI draws none; other menus' prompts end it. `OMEGA_PHOTO_LOOK=0` leaves photo mode a menu. The test `every_photo_mode_prompt_names_a_key_that_presses_its_button` checks its prompts.

The weapon wheel's B prompt shows Backspace (R is RB while the wheel is open), and C, which is also on the B line, no longer honks the horn in cars and boats: only the horn key (E) does (`patch 126`). Tests `every_wheel_menu_and_passenger_prompt_names_a_key_that_presses_its_button` and `every_aircraft_prompt_names_a_key_that_presses_its_button` check the wheel, menus, phone, passenger seat and flying. Not covered because the game's own state decides them: dialogue prompts (caps follow their pressed buttons by construction) and minigames.

Fixed-wing planes use Shift to accelerate, Ctrl to slow down, W to pitch down,
and S to pitch up. In a plane, W and S feed only pitch even if an older
bindings file assigns them to a trigger. `OMEGA_PLANE_THROTTLE_ONLY=0` restores
the earlier aircraft layout (patch 176).

Helicopters retain the existing flight layout (patch 128). With the default
aircraft pitch configuration, Shift and Ctrl control the triggers, W and S
pitch, A and D roll, and Q and E control the rudder. Custom aircraft pitch
keys keep the older W/S throttle layout. `OMEGA_AIRCRAFT_THROTTLE_KEYS=0`
restores that layout for the default pitch configuration too. In dialogue
and shops, the controller Y action uses X.

Hold Backslash or Down Arrow to open Quick Navigation, then press R for
Camera 1/2/3. `OMEGA_QUICK_NAV_CAMERA=0` restores the earlier camera
routing (patch 175).

Photo Studio saves (Pictures\Omega VI\<game>, with native keys too) are the frame the game presented, at the output resolution, with the upscaler and every post effect in it and none of the runner's panels (FPS line, menus). `OMEGA_PHOTO_EXPORT_FRAME=0` goes back to copying the window. Runner patch 151; the read-back approach follows the upstream project's photo export (credit in the README).

More native keys (`NativeActions = 1` in `runner/source`): V camera view (hold V for the cinematic camera), B look behind in vehicles, Period and Comma next and previous radio station, Z holster or unholster, Mouse4 previous weapon on foot (same as wheel up). Each is a line in bindings.ini (`CameraView`, `LookBehind`, `RadioNext`, `RadioPrev`, `Holster`, `PrevWeapon`) and `none` turns it off. None of these keys is used by another default. They attach to the game's own inputs by name; if the game has no input with that name the key does nothing and the runner log does not list it as bound. The prompts still show the pad button's own key until each is checked in game.

An earlier change tried to give the phone camera's Grid and Selfie their own keys (C and Caps Lock) but keyed it on the game's menu accept, which is also live in ordinary play, so it broke Focus (Caps pressed only the right stick click). That was undone: Caps Lock is always the Focus toggle (both stick clicks). The Selfie prompt on the phone camera has no separate key yet; it needs a real phone-camera signal first.

Detonate: G is the native shortcut for detonation and scoped detonation. It does not send D-pad Right or Quick Throw. The existing `QuickThrow` key in `bindings.ini` continues to configure the detonate shortcut. D-pad Right prompts use the regular D-pad binding because the same icon is used for the partner menu, vehicle indicator and detonation.

Radio wheel rows: in the radio wheel the mouse wheel and W and S move up and down through its rows (Vehicle, Radio, On Demand) on the right stick's up and down, and A and D keep stepping the stations. `OMEGA_RADIO_WHEEL_ROWS=0` gives the mouse wheel back the station triggers.
