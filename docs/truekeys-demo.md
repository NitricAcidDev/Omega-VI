# Temporary TrueKeys demo

[TrueKeys v0.6.2](https://github.com/FiveNine/truekeys/releases/tag/v0.6.2)
provides the native keyboard and mouse controls in this demo. Use the
[interactive control map](https://fivenine.github.io/truekeys/) to see what
a key does on foot, while aiming, in a vehicle, or in a menu.

In the Omega VI Launcher, open **Mods → TrueKeys native controls** and choose
**Install and play demo**. Use **Play TrueKeys demo** on subsequent runs and
**Edit bindings** to open the demo configuration. Your usual launch is on
Home. The demo uses separate saves for each profile and game folder.

From the Omega checkout, with the game closed, you can also use PowerShell:

```powershell
pwsh -NoProfile -NonInteractive -File scripts/TrueKeys-Demo.ps1
pwsh -NoProfile -NonInteractive -File scripts/TrueKeys-Demo.ps1 -Launch
```

The first command stages the mod and exits. The second starts the offline
demo with Omega Runner NG and Omega's TrueKeys defaults. Enter confirms in
menus and on the map. Space jumps. Left click activates supported menu items.
The setup backs up the input file when it applies the defaults. The demo uses a
separate game folder, a copy of the active profile's saves and graphics
settings, and the existing shader cache. The large game archives under the
root, `pack`, and `data/ttdb` are hard-linked on the same drive. Existing demos
are repaired when opened. TrueKeys' runtime and keycaps are installed alongside
the copied executable. The original game folder and regular Omega launch
are kept intact.

By default, the demo folder is `Omega\truekeys-demo` on the game drive.
Pass `-GameFolder` to choose a different supported game folder and
`-DemoRoot` for an empty location on the same drive. Use `-ShowLaunch` to
inspect the demo command and its input environment without starting the
game. Edit the demo’s `game\truekeys.ini` to customize the demo bindings.

## Crash status

The original demo was missing the game's streamed world archives under
`data/ttdb`. The repaired demo reached Story with native controls. A later
crash on opening the map went through the NVIDIA DLSS Frame Generation path.
The demo starts with Frame Generation off. Set
`OMEGA_TRUEKEYS_ALLOW_FRAME_GENERATION=1` before starting the launcher to let
the demo use the profile's Frame Generation setting for testing.

Each launch writes `runner-*.log` under the demo's `logs` folder.
`-ShowLaunch` prints the planned path. For a crash, also retain
`data/<title id>/crashes.log` inside the demo. That file shows the first
exception before the crash reporter's failure. See
[the current diagnosis](current-issues.md#truekeys-demo-startup-and-title-crash-reports).

See [the native-controls implementation handoff](HANDOFF-native-controls.md)
for the planned interactive F1 bindings editor.
