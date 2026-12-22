# Tests of the launcher's source fallback on a PC without build tools: what it installs, in which
# order, and what it says when Windows declines, needs a restart or has no space left. Offline: the
# installers are stand-ins and nothing on the PC changes. Exit code 1 when anything fails.
#   powershell -NoProfile -ExecutionPolicy Bypass -File scripts\tests\Test-ManagedSource.ps1
[CmdletBinding()]
param()

$ErrorActionPreference = 'Stop'
. (Join-Path $PSScriptRoot '..\Prepare-OmegaManagedSource.ps1')

$script:failures = New-Object System.Collections.Generic.List[string]
$script:count = 0
function Test-Case([string]$Name, [scriptblock]$Body) {
    $script:count++
    Reset-Pc
    try { & $Body; Write-Host "  ok    $Name" }
    catch { $script:failures.Add("$Name`n        $($_.Exception.Message)"); Write-Host "  FAIL  $Name" -ForegroundColor Red }
}
function Assert-Equal($Actual, $Expected) { if ($Actual -cne $Expected) { throw "expected '$Expected', got '$Actual'" } }
function Assert-Throws([scriptblock]$Body, [string]$Pattern) {
    try { & $Body } catch {
        if ($_.Exception.Message -notmatch $Pattern) { throw "threw '$($_.Exception.Message)', expected a match for '$Pattern'" }
        return
    }
    throw "did not throw (expected '$Pattern')"
}

$work = Join-Path ([IO.Path]::GetTempPath()) ('omega-managed-tests-' + [guid]::NewGuid().ToString('N'))
New-Item -ItemType Directory -Path $work | Out-Null
$StateDir = $work
$pathBefore = $env:Path
# Found by name only, never started.
[IO.File]::WriteAllText((Join-Path $work 'winget.exe'), '')
[IO.File]::WriteAllText((Join-Path $work 'dotnet.cmd'), "@echo 10.0.100 [C:\sdk]`r`n")
$env:Path = $work + ';' + $env:Path

# The stand-in PC: $has is what is installed, $exit the exit code of the next installers by package.
function Reset-Pc {
    $script:has = @{}
    $script:exit = @{}
    $script:calls = New-Object System.Collections.Generic.List[string]
    $script:exitCode = $null
}
function Show([double]$Part, [string]$Detail) { }
function Run([string]$File, [string[]]$Arguments, [string]$Directory, [scriptblock]$Watch, [int[]]$SuccessCodes = @(0)) {
    $id = $Arguments[2]
    $script:calls.Add($id)
    $script:lastArguments = $Arguments -join ' '
    $null = & $Watch @()
    $code = [int]$script:exit[$id]
    $script:exitCode = $code
    if ($code -notin $SuccessCodes) { throw "Get ready failed (exit code $code)." }
    if ($code -eq 0) {
        $script:has[$id] = $true
        if ($id -like '*BuildTools' -and $script:lastArguments -match 'Windows11SDK') { $script:has['Microsoft.WindowsSDK.10.0.26100'] = $true }
    }
}
function Invoke-ElevatedInstaller([string]$Path, [string[]]$Arguments, [string]$Label) {
    $script:calls.Add('elevated ' + $Arguments[0])
    $script:lastArguments = $Arguments -join ' '
    $script:has['Microsoft.VisualStudio.2022.BuildTools'] = $true
}
function Find-BuildTool([string]$Name, [string[]]$Locations) {
    $id = @{ 'git.exe' = 'Git.Git'; 'dotnet.exe' = 'Microsoft.DotNet.SDK.10'; 'cargo.exe' = 'Rustlang.Rustup' }[$Name]
    if ($script:has[$id]) { return (Join-Path $work 'dotnet.cmd') }
}
function Find-CppBuildTools { if ($script:has['Microsoft.VisualStudio.2022.BuildTools']) { 'C:\BuildTools' } }
function Find-VisualStudio([string[]]$Selection) { if ($script:has['partial']) { 'C:\Program Files (x86)\BuildTools' } }
function Test-ManagedSdk { [bool]$script:has['Microsoft.WindowsSDK.10.0.26100'] }
function Invoke-WebRequest { param([switch]$UseBasicParsing, $TimeoutSec, $Uri, $OutFile) [IO.File]::WriteAllText($OutFile, '') }

