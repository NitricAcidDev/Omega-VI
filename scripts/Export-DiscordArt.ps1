# Collects the two pictures for the Discord application (Rich Presence art) and
# optionally saves the application id for Omega. Nothing is uploaded.
[CmdletBinding()]
param(
    # The title's folder (default: the last game the launcher used).
    [string]$GameFolder,
    # The Discord application id (Developer Portal -> your application -> General Information).
    [string]$ApplicationId,
    [string]$OutputFolder = (Join-Path ([Environment]::GetFolderPath('Desktop')) 'Omega-Discord-art')
)
$ErrorActionPreference = 'Stop'
$project = Split-Path -Parent $PSScriptRoot
$omega = Join-Path $env:LOCALAPPDATA 'Omega'
if (!$GameFolder) {
    $settings = Join-Path $omega 'launcher\settings.json'
    if (Test-Path -LiteralPath $settings) { $GameFolder = (Get-Content -LiteralPath $settings -Raw | ConvertFrom-Json).Folder }
}
New-Item -ItemType Directory -Force -Path $OutputFolder | Out-Null
Copy-Item -LiteralPath (Join-Path $project 'branding\omega.png') -Destination (Join-Path $OutputFolder 'omega.png') -Force
$logo = if ($GameFolder) { Get-ChildItem -LiteralPath $GameFolder -Filter 'xbs_logo_480.png' -ErrorAction SilentlyContinue | Select-Object -First 1 }
if (!$logo -and $GameFolder) { $logo = Get-ChildItem -LiteralPath $GameFolder -Filter 'xbs_logo_150.png' -ErrorAction SilentlyContinue | Select-Object -First 1 }
if ($logo) { Copy-Item -LiteralPath $logo.FullName -Destination (Join-Path $OutputFolder 'title.png') -Force }
else { Write-Warning 'The title logo (xbs_logo_480.png) was not found; pass -GameFolder.' }
if ($ApplicationId) {
    if ($ApplicationId -notmatch '^\d{17,20}$') { throw 'The application id is 17 to 20 digits.' }
    New-Item -ItemType Directory -Force -Path $omega | Out-Null
    $ini = Join-Path $omega 'discord.ini'
    "# Omega Discord presence. Art keys are the asset names in the Developer Portal.`r`napp_id = $ApplicationId`r`nlarge_image = title`r`nsmall_image = omega`r`n" |
        Set-Content -LiteralPath $ini -Encoding ascii
    Write-Host "Saved $ini"
}
Write-Host "Art is in $OutputFolder (title.png -> asset name 'title', omega.png -> asset name 'omega')."
