# Build the NVIDIA runner with Omega window branding. The checkout and binary stay outside the repo.
param(
    [string]$SourceDir,
    [string]$TrainerGameDirectory,
    [switch]$OptimizedBuild,
    [switch]$BuildOnly,
    # Back up and replace NVIDIA source files that have changes of their own
    # (the launcher's update with "overwrite local changes").
    [switch]$OverwriteSourceChanges
)

$ErrorActionPreference = 'Stop'
# What `git show` prints is read as UTF-8: decoded with the console's code page
# (437) a non-ASCII character of the source (gameinput.rs has one) differed
# from the file and the build stopped with "Preserving local modifications".
try { [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch { }
$OutputEncoding = [Text.UTF8Encoding]::new($false)
$repo = Split-Path $PSScriptRoot -Parent
$sourceHelp = 'https://github.com/NitricAcidDev/Omega-VI#nvidia-fork-features-and-omega-support'
$commit = '8fc22547c81a0ae6e2e9d0669f776854016fb8a1'
if (!$SourceDir) {
    $SourceDir = Join-Path $env:LOCALAPPDATA ("victory/nvidia-source-" + $commit.Substring(0, 8))
}

if (!(Test-Path -LiteralPath (Join-Path $SourceDir '.git'))) {
    throw "The optional NVIDIA runner requires a local checkout of $commit. Use the default source directory '$SourceDir' or pass -SourceDir. See $sourceHelp."
}
$revision = git -C $SourceDir rev-parse HEAD
if ($LASTEXITCODE -or $revision -ne $commit) { throw "Expected a local checkout of runner commit $commit. See $sourceHelp." }
if (!(Test-Path -LiteralPath (Join-Path $SourceDir 'Cargo.toml'))) {
    git -C $SourceDir switch --detach $commit
    if ($LASTEXITCODE) { throw 'Could not check out the NVIDIA source.' }
}

# -Previous: what earlier versions of this script made of the file (one or more changes), kept as ours.
function Update-NvidiaSource([string]$Path, [scriptblock]$Change, [scriptblock[]]$Previous, [string[]]$PreviousHash) {
    $file = Join-Path $SourceDir $Path
    $original = ((git -C $SourceDir show "${commit}:$Path") -join [char]10).TrimEnd("`n")
    if ($LASTEXITCODE) { throw "Could not read $Path at $commit." }
    $updated = & $Change $original
    if ($updated -eq $original) { throw "The Omega branding change did not match $Path." }
    $current = ([IO.File]::ReadAllText($file) -replace '\r\n', "`n").TrimEnd("`n")
    if ($current -ne $original -and $current -ne $updated -and @($Previous | Where-Object { $_ } | Where-Object { $current -eq (& $_ $original) }).Count -eq 0) {
        if ((Get-NvidiaSourceHash $current) -notin $PreviousHash) {
            if (!$OverwriteSourceChanges) {
                throw "Preserving local modifications in $file. Use the launcher's Verify files > Repair (or -OverwriteSourceChanges) to replace them; a backup is kept beside the file."
            }
            Copy-Item -LiteralPath $file -Destination ($file + ".local-" + (Get-Date -Format "yyyyMMdd-HHmmss")) -Force
            Write-Host "Replaced local changes in $file (backup beside it)."
        }
    }
    [IO.File]::WriteAllText($file, $updated + [char]10, [Text.UTF8Encoding]::new($false))
}

function Get-NvidiaSourceHash([string]$Text) {
    $sha = [Security.Cryptography.SHA256]::Create()
    try { [BitConverter]::ToString($sha.ComputeHash([Text.Encoding]::UTF8.GetBytes($Text))).Replace('-', '') }
    finally { $sha.Dispose() }
}

# Remove managed overlays in reverse order before refreshing their source files.
$refreshPatch = Join-Path $PSScriptRoot 'nvidia-refresh-planning.patch'
$partialTexturePatch = Join-Path $PSScriptRoot 'nvidia-texture-partial-refresh.patch'
$textureRecheckPatch = Join-Path $PSScriptRoot 'nvidia-texture-recheck-order.patch'
$wavePairWaitPatch = Join-Path $PSScriptRoot 'nvidia-wave-pair-wait.patch'
$frameReflectionPatch = Join-Path $PSScriptRoot 'nvidia-frame-reflection-input.patch'
$indoorRadiancePatch = Join-Path $PSScriptRoot 'nvidia-indoor-radiance.patch'
$reflectionRadianceMaskPatch = Join-Path $PSScriptRoot 'nvidia-reflection-radiance-mask.patch'
$refreshBatchPatch = Join-Path $PSScriptRoot 'nvidia-refresh-batches.patch'
$preloadOnlyPatch = Join-Path $PSScriptRoot 'nvidia-preload-only.patch'
$ramTexturePreludePatch = Join-Path $PSScriptRoot 'nvidia-ram-texture-prelude.patch'
$wideEachItemsPatch = Join-Path $PSScriptRoot 'nvidia-wide-each-items.patch'
$nanScrubPatch = Join-Path $PSScriptRoot 'nvidia-nan-scrub.patch'
$photoCapturePatch = Join-Path $PSScriptRoot 'nvidia-photo-capture.patch'
$runnerDefaultsPatch = Join-Path $PSScriptRoot 'nvidia-runner-defaults.patch'
$recheckEveryPatch = Join-Path $PSScriptRoot 'nvidia-texture-recheck-every.patch'
$textureBackDrawnPatch = Join-Path $PSScriptRoot 'nvidia-texture-back-drawn.patch'
$indoorReflectionFallbackPatch = Join-Path $PSScriptRoot 'nvidia-indoor-reflection-fallback.patch'
$meshOneDimPatch = Join-Path $PSScriptRoot 'nvidia-mesh-one-dim.patch'
$sweepFirstPatch = Join-Path $PSScriptRoot 'nvidia-sweep-first.patch'
# Refreshes a range taken whole and noted nothing since answer "nothing new" without walking its
# pages (ReVIctory 54671d1, GPL-3.0). VICTORY_QUICK_CLEAN=0 turns it off.
$quickCleanPatch = Join-Path $PSScriptRoot 'nvidia-quick-clean.patch'
# The frame line says why draws and dispatches were dropped, in release builds too.
$dropReasonsPatch = Join-Path $PSScriptRoot 'nvidia-drop-reasons.patch'
# VICTORY_WC_NO_BACK_ALONE_KB: smaller write-combined copies nothing else shares keep shader writes on the card.
$wcAlonePatch = Join-Path $PSScriptRoot 'nvidia-wc-alone.patch'
# The frame line splits the submitting thread's card-step planning and card-memory copies into parts;
# the card-step plan makes room for its steps at once (ReVIctory 193c2f3).
$submitSplitPatch = Join-Path $PSScriptRoot 'nvidia-submit-split.patch'
# A copy-back that cannot be tiled logs its layout (swizzle mode) once per kind and a running count.
$textureBackModesPatch = Join-Path $PSScriptRoot 'nvidia-texture-back-modes.patch'
# Texture stand-ins: limited, grey instead of black, waiting slots first.
$standInPatch = Join-Path $PSScriptRoot 'nvidia-texture-stand-in.patch'
# XOR swizzle modes (64 KiB _X, 2D) addressed with addrlib's RB+ patterns, so ocean copy-backs land.
$xorTilingPatch = Join-Path $PSScriptRoot 'nvidia-xor-tiling.patch'
# Indoor reflections: miss dispatches of other layers (kept as water) take the estimate indoors.
$roomOtherLayersPatch = Join-Path $PSScriptRoot 'nvidia-room-other-layers.patch'
# The warm-up restart after a new build happens with frame generation off too (the launcher's
# "Restart once after a new runner build").
$warmupAlwaysPatch = Join-Path $PSScriptRoot 'nvidia-warmup-always.patch'
# Quicker preparing of submissions: quick-clean buckets of one page, an index of what flights write for
# the card steps' holders, a submission's sends copied in one set of jobs (VICTORY_SEND_TOGETHER=0: as before).
$perfBatch1Patch = Join-Path $PSScriptRoot 'nvidia-perf-batch1.patch'
# The card steps' fill destinations looked up with one lock per list; by default only the decal heap's
# defrag is left out (the heat haze runs).
$perfBatch2Patch = Join-Path $PSScriptRoot 'nvidia-perf-batch2.patch'
# Submissions joined 16 parts at a time by default (F1 JOIN PARTS gets 16).
$perfBatch3Patch = Join-Path $PSScriptRoot 'nvidia-perf-batch3.patch'
# Shader writes declared over GPU read-only title memory are left out of the copy-back (after
# ProjectLeonida/mandy; VICTORY_GPU_READ_ONLY_NO_BACK=0: as before).
$gpuReadOnlyPatch = Join-Path $PSScriptRoot 'nvidia-gpu-read-only.patch'
# Descriptor waterfalls collapse after loop restructuring on 32-lane hosts (Codex; VICTORY_WATERFALL_EXEC_PHI=0:
# as before; part of the shader cache key).
$waterfallPatch = Join-Path $PSScriptRoot 'nvidia-waterfall-exec-phi.patch'
# Root arguments, tables and vertex/index buffers a draw sets to the value they have are not recorded again
# (after ProjectLeonida/mandy's rootcache; Codex; VICTORY_STATE_CACHE=0: every call recorded).
$stateCachePatch = Join-Path $PSScriptRoot 'nvidia-state-cache.patch'
# Runner defaults that keep the picture as before: the state cache, the send stage and the waterfall fix off
# (=1 turns each on).
$safeDefaultsPatch = Join-Path $PSScriptRoot 'nvidia-safe-defaults.patch'
# On-screen warnings: the warm-up restart counts down, and a new runner build staged for the next start is said.
$restartWarningPatch = Join-Path $PSScriptRoot 'nvidia-restart-warning.patch'
# The title's thread priorities held at normal at most, time critical (audio) kept, so its spinning
# 'highest' job threads leave the submitting thread its processors (after Darner's
# DARNER_TITLE_PRIORITY_MAX, GPL-3.0; VICTORY_TITLE_PRIORITY_CAP=0: as before).
$titlePriorityPatch = Join-Path $PSScriptRoot 'nvidia-title-priority-cap.patch'
$aheadIndexPatch = Join-Path $PSScriptRoot 'nvidia-ahead-index.patch'
$textureIdentityPatch = Join-Path $PSScriptRoot 'nvidia-texture-identity.patch'
$reflectionBoundDepthPatch = Join-Path $PSScriptRoot 'nvidia-reflection-bound-depth.patch'
$recycleWorkerPatch = Join-Path $PSScriptRoot 'nvidia-recycle-worker.patch'
$sendPlanPatch = Join-Path $PSScriptRoot 'nvidia-send-plan-single-pass.patch'
$bufferSlotMaskPatch = Join-Path $PSScriptRoot 'nvidia-buffer-slot-mask.patch'
$relayFetchIndexPatch = Join-Path $PSScriptRoot 'nvidia-relay-fetch-index.patch'
$textureDueIndexPatch = Join-Path $PSScriptRoot 'nvidia-texture-due-index.patch'
$listIndexPatch = Join-Path $PSScriptRoot 'nvidia-list-index.patch'
# Omega's Series X 1080p output (VICTORY_MENU_RES=1080), beside the 1440p one.
$native1080pPatch = Join-Path $PSScriptRoot 'nvidia-native-1080p.patch'
# Each patch is undone with the copy that was applied (kept in .git/omega-applied), not
# only with the file in this checkout: after an update changed a patch, the new file could
# not undo the old one, the source looked edited by hand and the build stopped with
# "Preserving local modifications" (the launcher's update failed that way, 2026-12-01).
$sourceGitDir = git -C $SourceDir rev-parse --absolute-git-dir
if ($LASTEXITCODE) { throw 'Could not locate the runner checkout metadata.' }
$appliedDir = Join-Path $sourceGitDir 'omega-applied'

# A pristine pinned checkout has nothing to reverse. Some patches depend on
# managed source changes, so neither direction can apply to the pristine tree.
git -C $SourceDir diff --quiet HEAD --
if ($LASTEXITCODE -gt 1) { throw 'Could not inspect the runner checkout.' }
$sourceClean = $LASTEXITCODE -eq 0
function Undo-OmegaPatch([string]$Path) {
    if ($sourceClean) { return }
    $saved = Join-Path $appliedDir (Split-Path $Path -Leaf)
    foreach ($candidate in @($saved, $Path)) {
        if (!(Test-Path -LiteralPath $candidate -PathType Leaf)) { continue }
        git -C $SourceDir apply --reverse --check --quiet -- $candidate
        if (!$LASTEXITCODE) {
            git -C $SourceDir apply --reverse -- $candidate
            if ($LASTEXITCODE) { throw "Could not reverse $candidate." }
            return
        }
    }
    # No saved copy (a build before this one) and the file changed: the patch's earlier
    # versions in this checkout's history, newest first.
    $relative = 'scripts/' + (Split-Path $Path -Leaf)
    $older = Join-Path ([IO.Path]::GetTempPath()) ('omega-older-' + [Guid]::NewGuid() + '.patch')
    foreach ($revision in @(git -C $repo log --format=%H -n 30 -- $relative)) {
        # Written by cmd's redirection, byte for byte: through PowerShell the patch lost its
        # CR line ends and no longer matched what was applied.
        cmd /c "git -C `"$repo`" show `"${revision}:$relative`" > `"$older`" 2>nul"
        if ($LASTEXITCODE -or !(Test-Path -LiteralPath $older) -or (Get-Item -LiteralPath $older).Length -eq 0) { continue }
        git -C $SourceDir apply --reverse --check --quiet -- $older
        if (!$LASTEXITCODE) {
            git -C $SourceDir apply --reverse -- $older
            $failed = $LASTEXITCODE
            Remove-Item -LiteralPath $older -ErrorAction SilentlyContinue
            if ($failed) { throw "Could not reverse $relative at $revision." }
            return
        }
    }
    Remove-Item -LiteralPath $older -ErrorAction SilentlyContinue
    # Not undone: fine if it is simply not applied (it applies cleanly now), else the source
    # is in a state no version of it explains.
    git -C $SourceDir apply --check --quiet -- $Path
    if ($LASTEXITCODE) { $script:undoFailed += $Path }
}
$undoFailed = @()
function Save-OmegaPatch([string]$Path) {
    $null = [IO.Directory]::CreateDirectory($appliedDir)
    Copy-Item -LiteralPath $Path -Destination (Join-Path $appliedDir (Split-Path $Path -Leaf)) -Force
}
# The submitting thread in two stages: a thread of its own makes the calls to the card's queue and the
# Present, in the same order, while the next submission is prepared (VICTORY_SEND_STAGE=0: as before).
$sendStagePatch = Join-Path $PSScriptRoot 'nvidia-send-stage.patch'
# From Whiplash (GPL-3, after VIctory 13091f6e): VICTORY_OUTPUT (WxH) and VICTORY_RENDER_SCALE under their
# Whiplash names and meaning, and VICTORY_SHADER_CACHE_DIR for the shaders and pipelines folders.
$outputFoldersPatch = Join-Path $PSScriptRoot 'nvidia-output-and-folders.patch'
# Whiplash's shader fixes: one interpolation mode per signature row and the level query's layer coordinate
# (more shaders validate; part of the shader cache key).
$whiplashShadersPatch = Join-Path $PSScriptRoot 'nvidia-whiplash-shaders.patch'
# F1 menu in Whiplash's style: groups, a help line per row, ray tracing and lighting rows, folder rows.
$menuGroupsPatch = Join-Path $PSScriptRoot 'nvidia-menu-groups.patch'
$fullscreenShortcutsPatch = Join-Path $PSScriptRoot 'nvidia-fullscreen-shortcuts.patch'
$fullscreenMenuGuardPatch = Join-Path $PSScriptRoot 'nvidia-fullscreen-menu-guard.patch'
foreach ($patchPath in @($fullscreenMenuGuardPatch, $fullscreenShortcutsPatch, $titlePriorityPatch, $restartWarningPatch, $safeDefaultsPatch, $stateCachePatch, $menuGroupsPatch, $whiplashShadersPatch, $outputFoldersPatch, $sendStagePatch, $native1080pPatch, $listIndexPatch, $textureDueIndexPatch, $relayFetchIndexPatch, $bufferSlotMaskPatch, $sendPlanPatch, $recycleWorkerPatch, $reflectionBoundDepthPatch, $textureIdentityPatch, $aheadIndexPatch, $waterfallPatch, $gpuReadOnlyPatch, $perfBatch3Patch, $perfBatch2Patch, $perfBatch1Patch, $warmupAlwaysPatch, $xorTilingPatch, $roomOtherLayersPatch, $standInPatch, $submitSplitPatch, $wcAlonePatch, $textureBackModesPatch, $dropReasonsPatch, $quickCleanPatch, $sweepFirstPatch, $meshOneDimPatch, $indoorReflectionFallbackPatch, $textureBackDrawnPatch, $recheckEveryPatch, $runnerDefaultsPatch, $photoCapturePatch, $nanScrubPatch, $wideEachItemsPatch, $textureRecheckPatch, $wavePairWaitPatch, $partialTexturePatch, $reflectionRadianceMaskPatch, $ramTexturePreludePatch, $preloadOnlyPatch, $refreshBatchPatch, $indoorRadiancePatch, $refreshPatch, $frameReflectionPatch)) {
    Undo-OmegaPatch $patchPath
}

$textureMemoryPatch = Join-Path $PSScriptRoot 'nvidia-texture-system-memory.patch'
Undo-OmegaPatch $textureMemoryPatch
$roomReflectionPatch = Join-Path $PSScriptRoot 'nvidia-room-reflections.patch'
Undo-OmegaPatch $roomReflectionPatch
$materialBakePatch = Join-Path $PSScriptRoot 'nvidia-material-bake-order.patch'
Undo-OmegaPatch $materialBakePatch

# Undo only our texture patch before refreshing the managed descriptor source.
$textureSlotPatch = Join-Path $PSScriptRoot 'nvidia-texture-slot-generation.patch'
Undo-OmegaPatch $textureSlotPatch

# A patch no version undid: the source is in a state none of them explains (patches under it
# were undone around it). The source is only the pinned commit, the branding below and the
# patches, so with -OverwriteSourceChanges (the launcher's update and Repair) every change in
# it is kept in a backup patch and the tracked files go back to the pinned commit.
if ($undoFailed.Count) {
    $names = ($undoFailed | ForEach-Object { Split-Path $_ -Leaf }) -join ', '
    if (!$OverwriteSourceChanges) {
        throw "The NVIDIA source has changes these patches cannot undo ($names). Use the launcher's Verify files > Repair (or -OverwriteSourceChanges): the source then goes back to the pinned commit, with a backup of its changes."
    }
    $backup = Join-Path $sourceGitDir ('omega-source-backup-' + (Get-Date -Format 'yyyyMMdd-HHmmss') + '.patch')
    cmd /c "git -C `"$SourceDir`" diff --binary > `"$backup`""
    git -C $SourceDir checkout $commit -- .
    if ($LASTEXITCODE) { throw 'Could not put the NVIDIA source back to the pinned commit.' }
    Remove-Item -LiteralPath $appliedDir -Recurse -Force -ErrorAction SilentlyContinue
    Write-Host "The NVIDIA source went back to the pinned commit (could not undo: $names); its changes are in $backup."
}

$gpu = Join-Path $SourceDir 'crates/victory-gpu'
$null = [IO.Directory]::CreateDirectory((Join-Path $gpu 'assets'))
Copy-Item -LiteralPath (Join-Path $repo 'crates/victory-gpu/assets/omega.png') -Destination (Join-Path $gpu 'assets/omega.png')
Copy-Item -LiteralPath (Join-Path $repo 'crates/victory-gpu/src/window.rs') -Destination (Join-Path $gpu 'src/omega_window.rs')

Update-NvidiaSource 'crates/victory-gpu/Cargo.toml' {
    param($text)
    $text.Replace('features = ["Win32_Foundation", "Win32_Security"', 'features = ["Win32_Foundation", "Win32_Graphics_Gdi", "Win32_Security"')
}

Update-NvidiaSource 'crates/victory-gpu/src/lib.rs' {
    param($text)
    $text.Replace('mod host;', "mod host;`n#[cfg(windows)]`npub mod omega_window;")
}
$brandTitleWindow = {
    param($text)
    $text.Replace("    hook(hwnd);`n    hwnd", "    if !hwnd.is_null() {`n        victory_gpu::omega_window::brand(hwnd);`n    }`n    hook(hwnd);`n    hwnd")
}
Update-NvidiaSource 'crates/victory-hle/src/modules/lifecycle.rs' {
    param($text)
    $text = & $brandTitleWindow $text
    $text = $text -replace '(?s)fn fullscreen\(hwnd: HWND\) \{.*?\n\}\n', @'
fn fullscreen(hwnd: HWND) {
    victory_gpu::omega_window::set_fullscreen(hwnd, enabled("VICTORY_FULLSCREEN"));
}

'@
    $text.Replace('    if message == wm::WM_SETFOCUS {', @'
    if victory_gpu::omega_window::handle_fullscreen_message(hwnd, message, wparam) {
        return 0;
    }
    if message == wm::WM_SETFOCUS {
'@)
} -Previous $brandTitleWindow
$brandHostWindow = {
    param($text)
    $text = $text -replace '(?m)^    /// The caption the window had, once read\.\n    caption: Option<Vec<u16>>,\n', ''
    $text = $text -replace '(?m)^            caption: None,\n', ''
    $text = $text -replace '(?s)        if self\.caption\.is_none\(\) \{.*?        let Some\(caption\) = &self\.caption else \{ return \};\n', ''
    $text = $text.Replace(' | VIctory-NVIDIA ', ' | ')
    $text = $text.Replace('caption.iter().copied().chain(text.encode_utf16())', 'crate::omega_window::TITLE.encode_utf16().chain(text.encode_utf16())')
    $text = $text.Replace('w!("VIctory"),', 'w!("Omega VI"),')
    $text = $text.Replace("        CreateWindowExW(`n            WINDOW_EX_STYLE(0),`n            CLASS,", "        let hwnd = CreateWindowExW(`n            WINDOW_EX_STYLE(0),`n            CLASS,")
    $text.Replace("            Some(instance.into()),`n            None,`n        )", "            Some(instance.into()),`n            None,`n        )?;`n        crate::omega_window::brand(hwnd.0);`n        Ok(hwnd)")
}
$nvidiaHostChanges = {
    param($text)
    $text = & $brandHostWindow $text
    $text = $text.Replace('            p.menu.frame();', '            p.menu.frame(p.hwnd.0);')
    $text = $text.Replace('    // SAFETY: the default handling for our window.', @'
    if crate::omega_window::handle_fullscreen_message(hwnd.0, message, wparam.0) {
        return LRESULT(0);
    }
    // SAFETY: the default handling for our window.
'@)
    $text.Replace('        crate::omega_window::brand(hwnd.0);', @'
        crate::omega_window::brand(hwnd.0);
        let fullscreen = std::env::var_os("VICTORY_FULLSCREEN").is_some_and(|value| value == "1");
        crate::omega_window::set_fullscreen(hwnd.0, fullscreen);
'@)
}
Update-NvidiaSource 'crates/victory-gpu/src/host.rs' $nvidiaHostChanges -Previous {
    param($text)
    (& $nvidiaHostChanges $text).Replace('w!("Omega VI"),', 'w!("Victory | Omega"),')
}
$graphicsMenuBranding = {
    param($text)
    $text.Replace('SETTINGS                       F1 OR ESC CLOSES', 'OMEGA GRAPHICS                 F1 OR ESC CLOSES')
}
$frameRateMenu = {
    param($text)
    $text = & $graphicsMenuBranding $text
    $cap = '("30", "30 (THE GAME)")], live: false },'
    if (!$text.Contains($cap)) { throw 'Could not find the NVIDIA frame-rate cap choices.' }
    $text.Replace($cap, '("50", "50 (EXPERIMENTAL)"), ("45", "45 (EXPERIMENTAL)"), ("40", "40 (EXPERIMENTAL)"), ("30", "30 (THE GAME)"), ("15", "15 FPS")], live: false },')
}
$fullscreenMenu = {
    param($text)
    $text = & $frameRateMenu $text
    $text = $text.Replace('VK_ESCAPE, VK_F1, VK_LEFT', 'VK_ESCAPE, VK_F1, VK_F11, VK_LEFT')
    $text = $text.Replace('[u16; 7] = [VK_F1, VK_UP', '[u16; 8] = [VK_F1, VK_F11, VK_UP')
    $text = $text.Replace('var: "VICTORY_FULLSCREEN", label: "FULLSCREEN (NO BORDER)", values: UNSET_ON, live: false',
        'var: "VICTORY_FULLSCREEN", label: "FULLSCREEN (F11)", values: UNSET_ON, live: true')
    $text = $text.Replace('pub(super) fn frame(&mut self) {',
        'pub(super) fn frame(&mut self, hwnd: windows_sys::Win32::Foundation::HWND) {')
    $text = $text.Replace("        for vk in pressed {`n            let open = Self::open();", @'
        let fullscreen = ITEMS.iter().position(|item| item.var == "VICTORY_FULLSCREEN").unwrap();
        let previous_fullscreen = self.values[fullscreen].clone();
        for vk in pressed {
            if vk == VK_F11 {
                let step = if self.values[fullscreen] == "1" { 1 } else { -1 };
                self.change(fullscreen, step);
                self.changed = true;
                continue;
            }
            let open = Self::open();
'@)
    $text.Replace(@'
            self.changed = true;
        }
    }

    /// Records the copy of the box onto
'@, @'
            self.changed = true;
        }
        let enabled = self.values[fullscreen] == "1";
        if enabled != (previous_fullscreen == "1")
            && !crate::omega_window::request_fullscreen(hwnd, enabled)
        {
            self.values[fullscreen] = previous_fullscreen;
            self.apply_live(fullscreen);
            self.note = "COULD NOT CHANGE FULLSCREEN".to_owned();
        }
    }

    /// Records the copy of the box onto
'@)
}
$omegaGraphicsMenu = {
    param($text)
    $text = & $fullscreenMenu $text
    $text = $text.Replace('    // The layer''s switches.', @'
    Item { var: "VICTORY_GAME_KEYBOARD", label: "GAME KEYBOARD", values: &[("", "ON"), ("0", "OFF")], live: true },
    // The layer's switches.
'@)
    $text.Replace('("02384a60fda6f2d0,731a39171b568298", "LEFT OUT"), ("", "RUN (SLOWER, SMEARS)")',
        '("02384a60fda6f2d0,731a39171b568298", "LEFT OUT"), ("731a39171b568298", "DECALS ONLY"), ("02384a60fda6f2d0", "HEAT HAZE ONLY (FASTER)"), ("", "RUN BOTH")')
}
$omegaMenuBeforeVersion = {
    param($text)
    $text = & $omegaGraphicsMenu $text
    $water = 'label: "WATER LIGHT", values: &[("", "ON"), ("0", "OFF")]'
    if (!$text.Contains($water)) { throw 'Could not find the NVIDIA Water Light setting.' }
    $text = $text -replace '(?m)^    // On unless "0":.*\n    // and both start it on,.*\n', ''
    $text = $text.Replace('    std::env::var(var).unwrap_or_default()', @'
    let value = std::env::var(var).unwrap_or_default();
    if var == "VICTORY_OMEGA_WATER_WAVE64" && value.is_empty() { "1".to_owned() } else { value }
'@)
    # The F1 menu's footer names Omega's repository, not the upstream fork's.
    $text = $text.Replace('const REPO: &str = "GITHUB.COM/TRUSTNO1-CODER/VICTORY-NVIDIA";', 'const REPO: &str = "GITHUB.COM/NITRICACIDDEV/OMEGA-VI";')
    $text.Replace($water, 'label: "WATER LIGHT", values: &[("", "OFF"), ("base", "TRANSMISSION ONLY"), ("1", "BOTH PASSES")]').Replace(
        '    Item { var: "VICTORY_LEAVE_OUT",', @'
    Item { var: "VICTORY_OMEGA_WATER_WAVE64", label: "WATER WAVE64", values: &[("1", "ON"), ("0", "OFF")], live: false },
    Item { var: "VICTORY_LEAVE_OUT",
'@)
}
$omegaMenuWithVersion = {
    param($text)
    $text = & $omegaMenuBeforeVersion $text
    # The footer adds the Omega version this build sets in OMEGA_MENU_FOOTER
    # (below); the source stays the same from one version to the next.
    $repoLine = 'const REPO: &str = "GITHUB.COM/NITRICACIDDEV/OMEGA-VI";'
    if (!$text.Contains($repoLine)) { throw 'Could not find the NVIDIA menu footer.' }
    $text.Replace($repoLine, @'
const REPO: &str = match option_env!("OMEGA_MENU_FOOTER") {
    Some(footer) => footer,
    None => "GITHUB.COM/NITRICACIDDEV/OMEGA-VI",
};
'@)
}
# Mouse look and the key layout (scripts/omega-kbm.rs), beside MOUSE CAPTURE.
$omegaInputMenu = {
    param($text)
    $text = & $omegaMenuWithVersion $text
    $capture = '    Item { var: "VICTORY_MOUSE_CAPTURE", label: "MOUSE CAPTURE", values: UNSET_ON, live: false },'
    if (!$text.Contains($capture)) { throw 'Could not find the NVIDIA mouse capture setting.' }
    $text.Replace($capture, $capture + [char]10 + @'
    // Omega: mouse look and GTA V's key layout, adapted from mandy (Leonida, GPL-3.0): scripts/omega-kbm.rs.
    Item { var: "VICTORY_OMEGA_MOUSE_LOOK", label: "MOUSE LOOK (CLICK IN GAME, ESC FREES)", values: UNSET_ON, live: true },
    Item { var: "VICTORY_OMEGA_MOUSE_SPEED", label: "MOUSE LOOK SPEED", values: &[("", "1"), ("1.5", "1.5"), ("2", "2"), ("3", "3"), ("0.5", "0.5"), ("0.75", "0.75")], live: true },
    Item { var: "VICTORY_OMEGA_MOUSE_INVERT_Y", label: "MOUSE LOOK INVERT Y", values: UNSET_ON, live: true },
    Item { var: "VICTORY_OMEGA_KEYS", label: "KEY LAYOUT", values: &[("", "GTA V (LIKE MANDY)"), ("classic", "CLASSIC")], live: false },
'@)
}
Update-NvidiaSource 'crates/victory-gpu/src/host/menu.rs' $omegaInputMenu -Previous $omegaMenuWithVersion, $omegaMenuBeforeVersion -PreviousHash @(
    # The menu as builds before the version footer left it.
    '371B5A9C34A94B040D0BC2C1B94A1CD3DAC1BA3C58539358A7C2E85C9BC08079',
    '99E2B322E28E3C6959631F2FD075FF0D4F238AEE183772168BE3D6926403278D',
    '91A2717E47DD1C717E6FF134181A7087BAE6A32F0FCA3035E58DE17D79A544DB',
    'DE032347BC0ADD20E740B2C86D4C2553305A5ACD1751024678BA38F3312A441C',
    '169DE1BCA4A8735EF40C6D848A1B6300B10064C4AD140E2A7C0235E02A7723C7',
    'BA876DD32BAC0CBB0D22A234C44FDA2270C12D2C8D610EA5FED502204FEB32E4',
    'BA019D30C215EADFA1C2011800CF7351D346AAC58B622F075E7B32C693E2395A',
    '37FB175B7FE3E36CD42AD54BA0DD6AD9426B9B384889B0C2B34C178EA1929104'
)
$gameKeyboardGate = {
    param($text)
    $check = '            if victory_gpu::SETTINGS_MENU_OPEN.load(std::sync::atomic::Ordering::Relaxed) {'
    if (!$text.Contains($check)) { throw 'Could not find the NVIDIA game keyboard input gate.' }
    $text.Replace($check, @'
            if victory_gpu::SETTINGS_MENU_OPEN.load(std::sync::atomic::Ordering::Relaxed)
                || std::env::var_os("VICTORY_GAME_KEYBOARD").is_some_and(|value| value == "0")
            {
'@)
}
# GTA V's PC layout and mouse look, adapted from mandy (Leonida, GPL-3.0): scripts/omega-kbm.rs is the
# module; these hook it into the hub (the stand-in pad), the host (the mouse) and the poll.
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'omega-kbm.rs') -Destination (Join-Path $SourceDir 'crates/victory-hle/src/modules/gameinput/omega_kbm.rs')
function Edit-NvidiaText([string]$Text, [string]$Find, [string]$Replace, [string]$What) {
    $at = $Text.IndexOf($Find)
    if ($at -lt 0 -or $Text.IndexOf($Find, $at + 1) -ge 0) { throw "Could not find the NVIDIA $What once." }
    $Text.Remove($at, $Find.Length).Insert($at, $Replace)
}
$omegaGameInput = {
    param($text)
    $text = & $gameKeyboardGate $text
    $text = Edit-NvidiaText $text "#[cfg(any(windows, test))]`nmod playstation;`n" @'
#[cfg(any(windows, test))]
mod playstation;

// Omega: GTA V's PC layout and mouse look, adapted from mandy (Leonida, GPL-3.0).
mod omega_kbm;
pub use omega_kbm::{PlayerContext, driving_controls, player_context_wanted, set_player_context};

'@ 'input modules'
    $text = Edit-NvidiaText $text "    fn rumble(&mut self, slot: usize, low: u16, high: u16);`n}" @'
    fn rumble(&mut self, slot: usize, low: u16, high: u16);
    /// Omega: the right stick mouse look gives, read after `mouse`.
    fn look(&mut self) -> (f32, f32) {
        (0.0, 0.0)
    }
}
'@ 'input source'
    $text = Edit-NvidiaText $text "    running: Vec<(u64, ThreadId)>,`n}" @'
    running: Vec<(u64, ThreadId)>,
    /// Omega: the stand-in pad's keyboard and mouse half (`omega_kbm`).
    kbm: omega_kbm::Kbm,
}
'@ 'input state'
    $text = Edit-NvidiaText $text "                running: Vec::new(),`n            }),`n" @'
                running: Vec::new(),
                // The hub's tests are of the runner's table of before; omega_kbm tests its own.
                kbm: omega_kbm::Kbm::new(if cfg!(test) { omega_kbm::Config::CLASSIC } else { omega_kbm::Config::from_env() }),
            }),

'@ 'input state start'
    $text = Edit-NvidiaText $text @'
        let (pads, keys, mouse) = {
            let mut source = lock(&self.source);
            let pads: [_; PADS] = std::array::from_fn(|slot| source.pad(slot));
            (pads, source.keys(), source.mouse())
        };
        let events = self.state().poll(&self.devices, self.one_pad, pads, keys, mouse);
'@ @'
        let (pads, keys, mouse, look) = {
            let mut source = lock(&self.source);
            let pads: [_; PADS] = std::array::from_fn(|slot| source.pad(slot));
            // The mouse first: it says whether the window holds the mouse, which the mouse buttons follow.
            let mouse = source.mouse();
            (pads, source.keys(), mouse, source.look())
        };
        let events = self.state().poll(&self.devices, self.one_pad, pads, keys, mouse, look);
'@ 'input poll'
    $text = Edit-NvidiaText $text @'
        mouse: Option<MouseState>,
    ) -> Vec<Event> {
        let now = now();
        let mut events = std::mem::take(&mut self.pending);
        self.update(devices, MOUSE, mouse.map(Value::Mouse), now, &mut events);
        if one_pad {
            let pad = pads.into_iter().flatten().fold(fallback(&keys), merged);
'@ @'
        mouse: Option<MouseState>,
        look: (f32, f32),
    ) -> Vec<Event> {
        let now = now();
        let mut events = std::mem::take(&mut self.pending);
        self.update(devices, MOUSE, mouse.map(Value::Mouse), now, &mut events);
        // Omega (adapted from mandy): the keys and mouse buttons as a pad, by the table of what the player is in
        // (`omega_kbm`), and mouse look as its right stick. The mouse buttons are no keys of the keyboard.
        let look = PadState { right_x: look.0, right_y: look.1, ..Default::default() };
        let stand_in = merged(self.kbm.pad(&keys, now), look);
        let keys: Vec<KeyState> = keys
            .into_iter()
            .filter(|k| k.virtual_key != omega_kbm::VK_MOUSE_LEFT && k.virtual_key != omega_kbm::VK_MOUSE_RIGHT)
            .collect();
        if one_pad {
            let pad = pads.into_iter().flatten().fold(stand_in, merged);
'@ 'input state poll'
    $text = Edit-NvidiaText $text @'
        let any_pad = pads.iter().any(Option::is_some);
        for (slot, pad) in pads.into_iter().enumerate() {
            self.update(devices, slot, pad.map(Value::Pad), now, &mut events);
        }
        let fallback = (!any_pad).then(|| Value::Pad(fallback(&keys)));
'@ @'
        let any_pad = pads.iter().any(Option::is_some);
        let mut pads = pads;
        if let Some(first) = pads.iter_mut().flatten().next() {
            *first = merged(*first, look);
        }
        for (slot, pad) in pads.into_iter().enumerate() {
            self.update(devices, slot, pad.map(Value::Pad), now, &mut events);
        }
        let fallback = (!any_pad).then_some(Value::Pad(stand_in));
'@ 'input pads'
    $text = Edit-NvidiaText $text "        hid_slots: [Option<u64>; PADS],`n    }" @'
        hid_slots: [Option<u64>; PADS],
        /// Omega: mouse look (`omega_kbm`).
        look: super::omega_kbm::Grab,
    }
'@ 'input host'
    $text = Edit-NvidiaText $text @'
        fn mouse(&mut self) -> Option<MouseState> {
            let delta = crate::modules::lifecycle::captured_mouse_delta()?;
            let menu_open = victory_gpu::SETTINGS_MENU_OPEN.load(std::sync::atomic::Ordering::Relaxed);
'@ @'
        fn mouse(&mut self) -> Option<MouseState> {
            let menu_open = victory_gpu::SETTINGS_MENU_OPEN.load(std::sync::atomic::Ordering::Relaxed);
            // Omega mouse look (adapted from mandy): a click in the window holds the mouse, and its motion turns
            // the camera through the stand-in pad's right stick. With MOUSE CAPTURE on too, the mouse device
            // gets the same motion.
            let held = self.look.poll(menu_open);
            let delta = if super::omega_kbm::look_enabled() {
                if !crate::modules::lifecycle::enabled("VICTORY_MOUSE_CAPTURE") {
                    return None;
                }
                held.unwrap_or((0, 0))
            } else {
                crate::modules::lifecycle::captured_mouse_delta()?
            };
'@ 'input host mouse'
    $text = Edit-NvidiaText $text "        fn pad(&mut self, slot: usize) -> Option<PadState> {`n            // XInput first;" @'
        fn look(&mut self) -> (f32, f32) {
            self.look.stick()
        }
        fn pad(&mut self, slot: usize) -> Option<PadState> {
            // XInput first;
'@ 'input host pads'
    Edit-NvidiaText $text "                down.extend(held);`n            }`n" @'
                down.extend(held);
                // Omega (adapted from mandy): the mouse buttons are keys of GTA V's layout (the left shoots, the
                // right aims), as virtual keys 1 and 2; with mouse look only while the window holds the mouse,
                // and not the click that took it.
                if super::omega_kbm::mouse_buttons() && self.look.buttons_count() {
                    for vk in [super::omega_kbm::VK_MOUSE_LEFT, super::omega_kbm::VK_MOUSE_RIGHT] {
                        if vk == super::omega_kbm::VK_MOUSE_LEFT && self.look.swallowing_left() {
                            continue;
                        }
                        // SAFETY: plain query.
                        if unsafe { GetAsyncKeyState(i32::from(vk)) } < 0 {
                            down.push(vk);
                        }
                    }
                }
            }

'@ 'input host keys'
}
Update-NvidiaSource 'crates/victory-hle/src/modules/gameinput.rs' $omegaGameInput -Previous $gameKeyboardGate
Update-NvidiaSource 'crates/victory-gpu/src/texture.rs' {
    param($text)
    $original = @'
        let read = with_read(size, |read| {
            if !crate::host::read_into(self.memory, read) {
                return false;
            }
'@
    $start = $text.IndexOf('    fn refresh_unlocked(')
    $at = $text.IndexOf($original, $start)
    if ($at -lt 0) { throw 'Could not find the NVIDIA unlocked texture refresh.' }
    $retry = @'
        let read = with_read(size, |read| {
            // Retry a cold, small upload while title memory is being remapped.
            // Keep the usual single read for warm or large textures.
            let mut complete = crate::host::read_into(self.memory, read);
            if !complete && last.hash.is_none() && size <= 256 * 1024 {
                for _ in 0..2 {
                    std::thread::yield_now();
                    complete = crate::host::read_into(self.memory, read);
                    if complete { break; }
                }
            }
            if !complete {
                return false;
            }
'@
    $text = $text.Remove($at, $original.Length).Insert($at, $retry)
    $plane = '(?s)(fn fill_plane\([^\{]+\{\n).*?(?=    with_read\(len, \|read\| \{\n        crate::host::copy_mapped)'
    if (!$text.Contains('fn fill_plane(') -or ![regex]::IsMatch($text, $plane)) {
        throw 'Could not find the NVIDIA single-plane texture upload.'
    }
    $text -replace $plane, @'
${1}    // SAFETY: the list owns this upload allocation until its GPU work completes.
    let out = unsafe { std::slice::from_raw_parts_mut(dst as *mut u8, bytes) };
    let mip = &layout.mips[0];
    let straight = mip.offset == 0
        && mip.pitch as usize * layout.desc.element_bytes as usize == pitch
        && bytes <= len;

    // Foxhound v0.8 (4349ab5): try a complete read before waiting for remapping.
    static PIN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    if !*PIN.get_or_init(|| std::env::var_os("VICTORY_PLANE_PIN").is_some_and(|v| v == "1")) {
        let read = if straight {
            crate::host::read_into(at as *const _, out)
        } else {
            with_read(len, |read| {
                crate::host::read_into(at as *const _, read)
                    && layout.detile(read, 0, 0, out, pitch, bytes).is_ok()
            })
        };
        if read {
            return;
        }
    }
    let _pin = crate::watch::title_memory_reading();
    if straight && crate::host::read_into(at as *const _, out) {
        return;
    }
'@
} -PreviousHash '645C0E56AA4C6B99A712A75D598E2E2167AC8C7502A139551CED6D2AAFF08841'
Update-NvidiaSource 'crates/victory-gpu/src/descriptor/host.rs' {
    param($text)
    $original = @'
        // By the number of the write, counted over the run.
        again.sort_unstable_by_key(|e| std::cmp::Reverse(e.2));
        fresh.sort_unstable_by_key(|e| std::cmp::Reverse(e.2));
        let mut order: Vec<(u32, u64)> = again.iter().map(|&(_, index, write, _)| (index, write)).collect();
        let mut known: Vec<Option<Checked>> = again.iter().map(|a| a.3).collect();
        let (mut new, mut old) = (0, fresh.len());
        while new < old && order.len() < max {
            order.push((fresh[new].1, fresh[new].2));
            new += 1;
            if new < old && order.len() < max {
                old -= 1;
                order.push((fresh[old].1, fresh[old].2));
            }
        }
        order.truncate(max);
        known.resize(order.len(), None);
'@
    if (!$text.Contains($original)) { throw 'Could not find the NVIDIA texture queue ordering.' }
    $text.Replace($original, @'
        // Keep retries first, then alternate the newest and oldest new slots.
        // Partition away slots beyond the pass budget before sorting.
        if max < again.len() {
            again.select_nth_unstable_by_key(max, |e| std::cmp::Reverse(e.2));
            again.truncate(max);
        }
        again.sort_unstable_by_key(|e| std::cmp::Reverse(e.2));
        let mut order: Vec<(u32, u64)> = again.iter().map(|&(_, index, write, _)| (index, write)).collect();
        let mut known: Vec<Option<Checked>> = again.iter().map(|a| a.3).collect();

        let remaining = (max - order.len()).min(fresh.len());
        if remaining > 0 {
            let newest = remaining.div_ceil(2);
            let oldest = remaining / 2;
            let (recent, early) = if remaining == fresh.len() {
                fresh.sort_unstable_by_key(|e| std::cmp::Reverse(e.2));
                let (recent, early) = fresh.split_at_mut(newest);
                early.reverse();
                (recent, early)
            } else {
                fresh.select_nth_unstable_by_key(newest, |e| std::cmp::Reverse(e.2));
                let (recent, rest) = fresh.split_at_mut(newest);
                if oldest > 0 {
                    rest.select_nth_unstable_by_key(oldest, |e| e.2);
                }
                let early = &mut rest[..oldest];
                recent.sort_unstable_by_key(|e| std::cmp::Reverse(e.2));
                early.sort_unstable_by_key(|e| e.2);
                (recent, early)
            };
            for (index, &(_, slot, write)) in recent.iter().enumerate() {
                order.push((slot, write));
                if let Some(&(_, slot, write)) = early.get(index) {
                    order.push((slot, write));
                }
            }
        }
        known.resize(order.len(), None);
'@)
}

git -C $SourceDir apply --whitespace=error -- $textureSlotPatch
if ($LASTEXITCODE) { throw 'Could not apply the NVIDIA texture slot patch.' }
Save-OmegaPatch $textureSlotPatch

# Foxhound v0.8 translates material bake draws in order with their texture uploads.
git -C $SourceDir apply --whitespace=error -- $materialBakePatch
if ($LASTEXITCODE) { throw 'Could not apply the NVIDIA material bake ordering patch.' }
Save-OmegaPatch $materialBakePatch

Update-NvidiaSource 'crates/victory-gpu/src/descriptor.rs' {
    param($text)
    $single = '(?s)pub\(crate\) fn constant_slot\(\n.*?\n\}'
    if ($text -notmatch $single) { throw 'Could not find the NVIDIA constant-slot writer.' }
    $text -replace $single, @"
pub(crate) fn constant_slots(
    slots: &[(usize, u32, u64, u32)],
    buffer: &windows::Win32::Graphics::Direct3D12::ID3D12Resource,
    base: u64,
) {
    // Keep the read guard while using a registered heap. Bound the batch so
    // a thread unregistering another heap can acquire the write lock.
    for batch in slots.chunks(64) {
        let heaps = SHADER_HEAPS.read().unwrap_or_else(|e| e.into_inner());
        let mut current = None;
        for &(heap, index, offset, size) in batch {
            if current.is_none_or(|(address, _)| address != heap) {
                let host = heaps.iter().find(|&&(_, _, h)| h == heap).and_then(|_| {
                    // SAFETY: registered heaps are live under the read guard.
                    unsafe { &*(heap as *const Heap) }.host.get()?.as_ref()
                });
                current = Some((heap, host));
            }
            if let Some((_, Some(host))) = current {
                host.constant_at(index, buffer, base + offset, size);
            }
        }
    }
}
"@
}

Update-NvidiaSource 'crates/victory-gpu/src/host/card_steps.rs' {
    param($text)
    $single = @"
        crate::land::each_under(parts, &|part| {
            for op in &ops {
                if let To::Slot(heap, index) = &op.to
                    && *index as usize / 4 % parts == part
                {
                    // (A heap that is gone: nothing can read the slot.)
                    crate::descriptor::constant_slot(*heap, *index, &own.between, gpu + op.at, op.len as u32);
                }
            }
        });
"@
    if (!$text.Contains($single)) { throw 'Could not find the NVIDIA constant-slot preparation loop.' }
    $text.Replace($single, @"
        let mut slots: [_; 8] = std::array::from_fn(|_| Vec::new());
        for op in &ops {
            if let To::Slot(heap, index) = op.to {
                // All writes to a slot stay on the same worker, in their
                // original order.
                slots[index as usize / 4 % parts].push((heap, index, op.at, op.len as u32));
            }
        }
        crate::land::each_under(parts, &|part| {
            crate::descriptor::constant_slots(&slots[part], &own.between, gpu);
        });
"@)
}

Update-NvidiaSource 'crates/victory-gpu/src/pipeline/make.rs' {
    param($text)
    $water = '(?s)fn water_light_left_out\(shaders: &\[Arc<Shader>\]\) -> bool \{.*?\n\}'
    if ($text -notmatch $water) { throw 'Could not find the NVIDIA tiled water-light policy.' }
    $text = $text -replace $water, @'
fn water_light_left_out(shaders: &[Arc<Shader>]) -> bool {
    if victory_shader::emit::host_settings()[0] != 32 {
        return false;
    }
    static PASSES: OnceLock<usize> = OnceLock::new();
    let passes = *PASSES.get_or_init(|| match std::env::var("VICTORY_WATER_LIGHT").as_deref() {
        Ok("1") => WATER_LIGHT.len(),
        Ok("base") => 1,
        _ => 0,
    });
    shaders.iter().any(|s| WATER_LIGHT[passes..].contains(&s.hash.as_str()))
}
'@
    $text = $text -replace '(?m)^/// .*VICTORY_WATER_LIGHT=0.*$', '/// VICTORY_WATER_LIGHT=base enables transmission only, and 1 enables both.'
    $text.Replace('the water''s tiled light on a host of 32-lane waves, left out (VICTORY_WATER_LIGHT=0)', 'the water''s tiled light on a host of 32-lane waves, left out (see VICTORY_WATER_LIGHT)')
}
Update-NvidiaSource 'crates/victory-shader/src/native.rs' {
    param($text)
    # Port the unpacked FSSM reader from e70e031c. The title's three debug
    # text shaders store their native program directly in XDAT kind 0x0c.
    $kind = 'const KIND_NATIVE: u32 = 0x0d;'
    $skip = '        if u32_at(part, at)? != KIND_NATIVE {'
    $decode = '        out.extend(programs(&unpack(blob)?)?);'
    $tests = "    #[test]`n    fn reads_root_tables()"
    if (!$text.Contains($kind) -or !$text.Contains($skip) -or !$text.Contains($decode) -or !$text.Contains($tests)) {
        throw 'Could not find the NVIDIA native shader reader.'
    }
    $text.Replace($kind, "$kind`nconst KIND_NATIVE_RAW: u32 = 0x0c;").Replace($skip, @"
        let kind = u32_at(part, at)?;
        if kind != KIND_NATIVE && kind != KIND_NATIVE_RAW {
"@).Replace($decode, @"
        if kind == KIND_NATIVE_RAW {
            out.extend(programs(blob)?);
        } else {
            out.extend(programs(&unpack(blob)?)?);
        }
"@).Replace($tests, @"
    #[test]
    fn finds_programs_stored_without_xbch() {
        let blob = fssm(&[(HwStage::Vs, &VS_CODE), (HwStage::Ps, &PS_CODE)]);
        let raw = native_programs(&part(&[(KIND_NATIVE_RAW, &blob)])).unwrap();
        let packed = native_programs(&part(&[(KIND_NATIVE, &xbch(&blob))])).unwrap();
        assert_eq!(raw.len(), 2);
        assert_eq!(raw, packed);
        assert!(native_programs(&part(&[(KIND_NATIVE_RAW, &blob[..blob.len() - 1])])).is_err());
    }

    #[test]
    fn reads_root_tables()
"@)
}
Update-NvidiaSource 'crates/victory-shader/src/emit/mod.rs' {
    param($text)
    $anchor = "pub fn translate(container: &[u8]) -> Result<HostShader, ShaderError> {"
    $policy = 'let wide_on = wide_option.as_ref().map_or(scene_kernel, |v| v == "1");'
    if (!$text.Contains($anchor) -or !$text.Contains($policy)) { throw 'Could not find the NVIDIA Wave64 translation policy.' }
    $text.Replace($policy, 'let wide_on = wide_option.as_ref().map_or(scene_kernel || OMEGA_WATER_WAVE64.get(), |v| v == "1");').Replace(
        '/// Translates the vertex, pixel, compute or mesh program of a console', @'
thread_local! {
    static OMEGA_WATER_WAVE64: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// Allow the existing paired-wave lowering for one selected translation.
pub fn translate_water_wave64(container: &[u8]) -> Result<HostShader, ShaderError> {
    struct Reset(bool);
    impl Drop for Reset {
        fn drop(&mut self) {
            OMEGA_WATER_WAVE64.set(self.0);
        }
    }
    let _reset = Reset(OMEGA_WATER_WAVE64.replace(true));
    translate(container)
}

/// Translates the vertex, pixel, compute or mesh program of a console
'@)
}
Update-NvidiaSource 'crates/victory-gpu/src/shader_cache.rs' {
    param($text)
    $anchor = '    let translate = |c: &[u8]| victory_shader::emit::translate(c).map_err(|e| e.to_string());'
    if (!$text.Contains($anchor)) { throw 'Could not find the NVIDIA runtime and preload shader translator.' }
    $fingerprint = @"
            if let Some(value) = std::env::var_os(name) {
                bytes.extend_from_slice(value.as_encoded_bytes());
            }
"@
    $text.Replace('            "VICTORY_WAVE_WIDE",', "            `"VICTORY_WAVE_WIDE`",`n            `"VICTORY_OMEGA_WATER_WAVE64`",").Replace(
        $fingerprint, @"
            if name == "VICTORY_OMEGA_WATER_WAVE64" {
                bytes.push(if water_wave64() { b'1' } else { b'0' });
            } else if let Some(value) = std::env::var_os(name) {
                bytes.extend_from_slice(value.as_encoded_bytes());
            }
"@).Replace('static CACHE: OnceLock<Cache> = OnceLock::new();', @"
fn water_wave64() -> bool {
    static WATER: OnceLock<bool> = OnceLock::new();
    *WATER.get_or_init(|| std::env::var_os("VICTORY_OMEGA_WATER_WAVE64").is_none_or(|v| v != "0"))
}

fn extra_wave64() -> bool {
    static EXTRA: OnceLock<bool> = OnceLock::new();
    *EXTRA.get_or_init(|| std::env::var_os("VICTORY_OMEGA_EXTRA_WAVE64").is_some_and(|v| v == "1"))
}

fn paired_wave64(container: &[u8]) -> bool {
    if victory_shader::emit::host_settings()[0] != 32 || !(water_wave64() || extra_wave64()) {
        return false;
    }
    let hash = blake3::hash(container).to_hex();
    let hash = &hash[..16];
    if matches!(hash, "926c46bab3b86bd6" | "a10179ab7eda0dc3" | "6871d6e4b3ac9a10") {
        return water_wave64();
    }

    // Standalone DXIL and D3D12 pipeline checks passed on NVIDIA. Keep
    // these experimental until the dispatches have been checked in gameplay.
    const EXTRA_SHADERS: &[&str] = &[
        // GPU particle emitters.
        "18d957e62926ed3e", "407eca669212d400", "ae0deeafe219c15c", "5e3dd99e0f067aee",
        "9fe711566bec0d0a", "57f1b81de55c2842", "a40ae27594631121",
        // Screen-space hair shadow masks.
        "2889c21328c69e58", "888af37a584acf98",
        // Projected decal trails.
        "ffa3a7645374474b", "aeac9d880daff3ba", "a4cb3ce527ad8569", "3b02415f67c6b0d8",
        "98fef92f7a6d825e", "a09f0c1fae2b5ca3", "1d434307d981352a", "f38f83439083b9ef",
        "22338086ea4c5364",
    ];
    extra_wave64() && EXTRA_SHADERS.contains(&hash)
}

static CACHE: OnceLock<Cache> = OnceLock::new();
"@).Replace('        // So is whether pixel programs', @'
        // Keep the ordinary cache warm and separate explicit overrides of the
        // loop and shared-memory rules used by the water tile shaders.
        match std::env::var("VICTORY_LOOPS_WAVE").ok().as_deref().map(str::trim) {
            Some("0") => bytes.extend_from_slice(b"VICTORY_LOOPS_WAVE=0\0"),
            Some("2") => bytes.extend_from_slice(b"VICTORY_LOOPS_WAVE=2\0"),
            _ => {}
        }
        if std::env::var("VICTORY_LDS_FIRST_INIT").is_ok_and(|value| value.trim() == "0") {
            bytes.extend_from_slice(b"VICTORY_LDS_FIRST_INIT=0\0");
        }
        if extra_wave64() {
            bytes.extend_from_slice(b"VICTORY_OMEGA_EXTRA_WAVE64=1\0");
        }
        // So is whether pixel programs
'@).Replace($anchor, @"
    let translate = |c: &[u8]| {
        if paired_wave64(c) {
            victory_shader::emit::translate_water_wave64(c)
        } else {
            victory_shader::emit::translate(c)
        }.map_err(|e| e.to_string())
    };
"@)
} -PreviousHash @(
    '429E7DA40D706B1AA0AFACB42DF70B64C701CEA3FB54C4F70D50BF66CEDBEC00',
    '8D3BE4C7813125F968AEBB0CF0E4AC480B59680F0A821AA6B9DA99398228D7A2',
    '5742BE8651C229942DB4819D3A717E41AF34EF7D8174CB7C37790592340A192B'
)
Update-NvidiaSource 'crates/victory-gpu/src/frame.rs' {
    param($text)
    $text = $text.Replace(
        'const SIXTIETH: Duration = Duration::from_micros(16_667);',
        @'
const SIXTIETH: Duration = Duration::from_micros(16_667);
const THIRTIETH: Duration = Duration::from_micros(33_333);
// The existing capture trigger uses 500 draws to recognize a 3D scene.
#[cfg(windows)]
const WORLD_DRAWS: u64 = 500;

#[cfg(windows)]
pub(crate) fn note_present(drawn: u64) {
    if !menu_floor_enabled() {
        return;
    }
    let mut clock = clock();
    let Some(c) = clock.as_mut() else { return };
    let draws = drawn.saturating_sub(c.last_drawn);
    c.last_drawn = drawn;
    // Two light frames avoid switching pace on a single fade or dropped frame.
    c.light_frames = if draws >= WORLD_DRAWS { 0 } else { (c.light_frames + 1).min(2) };
}

fn menu_floor_enabled() -> bool {
    asked().is_none() && interval_override().is_some_and(|interval| interval > THIRTIETH)
}
'@)
    $text = $text.Replace(
        '    interval: Duration,',
        "    interval: Duration,`n    requested: Duration,`n    last_drawn: u64,`n    light_frames: u8,")
    $text = $text.Replace(
        "        interval,`n        first,",
        "        interval,`n        requested: interval,`n        last_drawn: 0,`n        light_frames: 2,`n        first,")
    $before = @'
    let c = clock.get_or_insert_with(|| Clock {
        start: Instant::now(),
        interval: asked().or_else(interval_override).unwrap_or(SIXTIETH),
        first: 0,
    });
'@
    if (!$text.Contains($before)) { throw 'Could not find the NVIDIA frame clock.' }
    $text.Replace($before, @'
    let c = clock.get_or_insert_with(|| {
        let requested = asked().or_else(interval_override).unwrap_or(SIXTIETH);
        Clock {
            start: Instant::now(),
            interval: requested,
            requested,
            last_drawn: 0,
            light_frames: 2,
            first: 0,
        }
    });
    if menu_floor_enabled() {
        let interval = if c.light_frames == 2 {
            c.requested.min(THIRTIETH)
        } else {
            c.requested
        };
        if interval != c.interval {
            let last_tick = LAST.iter().map(|tick| tick.load(Ordering::Relaxed)).max().unwrap_or(0);
            // Keep tick IDs monotonic and measure the next wait from the last tick.
            let now = Instant::now();
            let elapsed = now.duration_since(c.start);
            let since_tick = if last_tick > c.first {
                let tick_ns = u128::from(last_tick - c.first) * c.interval.as_nanos();
                Duration::from_nanos(elapsed.as_nanos().saturating_sub(tick_ns).min(u128::from(u64::MAX)) as u64)
            } else {
                elapsed
            };
            c.start = now - since_tick.min(interval);
            c.first = last_tick;
            c.interval = interval;
        }
    }
'@)
}
Update-NvidiaSource 'crates/victory-gpu/src/queue.rs' {
    param($text)
    $present = '    let frame = FRAMES.fetch_add(1, Ordering::Relaxed) + 1;'
    if (!$text.Contains($present)) { throw 'Could not find the NVIDIA present hook.' }
    $text.Replace($present, "$present`n    #[cfg(windows)]`n    crate::frame::note_present(crate::draw::drawn());")
}
$ambientProbeColor = {
    param($text)
    $luma = 'static const float3 LUMA = float3(0.2126, 0.7152, 0.0722);'
    $text = $text.Replace($luma, $luma + "`n" + @'

// Give reused probe color a small allowance in every channel and more
// where nearby scene radiance supports it. Neutral light keeps its value.
float3 bound_probe_color(float3 sample, float3 local_light, float gain) {
    float neutral = min(sample.r, min(sample.g, sample.b));
    float local_neutral = min(local_light.r, min(local_light.g, local_light.b));
    float3 allowance = 0.25 * dot(local_light, LUMA) + gain * (local_light - local_neutral);
    return min(sample, neutral + allowance);
}
'@)
    $text = $text.Replace('    float cap = air * lerp(dot(cells[CELLS].rgb, LUMA), dot(seen_there, LUMA), far);', @'
    float3 local_light = air * max(lerp(cells[CELLS].rgb, seen_there, far), 0.0);
    float cap = dot(local_light, LUMA);
'@)
    $text = $text.Replace('    if (has > cap) scattered[at] = c * (cap / has);', @'
    float3 held = c * min(1.0, cap / max(has, 1e-6));
    held = bound_probe_color(held, local_light, 1.0);
    if (any(held < c)) scattered[at] = held;
'@)
    $text = $text.Replace('    reflected[at.xy] = lerp(found, was, constant);', '    reflected[at.xy] = lerp(found, bound_probe_color(was, found, 1.0), constant);')
    $text = $text -replace '(?s)    // Magenta/violet garbage the probes.*?(?=    // What the program left counts)', ''
    $text.Replace('    float3 now = max(was, found);', '    float3 now = max(bound_probe_color(was, found, most), found);')
}
Update-NvidiaSource 'crates/victory-gpu/src/ambient.rs' {
    param($text)
    $text = & $ambientProbeColor $text
    $anchor = 'RWTexture2D<float3> reflected : register(u0);'
    $sample = '    found = lerp(found, cells[CELLS].rgb, 0.2) * level;'
    if (!$text.Contains($anchor) -or !$text.Contains($sample)) {
        throw 'Could not find the NVIDIA opaque reflection fallback.'
    }
    $text = $text.Replace($anchor, @'
RWTexture2D<float3> reflected : register(u0);

float3 local_reflection(float2 uv, float z) {
    float2 grid = uv * float2(CX, CY) - 0.5;
    int2 origin = int2(floor(grid));
    float2 fraction = frac(grid);
    float3 color = 0.0;
    float total = 0.0;
    // Reject cells across depth discontinuities, such as the view through a window.
    [unroll]
    for (int tap = 0; tap < 4; tap++) {
        int2 delta = int2(tap & 1, tap >> 1);
        int2 cell = clamp(origin + delta, int2(0, 0), int2(CX - 1, CY - 1));
        uint index = cell.y * CX + cell.x;
        float cell_z = cells[CELLS + 1 + index].z;
        float2 bilinear = lerp(1.0 - fraction, fraction, float2(delta));
        float match_depth = saturate(1.0 - abs(z - cell_z) / max(0.35, 0.16 * z));
        float weight = bilinear.x * bilinear.y * match_depth * match_depth;
        color += weight * cells[index].rgb;
        total += weight;
    }
    // At an unresolved edge, fade rather than borrowing the scene's sky color.
    return color / max(total, 0.06);
}

// Find nearby visible geometry in the reflected direction. Keep the ray
// inside the current depth image and reject self hits and large depth jumps.
bool reflected_surface(float3 start, float3 direction, float2 size, int2 source,
                       float3 local_light, out float3 light, out float sky_visibility) {
    light = local_light;
    sky_visibility = 0.0;
    float previous_gap = 0.0;
    float previous_distance = 0.0;
    float2 scale = float2(tan_y * size.x / size.y, -tan_y);
    float step_distance = max(0.12, start.z * 0.008);
    [loop]
    for (uint i = 0; i < 7; i++, step_distance *= 1.85) {
        float3 sample_position = start + direction * step_distance;
        if (sample_position.z <= near) break;
        float2 uv = sample_position.xy / (sample_position.z * scale) * 0.5 + 0.5;
        if (any(uv <= 0.0) || any(uv >= 1.0)) break;
        int2 pixel = int2(uv * size);
        if (all(abs(pixel - source) <= 2)) continue;
        float hit_z = seen(pixel, size).z;
        float edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
        // Fade visible sky near the screen edge where the ray can leave the depth image.
        sky_visibility = hit_z >= 999.0 ? smoothstep(0.0, 0.05, edge) : 0.0;
        float gap = sample_position.z - hit_z;
        float min_gap = max(0.035, hit_z * 0.004);
        float max_gap = max(0.25, hit_z * 0.025);
        // Refine a depth crossing once when the coarse march overshoots a ceiling or wall.
        if (gap >= max_gap && previous_distance > 0.0 && previous_gap < 0.0) {
            float distance = lerp(previous_distance, step_distance,
                                  saturate((min_gap - previous_gap) / (gap - previous_gap)));
            float3 candidate = start + direction * distance;
            float2 candidate_uv = candidate.xy / (candidate.z * scale) * 0.5 + 0.5;
            int2 candidate_pixel = int2(candidate_uv * size);
            float candidate_depth = seen(candidate_pixel, size).z;
            float candidate_gap = candidate.z - candidate_depth;
            if (any(abs(candidate_pixel - source) > 2) && candidate_gap > 0.0
                && candidate_gap < max(0.25, candidate_depth * 0.025)) {
                uv = candidate_uv;
                hit_z = candidate_depth;
                gap = candidate_gap;
                min_gap = 0.0;
                max_gap = max(0.25, hit_z * 0.025);
            }
        }
        previous_gap = gap;
        previous_distance = hit_z < 999.0 ? step_distance : 0.0;
        if (gap <= min_gap || gap >= max_gap) continue;
        edge = min(min(uv.x, 1.0 - uv.x), min(uv.y, 1.0 - uv.y));
        light = lerp(local_light, local_reflection(uv, hit_z), smoothstep(0.0, 0.06, edge));
        return true;
    }
    return false;
}
'@)
    $text = $text.Replace($sample, @'
    float3 surface_light;
    float sky_visibility;
    bool blocked = reflected_surface(c, ray, size, p, local, surface_light, sky_visibility);
    // Only a ray that reaches visible sky gets the wide scene estimate.
    // On misses, use the local directional light so a bright exterior cannot fill a room.
    found = (blocked ? surface_light : lerp(found, cells[CELLS].rgb, 0.2 * sky_visibility)) * level;
'@).Replace(
        '    reflected[at.xy] = lerp(found, bound_probe_color(was, found, 1.0), constant);',
        '    reflected[at.xy] = lerp(found, bound_probe_color(was, found, 1.0), blocked ? 0.0 : constant);'
    )
    $text = $text -replace '(?s)(void reflect_light\(.*?float3 ray = [^\n]+;\n).*?(?=    float3 surface_light;)', @'
${1}    float3 local = local_reflection((float2(p) + 0.5) / size, c.z);
    float3 found = local;
'@
    $oldGather = @'
                // The points afresh, from this frame's depth: the diffuse
                // stand-in makes them later in the frame.
                run(&pass.place, 8, 9, 1);
                run(&pass.gather, 20, 45, 1);
                run(&pass.reflect,
'@
    if (!$text.Contains($oldGather)) { throw 'Could not find the reflection lighting gather.' }
    # Foxhound v0.8 (4349ab5) rejects non-finite values in its probe resolve.
    $oldProbe = @'
    found = lerp(found, cells[CELLS].rgb, 0.2) * level * open;
    float3 was = unpack(light[p]);
'@
    if (!$text.Contains($oldProbe)) { throw 'Could not find the NVIDIA diffuse light resolve.' }
    $text = $text.Replace($oldProbe, @'
    found = lerp(found, cells[CELLS].rgb, 0.2) * level * open;
    if (any(isnan(found)) || any(isinf(found)) || any(found < 0.0)) found = 0.0;
    float3 was = unpack(light[p]);
    if (any(isnan(was)) || any(isinf(was)) || any(was < 0.0)) was = 0.0;
'@)
    $text.Replace($oldGather, @'
                // Reflections sample local cells directly. The full lighting
                // gather still runs in the diffuse resolve.
                run(&pass.place, 8, 9, 1);
                run(&pass.reflect,
'@)
} -Previous $ambientProbeColor -PreviousHash @(
    '4D80904F038F959F9E3E411FD21783DE0975D1BD04106EF7DBF908C18CC02A46',
    '20AB6B4FD7F1A33985A0C6332734F4730511ABA4BA3675B9DEBF00EC7240DBE5',
    '29D2432F058680079B289D8040D7F6989BE00B05CA4DF85F7983370A65079B14'
)
$omegaAudio = (Get-Content -LiteralPath (Join-Path $repo 'crates/victory-hle/src/modules/audio.rs') -Raw) -replace '\r\n', "`n"
git -C $SourceDir apply --whitespace=error -- $roomReflectionPatch
if ($LASTEXITCODE) { throw 'Could not apply the NVIDIA room reflection patch.' }
Save-OmegaPatch $roomReflectionPatch

git -C $SourceDir apply --whitespace=error -- $textureMemoryPatch
if ($LASTEXITCODE) { throw 'Could not apply the NVIDIA system-memory texture patch.' }
Save-OmegaPatch $textureMemoryPatch

Update-NvidiaSource 'crates/victory-hle/src/modules/audio.rs' {
    param($text)
    # The two runners share this XMA context layout and streaming protocol.
    $context = '(?s)impl Context \{.*?(?=\nimpl Xma)'
    $shared = [regex]::Match($omegaAudio, $context)
    if (!$shared.Success -or ![regex]::IsMatch($text, $context)) { throw 'Could not find the shared XMA context.' }
    $text = [regex]::Replace($text, $context, [Text.RegularExpressions.MatchEvaluator]{ param($match) $shared.Value })
    $text = $text.Replace('use std::ffi::c_void;', "use std::ffi::c_void;`nuse std::sync::atomic::{AtomicU32, Ordering};")
    $text = $text.Replace("            context.set_field(2, 26, 5, INPUT_INVALID);`n            context.set_field(2, 31, 1, 1);", '            context.set_field(2, 26, 6, INPUT_INVALID | 32);')
    $text = $text.Replace('    if next == 0 {', '    if next == 0 && !looping {')
    $endInput = "        context.set_field(0, 20 + current, 1, 0);`n    }`n    context.set_field(2, 0, 26, next as u32);"
    if (!$text.Contains($endInput)) { throw 'Could not find the shared XMA input handoff.' }
    $text = $text.Replace($endInput, "        context.finish_input(current);`n    } else {`n        context.set_field(2, 0, 26, next as u32);`n    }")
    $text = $text.Replace("        context.set_field(0, 20 + current, 1, 0);`n        return true;", "        context.finish_input(current);`n        return true;")
    $text = $text.Replace('        context.set(3, first);', '        context.set(3, 0);')
    $text.Replace('assert_eq!(step(first), 2 * subframe, "the loop', 'assert_eq!(step(0), 2 * subframe, "the loop')
} -PreviousHash 'E884E10E0D509FC43F385EE74DFE7D6A48BE0F7568469C9DFBED50E00BF35EDE'
Update-NvidiaSource 'crates/victory-gpu/src/streamline.rs' {
    param($text)
    $start = $text.IndexOf('fn record(list: *mut c_void, textures: &Textures, camera: &plan::Camera')
    $end = $text.IndexOf('pub fn upscaler_destroyed(', $start)
    if ($start -lt 0 -or $end -lt 0) { throw 'Could not find the NVIDIA DLSS evaluation path.' }
    $record = $text.Substring($start, $end - $start)
    $constants = '    let constants = camera.constants(plan.asked.jitter, plan.asked.mvec);'
    if (!$record.Contains($constants)) { throw 'Could not find the NVIDIA DLSS camera constants.' }
    $record = $record.Replace($constants, @"
    // FidelityFX accepts reversed near/far arguments for inverted depth.
    // Streamline needs physical distances and a separate inverted-depth flag.
    let constants = camera.planes_in_order().constants(plan.asked.jitter, plan.asked.mvec);
"@)
    $text.Substring(0, $start) + $record + $text.Substring($end)
}

Update-NvidiaSource 'crates/victory-core/src/logging.rs' {
    param($text)
    $text.Replace('.with(CAP)', @'
.with(if std::env::var_os("VICTORY_OMEGA_AUDIO_TRACE").is_some_and(|value| value == "1") {
            LevelFilter::DEBUG
        } else {
            CAP
        })
'@)
}
$launcherOptions = {
    param($text)
    $interval = '    set("VICTORY_FRAME_INTERVAL_US", &(1_000_000.0 / f64::from(fps)).round().to_string());'
    if (!$text.Contains($interval)) { throw 'Could not find the NVIDIA frame interval setting.' }
    $text = $text.Replace($interval, @'
    set("VICTORY_FRAME_INTERVAL_US", &(1_000_000.0 / f64::from(fps)).round().to_string());
    // Foxhound's higher targets update the title's frame interval as well.
    // The title loader verifies patch sites before it changes the game.
    if (31..=120).contains(&fps) {
        set("VICTORY_FRAME_INTERVAL_MS", &(1000.0 / f64::from(fps)).to_string());
    }
'@)
    $text.Replace(
        '    let menu = parse_menu(&std::fs::read_to_string(&menu_file).unwrap_or_default());',
        @'
    let mut menu = parse_menu(&std::fs::read_to_string(&menu_file).unwrap_or_default());
    // Launcher choices apply once. An F1 restart reads its own saved choices.
    if let Ok(options) = std::env::var("VICTORY_OMEGA_LAUNCH") {
        menu.extend(parse_menu(&options));
    }
'@)
}
Update-NvidiaSource 'apps/victory/src/play.rs' $launcherOptions -PreviousHash 'BF6F42374B24B2593AFB91D0BA1E72DEC230314BEB56CFA155143B8CB680542C'

Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'omega-scripthook-host.rs') -Destination (Join-Path $SourceDir 'apps/victory/src/omega_scripthook_host.rs')
$scriptHookRun = {
    param($text)
    $entry = '    let main = unsafe { Arc::new(image).spawn_main(dlls)? };'
    if (!$text.Contains($entry)) { throw 'Could not find the NVIDIA title entry point.' }
    $text = "#[cfg(windows)]`n#[path = `"omega_scripthook_host.rs`"]`nmod omega_scripthook_host;`n`n" + $text
    $text.Replace($entry, "    omega_scripthook_host::start(image.base(), image.info().size_of_image as u64, exe);`n$entry")
}
# What the player is in, for the key layout (scripts/omega-player-context.rs, adapted from mandy).
Copy-Item -LiteralPath (Join-Path $PSScriptRoot 'omega-player-context.rs') -Destination (Join-Path $SourceDir 'apps/victory/src/omega_player_context.rs')
$omegaRun = {
    param($text)
    $text = & $scriptHookRun $text
    $start = '    omega_scripthook_host::start(image.base(), image.info().size_of_image as u64, exe);'
    $text = "#[cfg(windows)]`n#[path = `"omega_player_context.rs`"]`nmod omega_player_context;`n" + $text
    $text.Replace($start, "    // SAFETY: the title is mapped and none of its code runs yet.`n    unsafe { omega_player_context::start(image.base(), image.info()) };`n$start")
}
Update-NvidiaSource 'apps/victory/src/run.rs' $omegaRun -Previous $scriptHookRun

foreach ($patchPath in @($frameReflectionPatch, $refreshPatch, $indoorRadiancePatch, $refreshBatchPatch, $preloadOnlyPatch, $ramTexturePreludePatch, $reflectionRadianceMaskPatch, $partialTexturePatch, $wavePairWaitPatch, $textureRecheckPatch, $wideEachItemsPatch, $nanScrubPatch, $photoCapturePatch, $runnerDefaultsPatch, $recheckEveryPatch, $textureBackDrawnPatch, $indoorReflectionFallbackPatch, $meshOneDimPatch, $sweepFirstPatch, $quickCleanPatch, $dropReasonsPatch, $textureBackModesPatch, $wcAlonePatch, $submitSplitPatch, $standInPatch, $roomOtherLayersPatch, $xorTilingPatch, $warmupAlwaysPatch, $perfBatch1Patch, $perfBatch2Patch, $perfBatch3Patch, $gpuReadOnlyPatch, $waterfallPatch, $aheadIndexPatch, $textureIdentityPatch, $reflectionBoundDepthPatch, $recycleWorkerPatch, $sendPlanPatch, $bufferSlotMaskPatch, $relayFetchIndexPatch, $textureDueIndexPatch, $listIndexPatch, $native1080pPatch, $sendStagePatch, $outputFoldersPatch, $whiplashShadersPatch, $menuGroupsPatch, $stateCachePatch, $safeDefaultsPatch, $restartWarningPatch, $titlePriorityPatch, $fullscreenShortcutsPatch, $fullscreenMenuGuardPatch)) {
    git -C $SourceDir apply --whitespace=error -- $patchPath
    if ($LASTEXITCODE) { throw "Could not apply $patchPath." }
    Save-OmegaPatch $patchPath
}

# The Omega version is the number of commits on the checkout's branch, as the
# launcher shows it: the F1 menu's footer reads "<repo>  V<commits> (<commit>)".
$omegaCount = git -C $repo rev-list --count HEAD
$omegaCommit = git -C $repo rev-parse --short=7 HEAD
$omegaVersion = if ($LASTEXITCODE -or !$omegaCount) { $null } else { 'V{0} ({1})' -f $omegaCount, $omegaCommit.ToUpperInvariant() }
if ($omegaVersion) { Write-Host "Omega version: $omegaVersion" }
$oldLto = $env:CARGO_PROFILE_RELEASE_LTO
$oldCodegenUnits = $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS
$oldFooter = $env:OMEGA_MENU_FOOTER
Push-Location $SourceDir
try {
    if ($OptimizedBuild) {
        $env:CARGO_PROFILE_RELEASE_LTO = 'fat'
        $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = '1'
    }
    $env:OMEGA_MENU_FOOTER = if ($omegaVersion) { "GITHUB.COM/NITRICACIDDEV/OMEGA-VI  $omegaVersion" } else { $null }
    cargo build --release --locked -p victory
    if ($LASTEXITCODE) { throw 'The Omega NVIDIA runner build failed.' }
} finally {
    if ($OptimizedBuild) {
        $env:CARGO_PROFILE_RELEASE_LTO = $oldLto
        $env:CARGO_PROFILE_RELEASE_CODEGEN_UNITS = $oldCodegenUnits
    }
    $env:OMEGA_MENU_FOOTER = $oldFooter
    Pop-Location
}

if ($BuildOnly) { return }

# Install beside older builds so an active game can finish its session.
$target = Join-Path $env:LOCALAPPDATA 'victory/nvidia-runner/omega-options-v1'
$null = [IO.Directory]::CreateDirectory($target)
$active = Join-Path $target 'victory.exe'
$pending = Join-Path $target 'victory.next'
$running = Get-Process victory -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $active }
$install = if ($running) { $pending } else { $active }
$stage = Join-Path $target ('.omega-install-' + [Guid]::NewGuid())
try {
    [IO.File]::Copy((Join-Path $SourceDir 'target/release/victory.exe'), $stage)
    if ([IO.File]::Exists($install)) {
        [IO.File]::Replace($stage, $install, [NullString]::Value)
    } else {
        [IO.File]::Move($stage, $install)
    }
    if ($running) { Write-Output 'The update will be installed at the next launch.' }
    else { [IO.File]::Delete($pending) }
} finally { [IO.File]::Delete($stage) }
[IO.File]::WriteAllText((Join-Path $target 'omega-branding-v1'), $commit)
if ($TrainerGameDirectory) {
    $trainerRoot = Join-Path $TrainerGameDirectory 'shvi'
    if (!(Test-Path -LiteralPath (Join-Path $trainerRoot 'shvi_core.dll') -PathType Leaf) -or
        !(Test-Path -LiteralPath (Join-Path $trainerRoot 'plugins/trainer.asi') -PathType Leaf) -or
        !(Test-Path -LiteralPath (Join-Path $trainerRoot 'omega-status-line-off') -PathType Leaf) -or
        !(Test-Path -LiteralPath (Join-Path $trainerRoot 'natives/1794606036.json') -PathType Leaf)) {
        & (Join-Path $PSScriptRoot 'Install-ScriptHookVI.ps1') -GameDirectory $TrainerGameDirectory
    }
}
