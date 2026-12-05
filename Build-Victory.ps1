# Kept only for launchers whose updater still runs this name: builds with Build-Omega.ps1.
# Remove once the launcher calls Build-Omega.ps1.
& (Join-Path $PSScriptRoot 'Build-Omega.ps1') @args
exit $LASTEXITCODE
