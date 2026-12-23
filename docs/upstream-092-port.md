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
  the pointer, controller prompts show at startup, and an optional keyboard gas ramp (off;
  classic keyboard mode only).
- **Performance and graphics:** readback copies wait for their shader writes, Neural Rendering
  backs off longer under memory pressure, the warm pipeline list survives an SDK folder change,
  one ultrawide tile fix instead of two, better device-removed and frame generation hitch
  reports, separate DLSS Super Resolution and Ray Reconstruction preset handling.

The upstream reports no translation changes, so `shaderCacheRevision` stays 3.

## Left out on purpose

- Upstream's device-based prompt switching: Omega has its own.
- Left and right click as triggers in the vehicle radial wheel: in Omega a left click there
  confirms.

## Plan for the rest (not started)

In suggested order.

1. **Game test of what is in.** Frame pacing at his cap with frame generation off and on, menu
   and map clicks, classic and native keyboard modes, and a DualSense if there is one.
2. **Controller button remapping** (`8cb94504`): F1 rows plus a launcher page. Medium; it
   touches the same input code as Omega's separate pads.
3. **Startup stability:** reserve the game's low memory first (`090fd416`). Small to medium.
4. **Launcher items**, rewritten for Omega's launcher: choose the monitor and remember the window
   (`2c9af7d8`, also a runner part), single-channel RAM warning (`86c293bc`), mod profiles
   (`5f518e85`), mod update checks (`7fe3a21e`), restore Custom after a preset (`8934808a`),
   keyboard and mouse off switch (`91e3fde5`), name an NVIDIA compiler crash (`dc9edc06`) and
   keep the device-removed code in crash reports (`fad58950`).
5. **Looks:** picture prompts for mouse and keyboard (`d9a853d5`, `e9b69409`), only if wanted
   over Omega's own glyphs.
6. **Low value here:** ray tracing diagnostics (`947d674f`, `a84cd8eb`), numeric XeSS frame
   generation setting (`c3945f6a`), the Raw reflections fix for Linux and Proton (`5cc07556`),
   Vietnamese. The upstream's GTA Hub updater does not apply: Omega has its own updates.
