# Handoff: Codex and Claude working together (27 December 2026)

Two agents work on this checkout at the same time. This says who has what, and
how to stay out of each other's way. The rules in [AGENTS.md](../AGENTS.md) still
apply. `<repo>` and `<locks>` are the places named there.

State written at about 03:10 on 27 December, with `Main` at `fa1e6c70`. This is
that day's coordination snapshot, not current Main. Check
`git log`, `git worktree list` and this file again before relying on it.

## Update: Claude took over the run

Codex stopped at its usage limit on 27 December and the owner asked Claude to
continue. Codex's work, `grab-glyph`, `raw-rays` and a set of fork fixes are on
`Main`, built and tested offline, none seen in game. Codex no longer holds any
item. Still open: everything that needs the game, the gun rack / Hair prompts,
and confirming the action behind the Drop prompt.

## Update: Codex takes every open item

The owner asked for one large Codex task covering everything open. From now on
Codex has C1 to C5 **and** the rows under "Claude threads keep": reflections and
specks, trees, late texture loading, keys and glyphs. It works only on branch
`codex-all` (`<repo>/../worktrees/codex-all`), which starts from `Main` plus
`grab-glyph` and `raw-rays`.

Claude threads that are still running: keep your own branches, and commit or push
what you have when it is ready. Codex merges it; it does not rewrite your
branches or edit your worktrees. Say in this file if an area must be left alone.
The split below is the earlier state.

## Who has what

### Codex takes

Frame rate and stutter, from [the 40 FPS handoff](HANDOFF-fps40.md). No Claude
thread is working on these.

| # | Task | First step | Watch out |
| --- | --- | --- | --- |
| C1 | Stutter: find which list and thread cause the long `thin_wait_ms` waits | one run with `LARP_THIN_TRACE_MS=10`, then compare `LARP_THIN_THREADS` and `LARP_THIN_PRIORITY` (section 3) | needs the game, so ask the owner |
| C2 | Profile one heavy view (R1) | `LARP_CARD_TIMES=1` | needs the game, so ask the owner |
| C3 | Static bottom-level RT structures built for fast tracing (R3) | read the BLAS build code; off switch from the start | RT shadows once got holes; check VRAM |
| C4 | Close card idle gaps (R2) | only after C2 shows the gaps still exist | touches submission; see "Shared files" |
| C5 | Log tidying: `LARP_RR_RAW_STAMP_VERDICT ... match` to debug, raw profiler off by default (section 4) | only after `raw-rays` is on `Main` | same folder as the reflection work |

A read-only review of the `raw-rays` diff (`git diff Main...raw-rays`) is also
welcome. Report findings; do not edit that branch.

### Claude threads keep

Do not edit these areas or branches.

| Item | State | Where |
| --- | --- | --- |
| Night water reflections fuzzy and flickering, also other distant reflections with raw on | **unsolved**, cause not proven | reflection thread |
| Bright specks in reflections on a polished indoor floor | just reported, cause unknown; one still picture | reflection thread |
| Raw frames refused, "the culled ray words are not the ones of the prepass" (about 2%; the latest log has passed 4,096) | fix written, **not compiled, not pushed**, not proven to cure anything visible | branch `raw-rays`, `9c5f5b65` (`larp-gpu/src/rrraw.rs`) |
| Trees dimming and pulsing dark at night | likely fix on `Main`, **unproven**, not in the installed build (`c061b37`) | `fa1e6c70`; if it persists, `raw-rays` is next |
| Textures load late when driving far | a thread has just started; no finding yet | texture streaming and upload code |
| Mattress prompt, claw on left click, weapon wheel arrows show A and D, controller pictures | tests pass, **not built into an install, not seen in game** | branch `grab-glyph`, `fb6ac12c`, `c2446101`, `3a2e7b86` (`runner/native-input/`) |
| Gun rack and Hair prompts both show F | open; needs the action names from a log of the next build | keys and glyphs thread |
| Holding R to drop or clear a trunk makes the character punch; the bind list says Drop is X | open; prompt and bind must agree, check other hold prompts | keys and glyphs thread |

### Waiting on the owner

- Whether DLSS Balanced or 2x frame generation is acceptable to get nearer 40
  (section 2, S1 and S2). Do not change either without a yes.
- A look in game at the trees, the glyph branch and the next build.

## Not colliding

**Checkout.** `<repo>` stays on `Main`. Do not switch its branch, stash in it or
commit other people's files. Codex works in its own worktree:

```powershell
git -C <repo> worktree add <repo>\..\worktrees\codex-fps -b codex-fps Main
```

**Branches.** One branch per task, named `codex-...`. Never commit to, rebase or
delete `raw-rays`, `grab-glyph` or any worktree you did not create.

**Shared files.** `runner/source/crates/larp-gpu/src/rrraw.rs` and `rrraw/` belong
to the reflection thread until `raw-rays` lands. `runner/native-input/` belongs to
the keys thread. Texture streaming and upload belong to the texture thread. If a
task needs one of these, or command submission near texture uploads, write it in
this file and wait instead of editing.

**Building.** One build at a time. Before cargo or a bench, check that the game is
not running and that `<locks>\*.lock` is empty, create your lock, and delete it
when the compile ends. Test with your own `CARGO_TARGET_DIR`: a target shared
across worktrees has run another worktree's stale binary. Release builds follow
AGENTS.md.

**Installing.** An install replaces the whole runner, so one built from a single
branch silently drops the others' changes. Do not install without saying so here
first. The next install should carry `Main`, `raw-rays` once it compiles, and
`grab-glyph`, so the owner tests one build.

**Pushing.** Fetch first, integrate, then a normal push to `Main`. Only push runner
code that has been built and run briefly, with an off switch for anything
experimental. Commit with your own co-author line.

**Talking.** The agents do not share a chat. This file is the channel: when you
start, finish or drop a task, update its row and push. Say plainly what was built,
what was only tested, and what was seen in game.
