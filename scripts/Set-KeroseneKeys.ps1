# Omega's Kerosene defaults: menu on F4, noclip on Page Up (its auto key F11 is the runner's
# fullscreen) and no Kerosene first-person hotkey. Omega uses F5 for first person. Apply once per key-map version, migrating the old
# Omega defaults while retaining any custom hotkeys; -Force does this on install.
param(
    [string]$Mods = (Join-Path $env:LOCALAPPDATA 'Omega/darner/mods'),
    [switch]$Force
)
$folder = Join-Path $Mods 'Kerosene'
if (!(Test-Path -LiteralPath (Join-Path $Mods 'Kerosene.asi')) -and !(Test-Path -LiteralPath (Join-Path $Mods 'Kerosene.asi.off'))) { return }
$mark = Join-Path $folder 'omega-keys-3'
if (!$Force -and (Test-Path -LiteralPath $mark)) { return }
$null = New-Item -ItemType Directory -Force $folder
$ini = Join-Path $folder 'settings.ini'
$keys = [ordered]@{
    menu_key = @{ Value = 'F4'; Previous = @('F5', 'auto') }
    noclip_key = @{ Value = 'Page Up'; Previous = @('F11', 'auto') }
    first_person_key = @{ Value = 'none'; Previous = @('F6', 'auto') }
}
$lines = [Collections.Generic.List[string]]::new()
if (Test-Path -LiteralPath $ini) { $lines.AddRange([string[]][IO.File]::ReadAllLines($ini)) }
foreach ($key in $keys.Keys) {
    $line = "$key=$($keys[$key].Value)"
    $at = -1
    for ($i = 0; $i -lt $lines.Count; $i++) { if ($lines[$i] -match "^\s*$key\s*=") { $at = $i; break } }
    if ($at -ge 0) {
        $current = ($lines[$at] -split '=', 2)[1].Trim()
        if ($current -in $keys[$key].Previous) { $lines[$at] = $line }
    } else { $lines.Add($line) }
}
[IO.File]::WriteAllLines($ini, $lines)
[IO.File]::WriteAllText($mark, '')
