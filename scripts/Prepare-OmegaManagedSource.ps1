# The launcher calls this only for its managed source directory.
function Find-BuildTool([string]$Name, [string[]]$Locations) {
    $command = Get-Command $Name -CommandType Application -ErrorAction SilentlyContinue | Select-Object -First 1
    if ($command) { return $command.Source }
    foreach ($location in $Locations) {
        if ($location -and (Test-Path -LiteralPath $location -PathType Leaf)) {
            $env:Path = (Split-Path -Parent $location) + ';' + $env:Path
            return $location
        }
    }
}

function Install-BuildTool([string]$Id, [string]$Label, [string[]]$Options = @()) {
    if (!(Get-Command winget.exe -CommandType Application -ErrorAction SilentlyContinue)) {
        throw "Windows Package Manager is required to install $Label. Update App Installer in Microsoft Store, then retry."
    }
    $arguments = @('install','--id',$Id,'--exact','--source','winget','--accept-source-agreements','--accept-package-agreements','--disable-interactivity')
    $watch = { param($lines) @(0.35, "Installing $Label") }.GetNewClosure()
    Run 'winget.exe' ($arguments + $Options) $StateDir $watch
}

function Find-CppBuildTools {
    $vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (!(Test-Path -LiteralPath $vswhere -PathType Leaf)) { return }
    & $vswhere -latest -products '*' -requires 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64' -property installationPath
}

function Test-ManagedSdk {
    $kits = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits\10\bin'
    return [bool](Get-ChildItem -LiteralPath $kits -Directory -ErrorAction SilentlyContinue |
        Where-Object { Test-Path -LiteralPath (Join-Path $_.FullName 'x64\dxc.exe') } | Select-Object -First 1)
}

function Prepare-ManagedBuildTools {
    $gitLocations = @((Join-Path $env:ProgramFiles 'Git\cmd\git.exe'), (Join-Path $env:LOCALAPPDATA 'Programs\Git\cmd\git.exe'))
    if (!(Find-BuildTool 'git.exe' $gitLocations)) {
        Install-BuildTool 'Git.Git' 'Git'
        if (!(Find-BuildTool 'git.exe' $gitLocations)) { throw 'Git could not be found after installation. Restart Omega and retry.' }
    }

    $dotnetLocations = @((Join-Path $env:ProgramFiles 'dotnet\dotnet.exe'), (Join-Path $env:LOCALAPPDATA 'Microsoft\dotnet\dotnet.exe'))
    $sdk = Find-BuildTool 'dotnet.exe' $dotnetLocations
    if (!$sdk -or !((& $sdk --list-sdks) -match '^10\.')) {
        Install-BuildTool 'Microsoft.DotNet.SDK.10' '.NET 10 SDK'
        $sdk = Find-BuildTool 'dotnet.exe' $dotnetLocations
        if (!$sdk -or !((& $sdk --list-sdks) -match '^10\.')) { throw '.NET 10 SDK could not be found after installation.' }
    }

    if (!(Find-CppBuildTools) -or !(Test-ManagedSdk)) {
        Install-BuildTool 'Microsoft.VisualStudio.2022.BuildTools' 'C++ Build Tools and Windows SDK' @(
            '--override', '--wait --passive --norestart --add Microsoft.VisualStudio.Workload.VCTools --includeRecommended')
        if (!(Find-CppBuildTools) -or !(Test-ManagedSdk)) { throw 'The C++ compiler or Windows SDK was not found. If Windows requested a restart, restart and retry.' }
    }

    $rustLocations = @((Join-Path $env:USERPROFILE '.cargo\bin\cargo.exe'))
    if ($env:CARGO_HOME) { $rustLocations += Join-Path $env:CARGO_HOME 'bin\cargo.exe' }
    if (!(Find-BuildTool 'cargo.exe' $rustLocations)) {
        Install-BuildTool 'Rustlang.Rustup' 'Rust'
        if (!(Find-BuildTool 'cargo.exe' $rustLocations)) { throw 'Rust could not be found after installation. Restart Omega and retry.' }
    }
}

function Update-ManagedCheckout([string]$Path, [string]$Ref) {
    $url = 'https://github.com/NitricAcidDev/Omega-VI.git'
    if ($Ref -ne 'Main' -and $Ref -notmatch '^v[0-9]{1,8}(\.[0-9]{1,8}){0,2}$') { throw 'Invalid Omega source revision.' }
    $env:GIT_TERMINAL_PROMPT = '0'
    if (!(Test-Path -LiteralPath $Path)) {
        $parent = Split-Path -Parent $Path
        New-Item -ItemType Directory -Path $parent -Force | Out-Null
        $stage = Join-Path $parent ('.omega-source-' + [guid]::NewGuid().ToString('N'))
        try {
            Run 'git.exe' @('clone','--single-branch','--branch','Main','--',$url,$stage) $parent {
                param($lines) @(0.4, 'Downloading the managed Omega checkout')
            }
            Move-Item -LiteralPath $stage -Destination $Path
        } finally {
            if (Test-Path -LiteralPath $stage -PathType Container) { Remove-Item -LiteralPath $stage -Recurse -Force }
        }
    }
    $folder = Get-Item -LiteralPath $Path
    $gitFolder = Get-Item -LiteralPath (Join-Path $Path '.git') -ErrorAction SilentlyContinue
    if (!$gitFolder -or !$gitFolder.PSIsContainer -or
        ($folder.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        ($gitFolder.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'The managed source folder is not an Omega checkout.' }
    $remote = & git.exe -C $Path remote get-url origin
    if ($LASTEXITCODE -ne 0 -or $remote -cne $url) { throw 'The managed checkout has a different source repository.' }
    if (& git.exe -C $Path status --porcelain --untracked-files=no) { throw 'The managed checkout contains tracked local edits.' }
    if ($LASTEXITCODE -ne 0) { throw 'The managed checkout could not be verified.' }
    $target = if ($Ref -eq 'Main') { 'refs/heads/Main' } else { "refs/tags/$Ref" }
    Run 'git.exe' @('-C',$Path,'fetch','--no-tags','origin',$target) $Path {
        param($lines) @(0.7, 'Checking for the selected Omega revision')
    }
    Run 'git.exe' @('-C',$Path,'checkout','--detach','FETCH_HEAD') $Path {
        param($lines) @(0.9, 'Preparing the downloaded source')
    }
}