try {
    Test-Case 'a PC without any tools gets all of them, C++ and the Windows SDK in one install' {
        Prepare-ManagedBuildTools
        Assert-Equal ($script:calls -join ' ') 'Git.Git Microsoft.DotNet.SDK.10 Microsoft.VisualStudio.2022.BuildTools Rustlang.Rustup'
    }
    Test-Case 'a runner-only setup leaves the .NET SDK out' {
        Prepare-ManagedBuildTools -RunnerOnly
        Assert-Equal ($script:calls -join ' ') 'Git.Git Microsoft.VisualStudio.2022.BuildTools Rustlang.Rustup'
    }
    Test-Case 'installed tools are used and nothing is installed' {
        foreach ($id in 'Git.Git', 'Microsoft.DotNet.SDK.10', 'Microsoft.VisualStudio.2022.BuildTools', 'Microsoft.WindowsSDK.10.0.26100', 'Rustlang.Rustup') { $script:has[$id] = $true }
        Prepare-ManagedBuildTools
        Assert-Equal $script:calls.Count 0
    }
    Test-Case 'only the Windows SDK is added when the compiler is there' {
        foreach ($id in 'Git.Git', 'Microsoft.VisualStudio.2022.BuildTools', 'Rustlang.Rustup') { $script:has[$id] = $true }
        Prepare-ManagedBuildTools -RunnerOnly
        Assert-Equal ($script:calls -join ' ') 'Microsoft.WindowsSDK.10.0.26100'
    }
    Test-Case 'Build Tools without the compiler are changed with administrator rights' {
        function Get-AuthenticodeSignature {
            $certificate = [pscustomobject]@{} | Add-Member -PassThru ScriptMethod GetNameInfo { 'Microsoft Corporation' }
            [pscustomobject]@{ Status = 'Valid'; SignerCertificate = $certificate }
        }
        foreach ($id in 'Git.Git', 'Microsoft.WindowsSDK.10.0.26100', 'Rustlang.Rustup', 'partial') { $script:has[$id] = $true }
        Prepare-ManagedBuildTools -RunnerOnly
        Assert-Equal ($script:calls -join ' ') 'elevated modify'
        if ($script:lastArguments -notmatch 'VC\.Tools\.x86\.x64') { throw 'the compiler was not asked for' }
    }
    Test-Case 'an installer that is not signed by Microsoft never starts' {
        function Get-AuthenticodeSignature { [pscustomobject]@{ Status = 'NotSigned'; SignerCertificate = $null } }
        foreach ($id in 'Git.Git', 'Rustlang.Rustup', 'partial') { $script:has[$id] = $true }
        Assert-Throws { Prepare-ManagedBuildTools -RunnerOnly } 'could not be verified'
        Assert-Equal $script:calls.Count 0
        Assert-Equal @(Get-ChildItem -LiteralPath $work -Filter 'vs-buildtools-*').Count 0
    }
    Test-Case 'a declined permission prompt says what to do' {
        $script:exit['Git.Git'] = -1978334964
        Assert-Throws { Prepare-ManagedBuildTools } '^Installing Git was cancelled\..*choose Yes'
    }
    Test-Case 'a restart is asked for by name' {
        $script:exit['Microsoft.VisualStudio.2022.BuildTools'] = -1978334967
        Assert-Throws { Prepare-ManagedBuildTools } 'must restart to finish installing MSVC build tools'
    }
    Test-Case 'a full drive is named as the reason' {
        $script:exit['Rustlang.Rustup'] = -1978334971
        Assert-Throws { Prepare-ManagedBuildTools } 'not enough free space to install Rust'
    }
    Test-Case 'an unknown installer error keeps its exit code' {
        $script:exit['Git.Git'] = 42
        Assert-Throws { Prepare-ManagedBuildTools } 'exit code 42'
    }
    Test-Case 'already installed but not found is reported as not found' {
        $script:exit['Git.Git'] = -1978335189
        Assert-Throws { Prepare-ManagedBuildTools } 'Git could not be found after installation'
    }
    Test-Case 'a restart of an earlier attempt continues with the next missing tool' {
        $script:exit['Microsoft.VisualStudio.2022.BuildTools'] = -1978334967
        Assert-Throws { Prepare-ManagedBuildTools } 'must restart'
        $script:exit = @{}
        $script:calls.Clear()
        Prepare-ManagedBuildTools
        Assert-Equal ($script:calls -join ' ') 'Microsoft.VisualStudio.2022.BuildTools Rustlang.Rustup'
    }
} finally {
    $env:Path = $pathBefore
    Remove-Item -LiteralPath $work -Recurse -Force -ErrorAction SilentlyContinue
}

Write-Host "$($script:count - $script:failures.Count) of $($script:count) passed"
if ($script:failures.Count) { $script:failures | ForEach-Object { Write-Host "  $_" -ForegroundColor Red }; exit 1 }
