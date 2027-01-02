# Keyboard and mouse: Omega native keys

Native keys are how Omega is played on keyboard and mouse from Stable 4.0.0. The game reads keys
and mouse buttons through its own control system instead of a pretend controller. The code is
`runner/native-input`, Omega's fork of JF PC Native Controls 1.5.2 (GPL-3.0-or-later), built with
the runner as `native-binds/omega_input.dll`.

## Using it

- **Switch:** launcher → Settings → Controls → **Omega native keys**. It is on by default and takes
  effect at the next launch.
- **Edit keys:** press **F2** in game. Click a key, then press the new one; **+** adds a second.
- **Mouse look** is direct (1:1).
- **Phone:** middle mouse takes it out. The mouse is a finger on its screen (a dot): left click taps,
  hold and move drags, the wheel scrolls, right mouse goes back or hangs up, and holding middle
  mouse turns the camera. A trackball mode is in the F2 menu.
- **Prompts** show the bound key, as Kenney Input Prompts pictures (CC0).
- **Files:** kept in the mod folder `native-binds` (`native-bindings.ini`). Delete that file, or use
  **Reset all** in the F2 menu, to get the defaults back. Keys changed in the old JF card are not
  carried over.

All defaults: [native-input-defaults.md](../runner/native-input/docs/native-input-defaults.md).
That page comes from the upstream mod; where it speaks of installing a DLL into `mods` or of
`mods\native-input\native-bindings.ini`, Omega keeps the keys in `native-binds`.

## Where it applies

Single player, started from the launcher, on game build 1.0.2.1. VI-MP and ReVIvedMP do not load
native keys yet.

## The older modes

The controller-style keyboard mode (`bindings.ini`, **Mouse and keyboard** in the launcher and F1,
listed in [default controls](default-controls.md)) and the earlier preview behind F1 → Controls →
**Keyboard and mouse mode** are being phased out. They are what you get with native keys switched
off and in multiplayer.
