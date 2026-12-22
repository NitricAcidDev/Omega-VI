# Omega VI handoff prompt for Claude

Copy the block below into Claude and open the shared Omega VI checkout.

~~~text
Continue Omega VI from the shared checkout on Main. Read AGENTS.md and
HANDOFF.md first. Then read docs/HANDOFF-launcher.md, docs/current-issues.md,
docs/release.md, and docs/runner-build.md. For renderer or input work also read
docs/performance.md and the relevant handoff linked from HANDOFF.md.

Check git status and git worktree list, fetch origin Main, and inspect any
commits after 8c34ecb8. Keep other contributors' changes and untracked
runner patches intact. Follow AGENTS.md for direct pushes, staging,
co-author credit, asset policy, build locks, and game-process checks.
Do not launch the game or a benchmark without the owner's approval.
Use isolated storage for install checks and leave the owner's saves and
settings in place.

Stable v1.7.0 was released at a596456f on 22 December 2026. The launcher
handoff lists what was tested. If a v1.5.0 launcher rejects the runner manifest,
have the user open the v1.7.0 standalone EXE directly and select Set up
runner. The verified Nightly at 8c34ecb8 adds the API-rate-limit fallback
for Stable, the shared version label, the Chapter 1 Sandbox caption, and
new profiles with optional mods off except installed Kerosene in Sandbox.
Pinned and standalone Runner NG launchers share the Stable installer.

Use docs/HANDOFF-launcher.md as the verification record. Next, check a
GitHub Nightly cold build and then a cache hit on unchanged runner inputs.
Verify the exact commit tag, both asset digests, and that Stable's latest
release stayed v1.7.0. If publication reports a permission error, inspect
whether the exact tag exists and see the documented credential scope.
Never use personal credentials as a workflow secret without approval.

The remaining hands-on checks are a clean Windows source fallback with
missing build tools, and the owner's in-game check of the Sandbox caption
and Kerosene's Story/Sandbox switches. Check which of those the owner
wants next. Clarify before merging the Legacy runner into Runner NG. The
pinned/standalone update paths were unified already. Report what you
verified, what remains pending, and the commit that contains any fix.
~~~

## References

- [Repository instructions](../AGENTS.md)
- [Main handoff](../HANDOFF.md)
- [Launcher verification and open checks](HANDOFF-launcher.md#verification-and-open-checks)
- [Current issues](current-issues.md)
- [Release guide](release.md) and [runner build guide](runner-build.md)
- [GitHub Nightly workflow runs](https://github.com/NitricAcidDev/Omega-VI/actions/workflows/nightly.yml)
