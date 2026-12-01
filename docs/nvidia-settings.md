# NVIDIA runner settings

The F1 menu marks settings that apply immediately with **Live**. Other changes
take effect on the next start. The Omega Launcher **NVIDIA** tab shows changes
from F1 while the launcher is open. Launcher changes apply when you start the game.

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
| English Keyboard | Selects an installed US English keyboard layout at startup. |
| Console | Selects the emulated Series S or Series X graphics profile. |
| Series X Picture | Selects 1440p output, 1080p scaled to 1440p, or stock 4K. In 1440p mode, disable DLSS to request native 1440p. |
| Game Keyboard | Enables Victory keyboard input and keyboard-to-controller emulation. Physical controllers and ScriptHook VI have separate input paths. |
| DLSS Model | Chooses the DLSS preset requested from Streamline. |
| Light Estimate | Sets the strength of Omega's estimate for indirect lighting. |
| Reflection Estimate | Enables the reflection fallback. It uses scene depth along the reflection ray and samples the light from nearby surfaces at matching depths. A nearby wall or ceiling can block the sky estimate. Screen-space depth cannot provide off-screen geometry or separate glass from the opaque surface behind it. |
| Fog Cap | Limits the lighting fed into the fog estimate. |
| Ray Tracing | Enables the experimental acceleration-structure and ray tracing path. |
| Water Light | On 32-lane hardware, **Off** skips both experimental tiled water passes, **Transmission Only** runs the base transmission pass, and **Both Passes** also runs tiled local lighting. Save and restart to compare the tiles. All three modes are also available on the **NVIDIA** tab. |
| Water Wave64 | Tries paired-wave lowering for three non-tiled water transmission shaders on 32-lane GPUs. On by default. Restart to apply. |
| Loop fix for all compute shaders | `VICTORY_LOOPS_WAVE=2`: the branches that close or leave loops are taken by each host wave together in every compute shader, not only the console wave64 ones (the fix for the dark water tiles, extended to 1,304 programs; 28 keep their old form). Aimed at the blocky squares (water under boats, at hair and arm edges indoors). Off by default: it has its own shader cache, prepared once (31 min on an RTX 5080). On the deck at Jason's house it showed no regression and the same frame time (about 47 ms, Frame Generation off). Restart to apply. |
| Phone photo probe (test) | `VICTORY_TEXTURE_BACK_PROBE=1`: logs each kind of texture the first time it is drawn into or written ("texture back probe" in the run log), and copies back drawn targets of the kinds in `VICTORY_TEXTURE_BACK`. For finding the phone camera photo's texture: turn on, take one phone photo, note the time. Off by default; costs a look-up per draw while on. |
| Shared card memory (ReBAR, test) | `VICTORY_WC_BAR=1`: the PC side of Xbox shared memory. Write-combined title buffers of 64 MB and more (`VICTORY_WC_NO_BACK_MIN_KB`) get one copy in card memory the CPU writes straight into (resizable BAR), instead of a PC copy that is compared and sent up every frame; smaller ones keep their copy-back. Needs resizable BAR on (RTX 5080: 16 GB). Off by default and not yet measured in game: try it with `scriptsBenchmark-Nvidia.ps1`. |
| Heat Haze and Decal Defrag | **Left Out** skips both passes. **Decals Only** runs triangle-clipping heap relocation while keeping heat haze off. Black lettering has also been reproduced with **Decals Only** active. **Run Both** additionally enables heat haze. |
| Use system RAM when VRAM is full | Lets newly streamed shader textures use GPU-accessible system memory when the video-memory budget is full, instead of leaving them waiting while their slots show another texture (green or black walls, vehicles and props). On by default. |
| Shader preparation threads | Limits workers during shader preparation. Auto lets the runner choose. |
| Early Depth Test | Allows supported translated pixel shaders to reject hidden pixels before shading. |
| Skip Big Copy-Backs | Avoids some large GPU-to-CPU copies for write-combined memory. |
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

The **NVIDIA** tab includes cache and Streamline folder pickers, VRAM budget,
texture detail and **Recommended settings**. The recommendation uses the detected
RTX card's dedicated memory when available and previews its settings before
applying them. It selects Transmission Only for Water Light on NVIDIA. It
keeps a 30 FPS target, Frame Generation and ray tracing off,
and all texture levels enabled. Clear a folder field to return to the default.
A custom cache folder keeps the two renderers' caches in separate subfolders.

If Series S exits during startup with DLAA selected, try **DLSS → Quality**
in the NVIDIA tab and launch again. An RTX 5060 Ti test reached the menu with
Quality and 2× Frame Generation after startup failed twice with DLAA.

Water Light affects shading. Water appearing inland with splashes is a
separate shoreline issue.

For performance comparisons, leave **Audio tracing** off on Home. The FPS HUD
and logs still report frame time, dropped draws, copy costs, and texture
streaming. Add **-PipelineTrace** to the PowerShell launch command when a
rendering investigation needs individual shader and pipeline messages.
