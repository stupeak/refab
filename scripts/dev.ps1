param(
    [switch]$NoRun
)

$ErrorActionPreference = "Stop"

$RepoRoot = Resolve-Path (Join-Path $PSScriptRoot "..")
$PluginOutput = Join-Path $RepoRoot "Refab.rbxm"
$PluginInstallPath = Join-Path $env:LOCALAPPDATA "Roblox\Plugins\Refab.rbxm"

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

    throw "Rojo is not available. Run `rokit install` first."
}

function Stop-Refab {
    $previousErrorActionPreference = $ErrorActionPreference
    $ErrorActionPreference = "SilentlyContinue"
    $response = Invoke-WebRequest `
        -UseBasicParsing `
        -Uri "http://127.0.0.1:34874/shutdown" `
        -Method POST `
        -TimeoutSec 3
    $ErrorActionPreference = $previousErrorActionPreference

    if ($response -and $response.StatusCode -eq 200) {
        Write-Host "Stopped existing Refab CLI." -ForegroundColor DarkGray
        Start-Sleep -Seconds 1
    } else {
        Write-Host "No running Refab CLI found." -ForegroundColor DarkGray
    }
}

Step "Stop running CLI"
Stop-Refab

Step "Build CLI"
cargo build --manifest-path cli/Cargo.toml --locked

Step "Build plugin"
$rojo = Get-RojoCommand
& $rojo build plugin/plugin.project.json -o $PluginOutput
if ($LASTEXITCODE -ne 0) {
    throw "Rojo plugin build failed."
}

Step "Install local plugin"
$pluginDirectory = Split-Path $PluginInstallPath -Parent
New-Item -ItemType Directory -Path $pluginDirectory -Force | Out-Null
Copy-Item -LiteralPath $PluginOutput -Destination $PluginInstallPath -Force
Write-Host "Installed $PluginInstallPath" -ForegroundColor Green

if ($NoRun) {
    Step "Done"
    Write-Host "Refab plugin rebuilt and installed. CLI was not started." -ForegroundColor Green
    exit 0
}

Step "Start CLI"
$binary = Join-Path $RepoRoot "cli\target\debug\refab.exe"
$process = Start-Process `
    -FilePath $binary `
    -ArgumentList @("r", "--no-plugin-check") `
    -WorkingDirectory $RepoRoot `
    -WindowStyle Hidden `
    -PassThru

Start-Sleep -Seconds 1
$status = Invoke-WebRequest -UseBasicParsing -Uri "http://127.0.0.1:34874/status" -TimeoutSec 3
if ($status.StatusCode -ne 200) {
    throw "Refab CLI started but did not respond on port 34874."
}

Step "Done"
Write-Host "Refab CLI running. PID: $($process.Id)" -ForegroundColor Green
