# Checks the Rust app against the C# original with rust-anything (cargo install rust-anything).
# Needs the C# project in ..\..\Battery and the .NET 8 SDK.
#   -Record   ask the C# original again first (after a change in the C# app)
param([switch]$Record)
$ErrorActionPreference = 'Stop'
$crate = Join-Path $PSScriptRoot 'facade\rust\facade-rs'
function Step($name, [scriptblock]$run) {
    Write-Host "$name..." -ForegroundColor Cyan
    & $run
    if ($LASTEXITCODE -ne 0) { throw "$name failed" }
}
Push-Location $PSScriptRoot # For global.json, which picks the .NET 8 SDK.
try {
    if ($Record) {
        & (Join-Path $PSScriptRoot 'original\prepare.ps1')
        Step 'Building the C# original' { dotnet build original -c Release -v q --nologo }
        Step 'Recording the C# original' { rust-anything record $crate --inputs (Join-Path $crate 'inputs.jsonl') }
    }
    Step 'Building the Rust side' { rust-anything build $crate }
    Step 'Comparing' { rust-anything diff $crate }
} finally {
    Pop-Location
}
