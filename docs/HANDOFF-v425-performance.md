# Omega VI performance handoff for V425

## Status on 27 December

V425 used the retired runner. The heap-pass switches and install path
below belong to that build. No reader for `DARNER_HEAP_PASS_DEFER_BUSY`,
`DARNER_CRITICAL_HIGHEST` or `DARNER_OMEGA_HEAP_FEED` remains in
`runner/source`. Do not carry the old wait totals over to the current
submission path. The current [40 FPS handoff](HANDOFF-fps40.md) starts
with the last deferred recording and queue timing. Separate the calling
thread's total wait from overlapping worker time before changing ordering.

## Repro and evidence

- The owner observed **10.2 base FPS**, **98.1 ms** per frame, **181 ms** longest
  frame and **53.7 ms** of GPU work on Omega V425 (`cae8f8fe`). This was
  Series X at native 1920×1080, DLAA, hardware DXR and 6× frame generation.
  The overlay reported zero dropped draws, 25.7 GB of game RAM and 1.6 GB
  free system RAM. The displayed 61.2 FPS includes generated frames.
- The matching local log is
  `%LOCALAPPDATA%\Omega\darner\logs\omega-play-20261206-190712-2436.log`.
  Around 19:09:39–19:09:54 the game was at roughly 10 base FPS with zero
  dropped draws. The old submission-lock bucket measured 19.5–41.8 ms
  per frame in this stretch, and the separate thin heap order counters
  measured 1.2–1.7 seconds waiting for passes in multiple five-second
  windows. The old bucket includes earlier sends, heap pass work and
  upscaling bookkeeping after lock acquisition.
- V425 restored the earlier priority default (`cae8f8fe`) and reused mip
  layout metadata (`b790c6aa`). The report shows the slowdown still occurs.
  V419 and V425 ran different gameplay routes, so the logs do not isolate
  the effect of the priority default.

## Change tested on the old base

Patch 115 records the latest heap pass number a list sees when it skips
the frame's pass and bounds the submission's wait by that number. It
reuses the numbered wait already used for texture uploads. The pass is
still claimed under the submission lock ahead of the dependent list.
Passes opened later can finish independently. The timeout and claim
order remain in place. `DARNER_OMEGA_HEAP_PASS_MARK=0` restores the
previous wait. The normal log now calls the combined bucket “before
preparation”; `DARNER_SUBMISSION_TIMING=1` separates lock acquisition,
earlier sends and claiming heap passes.

The patch applies to the V425 source. The patched Windows workspace passed
`cargo check --locked -p darner --tests`, and all nine hoist tests passed,
including the test that keeps a later pass open while claiming an earlier
one. V425 is still installed. Patch 115 is ready for the next release build
and needs a matched gameplay check.

## Original V425 check

Use the owner's own gameplay log after a warmed repeat of the same view.
Compare base FPS, the combined bucket, the `thin heap order` wait totals and
timeouts, and dropped draws. Check foliage and dark materials because
ordering the heap refreshes was added for those glitches. If the pass
wait remains high, look at the heap pass producer and scheduling before
changing the timeout or dropping the ordering guard. The log's heap pass
byte totals count declared ranges, so use the transfer counters for
actual upload size.

The checkout is `<repo>`. V425's installed runner was
`%LOCALAPPDATA%\Omega\runner\omega.exe`; the current runner is a slot in
`%LOCALAPPDATA%\Omega\Omega-RunnerNG`. Use `AGENTS.md` and preserve the
user's settings. The owner does gameplay checks. Keep raw logs and game data
outside Git, and check the local game and build lock before compiling.

## Claude's read of the V425 log (6 December, evening)

- In `omega-play-20261206-190712-2436.log`, the submitting thread's "waiting for the submission
  lock" was 19.5-34.3 ms a frame. The `thin heap order` lines show 27-37 waits for heap passes in
  every five seconds, 1.2-1.8 s in all, the longest 80-101 ms. In the normal P95-2 bench (8 min,
  19.4 FPS) the same wait was about 70 ms per five seconds, and in the slow P94-1 run up to 1.08 s.
  So the 10 FPS stretch comes from the heap buffer pass being slow, and the submission waits for it.
- The slow-run timeline tl87-5 had the pass's threads waiting on slot locks held 16-209 ms by
  title threads copying descriptors that were off the processor. Patches 87 and 88 address that
  (V425 has both), and patch 115 bounds which passes a submission waits for.
- Ready for the next matched check, all opt-in: `DARNER_HEAP_PASS_DEFER_BUSY=1` (patch 117: the
  pass looks at slots another thread is making last in each part, instead of waiting behind
  them), `DARNER_CRITICAL_HIGHEST=1` (patches 105, 116 and 118: the submitting, prelude and relay
  threads, their helper pools, and the heap pass's own thread and views pool at highest priority) and `DARNER_OMEGA_HEAP_FEED=1` (patch 90).
  Compare `thin heap order` wait totals and the "before preparation" bucket with each one.
