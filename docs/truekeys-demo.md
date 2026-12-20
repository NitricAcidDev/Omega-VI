# Temporary TrueKeys demo

[TrueKeys v0.6.2](https://github.com/FiveNine/truekeys/releases/tag/v0.6.2)
provides the native keyboard and mouse controls in this demo. Use the
[interactive control map](https://fivenine.github.io/truekeys/) to see what
a key does on foot, while aiming, in a vehicle, or in a menu.

From the Omega checkout, with the game closed, use PowerShell 7:

```powershell
pwsh -NoProfile -NonInteractive -File scripts/TrueKeys-Demo.ps1
pwsh -NoProfile -NonInteractive -File scripts/TrueKeys-Demo.ps1 -Launch
```

The first command stages the mod and exits. The second starts the offline
demo with Omega Runner NG and TrueKeys' stock bindings. The demo uses a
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

## Startup crash status

The original demo was missing the game's streamed world archives under
`data/ttdb`. Both smoke tests confirmed that TrueKeys was active in the
menu. The game failed a resource lookup on the way into Story, then hit
a second error while assembling its crash report.

Each launch writes `runner-*.log` under the demo's `logs` folder.
`-ShowLaunch` prints the planned path. For a crash, also retain
`data/<title id>/crashes.log` inside the demo. That file shows the first
exception before the crash reporter's failure. See
[the current diagnosis](current-issues.md#truekeys-demo-startup-and-title-crash-reports).

Use the ordinary Omega launcher to return to your usual controls and saves.
See [the native-controls implementation handoff](HANDOFF-native-controls.md)
for the F1 integration, which is a separate change.
