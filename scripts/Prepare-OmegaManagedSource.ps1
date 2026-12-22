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
    $script:exitCode = $null
    try {
        # Already installed or no newer version: the caller checks for the tool itself.
        Run 'winget.exe' ($arguments + $Options) $StateDir $watch @(0, -1978335189, -1978335135, -1978334963)
    } catch {
        $reason = Get-InstallFailure $script:exitCode $Label
        if ($reason) { throw $reason }
        throw
    }
}

# What the player can do about the exit codes Windows Package Manager and Microsoft's installers document.
function Get-InstallFailure($Code, [string]$Label) {
    switch ($Code) {
        { $_ -in 1602, 1223, -1978334964 } { return "Installing $Label was cancelled. Retry and choose Yes when Windows asks for permission." }
        { $_ -in 740, -1978335207 } { return "Installing $Label needs an administrator. Retry from a Windows account that can approve the prompt." }
        { $_ -in 3010, 1641, -1978334967, -1978334966, -1978334965 } { return "Windows must restart to finish installing $Label. Restart the PC, open Omega and retry." }
        { $_ -in 1618, -1978334974 } { return "Another installation is running. Let it finish, then retry." }
        { $_ -in 112, -1978334971 } { return "There is not enough free space to install $Label. Free some space on the Windows drive, then retry." }
    }
}

# Microsoft's installer refuses --passive without administrator rights, and Run cannot ask for them:
# a program with redirected output starts with the launcher's own rights.
function Invoke-ElevatedInstaller([string]$Path, [string[]]$Arguments, [string]$Label) {
    $start = New-Object Diagnostics.ProcessStartInfo $Path
    $start.Arguments = ($Arguments | ForEach-Object { if ($_ -match '\s') { '"' + $_ + '"' } else { $_ } }) -join ' '
    $start.UseShellExecute = $true
    $start.Verb = 'runas'
    Show 0.35 "Installing $Label"
    try { $installer = [Diagnostics.Process]::Start($start) }
    catch {
        $cause = $_.Exception.GetBaseException()
        $reason = if ($cause -is [ComponentModel.Win32Exception]) { Get-InstallFailure $cause.NativeErrorCode $Label }
        if ($reason) { throw $reason }
        throw
    }
    if (!$installer.WaitForExit(45 * 60 * 1000)) {
        throw "Installing $Label is taking longer than 45 minutes. Let Microsoft's installer finish, then retry."
    }
    # 3010 is success with a restart pending. The caller checks whether the tools can be used already.
    if ($installer.ExitCode -notin 0, 3010) {
        $reason = Get-InstallFailure $installer.ExitCode $Label
        if ($reason) { throw $reason }
        throw "Installing $Label failed (exit code $($installer.ExitCode))."
    }
}

function Find-VisualStudio([string[]]$Selection) {
    $vswhere = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Microsoft Visual Studio\Installer\vswhere.exe'
    if (!(Test-Path -LiteralPath $vswhere -PathType Leaf)) { return }
    & $vswhere -latest @Selection -property installationPath
}

