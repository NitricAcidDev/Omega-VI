# NVIDIA runner settings

The F1 menu marks settings that apply immediately with **Live**. Other changes
take effect on the next start. The Omega VI Launcher's **Settings** page (the
**NVIDIA** tab in the classic window) shows changes from F1 while the launcher is open. Launcher changes apply when you start the game.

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

If Series S exits during startup with DLAA selected, try **DLSS → Quality**
in the launcher's Settings and launch again. An RTX 5060 Ti test reached the menu with
Quality and 2× Frame Generation after startup failed twice with DLAA.

Water Light affects shading. Water appearing inland with splashes is a
separate shoreline issue.

For performance comparisons, leave **Audio tracing** off on Home. The FPS HUD
and logs still report frame time, dropped draws, copy costs, and texture
streaming. Add **-PipelineTrace** to the PowerShell launch command when a
rendering investigation needs individual shader and pipeline messages.
