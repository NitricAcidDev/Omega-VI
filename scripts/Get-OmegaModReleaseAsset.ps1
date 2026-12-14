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
$release = Invoke-RestMethod -Uri $api -Headers @{'User-Agent'='OmegaLauncher/1.0'} -TimeoutSec 15
$match = @($release.assets | Where-Object { $_.name -ceq $Name -and $_.browser_download_url -ceq $url })
if ($release.tag_name -cne $Tag -or $release.draft -or ($release.prerelease -and !$AllowPrerelease) -or
    $match.Count -ne 1 -or $match[0].digest -notmatch '^sha256:[a-fA-F0-9]{64}$' -or
    $match[0].size -le 0 -or $match[0].size -gt ($MaxSizeMB * 1MB)) {
    throw "Could not verify $Name on the official $Repository $Tag release."
}
[pscustomobject]@{ Url = $url; Sha256 = $match[0].digest.Substring(7) }
