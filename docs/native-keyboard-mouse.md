# Native keyboard and mouse (preview): comparison and state

An optional second mode in the runner. F1 → Controls → **Keyboard and mouse mode** switches it, and
**Native keys editor** edits it. Classic (`bindings.ini`) is the default and is not changed. Native keys
are saved in `native-controls.ini` beside the profile's `bindings.ini`.

**Rollback:** set the mode to classic in F1, or delete `native-controls.ini`, or start with
`OMEGA_NATIVE_KBM=0`.

References: [TrueKeys v0.6.2](https://github.com/FiveNine/truekeys/releases/tag/v0.6.2) (`config/truekeys.ini`)
and [JF PC Native Controls v1.3.0](https://git.gtahub.st/jfmmm/jf-pc-native-controls/releases/tag/v1.3.0)
(`docs/native-input-defaults.md`). No code was taken from either; JF is GPL-3.0-or-later.

JF 1.3.3 changes no 1.3.0 default in that file. It adds Space for the next camera in the camera menu,
a left-click gym tap, W/S for shop styles, Shift for nitrous, A/D for drone yaw and a held middle
button for a phone camera app. The table below was not extended with these; none is verified here.

## What is and is not verified

Nothing below has been played. Unit tests cover the router, the pad composer, the saved file, prompt
keys and the editor drawing. Contexts come from what the runner can detect:

| Context | How it is told apart |
|---|---|
| Menus, map, photo mode | the title's screen state |
| Weapon wheel, radio wheel | the HUD wheel and the radio's stick mapping |
| Phone and in-world prompts | the title's in-world menu accept is live |
| Minigame | a right-stick minigame mapping is live |
| On foot, car, boat, passenger, plane, helicopter | the seat |
| Focused on a person | aim held on foot with no gun out |

## Known gaps

- The pad is still how most actions reach the game, as in classic. Jump, sprint, crouch, block, confirm
  and the keys in "none (native)" rows use the title's own inputs where the runner has them.
- Phone touch, mouse steering, fishing, pool and the other per-minigame layouts are not mapped. A
  minigame with no right-stick mapping is treated as on foot.
- Prompt caps are drawn at start for every key in `CAP_KEYS`, so rebinds show at once. A key outside
  that list, or a start in classic mode followed by a switch, can still show the pad picture.
- The phone camera's grid and selfie buttons are the two stick clicks (`H` and middle click on foot).
  Which is which is not verified in game.
- The classic aircraft bumper yaw and tenkeyless flight options do not apply in native mode; rebind
  the aircraft actions in the editor instead.
- W/S in the weapon wheel send D-pad up and down for wear style; not checked in game.

## Actions

| Action (id) | Context | Type | Prompt | Omega classic | TrueKeys 0.6.2 | JF 1.3.0 | Native default | Why |
|---|---|---|---|---|---|---|---|---|
| Move forward (`move.forward`) | On foot, talking; Phone / prompt; Minigame | axis (held keys) | stick | W A S D | W A S D | W A S D | W | Same in all three. |
| Move back (`move.back`) | On foot, talking; Phone / prompt; Minigame | axis (held keys) | stick | W A S D | W A S D | W A S D | S | Same in all three. |
| Move left (`move.left`) | On foot, talking; Phone / prompt; Minigame | axis (held keys) | stick | W A S D | W A S D | W A S D | A | Same in all three. |
| Move right (`move.right`) | On foot, talking; Phone / prompt; Minigame | axis (held keys) | stick | W A S D | W A S D | W A S D | D | Same in all three. |
| Right stick up (`look.up`) | On foot, talking; Seated; Minigame | axis (held keys) | stick | I J K L | mouse only | mouse; hotwire rings on WASD and arrows | I | Kept: the owner asked for IJKL as the minigame fallback. |
| Right stick down (`look.down`) | On foot, talking; Seated; Minigame | axis (held keys) | stick | I J K L | mouse only | mouse; hotwire rings on WASD and arrows | K | Kept: the owner asked for IJKL as the minigame fallback. |
| Right stick left (`look.left`) | On foot, talking; Seated; Minigame | axis (held keys) | stick | I J K L | mouse only | mouse; hotwire rings on WASD and arrows | J | Kept: the owner asked for IJKL as the minigame fallback. |
| Right stick right (`look.right`) | On foot, talking; Seated; Minigame | axis (held keys) | stick | I J K L | mouse only | mouse; hotwire rings on WASD and arrows | L | Kept: the owner asked for IJKL as the minigame fallback. |
| Sprint (`foot.sprint`) | On foot, talking | hold | LS (A in Classic) | Shift | Left Shift | Shift | Shift | Same. |
| Jump (`foot.jump`) | On foot, talking | press | A (X in Classic) | Space | Space | Space | Space | Same. |
| Crouch (`foot.crouch`) | On foot, talking | hold | B (LS in Classic) | Ctrl; C is crouch and B | Left Ctrl | Ctrl | Ctrl, C | Ctrl or C, as asked. |
| Confirm / accept prompt (`foot.confirm`) | On foot | press | A | Enter | Space, E | LMB (menus) | Enter | Enter, the owner's key. |
| Enter vehicle / interact (`foot.enter`) | On foot | press | Y | F | F | F | F | Same. |
| Take cover / gesture (`foot.cover`) | On foot, talking | press | RB | Q | Q | Q | Q | Same. |
| Reload / melee (`foot.reload`) | On foot | press | B | R | R | R | R | Same. |
| Block / counter (`foot.block`) | On foot | press | A | E | Space | Space | E | Omega's key kept; Space stays jump. |
| Contextual action (`foot.context`) | On foot | press | X | X | R | E | X | Omega's key kept. |
| Aim (`foot.aim`) | On foot, talking | hold | LT | Mouse2 | Mouse2 | RMB | Mouse2 | Same. |
| Fire (`foot.fire`) | On foot, talking | hold | RT | Mouse1 | Mouse1 | LMB | Mouse1 | Same. |
| Look behind / melee camera (`foot.stick_click`) | On foot, talking | press | RS | Mouse3 | Mouse3 / C look behind | C look behind, MMB phone | Mouse3 | Omega's key kept. |
| Switch shoulder (`foot.shoulder`) | On foot | press | none (native) | X | X (aiming) | X | X | Same. |
| Dive (swimming) (`foot.dive`) | On foot | press | none (native) | Ctrl | Left Ctrl | Ctrl | Ctrl | Same; only read while swimming. |
| Holster (`foot.holster`) | On foot | press | none (native) | Z | X | unverified | Z | Omega's key kept. |
| Previous weapon (`foot.prev_weapon`) | On foot | press | none (native) | Mouse4, wheel up | wheel up | 1-4 slots | Mouse4 | Omega's key kept; wheel still cycles. |
| Detonate (`foot.detonate`) | On foot | press | none (native) | G | T (G is quick throw) | G | G | Omega and JF. Only on foot; D-pad Right is not used. |
| Greet / pet (`talk.greet`) | Focused on a person | press | A | R | G (lock-on positive) | E | R | Owner's R. |
| Antagonize / scold (`talk.antagonize`) | Focused on a person | press | X | F | H | unverified | F | Owner's F. |
| Rob (`talk.rob`) | Focused on a person | press | B | E | F22 (E) | unverified | E | Owner's E. |
| Fourth prompt (`talk.follow`) | Focused on a person | press | Y | X | unverified | unverified | X | Unverified in game. |
| Exit vehicle (`vehicle.exit`) | Seated; Aircraft | press | Y | F | F | F | F | Same. |
| Drive-by / shoulder button (`vehicle.weapon`) | Passenger; Car, bike; Boat | press | RB | Q; Mouse1 fires | Mouse1 | LMB | Q, Mouse1 | Omega's routes kept. |
| X button (`vehicle.x`) | Car, bike; Passenger | press | X | X | X duck | X duck (hold) | X | Owner asked for X to X. |
| Accelerate (`vehicle.throttle`) | Car, bike, boat | hold | RT | W S | W S | W S | W | Same. |
| Brake / reverse (`vehicle.brake`) | Car, bike, boat | hold | LT | W S | W S | W S | S | Same. |
| Steer left (`vehicle.steer_left`) | Seated | axis (held keys) | stick | A D | A D | A D, hold LMB mouse steer | A | Mouse steering not in this prototype. |
| Steer right (`vehicle.steer_right`) | Seated | axis (held keys) | stick | A D | A D | A D, hold LMB mouse steer | D | Mouse steering not in this prototype. |
| Lean forward (`vehicle.lean_forward`) | Car, bike | axis (held keys) | stick | Shift Ctrl | Num8 Num5 | Shift Ctrl (bikes) | Shift | Omega and JF. |
| Lean back (`vehicle.lean_back`) | Car, bike | axis (held keys) | stick | Shift Ctrl | Num8 Num5 | Shift Ctrl (bikes) | Ctrl | Omega and JF. |
| Handbrake (`drive.handbrake`) | Car, bike | press | A | Space | Space | Space | Space | Owner asked for Space to A. |
| Boat jump (`boat.jump`) | Boat | press | X | Space | Space | unverified | Space | Omega's behaviour. |
| Horn (`drive.horn`) | Car, bike, boat | press | LS | E (saved files: N) | G | E | E | Omega and JF. |
| Headlights (`drive.headlights`) | Car, bike | press | none (native) | H | H | H | H | Same. |
| Drive-by aim (`drive.aim`) | Seated | press | none (native) | Mouse2 | Mouse2 | unverified | Mouse2 | Same. |
| Look behind (`drive.look_behind`) | Seated | press | stick | B | C | C | B | Omega's key kept (C is crouch). |
| Next station (`drive.radio_next`) | Seated | press | none (native) | Period Comma | Period Comma | Q (hold) menu, wheel tabs | Period | Same as TrueKeys. |
| Previous station (`drive.radio_prev`) | Seated | press | none (native) | Period Comma | Period Comma | Q (hold) menu, wheel tabs | Comma | Same as TrueKeys. |
| Throttle up (`air.throttle_up`) | Aircraft | hold | RT | Shift Ctrl | W S | W S | Shift | Owner's choice over both references. |
| Throttle down (`air.throttle_down`) | Aircraft | hold | LT | Shift Ctrl | W S | W S | Ctrl | Owner's choice over both references. |
| Pitch nose down (`air.pitch_down`) | Aircraft | axis (held keys) | stick | W S | Num8 Num5 | Num8 Num5 | W | Owner's choice. |
| Pitch nose up (`air.pitch_up`) | Aircraft | axis (held keys) | stick | W S | Num8 Num5 | Num8 Num5 | S | Owner's choice. |
| Roll left (`air.roll_left`) | Aircraft | axis (held keys) | stick | A D | Num4 Num6 | Num4 Num6 | A | Owner's choice. |
| Roll right (`air.roll_right`) | Aircraft | axis (held keys) | stick | A D | Num4 Num6 | Num4 Num6 | D | Owner's choice. |
| Yaw left (`air.yaw_left`) | Aircraft | press | X | Q E | A D | A D | Q | Owner's choice. |
| Yaw right (`air.yaw_right`) | Aircraft | press | B | Q E | A D | A D | E | Owner's choice. |
| Fire (`air.fire`) | Aircraft | press | RB | Space | Mouse1 | Space | Space, Mouse1 | Omega and JF; Mouse1 added as second key. |
| Landing gear (`air.gear`) | Plane; Helicopter | press | LS | G | unverified | unverified | G | G only means gear in an aircraft. |
| Confirm (`phone.confirm`) | Phone / prompt | press | A | Enter | Up (respond) | LMB | Enter, Mouse1 | Enter or click. |
| Back (`phone.back`) | Phone / prompt | press | B | Backspace | Left Ctrl | RMB | Backspace | Omega's key. |
| Action (menu stays open) (`phone.action`) | Phone / prompt | press | X | Space | Space | unverified | Space | Space sends X so the phone stays open. |
| Alternate action (`phone.alternate`) | Phone / prompt | press | Y | F | unverified | unverified | F | Unverified. |
| Weapon wheel (hold) (`wheel.hold`) | On foot, talking; Seated; Weapon wheel; Radio wheel | hold | LB | Tab | Tab | Tab | Tab | Same. |
| Weapons / Items (`wheel.group`) | Weapon wheel | press | RB | R | Mouse2 | E | R | Owner's R. |
| Previous variant (`wheel.prev`) | Weapon wheel | hold | LT | A D | Q E | wheel | A | Owner's A/D. |
| Next variant (`wheel.next`) | Weapon wheel | hold | RT | A D | Q E | wheel | D | Owner's A/D. |
| Wear style up (`wheel.style_up`) | Weapon wheel | press | D-pad up | (W S move) | wheel (D-pad up/down) | unverified | W | Owner's W/S; D-pad mapping unverified in game. |
| Wear style down (`wheel.style_down`) | Weapon wheel | press | D-pad down | (W S move) | wheel (D-pad up/down) | unverified | S | Owner's W/S; D-pad mapping unverified in game. |
| Equip / confirm (`wheel.confirm`) | Weapon wheel; Radio wheel | press | A | Enter, click | Mouse1 | mouse slice | Enter, Mouse1 | Same. |
| Use item (`wheel.use`) | Weapon wheel; Radio wheel | press | X | Space, X | R, F | unverified | Space, X | Omega's keys. |
| Back (`wheel.back`) | Weapon wheel; Radio wheel | press | B | Backspace | unverified | unverified | Backspace | Omega's key. |
| Radio row up (`radio.up`) | Radio wheel | axis (held keys) | stick | W S, wheel | wheel | wheel (tabs) | W, Wheel up | Same as Omega. |
| Radio row down (`radio.down`) | Radio wheel | axis (held keys) | stick | W S, wheel | wheel | wheel (tabs) | S, Wheel down | Same as Omega. |
| Station back (`radio.prev`) | Radio wheel | hold | LT | A D | wheel | Q E (volume) | A | Omega's keys. |
| Station forward (`radio.next`) | Radio wheel | hold | RT | A D | wheel | Q E (volume) | D | Omega's keys. |
| Confirm (`activity.confirm`) | Minigame | press | A | pad keys (Enter Space R F, mouse) | per minigame | per minigame | Enter, E | Literal pad buttons; each minigame unverified. |
| Action (`activity.action`) | Minigame | press | X | pad keys (Enter Space R F, mouse) | per minigame | per minigame | Space | Literal pad buttons; each minigame unverified. |
| Back (`activity.back`) | Minigame | press | B | pad keys (Enter Space R F, mouse) | per minigame | per minigame | R, Backspace | Literal pad buttons; each minigame unverified. |
| Alternate (`activity.alternate`) | Minigame | press | Y | pad keys (Enter Space R F, mouse) | per minigame | per minigame | F | Literal pad buttons; each minigame unverified. |
| Left trigger (`activity.left_trigger`) | Minigame | hold | LT | pad keys (Enter Space R F, mouse) | per minigame | per minigame | Mouse2 | Literal pad buttons; each minigame unverified. |
| Right trigger (`activity.right_trigger`) | Minigame | hold | RT | pad keys (Enter Space R F, mouse) | per minigame | per minigame | Mouse1 | Literal pad buttons; each minigame unverified. |
| Right stick click (`activity.stick_click`) | Minigame | press | RS | pad keys (Enter Space R F, mouse) | per minigame | per minigame | Mouse3 | Literal pad buttons; each minigame unverified. |
| Left shoulder (`activity.shoulder_left`) | Minigame | press | LB | pad keys (Enter Space R F, mouse) | per minigame | per minigame | Q | Literal pad buttons; each minigame unverified. |
| Right shoulder (`activity.shoulder_right`) | Minigame | press | RB | pad keys (Enter Space R F, mouse) | per minigame | per minigame | Tab | Literal pad buttons; each minigame unverified. |
| Up (`menu.up`) | Menus, map, photo | press | D-pad up | arrows | arrows | arrows | Up | Same. |
| Down (`menu.down`) | Menus, map, photo | press | D-pad down | arrows | arrows | arrows | Down | Same. |
| Left (`menu.left`) | Menus, map, photo | press | D-pad left | arrows | arrows | arrows | Left | Same. |
| Right (`menu.right`) | Menus, map, photo | press | D-pad right | arrows | arrows | arrows | Right | Same. |
| Stick up (`menu.stick_up`) | Menus, map, photo | axis (held keys) | stick | W A S D | W A S D | unverified | W | Same. |
| Stick down (`menu.stick_down`) | Menus, map, photo | axis (held keys) | stick | W A S D | W A S D | unverified | S | Same. |
| Stick left (`menu.stick_left`) | Menus, map, photo | axis (held keys) | stick | W A S D | W A S D | unverified | A | Same. |
| Stick right (`menu.stick_right`) | Menus, map, photo | axis (held keys) | stick | W A S D | W A S D | unverified | D | Same. |
| Accept (`menu.accept`) | Menus, map, photo | press | A | Enter, Space | Space, Enter | LMB | Enter, Space | Same. |
| Back (`menu.back`) | Menus; Photo | press | B | Backspace, R | Esc, Backspace, Mouse2 | RMB | Backspace, R | Omega's keys. |
| Back (`map.back`) | Map | press | B | Backspace, R | Esc, Backspace, Mouse2 | RMB | Backspace, R | Omega's keys. |
| Recenter (`map.recenter`) | Map | press | LS | C | C (LS) | unverified | C | Same. |
| 2D view (`map.view_2d`) | Map | press | RS | Caps Lock | V (RS) | unverified | Caps Lock | Omega's key. |
| X option (`menu.x`) | Menus, map, photo | press | X | X F | R Y | unverified | X | Omega's keys. |
| Y option (`menu.y`) | Menus, map, photo | press | Y | X F | R Y | unverified | F | Omega's keys. |
| Previous tab (`menu.tab_left`) | Menus, map, photo | press | LB | Tab Q | Q E | Q E | Q, Tab | Q and E tabs as both references; Tab second. |
| Next tab (`menu.tab_right`) | Menus, map, photo | press | RB | Tab Q | Q E | Q E | E | Q and E tabs as both references; Tab second. |
| Focus (toggle) (`game.focus`) | On foot, talking; Seated; Aircraft | tap (toggle) | LS+RS | Caps Lock | Caps Lock | RMB (Caps Lock is special) | Caps Lock | Owner's key, also while driving. |
| Pause (`game.pause`) | On foot, talking; Seated; Aircraft; Phone / prompt; Weapon wheel; Minigame; Menus, map, photo | press | Menu | Esc | Esc, P | P, Esc | Esc | Same. |
| Map (`game.map`) | On foot, talking; Seated; Aircraft; Phone / prompt; Minigame; Menus, map, photo | press | View | M | M | M | M | Same. |
| Camera view (`game.camera`) | On foot, talking; Seated; Aircraft | press | none (native) | V | V | V | V | Same. |
| Phone / D-pad up (`game.phone_up`) | On foot, talking; Seated; Aircraft; Phone / prompt | press | D-pad up | Up | Up; N opens phone | MMB opens phone | Up | Arrows stay the D-pad. |
| D-pad down / radar (`game.dpad_down`) | On foot, talking; Seated; Aircraft; Phone / prompt | press | D-pad down | Down, Backslash | Down; Z radar | Z | Down, Backslash | Omega's keys. |
| D-pad left (`game.dpad_left`) | On foot, talking; Seated; Aircraft; Phone / prompt | press | D-pad left | Left | Left | Left | Left | Same. |
| D-pad right (`game.dpad_right`) | On foot, talking; Seated; Aircraft; Phone / prompt | press | D-pad right | Right, T | Right | unverified | Right, T | Same as Omega. |
