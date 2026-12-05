# Kept only for launchers whose updater still runs this name: builds with Build-OmegaRunner.ps1.
# Remove once the launcher calls Build-OmegaRunner.ps1.
& (Join-Path $PSScriptRoot 'Build-OmegaRunner.ps1') @args
exit $LASTEXITCODE
