# Omega VI

<img src="branding/omega.png" alt="Omega VI logo" width="120" align="right">

**Omega VI runs the Xbox Series build of the game natively on a Windows PC**, with Direct3D 12,
hardware ray tracing and NVIDIA DLSS. One launcher installs, updates and starts everything. The
aim is console parity with no loss of visual quality; [current issues](docs/current-issues.md)
lists what still differs.

**No game files, code or assets are included.** You need your own copy of the game. Omega VI is
not affiliated with or endorsed by the game's developer or publisher.

[OmegaVI.xyz](https://OmegaVI.xyz/) ·
[PortWatch VI listing](https://portwatch-vi.xyz/lab/#builds:~:text=Endorse-,Omega%2DVI,-NitricAcidDev/Omega%2DVI) (report benchmarks if you like it) ·
[Fluxer community](https://fluxer.gg/q8FDrM1F) ·
[Ko-fi](https://ko-fi.com/nitricacid17)

## Quick start

You need Windows x64, an AVX2 CPU and a Direct3D 12 GPU with shader model 6.6 and mesh shaders.
Omega VI works best on NVIDIA GeForce RTX 50 series cards but should work on most NVIDIA and AMD GPU's.

1. Download **Omega.Launcher.exe** from the [latest release](https://github.com/NitricAcidDev/Omega-VI/releases/latest).
2. Select **Set up runner** and choose your complete Xbox game folder.
3. Run **Warm-up → Start warm-up** to prepare shaders.
4. Select **Launch** on Home.

**Do the shader warm-up in the launcher before benchmarking.**

In game, **F1** opens the menu, **F2** edits the keys, **F3** cycles the performance overlay and
**F11** toggles borderless fullscreen.

## Why Omega VI

A high performance and quality build:

- **Native keyboard and mouse.** Keys drive the game's own actions instead of posing as a
  controller: a binding per action, 1:1 mouse camera, the phone by touch, and prompts that show
  your key. Xbox and DualSense controllers work too, with adaptive triggers.
- **Sharper ray-traced reflections.** Raw reflections with Ray Reconstruction and Omega's own
  tuning (RTX cards).
- **Frame rate without cutting quality.** Performance work aims to keep the Series X picture, with
  shaders translated ahead of time and warmed up before you play.
- **Multi frame generation on RTX 20, 30 and 40** as an optional switch, off by default.
- **A repeatable benchmark** on fixed routes, powered by
  [VIrage](https://github.com/VIrage-bench/VIrage).

More in [Launcher, mods and multiplayer](docs/launcher.md) and
[Keyboard and mouse](docs/native-keyboard-mouse.md).

## Anti-cheat warning

Close games with kernel anti-cheat (Fortnite, Easy Anti-Cheat, BattlEye, Vanguard, FACEIT and
others) before you start Omega VI. The runner patches a game executable and feeds it input, which
anti-cheat can take for a cheat tool.

## Performance

<img src="docs/images/omega-progress.svg" alt="Omega VI benchmark on an RTX 5060 Ti, DLSS Quality: 34 base FPS at 1080p output and 21 base FPS at 4K output" width="100%">

Measured with the owner's benchmark. **Goal: 40 base FPS.** Older measurements are in the
[performance report](docs/performance.md).
Driver: NVIDIA 621.47

## Build from source

Install Git, Rust via rustup, the MSVC x64/x86 tools, a Windows SDK with DXC and the resource
compiler, and the .NET 10 SDK. Then run in PowerShell:

```powershell
git clone --branch Main https://github.com/NitricAcidDev/Omega-VI.git Omega
Set-Location Omega
.\Build-Omega.ps1
Start-Process '.\Omega VI Launcher.lnk'
```

See the [runner build](docs/runner-build.md) and [release guide](docs/release.md). Before
contributing, read [AGENTS.md](AGENTS.md).

## Credits

Omega Runner NG is built from Vodka by skuza-oss and its
contributors, with fixes from many other projects.

<details>
<summary>Full credits</summary>

Omega Runner NG, the default runner, is built from Vodka by
skuza-oss and its contributors (GPL-3.0). Its source, with Omega's changes, is in
[`runner/source`](runner/source). Many of those changes port fixes from other projects: larp and
LarpCity (larpcity/larp), vodka-rdna and vodka-fw, whiskey, Kerosene and others.
[Runner build](docs/runner-build.md) explains how the runner is built.
Multi frame generation on RTX 20, 30 and 40 cards (off by default) uses [MFG-Unlocker](https://github.com/dashdogy/MFG-Unlocker) by dashdogy (MIT; it embeds Intel XeSS data under Intel's terms), downloaded unchanged from its release.
The launcher's Benchmark page runs [VIrage](https://github.com/VIrage-bench/VIrage) (GPL-3.0-or-later), downloaded unchanged from its release.
Its test scenes (`runner/test-scenes`) are loaded by [ViceHook](https://github.com/0x000NULL/vicehook) (MIT), use native ids from the GTA VI NativeDB (CC BY 4.0), and place props the way [Kerosene](https://github.com/ACDevkit/Kerosene) (MIT) and its Spooner by Kyuhl do.
The launcher's PS5 Pro setting values are adapted from [recompdev/tequila v0.3.0](https://github.com/recompdev/tequila) and LMB v0.6.3 (GPL-3.0), by way of Vodka's launcher.
The 27 December 2026 fixes for raw reflections, frame generation, ray tracing scratch memory and buffer views are ported from [Vodka Continued](https://codefloe.com/ClemEsBot1/vodka-continued) (GPL-3.0-or-later); each commit names its author. Display choice and window memory are adapted from upstream 2c9af7d8 by ge1st and skuzadev, and the rough-surface reflection filter from [sh4rron/vcrr](https://github.com/sh4rron/vcrr) (GPL-3.0-or-later).
The 30 December 2026 fixes for reflections on worn metal, leaves at night, lamp shadows, decals and exposure come by way of [Suspect Native 3.2.0](https://github.com/DKSus17/Suspect) by DKSuspect (GPL-3.0-or-later). They are the work of Darner (TrustNo1 and its contributors), pixzl, Mandy (OreoFR), clancy-larp (ka1qux), the Coroq contributors, Bionov (larp-more-better) and Kosko4578 (yotikz); each commit names its author.

Two fixes for reflections, odd colours on repeated objects and the old colour of untraced rays, are from [Mandy](https://github.com/MandyFR/mandy) (GPL-3.0-or-later), which says it adapted them from a GPL-3.0-or-later port.

No skipped rays on glass with raw reflections is from Darner (TrustNo1 and its contributors), the order of a sound's two input buffers from the Coroq contributors, and the own file handles of the extra streaming workers from the measurements of [yotikz](https://github.com/Kosko4578/yotikz) (Kosko4578), all GPL-3.0-or-later.
On AMD cards the sun-shadow, particle-lighting and ray-tile-sort programs stay with the title's translation, from the Coroq contributors (GPL-3.0-or-later). `LARP_AMD_REPLACE_EXCLUDE=0` keeps Omega's replacements.
On NVIDIA cards the two fog programs use replacements from the Coroq contributors (GPL-3.0-or-later). AMD keeps the title shader. `LARP_FOG_REPLACEMENTS=0` leaves those programs to the title.
On NVIDIA cards, 25 further compute programs use hand-written replacements from the same contributors. AMD keeps the title shader. `LARP_NVIDIA_COMPUTE=0` leaves those programs to the title.
The submission-list reservation fix is adapted from [upstream #4159](https://github.com/skuza-oss/vodka/pull/4159). The bounded texture-layout cache is adapted from the [v0.8.0 release](https://github.com/skuza-oss/vodka/releases/tag/v0.8.0), including work credited there to [PengVIn](https://git.gtahub.st/joshdude/PengVIn) (GPL-3.0-or-later).
Shadow-range hashing is adapted from [upstream #4270](https://github.com/skuza-oss/vodka/pull/4270), credited there to Finesse9x (GPL-3.0-or-later).
The December 2026 shader and decode fixes are adapted from upstream (GPL-3.0): the shader exchange default from [#2835](https://github.com/skuza-oss/vodka/pull/2835), the material mask from [#4684](https://github.com/skuza-oss/vodka/pull/4684), the ray-hit reads from [#2060](https://github.com/skuza-oss/vodka/pull/2060) by slashkeyvalue and FrancescoGrazioso, the private-data lock from [#4696](https://github.com/skuza-oss/vodka/pull/4696) by Nik1313132, and the shadow compare from [#4683](https://github.com/skuza-oss/vodka/pull/4683) by akaydesu.

Omega's earlier runner, removed in December 2026 and kept in Git history, was built on
[Darner](https://git.gtahub.st/TrustNo1/Darner) by its authors (GPL-3.0). Omega VI began as a
fork of fxceless's victory-fork. Ports from other projects are credited where they are used: larp by gamingwithhomie
and CNF (raw mouse look, keyboard bindings, the graphics heap feed), [mandy (Leonida)](https://github.com/MandyFR/mandy) for the
keyboard layout and for ending the driver's background compiles during frame generation, larp-more-better (the crisp ray-traced reflection tuning), ReVIctory, VIctoryUnified, Whiplash and Foxhound (see the
[performance report](docs/performance.md)).

**Codex** and **Claude Code** assisted with Omega development, testing and documentation. [Codex](https://openai.com/codex/) · [Claude Code](https://claude.com/claude-code)

</details>

## License

GPL-3.0-or-later. See [LICENSE](LICENSE); the one file that is not covered is named in
[docs/asset-policy.md](docs/asset-policy.md).
