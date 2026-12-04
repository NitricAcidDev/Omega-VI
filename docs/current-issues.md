# Omega VI current issues

This is the active list for agents working on the runner and launcher. Follow [AGENTS.md](../AGENTS.md) for build, Git, and asset rules. Use [the performance notes](performance-nvidia.md) for historical results.

## Maintain this file

- Add newly discovered issues here with the affected build, profile, symptom, and best known way to reproduce them. Update the existing entry when new captures or logs change the diagnosis.
- Keep an issue open until its verification step passes on the affected profile. Leave the build, test result, and relevant summary metrics in the project notes, then remove the fixed entry from this file in the same change.
- Treat screenshots, captures and logs as evidence. Keep their raw files, game files and saves outside Git. Never assume a successful compile proves that gameplay is fixed.
- Use existing logs and offline tests. NitricAcidDev performs gameplay checks. Leave a running game alone, preserve saved settings and make visual changes easy to turn off for comparison.

## High priority

| Issue | Evidence and what to check |
| --- | --- |
| Foliage and world flicker | V264 base-frame strips at `f36073` and `f36134` show a one-frame change outdoors beside a steady wall and character. These frames were sampled before frame generation. Around the captures there were no dropped direct draws or rejected indirect mesh records. Identify the affected depth, lighting, material or streaming pass. Check the same porch view stationary and while panning, then repeat on Series S and during a city drive. V269 counted 62 small one-frame events in 368 seconds, against 3 in 179 seconds for V264 on the same Series X RT profile. Its strips show camera motion and a TV screen, so the counts depend on what was played. Patch 38 (`DARNER_ASK_FAST`) is removed and patch 37's cold-pool trim is opt-in from V270. Compare the flicker counts before bringing either back. |
| Base FPS, RAM and VRAM | Late V264 Series X gameplay reached 12 FPS at 83 ms per frame. The log reported 28,700–29,000 MiB committed, about 12,900 MiB of local GPU memory, and 3,400 MiB shared. Write tracking and buffer refresh were recurring CPU costs. The 4 December V262 and V264 Series X runs used hardware RT, DLAA with ray reconstruction, and 6× frame generation on the RTX 5060 Ti. Their log reports a median of 80–92% "card about busy", so those runs were GPU-bound. The submitting thread took about 33 ms. The V253 Series S DLSS Quality run without RT reports a median of 52% busy and a submitting thread of about 32 ms per frame. That profile is limited by the CPU: write watch about 7.4 ms, list refreshes 7–10 ms and copies in card memory about 3.8 ms. Measure CPU submission work on Series S with RT off. Measure GPU cost on Series X with RT, DLAA and the frame-generation multiplier recorded. Focus on submission and idle-pool costs without reducing visible texture detail. Compare matched warmed gameplay separately from menu FPS and frame-generation output. |
| Orange electronic road signs | The last readable evidence shows a dark LED board. Darner retries late-painted small texture updates, but the active sign message has yet to be seen in a current build. Check a board known to display a message at the same position in daylight and at night. If blank, trace the label texture or emissive draw and check whether it is populated before upload. |

## Renderer follow-ups

| Issue | Evidence and what to check |
| --- | --- |
| Interior reflections, fog and particles | Jason’s bed, door trim, blinds, glass and mirrors have shown exterior sky highlights. Indoor fog, dust and smoke can get overbright. Current fixes use scene depth and room flags. Check a daylight and night pan past the bed and door, with the window visible and off-screen. Keep legitimate outdoor reflections and room lighting. |
| Outdoor dark reflection patches | V259 showed dark patches on a van and roads that shrank or faded on approach. V262 restored the opaque reflection miss pass while RT is active. Repeat the same approach and hold still to distinguish camera motion from temporal decay. |
| Water, puddles and shoreline | Black squares have appeared under boats, near docks and in puddles. Some beaches have turned dark or reflective while the character stands on dry sand. Verify water lighting, shoreline masking and puddle reflections together at the original locations. |
| Texture and character corruption | Green vehicles and foliage, black signs and buildings, brief road texture swaps, and disappearing heads or limbs have recurred. Check a long drive that reaches the local memory budget and a crowded scene. Inspect resource lifetime and mip/view identity before altering the materials. Darner's play default `DARNER_KEEP_SHOWN=2` keeps showing a slot's old texture of the same dimension while 21,000–27,600 textures wait to upload, as the V253–V264 logs show. Test `play.ps1 -More @{DARNER_KEEP_SHOWN='3'}`, which hurries those uploads, on the same route. |
| Ray-tracing and frame-generation stalls | V262 retains 2× frame generation when severe stalls recur. Streamline can still pause generated frames. Verify sustained Series X output and distinguish actual hardware RT from the selected setting using the log. Record base frame times and look for stalls in residency, write tracking or GPU work. |
| Mouse capture does not hold the cursor | NitricAcidDev reported on 4 December that **Mouse capture** hides the cursor but lets it leave the window. Darner only clipped the cursor when mouse input drives the game, so with a pad the cursor was hidden and free. Patch 41 (`DARNER_OMEGA_PAD_MOUSE_LOCK`, on by default) clips it to the window whenever capture is on, without making the mouse steer the game. Check alt-tab, the F1 menu and a second monitor in borderless fullscreen and in a window. |
| Shader and pipeline coverage | The current Series X log still reports a Wave64 translation failure. Record the affected pass and validate its host pipeline before calling coverage complete. Check that first-launch preparation and manual warm-up use the same settings as gameplay and handle cancellation. |

## Local evidence

- The Darner install is under `%LOCALAPPDATA%\victory\darner-runner\omega-v1`. Build with `scripts\Build-OmegaDarner.ps1`. Runner changes are numbered patches under `scripts`.
- Play logs are under `%LOCALAPPDATA%\darner\logs`. The launcher’s **Flicker capture** saves greyscale strips under its `flicker` subfolder. Each strip shows the base frame before, during and after an event. Thin or colour-only flicker can be missed.
- The launcher source is under `tools\omega-launcher`. Darner is the launcher's only runner from V277; `Build-Victory.ps1` builds and installs it. The classic NVIDIA runner remains reachable only through `play.ps1 -Runner classic`.
