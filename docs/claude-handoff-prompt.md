# Omega VI handoff prompt

Copy the block below into any coding agent (Codex, Claude or another) with the shared
Omega VI checkout open.

~~~text
Continue Omega VI from the shared checkout on branch Main. Read AGENTS.md (binding) and
HANDOFF.md first, then docs/current-issues.md. For runner work read docs/runner-build.md
and edit runner/source directly. For the launcher read docs/HANDOFF-launcher.md.

Before changing anything: run git status and git worktree list, fetch origin Main, check
for a running game, running builds and lock files, and see whether the overlay and F1 menu
work in HANDOFF.md section 1 is still unfinished.

Do not launch the game, run a benchmark or publish a Stable release without my OK. Leave my
saves and settings alone. Tell me what you verified and what you did not.
~~~
