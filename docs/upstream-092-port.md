# Upstream 0.9.2 in Runner NG (23 December 2026)

Parts of upstream v0.9.2 (GPL-3.0) were brought into `runner/source`; the base is still
0.9.1. Each commit names its upstream commit. All runner test suites pass. **Not yet run in
game**, and nothing was tried on a DualSense.

## Brought in

- **Smoother frame rate at a cap.** The wait is split between the game's flip and Present, and
  a title 60 Hz display commit no longer drops a configured cap. `LARP_PRESENT_GATE=0` goes
  back to one wait at the flip.
- **DualSense** (F1, DualSense tab): input, adaptive triggers, light bar, touchpad options,
  haptics over USB and Bluetooth, and phone calls and police radio on the controller speaker.
  The speaker is on by default when a DualSense is connected (`LARP_DS_SPEAKER=0` leaves it out).
- **Keyboard and mouse:** menu clicks wait for the item under the pointer, map marks land under
  the pointer, controller prompts show at startup, and a keyboard gas ramp (classic
  keyboard mode only).
- **Performance and graphics:** readback copies wait for their shader writes, Neural Rendering
  backs off longer under memory pressure, the warm pipeline list survives an SDK folder change,
  one ultrawide tile fix instead of two, better device-removed and frame generation hitch
  reports, separate DLSS Super Resolution and Ray Reconstruction preset handling.

The upstream reported no translation changes, so `shaderCacheRevision` stayed 3
at that port. The current revision is 4.

## Left out on purpose

- Upstream's device-based prompt switching: Omega has its own.
- Left and right click as triggers in the vehicle radial wheel: in Omega a left click there
  confirms.

## Added afterwards

- The game's low memory is reserved first (`090fd416`, runner part).
- The keyboard gas ramp is always on (500 ms) and is not a setting.
- The DualSense options have their own F1 tab; before this they were on the Picture tab.
- Raw reflections as in 0.9.2, with its Linux fix (`5cc07556`); Omega's reflection changes stay
  off while they are on.
- The launcher's System check warns when one memory module means single-channel RAM.

## Left out by the owner

- Controller button remapping (`8cb94504`).
- Mod profiles (`5f518e85`).

## Custom settings after a picture preset (27 December)

Omega adapts the behaviour of `8934808a` in its own launcher. After a
built-in preset, Restore custom settings restores the previous mix except
rows edited since. The snapshot survives a restart. Unit tested, pending
an interactive check on both Home and Settings.

## Not done

- Mod update checks (`7fe3a21e`), crash report naming (`dc9edc06`, `fad58950`).
  Monitor choice and window placement (`2c9af7d8`) are in the launcher:
  **Game display** and **Remember window placement**.
- Picture prompts (`d9a853d5`, `e9b69409`), ray tracing diagnostics, XeSS frame generation
  number, Vietnamese.
- Keyboard and mouse off switch: Omega already has one.
