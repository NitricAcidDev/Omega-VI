# Native controls implementation handoff

For a fresh implementation, start with the [Claude handoff prompt](claude-native-controls-prompt.md).

Product spec and proposed layout are in [the native controls plan](native-controls-plan.md).
Start with the F1 editor and one working native input group. The feature is
planned. The current runner still uses Omega's existing controls.

## Source selection

| Reference | Use in Omega |
| --- | --- |
| [TrueKeys interactive map](https://fivenine.github.io/truekeys/) and [TrueKeys v0.6.2](https://github.com/FiveNine/truekeys/releases/tag/v0.6.2) | Primary reference for bindings, action dispatch and the editor’s context navigation. Use the [tagged configuration](https://github.com/FiveNine/truekeys/blob/v0.6.2/config/truekeys.ini) as the binding source of truth for the demo. Follow the map’s context-first design, keyboard and mouse highlights, and per-context action descriptions. Add editing, conflict review and a test view in Omega’s F1 style. |
| [JF PC Native Controls v1.3.0](https://git.gtahub.st/jfmmm/jf-pc-native-controls/releases/tag/v1.3.0) | Secondary reference for phone touch, minigames and an interactive binding editor. Check its behavior where the TrueKeys prototype has a gap. |
| [LarpCity input guide](https://github.com/larpcity/larp/blob/main/docs/controls-and-input.md) | Compare short presses during hitches, scroll queues, raw mouse ownership, focus loss and switching between keyboard and controller. |

Keep an inventory of the revision, source file and purpose for each port.
Follow [the asset policy](asset-policy.md). Use original Omega keyboard and
mouse drawings and the existing glyph renderer. Keep third-party executables,
game assets, screenshots and extracted action tables outside the repository.

## Defaults and migration

Use [Omega's current controls](default-controls.md) and the
`shipped_default_controls_are_the_15_december_map` test as baseline evidence.
Make a per-action mapping from the effective Omega defaults before adding any
TrueKeys actions. The temporary demo starts from stock TrueKeys with Enter
for menu confirmation and Space for jump. Preserve existing Omega profile
bindings and use a separate preset in Native. For known one-to-one actions,
offer to seed the native layout with the player's compatible custom bindings
once. Where a saved pad mapping covers multiple actions, show that mapping
during migration and let the player choose which native action gets the key.
Save native bindings separately. Reset Native to Omega's native defaults.

| Context | Initial bindings to preserve |
| --- | --- |
| On foot | WASD move, Shift sprint, Space jump, Ctrl crouch, Enter confirm, F enter or exit a vehicle, Q cover, Caps Lock Focus, M map |
| Menus and gear | Tab weapon wheel, R toggles Weapons and Items, A/D change variants, Enter confirms, Backspace goes back |
| Context and combat | R greet or pet, F antagonize or scold, E rob where offered, G detonate, Right Arrow/T D-pad Right. Hold Right Arrow and tap Q for character switching. |
| Vehicles and flight | W/S gas and brake on land, Shift/Ctrl lean where applicable. Fixed-wing Shift/Ctrl throttle, W/S pitch, G landing gear. Wheel scroll moves radio rows. Keep existing bindings for other flight controls. |
| Mouse and activities | Mouse1/Mouse2 fire and aim, Mouse3 right-stick click in supported contexts, IJKL as the existing minigame right-stick fallback. Phone touch and vehicle mouse steering are optional. |
| Runner | F1 settings, F3 stats, F5 first person. Read configured overlay and session keys before claiming anything in Native. |

Confirm each entry against the effective runner bindings and current patches.
If an action has no native route in the target game build, retain the existing
context fallback and label it accordingly in the editor.

## Temporary demo

Use the [TrueKeys demo setup](truekeys-demo.md) in the launcher's Mods page
to try the native preset inside Omega before building the editor. Compare the demo and Omega side by side in
Story. Check the bindings the player values first and record discrepancies
between the map and the pinned release. Convert validated actions into the
F1 editor’s action catalog without modifying existing profiles.

The repaired demo reaches Story after staging the missing world-data
archives. A map crash reached the NVIDIA driver through DLSS Frame Generation.
The demo starts with Frame Generation off. Use the
[crash notes](current-issues.md#truekeys-demo-startup-and-title-crash-reports)
for a map and F1 retest. The interactive F1 binding editor is still planned.

## Implementation order

1. **Audit and pin.** Fetch Main, choose the next free runner patch number
   and materialize the manifest's effective source in scratch. Start in
   `larp-hle/src/native_actions.rs` and `modules/gameinput/mnk.rs`. Compare
   where TrueKeys registers actions, chooses contexts and decides which input
   provider owns the press. Record the known game-build match before enabling
   anything. Keep Omega mode as the default and `OMEGA_NATIVE_CONTROLS=0`
   available for recovery.
2. **Build a data-driven F1 editor.** Extend the existing F1 controls model
   in the runner and its `larp-gpu/src/overlay/omega_menu.rs` view. Start
   with synthetic action data so the full interaction can be exercised
   without launching the title. Place a searchable category/action list on
   the left, and a keyboard, mouse and selected-key action list on the
   right. Include the function row, modifiers, arrows, navigation cluster
   and numpad. Hover previews, click pins a key, and clicking one of its
   actions scrolls to that row. Clicking a binding captures on the first
   click. Show the active category and device, an outline for focus, and
   a marker for custom keys and conflicts. Buttons and keys are reachable
   with arrows and a controller. Reuse the existing hittest, cursor and
   rebind flow, and retain a usable layout at 1080p and when scaled.
3. **Connect one action snapshot.** Each row needs a stable action ID,
   category, gameplay context, trigger type, primary and alternate key,
   and effective route. Share the snapshot between the editor, dispatch,
   tester and prompt glyphs. Add normalization for mouse wheel steps and
   modifier chords. Persist a validated complete edit atomically and
   publish it live. Run the editor test mode with gameplay input consumed.
   Resolve same-context conflicts explicitly. Determine the prompt from
   the action when supported. A shared pad-button icon cannot identify
   the action. See the D-pad Right regression in [current issues](current-issues.md).
4. **Deliver the first slice.** Wire movement, sprint, jump, crouch, aim,
   fire and confirm through the supported native path for offline Story.
   Before enabling the new provider, prepare it and verify that it can
   claim each of these actions. Suppress Omega's synthetic pad output
   for those owned actions only. Clear keys at focus and mode transitions
   and retain physical controller input. Recheck the old route with
   Native off and on an unavailable build.
5. **Expand by context.** Add vehicle and aircraft input, then the phone,
   loadout and radio, shops and photo mode, and the minigames using the
   [verification matrix in the plan](native-controls-plan.md#runner-integration).
   Keep mouse steering opt-in. Test both short and held presses, scripted
   prompts, rebounds, wheel direction, user profiles, controller handoff
   and focus loss. Verify offline before testing a multiplayer session
   where the integration supports it. Use the existing launcher profile
   settings and runner F1 entry point for every check.

## Effort and validation

Budget roughly one to two working days for the first offline slice if the
hooks fit the pinned build. The interactive editor and broader context
coverage take several more days, with time for repeated gameplay verification.
The main risk is a context claiming an action too early or in parallel with
the old route. Test the underlying event and the displayed glyph together.
Keep the preview label until the verification matrix is covered.

Use the game and build-lock rules in [AGENTS.md](../AGENTS.md). Run the
existing controls tests and the new editor and migration fixtures before
asking for gameplay verification. Make separate commits for the editor,
the first native input slice and subsequent context groups.
