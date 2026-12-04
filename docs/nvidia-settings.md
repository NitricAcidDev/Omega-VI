# NVIDIA runner settings

The F1 menu marks settings that apply immediately with **Live**. Other changes
take effect on the next start. The Omega VI Launcher's **Settings** page (the
**NVIDIA** tab in the classic window) shows changes from F1 while the launcher is open. Launcher changes apply when you start the game.

## Settings file

Every setting below is one line `NAME=value` in `victory-settings.txt`, in
`%VICTORY_HOME%` (default `%LOCALAPPDATA%\victory`). An empty value, or no
line, means unset. Names that start with `VICTORY_MENU_` are launcher choices
that the runner turns into its own switches; every other name is set as an
environment variable for the game. A variable already set in the environment
wins for the folder settings. **Default** is the first value, what the launcher
and **Reset All to Play Defaults** start with. **Live** settings apply at once
from F1; the rest apply at the next start. **Section** is the launcher's
**Settings** page section the setting belongs on.

### Display and upscaling

| Name | Type | Default | Allowed values | Applies |
| --- | --- | --- | --- | --- |
| `VICTORY_MENU_DLSS` | choice | `quality` | `quality`, `balanced`, `performance`, `dlaa`, `off` | restart |
| `VICTORY_DLSS_PRESET` | choice | unset | unset (default model), `k`, `j`, `m`, `l` | restart |
| `VICTORY_MENU_CONSOLE` | choice | `series-x` | `series-x`, `series-s` | restart |
| `VICTORY_OUTPUT` | size `WxH` | unset | unset (follow `VICTORY_MENU_RES`), `2560x1440`, `3840x2160`, `1920x1080`, `1280x720`, `1664x936` | restart |
| `VICTORY_RENDER_SCALE` | number | unset | unset (the game's 2/3), `0.5` to `1.0`; the menu offers `1.0`, `0.75`, `0.5` | restart |
| `VICTORY_MENU_RES` | choice | `1440` | `1440`, `1080to1440`, `4k`, `1080` | restart |
| `VICTORY_FULLSCREEN` | on/off | unset | unset (off), `1` | live (F11) |

`VICTORY_OUTPUT` and `VICTORY_RENDER_SCALE` have Whiplash's names and meaning
(the launcher detects them by these names in the exe). `VICTORY_OUTPUT` picks
the game's output size on Series X and decides over `VICTORY_MENU_RES` when set;
Series S ignores it and says so in the log. `3840x2160` is the stock picture and
`2560x1440` the 1440p picture (`VICTORY_MENU_RES=1440`). `1920x1080`
(also `VICTORY_MENU_RES=1080`), `1280x720` and `1664x936` use Whiplash's patch:
the game's own settings and screen size take the size, and its screen buffer
pool keeps its stock size. (The 1440p picture's patch at 1080p made the game stop
at the start on Series X, exit code -2147483645; `VICTORY_OUTPUT_ROUTE=image`
brings it back for testing only.) With DLSS on, the DLSS mode sets the render
size and `VICTORY_RENDER_SCALE` is ignored; with DLSS off it is the share of the
output the game renders at before its own upscaler (`1.0` renders at the output
size, unset is the game's 2/3). Without `VICTORY_OUTPUT` the `VICTORY_MENU_RES`
pictures render at the output size as before (`1080to1440`: 0.75).

### Frame rate

| Name | Type | Default | Allowed values | Applies |
| --- | --- | --- | --- | --- |
| `VICTORY_MENU_FRAMEGEN` | choice | `0` | `0`, `2`, `3`, `4`, `5`, `6` | live when frame generation started on, else restart |
| `VICTORY_MENU_FG_TYPE` | choice | `auto` | `auto`, `dlss`, `fsr` | restart |
| `VICTORY_MFG_UNLOCKER` | on/off | unset | unset (off), `1` | restart |
| `VICTORY_MENU_FPS` | choice | `1000` | `1000` (unlimited), `120`, `60`, `50`, `45`, `40`, `30`, `15` | restart |

### Lighting and materials

| Name | Type | Default | Allowed values | Applies |
| --- | --- | --- | --- | --- |
| `VICTORY_BVH_BUILDER` | on/off | unset | unset (off), `1` | restart |
| `VICTORY_RT_RESOLVE` | on/off | unset | unset (off), `1` | restart |
| `VICTORY_ACTIVATE_RAYS` | on/off | unset | unset (on), `0` (off) | restart |
| `VICTORY_BVH_QUARANTINE` | on/off | unset | unset (off), `1` | restart |
| `VICTORY_AMBIENT` | choice | `0.8` | `0.8`, `1`, `0.5`, unset (off) | restart |
| `VICTORY_AMBIENT_SPECULAR` | on/off | `1` | `1`, unset (off) | restart |
| `VICTORY_AMBIENT_AIR` | choice | `1.5` | `1.5`, `1`, `2`, unset (no clamp) | restart |
| `VICTORY_WATER_LIGHT` | choice | unset | unset (off), `base`, `1` (both passes) | restart |
| `VICTORY_OMEGA_WATER_WAVE64` | on/off | `1` | `1`, `0` | restart |
| `VICTORY_LEAVE_OUT` | choice | `02384a60fda6f2d0,731a39171b568298` | that (both left out), `731a39171b568298` (decals only), `02384a60fda6f2d0` (heat haze only), unset (run both) | restart |
| `VICTORY_WHIPLASH_SHADERS` | on/off | unset | unset (off), `1` | restart |

`VICTORY_WHIPLASH_SHADERS=1` turns on Whiplash's two shader translator fixes
(one interpolation mode per signature row, and the level query reading only its
spatial coordinates). With them 48 more of the game's shaders pass the check and
draw, but NitricAcidDev saw walls and arms flicker black with them on (3 Dec), so they are
off by default. Changing it prepares the shaders again on the next start.

`VICTORY_RT_RESOLVE=1` runs the game's ray-traced light resolve without the BVH
(Whiplash's "real bounce light"). It is tied to the estimates it would be mixed
with: turning it on sets `VICTORY_AMBIENT`, `VICTORY_AMBIENT_AIR` and
`VICTORY_AMBIENT_SPECULAR` to unset; turning it off puts back `0.8`, `1.5` and
unset. A launcher should do the same.

### Keyboard and mouse

| Name | Type | Default | Allowed values | Applies |
| --- | --- | --- | --- | --- |
| `VICTORY_MOUSE_CAPTURE` | on/off | unset | unset (off), `1` | restart |
| `VICTORY_OMEGA_MOUSE_LOOK` | on/off | unset | unset (off), `1` | live |
| `VICTORY_OMEGA_MOUSE_SPEED` | number | unset | unset (1), `0.1` to `10`; the menu offers `1.5`, `2`, `3`, `0.5`, `0.75` | live |
| `VICTORY_OMEGA_MOUSE_INVERT_Y` | on/off | unset | unset (off), `1` | live |
| `VICTORY_OMEGA_KEYS` | choice | unset | unset (GTA V keys), `classic` | restart |
| `VICTORY_IME_ENGLISH` | on/off | unset | unset (off), `1` | restart |
| `VICTORY_GAME_KEYBOARD` | on/off | unset | unset (on), `0` (off) | live |

### Performance

| Name | Type | Default | Allowed values | Applies |
| --- | --- | --- | --- | --- |
| `VICTORY_FPS_LINE` | on/off | `1` | `1`, `0` | live |
| `VICTORY_PANEL` | on/off | `0` | `0`, `1` | live (F3) |
| `VICTORY_EARLY_DEPTH` | on/off | `1` | `1`, unset (off) | restart |
| `VICTORY_WC_NO_BACK` | on/off | `1` | `1`, unset (off) | restart |
| `VICTORY_SOFT_VIEWS` | choice | `copies` | `copies` (on), unset (off) | restart |
| `VICTORY_TEXTURE_NO_WAIT` | on/off | `1` | `1`, unset (off) | restart |
| `VICTORY_RELAY` | stage | `2` | `2`, `1`, `0` (off) | restart |
| `VICTORY_CARD_STEPS` | stage | `2` | `2`, `1`, `0` (off) | restart |
| `VICTORY_INDIRECT_BATCH` | stage | `2` | `2`, `1`, `0` (off) | restart |
| `VICTORY_CARD_BUFFERS_MIN_KB` | number | `64` | `64`, `1024` | restart |
| `VICTORY_PORT_CONSTANTS` | on/off | unset | unset (off), `1` | restart |
| `VICTORY_THIN` | on/off | `1` | `1`, unset (off) | restart |
| `VICTORY_JOIN_PARTS` | choice | `16` | `16`, `8`, unset (1, off) | restart |
| `VICTORY_ASYNC_SUBMIT` | on/off | unset | unset (off), `1` | restart |
| `VICTORY_SEND_STAGE` | on/off | unset | unset (on), `0` (off) | restart |

### Folders

| Name | Type | Default | Allowed values | Applies |
| --- | --- | --- | --- | --- |
| `VICTORY_GAME_DIR` | folder | the folder of the game's exe | the game dump (read only) | restart |
| `VICTORY_DATA_DIR` | folder | `%VICTORY_HOME%\data` | any folder outside the cache | restart |
| `VICTORY_CACHE_DIR` | folder | `%LOCALAPPDATA%\victory\cache-nvidia` from the launcher, else `%VICTORY_HOME%\cache` | any folder | restart |
| `VICTORY_SHADER_CACHE_DIR` | folder | unset (the cache folder) | any folder; holds `shaders` and `pipelines` | restart |
| `VICTORY_HOME` | folder | `%LOCALAPPDATA%\victory` | environment only (it is where the settings file lives) | restart |

The F1 menu shows each folder and opens it in Explorer with Enter; folders are
changed in the launcher or the settings file. The saves folder must not be the
cache or inside it, since the cache can be deleted at any time. Moving the
shader cache folder means the first start translates the shaders again unless
the old `shaders` and `pipelines` folders are moved with it.

## What each setting does

| Setting | What it does |
| --- | --- |
| DLSS | Chooses the NVIDIA upscaling mode. DLAA uses native rendering resolution with NVIDIA anti-aliasing. |
| Frame Generation | Chooses how many frames to show per game-rendered frame. CPU simulation and input still run at the base rate. |
| Frame Gen Type | Chooses DLSS or FSR 3 as the interpolation backend. Auto selects a supported backend. |
| MFG Unlocker | Enables the optional third-party frame generation mod for older RTX cards. |
| Frame Rate Cap | Targets a base rendering rate. The 15 FPS setting allows 30 FPS in menus and intro video. Targets above 30 are experimental and also request a matching title interval. |
| FPS at the Top | Shows the small base FPS and frame generation counter. |
| Stats Panel (F3) | Shows frame time, draw drops, transfers and memory counters. |
| Fullscreen (F11) | Toggles borderless monitor-sized output while the game runs. |
| Mouse Capture | Captures mouse movement for the game while its window has focus. |
| Mouse Look (click in game, Esc frees) | `VICTORY_OMEGA_MOUSE_LOOK=1`, off by default, applies at once. A click in the game window holds the mouse, and its motion turns the camera through the emulated controller's right stick. Esc, F1 or another window in front gives the mouse back. Adapted from mandy (Leonida). |
| Mouse Look Speed | `VICTORY_OMEGA_MOUSE_SPEED` (1, 0.1 to 10). A full stick push at 1600 pixels a second divided by this. `VICTORY_OMEGA_MOUSE_DEADZONE` (0.24) and `VICTORY_OMEGA_MOUSE_CURVE` (0.6) shape it further. |
| Mouse Look Invert Y | `VICTORY_OMEGA_MOUSE_INVERT_Y=1`: moving the mouse up looks down. |
| Key Layout | `VICTORY_OMEGA_KEYS`: GTA V's PC keys (default, as in mandy) or `classic`, the layout before. GTA V's layout has an on-foot and a driving table; the runner reads whether the player is in a vehicle from the game (`VICTORY_OMEGA_PLAYER_VEHICLE_AT=off` stops that), and Caps Lock switches by hand when it cannot. `VICTORY_OMEGA_KEYS_DRIVE=on/off` forces a table, `VICTORY_OMEGA_KEYS_SETTLE_MS` (400) is the pause after a switch. Restart to apply. |
| English Keyboard | Selects an installed US English keyboard layout at startup. |
| Console | Selects the emulated Series S or Series X graphics profile. |
| Series X Picture | Selects 1440p output, 1080p scaled to 1440p, or stock 4K. In 1440p mode, disable DLSS to request native 1440p. |
| Game Keyboard | Enables Victory keyboard input and keyboard-to-controller emulation. Physical controllers and ScriptHook VI have separate input paths. |
| DLSS Model | Chooses the DLSS preset requested from Streamline. |
| Light Estimate | Sets the strength of Omega's estimate for indirect lighting. |
| Reflection Estimate | Enables the reflection fallback. It uses scene depth along the reflection ray and samples the light from nearby surfaces at matching depths. A nearby wall or ceiling can block the sky estimate. Screen-space depth cannot provide off-screen geometry or separate glass from the opaque surface behind it. |
| Indoor Reflection Strength | `VICTORY_ROOM_REFLECTION_LEVEL` (0.6 when unset). Indoors, the reflection estimate is first limited to six times the room's own light, then scaled by this share. Lower it if clothes or skin look washed out; raise it for shinier floors. Needs **Reflection Estimate** on. |
| Room flags view (test) | `VICTORY_ROOM_DEBUG=1`: the reflection estimate draws the scene stencil's room flags instead of light: magenta for indoor pixels, green for outdoor pixels, red for indoor pixels whose nearby samples are all outdoors (they take the room's average light). Use it to check that rooms are recognised before judging reflections. Restart to apply. |
| Fog Cap | Limits the lighting fed into the fog estimate. |
| Ray Tracing | Enables the experimental acceleration-structure and ray tracing path. |
| Water Light | On 32-lane hardware, **Off** skips both experimental tiled water passes, **Transmission Only** runs the base transmission pass, and **Both Passes** also runs tiled local lighting. Save and restart to compare the tiles. All three modes are also available in the launcher's Settings. |
| Water Wave64 | Tries paired-wave lowering for three non-tiled water transmission shaders on 32-lane GPUs. On by default. Restart to apply. |
| Ocean tile layout (test) | `VICTORY_GPU_PIPES`: the console GPU's pipes x packers used to write the ocean height and displacement maps back in the console's XOR layout (what boats float on). The console's value is unknown; **8x4** is the Series S guess. If boats still bob or sink wrong, try **8x8**, then **16x8**. Restart to apply. |
| Loop fix for all compute shaders | `VICTORY_LOOPS_WAVE=2`: the branches that close or leave loops are taken by each host wave together in every compute shader, not only the console wave64 ones (the fix for the dark water tiles, extended to 1,304 programs; 28 keep their old form). Aimed at the blocky squares (water under boats, at hair and arm edges indoors). Off by default: it has its own shader cache, prepared once (31 min on an RTX 5080). On the deck at Jason's house it showed no regression and the same frame time (about 47 ms, Frame Generation off). Restart to apply. |
| Phone photo probe (test) | `VICTORY_TEXTURE_BACK_PROBE=1`: logs each texture drawn into or written (kind and title address) the first time, and again when it is written after a pause of 30 frames or more; also logs once each kind that can never be copied back (more than one sample or plane). Lines start with "texture back probe" in the run log. Also copies back drawn targets of the kinds in `VICTORY_TEXTURE_BACK`. For finding the phone camera photo's texture: turn on, open the camera, wait 5 s, note the time, take one photo, note the time. Off by default; costs a look-up per draw while on. |
| Heat Haze and Decal Defrag | **Left Out** skips both passes. **Decals Only** runs triangle-clipping heap relocation while keeping heat haze off. Black lettering has also been reproduced with **Decals Only** active. **Run Both** additionally enables heat haze. |
| Use system RAM when VRAM is full | Lets newly streamed shader textures use GPU-accessible system memory when the video-memory budget is full, instead of leaving them waiting while their slots show another texture (green or black walls, vehicles and props). On by default. |
| Shader preparation threads | Limits workers during shader preparation. Auto lets the runner choose. |
| Early Depth Test | Allows supported translated pixel shaders to reject hidden pixels before shading. |
| Skip Big Copy-Backs | Avoids some large GPU-to-CPU copies for write-combined memory. |
| Skip unshared copy-backs (test) | `VICTORY_WC_NO_BACK_ALONE_KB=1024`: write-combined copies from 1 MB that no other copy, window or placed texture shares also keep shader writes on the card. With Skip Big Copy-Backs at its 64 MB minimum nothing is skipped (every such copy in the 1 Dec runs was smaller), and copy-back went from about 7 to 14 ms a frame. This tries to get that time back without the black props (the cooler on Jason's deck). Off by default. If props go black with it on, turn it off and say which ones. |
| Soft Views | Keeps eligible resource views in Victory's bookkeeping and materializes them when needed, reducing waits while copying. |
| Texture No Wait | Tries a nonblocking memory lock. During a remap, it reads through the kernel and retries cold, small failed reads before falling back to the usual streaming behavior. A new texture can appear a frame later. |
| Relay | Overlaps submissions and GPU readback. Higher stages send more work ahead and can expose synchronization artifacts. |
| Card Steps | Does eligible constant-buffer work and, at stage 2, copies on the GPU to avoid CPU waits. |
| Indirect Batch | Groups indirect GPU commands. Higher stages keep more commands in the same batch. |
| Card Compares From (KB) | Sets the minimum buffer size for eligible GPU-side comparisons. |
| Constants Heap in Place | Lets eligible shader constants use the shared title-memory heap directly. |

**Save for Next Start** keeps settings on disk. **Save and Restart Now** also
starts the game again. **Preload Shaders** restarts through the NVIDIA preloader.
**Reset All to Play Defaults** clears the saved menu overrides. **Close**
returns to the game.

The launcher's **Settings** page (the classic **NVIDIA** tab) includes cache and
Streamline folder fields, VRAM budget,
texture detail and **Recommended settings**. The recommendation uses the detected
RTX card's dedicated memory when available and previews its settings before
applying them. It selects Transmission Only for Water Light on NVIDIA. It
keeps a 30 FPS target, Frame Generation and ray tracing off,
and all texture levels enabled. Clear a folder field to return to the default.
A custom cache folder keeps the two renderers' caches in separate subfolders.

Under **Settings → Runner and launch**, **CPU limit** caps the share of
system CPU time the game and its child processes can use. **RAM commit
limit** caps their total committed memory, including memory backed by the
page file. Windows rejects allocations above that limit, so a low value
can make the game exit. Both controls default to Off and apply on the next
game launch. The classic launcher shows them under **Launch options**.

If Series S exits during startup with DLAA selected, try **DLSS → Quality**
in the launcher's Settings and launch again. An RTX 5060 Ti test reached the menu with
Quality and 2× Frame Generation after startup failed twice with DLAA.

Water Light affects shading. Water appearing inland with splashes is a
separate shoreline issue.

For performance comparisons, leave **Audio tracing** off on Home. The FPS HUD
and logs still report frame time, dropped draws, copy costs, and texture
streaming. Add **-PipelineTrace** to the PowerShell launch command when a
rendering investigation needs individual shader and pipeline messages.
