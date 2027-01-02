# Handoff: 40 base FPS, picture and quality of life (26 December 2026)

For Codex or the next agent. [AGENTS.md](../AGENTS.md) binds; read it and
[HANDOFF.md](../HANDOFF.md) first. This is analysis only: no code changed, nothing
was built or benched for it.

**Target:** 40 base FPS (25 ms a frame), not counting generated frames. It was 30
before. The owner's wording on priorities: "best reflections with more FPS".

## 1. Where it stands (measured)

One play session, 26 December 21:04 to 23:01, from
`%LOCALAPPDATA%\Omega\launcher-ng\game-stderr.log`. Runner `V1110+c061b37`
(it matches Main's `runner/source` except `228b5910`, a keys fix), RTX 5060 Ti,
driver 621.47. Output 1920x1080, **DLSS Quality (1280x720 render)**, raw
reflections and Ray Reconstruction on, reflection quality forced to Ultra, Neural
Rendering off, frame generation 4x, frame cap 60, densities and draw scale 100%.

Five-second windows with 2,000 draws or more (1,166 of them):

| | p10 | median | p90 |
| --- | ---: | ---: | ---: |
| Base FPS | 24.6 | 28.6 | 35.1 |
| CPU preparation, ms | 3.4 | 5.1 | 7.2 |
| Draws a frame | 3,055 | 6,975 | 9,985 |

| Draws a frame | 2-4k | 4-6k | 6-8k | 8-10k | 10-13k |
| --- | ---: | ---: | ---: | ---: | ---: |
| Median base FPS | 34.5 | 30.9 | 28.0 | 25.9 | 25.1 |

- 39% of windows reached 30 FPS and 0.4% reached 40. The median needs **10 ms less
  a frame**; the slow tenth needs about 16 ms less. Even light scenes miss 40.
- **Mostly card-bound (inferred):** Reflex held the game tick back 11 ms at the
  median and preparation is 5 ms. One `nvidia-smi` reading during play showed 93%
  busy, 2,820 MHz and 98 of 180 W. The log's "ms on the GPU" field is zero and says
  nothing.
- **Memory is not the problem:** about 10.1 of 15.3 GB card memory (least headroom
  3.6 GB at p10), 4 to 5 GB of RAM free.
- **Stutter is a separate, clear problem:** 806 hitches in gameplay (8 a minute,
  median 69 ms). In **598 of them (74%) the largest wait was `thin_wait_ms`**, the
  submit waiting for command-list translation (median 28 ms across all hitches).
  158 had no single large wait.

This is not the profile older documents use (native 1080p DLAA, frame generation
off). Native would be slower than these numbers. Compare only like with like.

## 2. FPS ideas, ranked by expected gain

"Guess" means estimated here, not measured on this runner.

### Settings (no code; each changes something the owner sees, so it is the owner's call)

| # | Change | Expected gain | Cost to the picture or feel | Evidence |
| --- | --- | --- | --- | --- |
| S1 | DLSS Quality to Balanced or Performance | guess +3 to +9 FPS | softer picture; raw reflections trace at the smaller size | none at these sizes. Earlier the owner ruled out lighter modes for the 4K benchmark; ask |
| S2 | Frame generation 4x to 2x | guess +2 to +5 base FPS | fewer presented frames | old runner, native 1080p: 6x cost about 6 ms a base frame (26.1 FPS off, 21.1 on) |
| S3 | Draw scale, crowd and traffic below 100% | guess +1 to +4 FPS in busy places | thinner city, nearer detail changes | FPS falls with draws (table above), but scene content differs too |
| S4 | Raw reflections off | guess +2 to +4 FPS | **goes against the priority**: worse reflections | upstream: 1.6 FPS at 1440p Quality on a 3070. Off also ends the forced Ultra level, not measured |

S1 with S2 is the only combination that plausibly reaches a 40 median, and even
that is a guess.

### Runner work that keeps the picture (start here)

| # | Work | Expected gain | State |
| --- | --- | --- | --- |
| R1 | **Profile first:** `LARP_CARD_TIMES=1` on the current runner, one heavy view | none itself | never run on the 0.9.x base; needs the owner's OK |
| R2 | Close card idle gaps: send a dependency-closed head of a submission while the tail still translates ([plan](fps-revamp-plan.md#heavy-scene-code-audit--19-december-2026)) | guess +1 to +3 FPS, may also cut hitches | not built. Old captures had 2.4 to 3.2 ms of queue gaps at 1080p, the ceiling |
| R3 | Static bottom-level RT structures built for fast tracing, in our own storage | guess +1 to +4 FPS | not built. The global switch once left holes in RT shadows; check VRAM and shadows |
| R4 | Time the Ray Reconstruction guide conversion and skip the bias-mask work when unused | guess under +0.5 FPS | RR itself was 6 ms at 1080p native (older runner); NVIDIA's own cost cannot be lowered |
| R5 | Small passes: depth twins, barrier waits, RT builds (0.3 to 0.7 ms each) | guess +1 FPS together | only worth it if R1 still shows them |
| R6 | Profile-guided build (PGO) | about 0 average while card-bound; maybe better 1% lows | never built; steps are in [current issues](current-issues.md) |

**Honest outlook:** the picture-neutral work adds up to a guess of 3 to 8 FPS, on a
gap of 11.4. A 40 median with today's picture settings is not supported by
anything measured so far.

### Test switch already installed, never tried in game

`OMEGA_RAW_OWN_LEVEL=1` runs raw reflections at the chosen reflection quality
instead of forced Ultra. An earlier reading of the code says the unfiltered
shaders exist at Ultra only, so raw may simply stand down below it. Check the play
log for `LARP_RR_RAW_REFUSED` / `BLOCKED` and compare the picture before quoting
any FPS.

## 3. Stutter (does not raise the average; likely felt more than 2 FPS)

1. Run once with `LARP_THIN_TRACE_MS=10` to find which list and thread a long wait
   comes from (`runner/source/crates/larp-gpu/src/list/thin.rs`).
2. Then compare `LARP_THIN_THREADS` (6 by default on 12 logical processors; try 4
   and 8) and `LARP_THIN_PRIORITY` over the same route, counting hitches a minute.
3. Turning deferred lists off is not the answer: it cost about 3 to 4 base FPS on
   the older runner.

## 4. Cheap tidying found in the log

- `LARP_RR_RAW_STAMP_VERDICT ... match` is logged at info level about once a frame:
  194,000 lines and about 50 MB in two hours, which buries everything else. Make a
  match `debug` and keep mismatches.
- The raw reflections profiler (`OMEGA_RAW_PROFILE`, on by default) was added to
  find the dark water, which is now fixed. Default it off.

Neither has a measured FPS cost; expect very little.

## 5. Already tried, do not repeat without a new reason

| Tried | Result |
| --- | --- |
| Ray Reconstruction models D and E | same cost as F or slightly more |
| `LARP_SUBMIT_AHEAD=1`, 5 recording threads with async compute | within noise in a light view (a heavy view is untested) |
| Replacing single title shaders for big wins | 17 December: about 1,400 programs at 0.5 ms or less each |
| Wider loop, indirect-batch, early-screen and drop-all-barrier switches | 0 to 2 ms, mostly noise (older runner) |
| Skipping the Reflex sleep with frame generation | test not valid unattended; frame generation needs Reflex |
| larp ports `54bf91a`, `d964563`, `0402057`, `dc8fb7b` | rejected ([why](performance.md)) |
| Own-present heap-record wait and window lock patches | no gain |
| Page-buffer heap changes, 16 MiB heaps | no change |
| Neural texture compression | no build behind the claim; card memory is not short |
| More CPU threading for average FPS | the card is the limit in normal play |
| Full-size reflections (`OMEGA_GI_MEDIUM=0`) | costs 0.4 to 0.9 FPS for slightly smoother detail |

## 6. Picture quality, open

| Item | What is known | Next step |
| --- | --- | --- |
| Distant reflections twitch and look fuzzy with Raw | one ray a pixel and nothing taken from the screen is the likely cause, unproven. The 3x trace distance branch (`raw-distance`) does nothing with the owner's settings | compare Raw with a screen-reuse or neighbour-mean fill; see next row |
| Rough ground under Raw | [vcrr](https://github.com/sh4rron/vcrr) commit `b2e0331` takes the neighbours' mean on rough surfaces (GPL-3.0-or-later) | port behind a switch; may also help the twitch (guess) |
| Chrome smears while driving | history or Ray Reconstruction, not known | A/B `OMEGA_RT_DENOISE_RAMP` and `LARP_RR_MIRROR_BIAS`, one at a time |
| TV glass and elevator panels | flicker and noise reported; never tested | [reflection plan](reflection-stability-plan.md) |
| Water far away: fuzz and flickering shadows | no cause found | look for a cause in a capture before asking for another run |
| Tree and shadow flicker | last reports are from older bases | ask whether it still happens before working on it |
| Neural Rendering contours, dark road patch | edge guard built long ago, look never confirmed | owner check, only if NR comes back on |

For picture bugs, come back with a checked cause. The owner does not want repeated
"try this setting" requests.

## 7. Quality of life, open

| Item | Note |
| --- | --- |
| Driver crash inside a frame generation present | mitigated by Streamline pacing, not proven; 2x is the fallback |
| Driver crash binding a pipeline | wider bind lock, not proven in game |
| Stutter and log spam | sections 3 and 4 |
| First start on a new PC | still compiles about 6,000 graphics pipelines before they are known |
| Upstream 0.9.2 leftovers | mod update checks, crash report naming ([notes](upstream-092-port.md#not-done)). Monitor choice and window placement shipped; restoring Custom after a preset is in the launcher. |
| Owner-declined | controller remapping, mod profiles: do not add |

## 8. Built but not yet checked in game

- Native keys: the newer wheel, per-action keys and menu wait. The 26 December
  note named `228b5910`; that object is not in this checkout.
- Compact FPS line and F3 panel. Both shipped in 4.0.0; current-issues still
  records no in-game result for the compact line.
- Narrower GPU waits with Raw on (FPS gain unmeasured).
- Upstream 0.9.0 to 0.9.2 parts, including anything on a DualSense.
- Neural Rendering staying available after a killed process.
- Controller glyph, weapon wheel arrow and punctuation key picture work is
  unfinished on side branches and worktrees. **Leave it uncommitted and
  undisturbed** unless asked.

## 9. Suggested order

1. Ask the owner which settings trade is acceptable (S1, S2), since 40 likely needs
   one.
2. With their OK, one card-time run (R1) and one thin-trace run (section 3) on the
   same heavy view.
3. Do the log tidying (section 4).
4. Build R2 or R3 according to what the profile shows, each behind an off switch.
