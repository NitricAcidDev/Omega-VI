# Native keyboard and mouse in Omega Runner NG

See [the implementation handoff](HANDOFF-native-controls.md) for the source
comparison, default binding map, and delivery order.

## Player experience

Add a **Keyboard and mouse** selector to **F1 → Controls** with **Omega** and
**Native (preview)**. Omega stays selected by default. Native uses the game's
individual actions and has its own bindings. Both layouts stay saved when the
player switches modes. Show the active mode and, when a restart is needed,
the mode selected for the next launch. The player can edit either layout from
the same Controls tab.

Base the native layout on the [TrueKeys interactive control map](https://fivenine.github.io/truekeys/)
and its [v0.6.2 binding file](https://github.com/FiveNine/truekeys/blob/v0.6.2/config/truekeys.ini).
The temporary demo uses the stock TrueKeys preset. For integration, use
its per-context bindings and action routing as the reference. Keep Omega’s
existing layout available alongside Native. Use JF as a secondary source for
phone touch and other context gaps. Draw the editor inside Omega’s existing
F1 overlay. Record the upstream revisions, licenses and credits for any
source brought into the runner. Follow [the asset policy](asset-policy.md).

## F1 Controls screen

```text
Keyboard and mouse   [ Native (preview) ▾ ]   [ Test inputs ]
[ General ] [ Combat ] [ Vehicles ] [ Aircraft ] [ Menus ] [ Activities ]
[ Search by action or key                                  ]

Action                Main       Alternate     Keyboard and mouse
Sprint                [ Shift ]  [ + ]         [ Esc ] [ 1 ] [ 2 ] ...
Jump                  [ Space ]  [ + ]           [ Q ] [ W ] [ E ] ...
Confirm               [ Enter ]  [ + ]         [ Shift ] [ Space ] ...
                                                [ Left ] [ Middle ] [ Right ]
                                                [ Wheel ↑ ] [ Wheel ↓ ]
[ Reset action ] [ Reset category ]           Actions on selected key
```

- Draw the keyboard and mouse with Omega's F1 renderer and use its glyphs,
  selected outlines and hover styling. The keyboard follows the active Windows
  layout. The diagram highlights assigned and recently pressed inputs. Hover
  shows the actions on a key in the selected context. Click selects it and
  filters the list. Selecting an action highlights both of its bindings.
- Clicking a binding immediately starts capture. Support keyboard keys,
  modifier combinations, Mouse1–Mouse5 and both scroll directions. The
  opening click and any previously held keys are ignored until release.
  Escape cancels capture. A visible **Clear** action removes a binding.
  Arrow keys and the controller D-pad navigate from the first press, and
  Enter or the controller confirm button activates the focused control.
  At narrower widths, let players switch between the list and diagram.
- Show both action names for a same-context conflict and offer **Replace**,
  **Swap** when valid, and **Cancel**. Sharing a key across mutually exclusive
  contexts is allowed. Reserve active runner and session shortcuts. **Test
  inputs** displays the resolved action, context and glyph while consuming the
  inputs so testing cannot move the character or toggle a mod.
- Apply accepted binding edits live as one update. Update the action list,
  keyboard diagram, prompts and dispatch from the same snapshot. Persist the
  edit atomically and keep the previous snapshot if saving fails. Confirm bulk
  resets. Keep the per-action default and alternate slots distinct.
- Expose mouse sensitivity, scope sensitivity, inverted look and the optional
  phone touch controls on this screen. Add vehicle mouse steering controls
  when the driving contexts are verified. Keep the options grouped with the
  relevant categories.

## Runner integration

1. **Port the action layer.** Compare JF's action tables and context handling
   with Omega's existing `native_actions`, `mouselook` and `gameinput::mnk`
   code. Start with offline Story on a supported game build. Dispatch each
   recognized keyboard or mouse event through one owner. Avoid sending a
   native action and a synthetic pad action for the same press. Keep physical
   controller input handled by Omega. Expose one shared action catalog to
   F1, runtime dispatch and glyph resolution.
2. **Add the mode and storage.** Keep a native bindings file beside the active
   profile's `bindings.ini` under Omega storage. Seed new files from verified
   Omega equivalents and retain an explicit list of actions without a reliable
   equivalent. Preserve user overrides across updates. Initially change engines
   on the next start, keep binding edits live, and use
   `OMEGA_NATIVE_CONTROLS=0` as a recovery switch. If the native layer cannot
   initialize on the detected build, keep Omega controls active and show the
   reason in F1. Clear captured and held inputs on focus or context changes.
3. **Verify each context.** Cover walking, combat, dialogue, the phone, map,
   radio, shops, weapon wheel, Photo Studio, vehicles, aircraft and minigames.
   Reuse Omega's photo export. Start with Shift sprint, Space jump,
   Enter confirm, Ctrl crouch, Caps Lock Focus, M map, Tab weapon wheel and
   Q cover in their applicable contexts. Preserve fixed-wing Shift/Ctrl
   throttle and W/S pitch. Keep wheel scrolling for radio rows. Verify
   middle-click actions independently in aiming and on the phone. Each shown
   glyph must match the configured input in that context. If an action needs
   controller input for a particular scene, identify that scene and keep a
   usable fallback with the correct prompt.
4. **Exercise the F1 editor and ship as opt-in.** Test capture cancellation,
   held-key suppression, context conflicts, wheel bindings, alternate bindings,
   missing or malformed settings, profile switching and controller hot-plug.
   Check first hover and first navigation press, focus loss, prompt changes and
   Windows display scaling. Run the existing default-controls regression
   suite. Verify the native mode in an authorized Story playtest before
   publishing the runner patch. Extend it to multiplayer only after checking
   each integration's supported input path and shortcuts.

The first delivery is the mode selector, working on-foot actions and the F1
editor. Keep the preview label while any of the listed gameplay contexts
still needs verification.
