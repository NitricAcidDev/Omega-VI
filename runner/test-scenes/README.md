# Test scenes

A ViceHook plugin that places props in front of a fixed camera, to look at one graphics problem with
the same picture every time. The runner build puts it in the runner's `test-scenes` folder. It loads
only when the launcher asks for a scene from the Benchmark page (**Test scenes**), with
`--test-scene <id>`, or in a [scene A/B test](../../bench/README.md#test-scenes).
Each uses a throwaway Sandbox copy with ViceHook and the plugin.

By hand, with Ctrl and Shift held: Page Down and Page Up change the scene, Home starts it again, End
gives the player their character back.

## A scene file

One text file in `scenes`; its name is the scene's id. Lines are `name = value`, `#` starts a comment.

| Name | Meaning |
|---|---|
| `name`, `about` | What the launcher shows. |
| `camera` | The camera's start in the world: x east, y north, z up, in metres. |
| `yaw`, `pitch` | Degrees; yaw 0 looks north, 90 west. |
| `hour`, `weather` | 0 to 23, and one of the game's weather names (`am_clear`, `am_rain`, `am_fog`). |
| `wind` | m/s, so that leaves move alike in every run. Without it, the weather's own. |
| `still`, `slide`, `speed` | Seconds the camera holds still, seconds it slides to the right, and m/s. |
| `prop` | `model\|another ; right, ahead, up ; options` |
| `vehicle` | The same for a vehicle. |

Prop scenes do not work in VIrage benchmarks. VIrage's direct boot gives ViceHook no script tick.
The launcher uses `OMEGA_TEST_SCENE_BENCH=0` even for A/B tests. The plugin sets the camera, hour,
weather and wind. Its `ready` report starts the shot clock after placement.

The first model of a list that this game has is used. The place is that of the prop's middle, in
metres from the camera's start, so a scene can stand in the air with the city behind it: no traffic,
no ground to know. A prop shows its wide side. Options: `turn=30` (degrees, left is positive),
`spin=10` (degrees a second), `swing=2,6` (2 m to each side, there and back in 6 s) and `ground` (it
stands on the ground below, once the game has loaded that).

The game's trees and floors are part of its map and cannot be placed: `foliage` and `wet-floor` use
real places instead.

## Credits

No code or data of the game is in here, only names. Loaded by and called through
[ViceHook](https://github.com/0x000NULL/vicehook) (MIT), which is not included. The native ids come
from the GTA VI NativeDB of ScriptHook VI (CC BY 4.0), as ViceHook's SDK lists them. How props are made
and which model names exist was learned from [Kerosene](https://github.com/ACDevkit/Kerosene) (MIT)
and its Spooner by Kyuhl.
