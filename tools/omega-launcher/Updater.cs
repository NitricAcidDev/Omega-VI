using System.Diagnostics;

namespace OmegaLauncher;

/// The launcher's build metadata and the update script: the checkout's upstream branch
/// pulled, rebuilt, installed and the launcher reopened by a script that runs after the
/// launcher has closed (it cannot rebuild its own executable while running; Web/UpdateWindow.cs).
internal sealed partial class Launcher
{
    internal static readonly string UpdatedFile = Path.Combine(StateDir, "updated.txt");

    /// What build.ps1 baked in: the checkout's commit count and short commit
    /// when this launcher was built (`null` for a build without them).
    internal static string? BuiltMetadata(string key) =>
        typeof(Launcher).Assembly.GetCustomAttributes(typeof(System.Reflection.AssemblyMetadataAttribute), false)
            .OfType<System.Reflection.AssemblyMetadataAttribute>()
            .FirstOrDefault(a => a.Key == key)?.Value is { Length: > 0 } value ? value : null;

    internal static readonly string? BuiltVersion = BuiltMetadata("OmegaVersion");
    internal static readonly string? ReleaseVersion = BuiltMetadata("OmegaReleaseVersion");
    internal static readonly string? BuiltCommit = BuiltMetadata("OmegaCommit");

