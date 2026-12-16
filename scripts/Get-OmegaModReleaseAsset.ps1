# Resolve one exact archive on a project's official GitHub release.
param(
    [Parameter(Mandatory)][string]$Repository,
    [Parameter(Mandatory)][string]$Tag,
    [Parameter(Mandatory)][string]$Name,
    [ValidateRange(1, 2048)][int]$MaxSizeMB = 64,
    [switch]$AllowPrerelease
)
$ErrorActionPreference = 'Stop'
if ($Repository -notmatch '^[a-zA-Z0-9_.-]+/[a-zA-Z0-9_.-]+$' -or
    $Tag -notmatch '^[a-zA-Z0-9_.-]+$' -or $Name -notmatch '^[a-zA-Z0-9_.-]+$') {
    throw 'Invalid release asset coordinates.'
}
$api = "https://api.github.com/repos/$Repository/releases/tags/$Tag"
$url = "https://github.com/$Repository/releases/download/$Tag/$Name"
try {
    $release = Invoke-RestMethod -Uri $api -Headers @{'User-Agent'='OmegaLauncher/1.0'} -TimeoutSec 15
}
catch {
    # The API allows 60 unauthenticated requests an hour per address and answers 403 past that.
    # The release page lists the same asset digests, so read them from there instead.
    $assetsUri = "https://github.com/$Repository/releases/expanded_assets/$Tag"
    $page = (Invoke-WebRequest -UseBasicParsing -Uri $assetsUri -Headers @{'User-Agent'='OmegaLauncher/1.0'} -TimeoutSec 15).Content
    $row = $null
    foreach ($item in ($page -split '(?i)<li\b')) {
        if ($item -match ('/releases/download/' + [regex]::Escape($Tag) + '/' + [regex]::Escape($Name) + '"')) { $row = $item; break }
    }
    if (!$row -or $row -notmatch 'sha256:([a-fA-F0-9]{64})') {
        throw "Could not verify $Name on the official $Repository $Tag release."
    }
    $digest = $Matches[1]
    $size = 1
    if ($row -match '>\s*([0-9.]+)\s*(KB|MB|GB)\s*<') {
        $size = [double]$Matches[1] * @{KB=1KB;MB=1MB;GB=1GB}[$Matches[2]]
    }
    if ($size -gt ($MaxSizeMB * 1MB)) { throw "Could not verify $Name on the official $Repository $Tag release." }
    return [pscustomobject]@{ Url = $url; Sha256 = $digest }
}
$match = @($release.assets | Where-Object { $_.name -ceq $Name -and $_.browser_download_url -ceq $url })
if ($release.tag_name -cne $Tag -or $release.draft -or ($release.prerelease -and !$AllowPrerelease) -or
    $match.Count -ne 1 -or $match[0].digest -notmatch '^sha256:[a-fA-F0-9]{64}$' -or
    $match[0].size -le 0 -or $match[0].size -gt ($MaxSizeMB * 1MB)) {
    throw "Could not verify $Name on the official $Repository $Tag release."
}
[pscustomobject]@{ Url = $url; Sha256 = $match[0].digest.Substring(7) }
