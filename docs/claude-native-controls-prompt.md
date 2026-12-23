# Claude handoff — native keyboard and mouse from scratch

Copy the prompt below into Claude in the shared Omega checkout.

~~~text
Design a fresh, optional native keyboard-and-mouse mode for Omega Runner NG.
Read AGENTS.md, HANDOFF.md, docs/current-issues.md, docs/default-controls.md,
and docs/HANDOFF-native-controls.md. Treat the previous handoff and TrueKeys
demo as research and regression history. Start the new input implementation
from a clean design in runner/source. Keep the current working mode available
and preserve existing bindings.ini files and profile settings.

Use TrueKeys as the primary reference for what feels right on keyboard and
mouse, including the tagged configuration and its interactive key map.
Use JF PC Native Controls to compare phone touch, activities, camera
handling, and rebinding. Record the reference versions. Borrow behavior
and layout ideas, and build the editor in Omega's own F1 style.

1. Make a comparison table before coding. For each action, record the Omega,
   TrueKeys, and JF defaults, proposed Omega default, active context, input
   type (tap, hold, repeat, axis or wheel), prompt glyph, and conflicts.
   Keep a short reason for each change. Leave unverified actions marked.
2. Use stable action IDs and one source of truth for dispatch, saved
   bindings, the F1 editor, and prompt glyphs. Route by explicit game
   context. Give menus, phone, weapon wheel and modal prompts precedence
   over gameplay, then handle on-foot, driving, aircraft and activities.
   Release held actions when context changes or the window loses focus.
   Give each input event one owner. Keep controller input independent and
   enable the new mode only when the player selects it.
3. Prototype movement, camera and menus first. Use direct mouse deltas for
   camera where supported. Test on-foot, first person, phone, wheel and
   driving transitions before adding aircraft and minigames. Add fallback
   mappings only for the contexts that need them. Record any unsupported
   context without silently routing the same key to a second action.
4. Build an F1 editor with a clickable keyboard and mouse, context tabs,
   action search, primary and secondary binds, reset per action and per
   context, and an input test view. Hovering a key shows its actions.
   Flag conflicts that can occur at the same time. Let players reuse a key
   in separate contexts. Make capture cancellable and suppress gameplay
   input while capturing. Show real mouse glyphs and use the current bind
   for text and HUD prompts, including while a prompt fades out.
5. Test the router with synthetic events and fixture profiles. Cover press,
   release, repeat, wheel direction, focus loss, mode switching, duplicate
   input and matching glyphs. Follow AGENTS.md for build locks and gameplay
   permission. Use isolated settings for a smoke test. Ask the owner to
   confirm feel in gameplay before making the mode the default.

Preserve the owner's established defaults in the proposal. Shift sprints,
Space jumps, Enter confirms, Ctrl or C crouches, F enters or exits vehicles
and interacts, Q takes cover, M opens Map, Tab opens the weapon wheel,
and Caps Lock activates Focus, including while driving. Keep Space usable
for contextual phone and inventory actions without closing their menus.
In the weapon wheel, use R for Weapons/Items, A/D to cycle, and W/S
for wear style. Use scroll wheel for radio up/down and IJKL as the
minigame right-stick fallback. On land, preserve W/S for pedals and the
requested X-to-X and Space-to-A mappings in driving context. For fixed
wing, Shift/Ctrl control throttle and W/S pitch. Use G for landing gear
only in its aircraft context and for detonation only when that action is
available. Avoid taking over D-pad Right or showing G for unrelated actions.
Use the existing bindings and preferred interactions as the starting point
when a reference differs, and record any ambiguities in the comparison.

For handback, include the action comparison, implementation order,
which contexts were verified, remaining issues, and the rollback path.
~~~

## References

- [Project rules](../AGENTS.md), [current handoff](../HANDOFF.md), and [open issues](current-issues.md)
- [Omega defaults](default-controls.md), [previous native controls handoff](HANDOFF-native-controls.md), and [TrueKeys demo notes](truekeys-demo.md)
- [TrueKeys interactive map](https://fivenine.github.io/truekeys/) and [tagged release](https://github.com/FiveNine/truekeys/releases/tag/v0.6.2)
- [JF PC Native Controls](https://git.gtahub.st/jfmmm/jf-pc-native-controls)
