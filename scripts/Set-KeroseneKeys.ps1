# Omega's keys for Kerosene (scripts/Install-Kerosene.ps1): its menu on F5 and its own first-person
# view on F6. Kerosene's default menu key is F7, the runner's memory flush, and F4 is the
# ScriptHook VI trainer. Written into Kerosene\settings.ini once (the omega-keys-1 mark), so keys
# changed later in Kerosene's own settings stay; -Force writes them again (a new install).
param(
    [string]$Mods = (Join-Path $env:LOCALAPPDATA 'Omega/darner/mods'),
    [switch]$Force
)
$folder = Join-Path $Mods 'Kerosene'
if (!(Test-Path -LiteralPath (Join-Path $Mods 'Kerosene.asi')) -and !(Test-Path -LiteralPath (Join-Path $Mods 'Kerosene.asi.off'))) { return }
$mark = Join-Path $folder 'omega-keys-1'
if (!$Force -and (Test-Path -LiteralPath $mark)) { return }
$null = New-Item -ItemType Directory -Force $folder
$ini = Join-Path $folder 'settings.ini'
$keys = [ordered]@{ menu_key = 'F5'; first_person_key = 'F6' }
$lines = [Collections.Generic.List[string]]::new()
if (Test-Path -LiteralPath $ini) { $lines.AddRange([string[]][IO.File]::ReadAllLines($ini)) }
foreach ($key in $keys.Keys) {
    $line = "$key=$($keys[$key])"
    $at = -1
    for ($i = 0; $i -lt $lines.Count; $i++) { if ($lines[$i] -match "^\s*$key\s*=") { $at = $i; break } }
    if ($at -ge 0) { $lines[$at] = $line } else { $lines.Add($line) }
}
[IO.File]::WriteAllLines($ini, $lines)
[IO.File]::WriteAllText($mark, '')