    /// The update channel chosen in the launcher (Stable until it is changed). It decides how every
    /// version is shown: the release number on Stable, the commit count and commit on Nightly.
    internal static bool OnNightly
    {
        get
        {
            try { return File.ReadAllText(Path.Combine(Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_STATE") ?? OmegaPaths.Launcher, "nightly-updates.json")).Trim() == "true"; }
            catch (Exception e) when (e is IOException or UnauthorizedAccessException) { return false; }
        }
    }

    /// Written when Stable is picked and removed once the Stable release is what is installed:
    /// until then the build is not named after the release.
    internal static string RollBackFile => Path.Combine(Environment.GetEnvironmentVariable("OMEGA_LAUNCHER_STATE") ?? OmegaPaths.Launcher, "stable-rollback.txt");

    internal static bool RollBackPending => !OnNightly && File.Exists(RollBackFile);

    internal static void SetRollBackPending(bool pending)
    {
        try
        {
            if (!pending) File.Delete(RollBackFile);
            else
            {
                Directory.CreateDirectory(Path.GetDirectoryName(RollBackFile)!);
                File.WriteAllText(RollBackFile, "true");
            }
        }
        catch (Exception e) when (e is IOException or UnauthorizedAccessException) { }
    }

    /// Whether the installed build is named after its release (Stable, and really installed).
    internal static bool ShowsRelease => !OnNightly && !RollBackPending;

    /// "v2.1.0" on Stable, "Nightly v941" on Nightly and on a build not yet rolled back to Stable.
    internal static string VersionLabel(string? build) => ShowsRelease && ReleaseVersion is { } release
        ? $"v{release}"
        : build is null ? "" : ShowsRelease ? $"v{build}" : $"Nightly v{build}";

    /// VersionLabel, with the commit on Nightly: "Nightly v941 (1c387cb)".
    internal static string FullVersionLabel(string? build, string? commit) =>
        !ShowsRelease && commit is not null ? $"{VersionLabel(build)} ({commit})".TrimStart() : VersionLabel(build);

    /// What the runner's overlay and F1 menu show: OMEGA_RELEASE_VERSION on Stable, the commit
    /// count in OMEGA_RUNNER_VERSION on Nightly.
    internal static void SetRunnerVersion(System.Diagnostics.ProcessStartInfo start)
    {
        start.Environment.Remove("OMEGA_RUNNER_VERSION");
        start.Environment.Remove("OMEGA_RELEASE_VERSION");
        if (!ShowsRelease)
        {
            if (BuiltVersion is { } build) start.Environment["OMEGA_RUNNER_VERSION"] = build;
        }
        else if (ReleaseVersion is { } release) start.Environment["OMEGA_RELEASE_VERSION"] = release;
    }

    /// Runs after the launcher closed: pull, build, install, record. With -Ui
    /// the update window (UpdateWindow, a copy of this launcher outside the
    /// folder being rebuilt) runs it hidden and reads its progress from lines
    /// starting `@@` (step, progress, finish, log, ok, fail), then reopens the
    /// launcher itself. Without -Ui (no WebView2) it shows the same steps in
    /// its own console window with Write-Progress, reopens the launcher and
    /// closes by itself. What git, cargo and dotnet print goes to `update.log`
    /// beside the settings either way.
    internal const string UpdateScript = """
        param([int]$LauncherPid, [string]$Repo, [string]$ShortcutDir, [string]$StateDir, [string]$Overwrite = '0', [string]$RebuildOnly = '0',
            [string]$SourceRef, [string]$PortableTarget, [string]$ManagedScript, [switch]$RunnerOnly, [switch]$Ui)
        $ErrorActionPreference = 'Stop'
        $managed = [bool]$SourceRef
        $managedLease = $null
        $selectedBefore = $null
        $selectedAfter = $null
        $runnerSelection = Join-Path $env:LOCALAPPDATA 'Omega\Omega-RunnerNG\current.txt'
        # UTF-8 for this window and the builds run in it: git and the builds print file
        # names and source lines, which the console's own code page (437) garbled.
        try { [Console]::OutputEncoding = [Text.UTF8Encoding]::new($false) } catch { }
        if (-not $Ui) { $Host.UI.RawUI.WindowTitle = 'Omega VI Launcher update' }
        New-Item -ItemType Directory -Force $StateDir | Out-Null
        $log = Join-Path $StateDir 'update.log'
        # The log is for reading later: a file held open elsewhere (an editor, a log viewer)
        # is retried for a few seconds and then skipped, never the reason an update fails.
        function Log([string[]]$Lines, [switch]$New) {
            $text = ($Lines -join "`r`n") + "`r`n"
            for ($i = 0; $i -lt 20; $i++) {
                try { if ($New) { [IO.File]::WriteAllText($log, $text) } else { [IO.File]::AppendAllText($log, $text) }; return }
                catch { Start-Sleep -Milliseconds 250 }
            }
        }
        Log -New "Omega VI Launcher update, $(Get-Date -Format 'yyyy-MM-dd HH:mm:ss')"
        $launcherName = 'Omega Launcher.exe'
        $launcherDir = Join-Path $Repo 'target\omega-launcher'
        $launcher = Join-Path $launcherDir $launcherName
        # The update window shows these names; keep them in step with UpdateWindow.Steps.
        # The weights are each step's share of the overall bar (the runner build is most of the time).
        $steps = @('Get ready', 'Download the update', 'Build the runner', 'Build the launcher')
        $weights = @(0.02, 0.06, 0.80, 0.12)
        $step = 0
        $failed = $null
        $ok = $false

        function Mark([string]$Text) { [Console]::Out.WriteLine('@@' + ($Text -replace '[\r\n]+', ' ')); [Console]::Out.Flush() }

        function Bar([double]$Fraction) {
            $f = [math]::Max(0.0, [math]::Min(1.0, $Fraction))
            $n = [int][math]::Round($f * 30)
            '[' + ('#' * $n) + ('.' * (30 - $n)) + ']' + (' {0,3}%' -f [int]($f * 100))
        }

        function Show([double]$Part, [string]$Detail) {
            $Part = [math]::Max(0.0, [math]::Min(1.0, $Part))
            if ($Ui) { Mark ('progress|{0}|{1}' -f $Part.ToString([Globalization.CultureInfo]::InvariantCulture), $Detail); return }
            $overall = $weights[$step - 1] * $Part
            for ($i = 0; $i -lt $step - 1; $i++) { $overall += $weights[$i] }
            Write-Progress -Id 1 -Activity 'Updating Omega VI' -Status ('{0,3}%  Step {1} of {2}: {3}' -f [int]($overall * 100), $step, $steps.Count, $steps[$step - 1]) -PercentComplete ([int]($overall * 100))
            Write-Progress -Id 2 -ParentId 1 -Activity $steps[$step - 1] -Status ('{0,3}%  {1}' -f [int]($Part * 100), $Detail) -PercentComplete ([int]($Part * 100))
        }

        function Next {
            $script:step++
            if ($Ui) { Mark ('step|' + $script:step) }
            Show 0 'Starting...'
        }

        function Finish([string]$Note) {
            if ($Ui) { Mark ('finish|' + $Note); return }
            Write-Host ('  {0}  {1}' -f (Bar 1), $steps[$step - 1]) -ForegroundColor Green -NoNewline
            if ($Note) { Write-Host "  ($Note)" -ForegroundColor DarkGray } else { Write-Host '' }
        }

        function Note([string]$Text) {
            Log $Text
            if ($Ui) { Mark ('log|' + $Text) }
        }

        # The checkout can change while the launcher closes or the network fetch runs.
        # Force update forces a rebuild only. Never move another writer's edits out of sight.
        function Assert-CleanCheckout([string]$Path) {
            $changes = @(git -C $Path status --porcelain --untracked-files=no)
            if ($LASTEXITCODE -ne 0) { throw 'Git could not verify the checkout. Check the repository and retry.' }
            if ($changes.Count) { throw 'The checkout has local changes. Finish or commit that work, then retry.' }
        }

        # Runs a program with its output kept in the log; $Watch turns what it
        # has printed so far into this step's progress (a fraction and a line).
        # The update window also gets each new line as it is printed.
        function Run([string]$File, [string[]]$Arguments, [string]$Directory, [scriptblock]$Watch, [int[]]$SuccessCodes = @(0)) {
            $exe = Get-Command $File -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
            if (-not $exe) { throw "'$File' was not found." }
            Note ("---- " + $steps[$step - 1] + ": " + $exe.Source + ' ' + ($Arguments -join ' '))
            $out = [IO.Path]::GetTempFileName()
            $err = [IO.Path]::GetTempFileName()
            $quoted = $Arguments | ForEach-Object { if ($_ -match '[\s"]') { '"' + ($_ -replace '"', '\"') + '"' } else { $_ } }
            $p = Start-Process -FilePath $exe.Source -ArgumentList $quoted -WorkingDirectory $Directory -NoNewWindow -PassThru -RedirectStandardOutput $out -RedirectStandardError $err
            $null = $p.Handle
            $seen = @{ $out = 0; $err = 0 }
            # New lines of both files, the last (perhaps half-written) one only once the program has ended.
            $flush = {
                param([bool]$All)
                foreach ($f in @($out, $err)) {
                    $got = @(Get-Content -LiteralPath $f -ErrorAction SilentlyContinue)
                    $end = if ($All) { $got.Count } else { $got.Count - 1 }
                    for ($i = $seen[$f]; $i -lt $end; $i++) { Mark ('log|' + $got[$i]) }
                    if ($end -gt $seen[$f]) { $seen[$f] = $end }
                }
            }
            $deadline = [DateTime]::UtcNow.AddMinutes(45)
            while (-not $p.HasExited) {
                if ([DateTime]::UtcNow -ge $deadline -or ($managed -and (Get-Process omega, darner, larp, vodka, sixmoon -ErrorAction SilentlyContinue))) {
                    & taskkill.exe /PID $p.Id /T /F | Out-Null
                    throw 'The update timed out or the game started. Close the game and retry.'
                }
                Start-Sleep -Milliseconds 250
                $lines = @(Get-Content -LiteralPath $out, $err -ErrorAction SilentlyContinue)
                $state = & $Watch $lines
                Show $state[0] $state[1]
                if ($Ui) { & $flush $false }
            }
            $p.WaitForExit()
            if ($Ui) { & $flush $true }
            $lines = @(Get-Content -LiteralPath $out, $err -ErrorAction SilentlyContinue)
            if ($lines.Count) { Log $lines }
            Remove-Item -LiteralPath $out, $err -ErrorAction SilentlyContinue
            $script:exitCode = $p.ExitCode
            if ($p.ExitCode -notin $SuccessCodes) { $script:failed = $lines; throw ('{0} failed (exit code {1}).' -f $steps[$step - 1], $p.ExitCode) }
            $state = & $Watch $lines
            Show $state[0] $state[1]
        }

        # The runner build's progress as a fraction of its step. Since the shared build cache
        # (%LOCALAPPDATA%\Omega\darner-target) an update compiles only the runner's own crates
        # (the lock's path packages, without a `source =` line), so those are what it counts
        # unless crates from crates.io compile too (an empty cache). The last crate, the runner
        # binary (its upstream package is named darner), then optimises and links with fat LTO on one core for minutes without a word:
        # a stage of its own from 85 % that creeps on toward 96 %, so it never looks stuck.
        function CargoProgress([string]$Lock) {
            $text = Get-Content -Raw -LiteralPath $Lock -ErrorAction SilentlyContinue
            $local = @{}
            $all = 0
            foreach ($block in @(($text -split '\[\[package\]\]') | Select-Object -Skip 1)) {
                $all++
                if ($block -notmatch '(?m)^source = ' -and $block -match 'name = "([^"]+)"' -and $Matches[1] -ne 'xtask') { $local[$Matches[1]] = $true }
            }
            $all = [math]::Max(1, $all)
            $own = [math]::Max(1, $local.Count)
            $memo = @{ LinkAt = $null }
            {
                param($lines)
                if ($lines | Where-Object { $_ -match '^\s*Finished ' }) { return @(1.0, 'Done') }
                $names = @($lines | Where-Object { $_ -match '^\s*Compiling ' } | ForEach-Object { $_ -replace '^\s*Compiling\s+(\S+).*$', '$1' })
                if (-not $names.Count) { return @(0.05, 'Checking what changed') }
                if ($names -contains 'darner') {
                    if (-not $memo.LinkAt) { $memo.LinkAt = [DateTime]::UtcNow }
                    $seconds = ([DateTime]::UtcNow - $memo.LinkAt).TotalSeconds
                    return @((0.85 + 0.11 * (1 - [math]::Exp(-$seconds / 240))), 'Optimising and linking the runner (takes a few minutes)')
                }
                $theirs = @($names | Where-Object { -not $local.ContainsKey($_) }).Count
                $total = if ($theirs -gt 0) { $all } else { $own }
                $detail = if ($names[-1] -eq 'darner-hle') { 'Compiling the compatibility layer (HLE)' }
                          else { 'Compiling ' + $names[-1] }
                @((0.05 + 0.80 * [math]::Min(1.0, $names.Count / $total)), $detail)
            }.GetNewClosure()
        }

        try {
            if (-not $Ui) {
                Write-Host ''
                Write-Host '  Omega VI Launcher update' -ForegroundColor Cyan
                Write-Host ''
            }
            Next
            if ($LauncherPid -gt 0) {
                Show 0.2 'Waiting for the launcher to close'
                Wait-Process -Id $LauncherPid -Timeout 60 -ErrorAction SilentlyContinue
                if ($managed -and (Get-Process -Id $LauncherPid -ErrorAction SilentlyContinue)) {
                    throw 'The standalone launcher is still open. Close it, then retry.'
                }
            }
            # Any other launcher window of this checkout (a second one, or the one a failed
            # update reopened) keeps its executable locked and the launcher build failed
            # ("Access to the path is denied"): closed, given 10 s, then ended. The update
            # window runs from its own copy elsewhere, so it is not among them.
            Show 0.5 'Closing other launcher windows'
            $others = @(Get-Process 'Omega Launcher','Omega Vodka Preview' -ErrorAction SilentlyContinue |
                Where-Object { $_.Path -and (Split-Path -Parent $_.Path) -eq $launcherDir })
            foreach ($o in $others) { [void]$o.CloseMainWindow() }
            foreach ($o in $others) { if (-not $o.WaitForExit(10000)) { Stop-Process -Id $o.Id -Force -ErrorAction SilentlyContinue } }
            # omega.exe is the runner (darner.exe in an install from before the rename).
            Show 0.8 'Checking that the game is closed'
            if (Get-Process omega, darner -ErrorAction SilentlyContinue) { throw 'The game is running. Close it and update again.' }
            if ($managed) {
                $managedParent = Split-Path -Parent $Repo
                New-Item -ItemType Directory -Path $managedParent -Force | Out-Null
                $managedLease = [IO.File]::Open((Join-Path $managedParent 'managed-update.lock'), 'OpenOrCreate', 'Write', 'None')
                . $ManagedScript
                Prepare-ManagedBuildTools -RunnerOnly:$RunnerOnly
                if (Test-Path -LiteralPath $runnerSelection) { $selectedBefore = [IO.File]::ReadAllText($runnerSelection) }
            }
            $before = if (Test-Path -LiteralPath (Join-Path $Repo '.git')) { (git -C $Repo rev-parse --short=7 HEAD) } else { '' }
            Finish ''

            Next
            if ($managed) {
                Update-ManagedCheckout $Repo $SourceRef
            } else {
                Assert-CleanCheckout $Repo
            }
            if (!$managed -and $RebuildOnly -ne '1') {
                Run 'git' @('-C', $Repo, 'fetch', 'origin', 'refs/heads/Main:refs/remotes/origin/Main') $Repo { param($lines) @(0.5, 'Downloading Main from GitHub') }
                Assert-CleanCheckout $Repo
                Run 'git' @('-C', $Repo, 'merge', '--ff-only', '--no-autostash', '--no-overwrite-ignore', 'refs/remotes/origin/Main') $Repo { param($lines) @(0.9, 'Updating the checkout') }
            }
            $after = (git -C $Repo rev-parse --short=7 HEAD)
            $count = if ($before) { (git -C $Repo rev-list --count "$before..$after") } else { 0 }
            if ($managed) { Finish ("Source ready ($after)") }
            elseif ($RebuildOnly -eq '1') { Finish ('Rebuilding the current checkout ({0})' -f $after) }
            elseif ($count -eq '0') { Finish ('Already up to date ({0})' -f $after) }
            else { Finish ('{0} new commit{1}, {2} -> {3}' -f $count, $(if ($count -eq '1') { '' } else { 's' }), $before, $after) }

            Next
            Show 0.01 'Finding the Rust toolchain'
            # rustup's own folder first (not on the launcher's PATH when it was started before
            # rustup was installed): the toolchain a build from a terminal uses. A different
            # toolchain, cargo home or linker gives every crate in the shared build cache a
            # different fingerprint, so the next build from the other side compiled all of them
            # (crates.io's too) again.
            $rustup = Join-Path $env:USERPROFILE '.cargo\bin'
            if (-not (Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue) -and (Test-Path (Join-Path $rustup 'cargo.exe'))) {
                $env:Path = $rustup + ';' + $env:Path
            }
            if (-not (Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue)) {
                # Else a toolchain kept beside the checkout (omega-tools or OMEGA_TOOLS; victory-tools
                # and VICTORY_TOOLS from before the rename).
                $places = @()
                foreach ($named in @($env:OMEGA_TOOLS, $env:VICTORY_TOOLS)) { if ($named) { $places += $named } }
                $dir = Split-Path $Repo -Parent
                while ($dir) { $places += (Join-Path $dir 'omega-tools'), (Join-Path $dir 'victory-tools'); $dir = Split-Path $dir -Parent }
                $tools = $places | Where-Object { Test-Path (Join-Path $_ 'cargo\bin\cargo.exe') } | Select-Object -First 1
            }
            if ($tools) {
                $env:RUSTUP_HOME = Join-Path $tools 'rustup'
                $env:CARGO_HOME = Join-Path $tools 'cargo'
                $env:Path = (Join-Path $tools 'cargo\bin') + ';' + $env:Path
                $lld = Get-ChildItem (Join-Path $tools 'rustup\toolchains') -Recurse -Filter rust-lld.exe -ErrorAction SilentlyContinue | Select-Object -First 1
                if ($lld) { $env:CARGO_TARGET_X86_64_PC_WINDOWS_MSVC_LINKER = $lld.FullName }
                $sdk = Join-Path $tools 'sdk'
                if (Test-Path $sdk) { $env:LIB = "$sdk\crt\lib\x86_64;$sdk\sdk\lib\um\x86_64;$sdk\sdk\lib\ucrt\x86_64" }
                Note "Rust toolchain: $tools"
            }
            Remove-Item Env:CARGO_TARGET_DIR -ErrorAction SilentlyContinue
            Note ("cargo: " + (Get-Command cargo -CommandType Application -ErrorAction SilentlyContinue).Source + "; RUSTUP_HOME: " + $env:RUSTUP_HOME)
            $lock = Join-Path $Repo 'Cargo.lock'
            $cargo = CargoProgress $lock
            $runnerScript = 'scripts\Build-OmegaRunnerNG.ps1'
            Note 'Updating the Omega runner'
            $runnerArgs = @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Repo $runnerScript))
            if ($Overwrite -ne '1') { $runnerArgs += '-IfChanged' }
            $runnerStep = @{ Current = $false }
            Run 'powershell.exe' $runnerArgs $Repo {
                param($lines)
                $state = & $cargo $lines
                if ($lines | Where-Object { $_ -match '^Runner already current ' }) {
                    $runnerStep.Current = $true
                    @(1.0, 'Installed runner is current')
                }
                elseif ($lines | Where-Object { $_ -match '^Installed ' }) { @(0.99, 'Installed') }
                elseif ($state[0] -ge 1) { @(0.97, 'Installing the runner') }
                elseif (-not ($lines | Where-Object { $_ -match '^\s*Compiling ' })) { @(0.04, 'Preparing the runner source') }
                else { $state }
            }.GetNewClosure()
            Finish $(if ($runnerStep.Current) { 'Installed runner is current' } else { '' })

            if ($managed -and (Test-Path -LiteralPath $runnerSelection)) { $selectedAfter = [IO.File]::ReadAllText($runnerSelection) }

            Next
            if ($managed -and !$RunnerOnly) {
                Show 0.1 'Publishing the standalone launcher'
                Run 'powershell.exe' @('-NoProfile','-NonInteractive','-ExecutionPolicy','Bypass','-File',
                    (Join-Path $Repo 'tools\omega-launcher\build.ps1'),'-SelfContained') $Repo {
                    param($lines) @(0.6, 'Publishing the standalone launcher')
                }
                $pending = $PortableTarget + '.' + [guid]::NewGuid().ToString('N') + '.pending'
                $backup = $pending + '.backup'
                try {
                    [IO.File]::Copy($launcher, $pending)
                    [IO.File]::Replace($pending, $PortableTarget, $backup, $true)
                } finally {
                    Remove-Item -LiteralPath $pending,$backup -ErrorAction SilentlyContinue
                }
            } elseif (!$managed) {
                Run 'powershell.exe' @('-NoProfile', '-NonInteractive', '-ExecutionPolicy', 'Bypass', '-File', (Join-Path $Repo 'Build-Omega.ps1'), '-LauncherOnly', '-ShortcutDirectory', $ShortcutDir) $Repo {
                    param($lines)
                    $text = $lines -join "`n"
                    if ($text -match 'Omega (VI )?Launcher\.lnk') { @(0.98, 'Updating the shortcut') }
                    elseif ($text -match 'target[\\/]omega-launcher') { @(0.9, 'Publishing the launcher') }
                    elseif ($text -match 'Omega Launcher\.dll') { @(0.75, 'Compiling the launcher') }
                    elseif ($text -match 'Restored') { @(0.5, 'Compiling the launcher') }
                    elseif ($text -match 'Determining projects') { @(0.3, 'Restoring the launcher''s packages') }
                    else { @(0.1, 'Building the launcher') }
                }
            }
            if ($managed) { $launcher = $PortableTarget }
            $ok = $true
            Finish ''

            [IO.File]::WriteAllText((Join-Path $StateDir 'updated.txt'), (Get-Date).ToUniversalTime().ToString('o') + "`n" + $after + "`n")
            $version = (git -C $Repo rev-list --count HEAD)
            $release = ((Get-Item -LiteralPath $launcher).VersionInfo.ProductVersion -split '\+')[0]
            $channel = Join-Path $(if ($env:OMEGA_LAUNCHER_STATE) { $env:OMEGA_LAUNCHER_STATE } else { Join-Path $env:LOCALAPPDATA 'Omega\launcher' }) 'nightly-updates.json'
            $nightly = (Test-Path -LiteralPath $channel) -and ((Get-Content -LiteralPath $channel -Raw).Trim() -eq 'true')
            $label = if (!$nightly -and $release -match '^\d+\.\d+\.\d+$') { "v$release" } elseif ($nightly) { "Nightly v$version" } else { "v$version" }
            # Stable names the release only, without commits.
            if (!$nightly) { $after = ''; $before = '' }
            $shown = if ($after) { '{0} ({1})' -f $label, $after } else { $label }
            Log ('', ('Up to date: {0}' -f $shown))
            if ($Ui) { Mark ('ok|{0}|{1}|{2}|{3}|{4}' -f $version, $after, $before, $count, $label) } else {
                Write-Progress -Id 2 -Activity 'Done' -Completed
                Write-Progress -Id 1 -Activity 'Updating Omega VI' -Completed
                Write-Host ''
                Write-Host ('  Omega VI is up to date: {0}.' -f $shown) -ForegroundColor Green
                Write-Host '  If the shaders changed, the first start prepares them again.' -ForegroundColor DarkGray
            }
            $ok = $true
        } catch {
            $why = $_.Exception.Message
            if (!$ok -and $managed -and $selectedAfter -and $selectedAfter -ne $selectedBefore -and
                (Test-Path -LiteralPath $runnerSelection) -and [IO.File]::ReadAllText($runnerSelection) -ceq $selectedAfter) {
                try {
                    if ($null -eq $selectedBefore) { Remove-Item -LiteralPath $runnerSelection }
                    else {
                        $restore = $runnerSelection + '.' + [guid]::NewGuid().ToString('N')
                        [IO.File]::WriteAllText($restore, $selectedBefore)
                        [IO.File]::Replace($restore, $runnerSelection, $null)
                    }
                } catch { Log "Could not restore the previous runner selection: $_" }
            }
            $ok = $false
            if ($Ui) { Mark ('fail|' + $why) }
            Log ('', ('FAILED: ' + $why))
            if (-not $Ui) {
                Write-Progress -Id 2 -Activity 'Stopped' -Completed
                Write-Progress -Id 1 -Activity 'Updating Omega VI' -Completed
                Write-Host ''
                if ($step -ge 1 -and $step -le $steps.Count) { Write-Host ('  {0}  {1}' -f (Bar 0), $steps[$step - 1]) -ForegroundColor Red }
                Write-Host ('  ' + $_.Exception.Message) -ForegroundColor Red
                if ($failed) {
                    Write-Host '  Its last lines:' -ForegroundColor DarkGray
                    $failed | Select-Object -Last 20 | ForEach-Object { Write-Host ('    ' + $_) -ForegroundColor DarkGray }
                }
                Write-Host ('  Full log: ' + $log) -ForegroundColor DarkGray
            }
        } finally {
            if ($managedLease) { $managedLease.Dispose() }
        }
        # The update window reopens the launcher itself (and offers Retry after a failure).
        if ($Ui) { if ($ok) { exit 0 } else { exit 1 } }
        Write-Host ''
        if (Test-Path $launcher) {
            Write-Host '  Opening the launcher...' -ForegroundColor Cyan
            Start-Process -FilePath $launcher -WorkingDirectory $ShortcutDir
        }
        if ($ok) { Start-Sleep -Seconds 4 } else {
            Write-Host '  The update did not finish; the launcher was opened as it was.' -ForegroundColor Yellow
            # Closes by itself (a window left waiting for Enter piled up behind the game).
            Write-Host '  This window closes in 60 seconds. The full log stays in Open logs.' -ForegroundColor DarkGray
            Start-Sleep -Seconds 60
        }
        Remove-Item -LiteralPath $MyInvocation.MyCommand.Path -ErrorAction SilentlyContinue
        """;
}