function Find-CppBuildTools {
    Find-VisualStudio @('-products', '*', '-requires', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64')
}

function Test-ManagedSdk {
    $kits = Join-Path ([Environment]::GetFolderPath('ProgramFilesX86')) 'Windows Kits\10'
    foreach ($sdk in Get-ChildItem -LiteralPath (Join-Path $kits 'bin') -Directory -Filter '10.*' -ErrorAction SilentlyContinue) {
        $version = $sdk.Name
        if ((Test-Path -LiteralPath (Join-Path $sdk.FullName 'x64\dxc.exe') -PathType Leaf) -and
            (Test-Path -LiteralPath (Join-Path $sdk.FullName 'x64\rc.exe') -PathType Leaf) -and
            (Test-Path -LiteralPath (Join-Path $kits "Include\$version\um\d3d12.h") -PathType Leaf) -and
            (Test-Path -LiteralPath (Join-Path $kits "Lib\$version\um\x64\kernel32.lib") -PathType Leaf) -and
            (Test-Path -LiteralPath (Join-Path $kits "Lib\$version\ucrt\x64\ucrt.lib") -PathType Leaf)) {
            return $true
        }
    }
    return $false
}

function Install-ManagedCppTools([bool]$IncludeSdk) {
    $arguments = @('--wait', '--passive', '--norestart', '--add', 'Microsoft.VisualStudio.Component.VC.Tools.x86.x64')
    if ($IncludeSdk) { $arguments += @('--add', 'Microsoft.VisualStudio.Component.Windows11SDK.26100') }

    $installed = Find-VisualStudio @('-products', 'Microsoft.VisualStudio.Product.BuildTools', '-version', '[17.0,18.0)')
    if (!$installed) {
        Install-BuildTool 'Microsoft.VisualStudio.2022.BuildTools' 'MSVC build tools' @('--override', ($arguments -join ' '))
        return
    }

    # A partially installed Build Tools instance needs modify, which WinGet's install command may skip.
    $bootstrapper = Join-Path $StateDir ('vs-buildtools-' + [guid]::NewGuid().ToString('N') + '.exe')
    try {
        Invoke-WebRequest -UseBasicParsing -TimeoutSec 60 -Uri 'https://aka.ms/vs/17/release/vs_buildtools.exe' -OutFile $bootstrapper
        $signature = Get-AuthenticodeSignature -FilePath $bootstrapper
        if ($signature.Status -ne 'Valid' -or
            $signature.SignerCertificate.GetNameInfo([System.Security.Cryptography.X509Certificates.X509NameType]::SimpleName, $false) -ne 'Microsoft Corporation') {
            throw 'The Microsoft Build Tools installer could not be verified.'
        }
        Invoke-ElevatedInstaller $bootstrapper (@('modify', '--installPath', $installed) + $arguments) 'MSVC build tools'
    } finally {
        Remove-Item -LiteralPath $bootstrapper -Force -ErrorAction SilentlyContinue
    }
}

function Prepare-ManagedBuildTools([switch]$RunnerOnly) {
    $gitLocations = @((Join-Path $env:ProgramFiles 'Git\cmd\git.exe'), (Join-Path $env:LOCALAPPDATA 'Programs\Git\cmd\git.exe'))
    if (!(Find-BuildTool 'git.exe' $gitLocations)) {
        Install-BuildTool 'Git.Git' 'Git'
        if (!(Find-BuildTool 'git.exe' $gitLocations)) { throw 'Git could not be found after installation. Restart Omega and retry.' }
    }

    if (!$RunnerOnly) {
        $dotnetLocations = @((Join-Path $env:ProgramFiles 'dotnet\dotnet.exe'), (Join-Path $env:LOCALAPPDATA 'Microsoft\dotnet\dotnet.exe'))
        $sdk = Find-BuildTool 'dotnet.exe' $dotnetLocations
        if (!$sdk -or !((& $sdk --list-sdks) -match '^10\.')) {
            Install-BuildTool 'Microsoft.DotNet.SDK.10' '.NET 10 SDK'
            $sdk = Find-BuildTool 'dotnet.exe' $dotnetLocations
            if (!$sdk -or !((& $sdk --list-sdks) -match '^10\.')) { throw '.NET 10 SDK could not be found after installation.' }
        }
    }

    $compiler = Find-CppBuildTools
    $hasWindowsSdk = Test-ManagedSdk
    if (!$compiler) {
        Install-ManagedCppTools (-not $hasWindowsSdk)
        if (!(Find-CppBuildTools)) { throw 'MSVC build tools were not found. If Windows requested a restart, restart and retry.' }
    } elseif (!$hasWindowsSdk) {
        Install-BuildTool 'Microsoft.WindowsSDK.10.0.26100' 'Windows SDK'
    }
    if (!$hasWindowsSdk -and !(Test-ManagedSdk)) {
        throw 'The Windows SDK headers, libraries, or shader and resource compilers were not found. If Windows requested a restart, restart and retry.'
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
    $commit = $Ref -cmatch '\A[0-9a-f]{40}\z'
    if (!$commit -and $Ref -ne 'Main' -and $Ref -notmatch '^v[0-9]{1,8}(\.[0-9]{1,8}){0,2}$') {
        throw 'Invalid Omega source revision.'
    }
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
    $folder = Get-Item -LiteralPath $Path -Force
    $gitFolder = Get-Item -LiteralPath (Join-Path $Path '.git') -Force -ErrorAction SilentlyContinue
    if (!$gitFolder -or !$gitFolder.PSIsContainer -or
        ($folder.Attributes -band [IO.FileAttributes]::ReparsePoint) -or
        ($gitFolder.Attributes -band [IO.FileAttributes]::ReparsePoint)) { throw 'The managed source folder is not an Omega checkout.' }
    $remote = & git.exe -C $Path remote get-url origin
    if ($LASTEXITCODE -ne 0 -or $remote -cne $url) { throw 'The managed checkout has a different source repository.' }
    if (& git.exe -C $Path status --porcelain --untracked-files=no) { throw 'The managed checkout contains tracked local edits.' }
    if ($LASTEXITCODE -ne 0) { throw 'The managed checkout could not be verified.' }
    $target = if ($commit) { $Ref } elseif ($Ref -eq 'Main') { 'refs/heads/Main' } else { "refs/tags/$Ref" }
    Run 'git.exe' @('-C',$Path,'fetch','--no-tags','origin',$target) $Path {
        param($lines) @(0.7, 'Checking for the selected Omega revision')
    }
    if ($commit -and (& git.exe -C $Path rev-parse FETCH_HEAD) -cne $Ref) {
        throw 'GitHub did not return the selected Nightly commit.'
    }
    Run 'git.exe' @('-C',$Path,'checkout','--detach','FETCH_HEAD') $Path {
        param($lines) @(0.9, 'Preparing the downloaded source')
    }
}
