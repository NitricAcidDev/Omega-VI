# The Darner runner

Omega VI's runner is Darner (GPL-3.0, `https://git.gtahub.st/TrustNo1/Darner`), built
from source with Omega's changes. Its source is part of this repository, so a build never
depends on another server being up.

## Layout

- `third_party/darner/` is Darner release v2026.12.02.02 (commit `fa84f7e6`) as it was
  published, less `apps/darner/darner.ico` and `docs/darner-logo.png`. The build puts the
  Omega icon in place of the first one, and the second one is only used by Darner's README.
  Darner's own `AGENTS.md`, `CLAUDE.md` and `README.md` there describe upstream Darner,
  not Omega VI.
- `scripts/darner-*.patch` are Omega's changes, applied in name order on top of that copy.
- `scripts/Build-OmegaDarner.ps1` copies `third_party/darner` into its managed source
  folder (`%LOCALAPPDATA%\victory\darner-source-fa84f7e6`), checks that the copy is the
  vendored release byte for byte (its git tree, `7f2636d5`), applies the patches, builds
  and installs `darner.exe`. Only a checkout without `third_party/darner` still fetches
  the release from Darner's server.

## Rules

- Do not edit `third_party/darner`: the build refuses a copy that differs from the
  vendored tree. Put each change in a new `scripts/darner-NN-*.patch`, with a header
  that says what it changes and why, and make it against the managed source folder after
  `Build-OmegaDarner.ps1` has applied the patches before it.
- Moving to a newer Darner release means replacing the folder with that release (less the
  same two pictures), updating `$commit`, `$release` and `$vendoredTree` in
  `Build-OmegaDarner.ps1`, and checking that every patch still applies.
- The repository policy (`xtask/src/policy.rs`) allows the folder's own file types
  (`.py`, `.cpp`, `.ini`, `.darner-root`), files up to 2 MiB, its generated offset table
  `crates/darner-loader/src/heap_sites/frame_users.rs` and the BCPack tables, which are
  byte for byte the ones `crates/victory-formats` already holds. Darner follows the same
  rule: no game files.
- Building still downloads Rust crates from crates.io (`Cargo.lock` pins them).
