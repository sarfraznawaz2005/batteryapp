# Builds the production exe: publish\BatteryTray.exe. It needs no runtime on the target machine.
$ErrorActionPreference = 'Stop'
$publishDir = Join-Path $PSScriptRoot 'publish'
$exe = Join-Path $publishDir 'BatteryTray.exe'

Write-Host 'Building...' -ForegroundColor Cyan
# cargo looks for .cargo\config.toml from the current folder.
Push-Location $PSScriptRoot
try { cargo build --release } finally { Pop-Location }
if ($LASTEXITCODE -ne 0) { throw "Build failed with exit code $LASTEXITCODE" }

# A running copy locks its exe. Only the copy from this folder is stopped, not the C# version.
$running = Get-Process -Name 'BatteryTray' -ErrorAction SilentlyContinue | Where-Object { $_.Path -eq $exe }
if ($running) {
    Write-Host 'Stopping running instance...' -ForegroundColor Cyan
    $running | Stop-Process -Force
    Start-Sleep -Milliseconds 300
}
New-Item -ItemType Directory -Force $publishDir | Out-Null
Copy-Item (Join-Path $PSScriptRoot 'target\release\BatteryTray.exe') $exe -Force
Write-Host "Done: $exe" -ForegroundColor Green
