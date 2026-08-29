param()

$ErrorActionPreference = "Stop"

$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..\..")
Set-Location $RepoRoot

function Step {
    param([string]$Name)
    Write-Host ""
    Write-Host "==> $Name" -ForegroundColor Cyan
}

function Get-RojoCommand {
    $previousErrorActionPreference = $ErrorActionPreference
    $ErrorActionPreference = "Continue"
    rojo --version *> $null
    $exitCode = $LASTEXITCODE
    $ErrorActionPreference = $previousErrorActionPreference

    if ($exitCode -eq 0) {
        return "rojo"
    }

    $fallback = Join-Path $env:USERPROFILE ".rokit\tool-storage\rojo-rbx\rojo\7.7.0\rojo.exe"
    if (Test-Path $fallback) {
        return $fallback
    }

    throw "Rojo is not available."
}

Step "Plugin build"
$rojo = Get-RojoCommand
& $rojo build plugin/plugin.project.json -o Refab.rbxm
if ($LASTEXITCODE -ne 0) {
    throw "Rojo plugin build failed."
}
Remove-Item Refab.rbxm -ErrorAction Stop

Step "Done"
Write-Host "Refab plugin build passed." -ForegroundColor Green
