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
settings, and the existing shader cache. The large game archives are linked
on the same drive. TrueKeys' runtime and keycaps are installed alongside
the copied executable. The original game folder and regular Omega launch
are kept intact.

By default, the demo folder is `Omega\truekeys-demo` on the game drive.
Pass `-GameFolder` to choose a different supported game folder and
`-DemoRoot` for an empty location on the same drive. Use `-ShowLaunch` to
inspect the demo command and its input environment without starting the
game. Edit the demo’s `game\truekeys.ini` to customize the demo bindings.

## Startup crash status

Two demo runs reached the same title allocator breakpoint seen in two
ordinary sessions before the demo was installed. TrueKeys read its
configuration with zero errors. The game failed a roughly 289 MiB
allocation despite having more than 18 GiB of system commit headroom.

Each launch now writes `runner-*.log` under the demo's `logs` folder.
`-ShowLaunch` prints the planned path. Two preflight calls confirmed distinct
paths and that the runner input and extra mods are disabled. On the next
attempt, retain that
log and the demo's `game/truekeys-status.txt`. Compare with an offline
Story launch using the same slot, save and graphics with other mods
disabled. See [the current diagnosis](current-issues.md#repeated-title-breakpoint).

Use the ordinary Omega launcher to return to your usual controls and saves.
See [the native-controls implementation handoff](HANDOFF-native-controls.md)
for the F1 integration, which is a separate change.
