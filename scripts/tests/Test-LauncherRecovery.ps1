# Offline tests of the checkout guard in the launcher's embedded updater.
# Only the guard runs. A stand-in for Git records what it was asked to do.
[CmdletBinding()]
param()
$ErrorActionPreference = 'Stop'
$source = Get-Content -Raw -Encoding UTF8 -LiteralPath (Join-Path $PSScriptRoot '..\..\tools\omega-launcher\Updater.cs')
$embedded = [regex]::Match($source, '(?s)const string UpdateScript = """(.*?)"""').Groups[1].Value
$tokens = $null
$errors = $null
$tree = [Management.Automation.Language.Parser]::ParseInput($embedded, [ref]$tokens, [ref]$errors)
if ($errors.Count) { throw $errors[0] }
$function = $tree.Find({
    param($node)
    $node -is [Management.Automation.Language.FunctionDefinitionAst] -and $node.Name -eq 'Assert-CleanCheckout'
}, $true)
if (!$function) { throw 'Missing checkout guard' }
# Include the function signature so PowerShell binds its Path parameter.
. ([scriptblock]::Create($function.Extent.Text))
function git {
    if (($args -join ' ') -cne '-C fake checkout status --porcelain --untracked-files=no') {
        throw "Unexpected Git operation: $args"
    }
    $script:LASTEXITCODE = $script:code
    $script:status
}
foreach ($case in @(
    @{ Code = 0; Status = @(); Error = '' },
    @{ Code = 0; Status = @(' M tracked'); Error = 'local changes' },
    @{ Code = 0; Status = @('A  staged', 'D  gone'); Error = 'local changes' },
    @{ Code = 128; Status = @(); Error = 'could not verify' }
)) {
    $script:code = $case.Code
    $script:status = $case.Status
    $failure = ''
    try { Assert-CleanCheckout 'fake checkout' } catch { $failure = $_.Exception.Message }
    if (($case.Error -and $failure -notlike "*$($case.Error)*") -or (!$case.Error -and $failure)) {
        throw "Unexpected checkout guard outcome ($($case.Code), $($case.Status)): $failure"
    }
}
if ($embedded -match "['`"]stash['`"]" -or
    $embedded -notmatch '(?s)Assert-CleanCheckout \$Repo\s*\}.*?''fetch''.*?Assert-CleanCheckout \$Repo\s*Run ''git''.*?''merge'', ''--ff-only'', ''--no-autostash'', ''--no-overwrite-ignore''') {
    throw 'Updates must check before fetching and merging, and preserve the checkout.'
}
Write-Host 'Launcher checkout recovery checks passed.'
