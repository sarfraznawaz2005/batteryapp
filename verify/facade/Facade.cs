namespace Verify;

/// <summary>What rust-anything records: calls into the C# app (see ../original/Doors.cs).</summary>
public static class Facade
{
    public static int[] Steps(int[] levels) => BatteryTray.Doors.Steps(levels);

    public static long ParseColor(string value) => BatteryTray.Doors.ParseColor(value);

    public static string Settings(string json) => BatteryTray.Doors.Settings(json);

    public static string Icon(string text, int state, string settings, int size) =>
        BatteryTray.Doors.Icon(text, state, settings, size);

    public static string FullText(int argb, int dpi) => BatteryTray.Doors.FullText(argb, dpi);

    public static string[] Alerts(string settings, int[] readings) => BatteryTray.Doors.Alerts(settings, readings);

    public static string Tooltip(bool known, int percent, bool plugged, bool charging, int seconds, int health) =>
        BatteryTray.Doors.Tooltip(known, percent, plugged, charging, seconds, health);
}
