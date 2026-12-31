using System.Reflection;
using System.Runtime.CompilerServices;
using System.Text.Json;
using System.Windows.Forms;

namespace BatteryTray;

/// <summary>Public doors to the internal logic of the C# app. No logic of its own.</summary>
public static class Doors
{
    private const BindingFlags Any = BindingFlags.NonPublic | BindingFlags.Public | BindingFlags.Static | BindingFlags.Instance;
    private static readonly JsonSerializerOptions Indented = new() { WriteIndented = true };

    // Turns any number into one from 0 up to (not including) count, so that random inputs are useful.
    private static int Wrap(int value, int count) => ((value % count) + count) % count;

    private static AppSettings Parse(string json)
    {
        try { return JsonSerializer.Deserialize<AppSettings>(json)?.Normalize() ?? new AppSettings(); }
        catch (JsonException) { return new AppSettings(); }
    }

    /// <summary>The 10% step told for each level, or 0 for none.</summary>
    public static int[] Steps(int[] levels)
    {
        var tracker = new StepTracker();
        return levels.Select(l => tracker.Update(Wrap(l, 101)) ?? 0).ToArray();
    }

    /// <summary>The color as 0xAARRGGBB, or -1 when it cannot be read.</summary>
    public static long ParseColor(string value)
    {
        var a = AppSettings.ParseColor(value, Color.FromArgb(1, 2, 3, 4));
        return a.ToArgb() == Color.FromArgb(1, 2, 3, 4).ToArgb() ? -1 : (uint)a.ToArgb();
    }

    /// <summary>Loads settings, repairs them and gives the text that would be saved.</summary>
    public static string Settings(string json) => JsonSerializer.Serialize(Parse(json), Indented);

    /// <summary>The pixels of an icon as hex. An empty text draws the plug. Size: 16 to 40.</summary>
    public static string Icon(string text, int state, string settings, int size)
    {
        using var bmp = IconRenderer.RenderBitmap(text == "" ? null : text, (BatteryState)Wrap(state, 4),
            Parse(settings), 16 + Wrap(size - 16, 25));
        return Pixels(bmp);
    }

    /// <summary>The size and a hash of the pixels of the "Battery Full!" text. DPI: 96 to 240.</summary>
    public static string FullText(int argb, int dpi)
    {
        var render = typeof(FullTextOverlay).GetMethod("Render", Any)!;
        using var bmp = (Bitmap)render.Invoke(null, [Color.FromArgb(argb), (96 + Wrap(dpi - 96, 145)) / 96f])!;
        ulong hash = 14695981039346656037; // FNV-1a.
        foreach (char c in Pixels(bmp))
            hash = (hash ^ c) * 1099511628211;
        return $"{bmp.Width}x{bmp.Height}:{hash:x16}";
    }

    private static string Pixels(Bitmap bmp)
    {
        var hex = new System.Text.StringBuilder();
        for (int y = 0; y < bmp.Height; y++)
            for (int x = 0; x < bmp.Width; x++)
                hex.Append(((uint)bmp.GetPixel(x, y).ToArgb()).ToString("x8"));
        return hex.ToString();
    }

    /// <summary>
    /// Runs the alerts of the tray over readings, each three numbers: percent, plugged in (odd), and
    /// the minutes since the reading before. Gives the alerts of each one as "title|message|color".
    /// </summary>
    public static string[] Alerts(string settings, int[] readings)
    {
        // Without the constructor: that one makes a tray icon and changes the screen brightness.
        var tray = RuntimeHelpers.GetUninitializedObject(typeof(TrayContext));
        FieldInfo Field(string name) => typeof(TrayContext).GetField(name, Any)!;
        var alerts = new List<(string Title, string Message, BatteryState? Color)>();
        Field("_settings").SetValue(tray, Parse(settings));
        Field("_steps").SetValue(tray, new StepTracker());
        Field("_newAlerts").SetValue(tray, alerts);
        Field("_lastPercent").SetValue(tray, -1);
        Field("_trendStartPercent").SetValue(tray, -1);
        var check = typeof(TrayContext).GetMethod("CheckAlerts", Any)!;
        var start = Field("_trendStartTime");
        var result = new List<string>();
        foreach (int[] r in readings.Chunk(3).Where(c => c.Length == 3))
        {
            if ((DateTime)start.GetValue(tray)! is var time && time != default)
                start.SetValue(tray, time.AddMinutes(-Wrap(r[2], 60)));
            alerts.Clear();
            check.Invoke(tray, [true, Wrap(r[0], 101), Wrap(r[1], 2) == 1]);
            result.Add(string.Join("\n", alerts.Select(a => $"{a.Title}|{a.Message}|{a.Color}")));
        }
        return result.ToArray();
    }

    /// <summary>The tray tooltip. Seconds and health below 0 mean unknown.</summary>
    public static string Tooltip(bool known, int percent, bool plugged, bool charging, int seconds, int health)
    {
        typeof(TrayContext).GetField("_secondsLeft", Any)!.SetValue(null, seconds);
        typeof(TrayContext).GetField("_healthPercent", Any)!.SetValue(null, health < 0 ? null : health);
        var build = typeof(TrayContext).GetMethod("BuildTooltip", Any)!;
        return (string)build.Invoke(null, [known, percent, plugged, charging, SystemInformation.PowerStatus])!;
    }
}
