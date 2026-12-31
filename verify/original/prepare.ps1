# Makes TrayContext.Patched.cs: the C# app's TrayContext with three small changes, so that its alert and
# tooltip code can run without a tray icon, a popup, sounds or this PC's own battery.
$ErrorActionPreference = 'Stop'
$source = Join-Path $PSScriptRoot '..\..\..\Battery\BatteryTray\TrayContext.cs'
$text = [IO.File]::ReadAllText($source)
$changes = @(
    @('        ShowNewAlerts();', ''),
    @('static readonly int? _healthPercent = BatteryHealth.ReadPercent()', 'static int _secondsLeft; private static int? _healthPercent'),
    @('status.BatteryLifeRemaining', '_secondsLeft')
)
foreach ($c in $changes) {
    if (-not $text.Contains($c[0])) { throw "Not found in TrayContext.cs: $($c[0])" }
    $text = $text.Replace($c[0], $c[1])
}
[IO.File]::WriteAllText((Join-Path $PSScriptRoot 'TrayContext.Patched.cs'), $text)
