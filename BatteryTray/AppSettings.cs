using System.Text.Json;
using System.Text.Json.Serialization;

namespace BatteryTray;

/// <summary>
/// A saved screen brightness and power plan that the user can apply from the tray menu. The user
/// sees it as a "profile"; the code keeps the older name, which is also used in settings.json.
/// </summary>
public sealed class BrightnessPreset
{
    /// <summary>Not 0: some screens go fully black there.</summary>
    public const int MinPercent = 1;

    public string Name { get; set; } = "";
    public int Percent { get; set; } = 85;

    /// <summary>The Windows power plan to switch to, or null to leave the plan as it is.</summary>
    public Guid? PowerPlan { get; set; }
}

/// <summary>User settings, stored as JSON in %AppData%\BatteryTray\settings.json.</summary>
public sealed class AppSettings
{
    public string FontFamily { get; set; } = "Segoe UI";
    public float FontSizePx { get; set; } = 15f;
    public bool Bold { get; set; } = true;

    /// <summary>Shrink the text when it is wider than the icon (e.g. "100").</summary>
    public bool ShrinkToFit { get; set; } = true;

    public string ChargingColor { get; set; } = "#15803D";
    public string OnBatteryColor { get; set; } = "#202020";
    public string LowColor { get; set; } = "#DC2626";
    public string FullColor { get; set; } = "#EA580C";

    /// <summary>Opt-in: fill a rounded box with the state color and draw the text on top.</summary>
    public bool UseBackground { get; set; } = false;
    public string BackgroundTextColor { get; set; } = "#FFFFFF";

    /// <summary>Show a plug symbol instead of "100" when full and plugged in.</summary>
    public bool ShowPlugWhenFull { get; set; } = true;

    public int LowThreshold { get; set; } = 30;
    public int UpdateIntervalSeconds { get; set; } = 10;

    public bool LowAlertEnabled { get; set; } = true;
    public bool ChargeAlertEnabled { get; set; } = true;
    public int ChargeAlertPercent { get; set; } = 90;

    /// <summary>
    /// Show big blinking "Battery Full!" text above the tray while plugged in and at or above
    /// ChargeAlertPercent. The tray icon blinks then too.
    /// </summary>
    public bool FullTextEnabled { get; set; } = true;

    /// <summary>Play an alarm sound over and over while charged to ChargeAlertPercent or more.</summary>
    public bool ChargedSoundEnabled { get; set; } = true;

    public bool StepAlertEnabled { get; set; } = true;
    public bool JumpAlertEnabled { get; set; } = true;

    /// <summary>Opt-in: every N minutes, tell how much the level changed.</summary>
    public bool TrendAlertEnabled { get; set; } = false;
    public int TrendAlertMinutes { get; set; } = 15;

    private const string PluggedInName = "Plugged in", OnBatteryName = "On battery";

    /// <summary>Applied when the charger is plugged in. Older versions saved it as "Default".</summary>
    [JsonPropertyName("DefaultPreset")]
    public BrightnessPreset PluggedInPreset { get; set; } = new() { Name = PluggedInName };

    /// <summary>Applied when the charger is unplugged.</summary>
    public BrightnessPreset OnBatteryPreset { get; set; } = new() { Name = OnBatteryName, Percent = 60 };

    /// <summary>Presets the user added. Applied only when the user clicks them.</summary>
    public List<BrightnessPreset> CustomPresets { get; set; } = new();

    private static readonly string FolderPath =
        Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.ApplicationData), "BatteryTray");

    private static readonly string FilePath = Path.Combine(FolderPath, "settings.json");

    private static readonly JsonSerializerOptions JsonOptions = new() { WriteIndented = true };

    public static AppSettings Load()
    {
        try
        {
            if (File.Exists(FilePath))
            {
                var loaded = JsonSerializer.Deserialize<AppSettings>(File.ReadAllText(FilePath));
                if (loaded != null)
                    return loaded.Normalize();
            }
        }
        catch (Exception ex) when (ex is IOException or JsonException or UnauthorizedAccessException)
        {
            // Fall back to defaults when the file is missing or broken.
        }
        return new AppSettings();
    }

    public void Save()
    {
        Directory.CreateDirectory(FolderPath);
        File.WriteAllText(FilePath, JsonSerializer.Serialize(this, JsonOptions));
    }

    public AppSettings Clone() => (AppSettings)MemberwiseClone();

    /// <summary>Repairs values that are missing or out of range, for example after an edit by hand.</summary>
    public AppSettings Normalize()
    {
        FontSizePx = Math.Clamp(FontSizePx, 6f, 64f);
        LowThreshold = Math.Clamp(LowThreshold, 1, 99);
        UpdateIntervalSeconds = Math.Clamp(UpdateIntervalSeconds, 1, 300);
        ChargeAlertPercent = Math.Clamp(ChargeAlertPercent, 50, 100);
        TrendAlertMinutes = Math.Clamp(TrendAlertMinutes, 1, 240);
        if (string.IsNullOrWhiteSpace(FontFamily))
            FontFamily = "Segoe UI";
        PluggedInPreset ??= new AppSettings().PluggedInPreset;
        PluggedInPreset.Name = PluggedInName;
        OnBatteryPreset ??= new AppSettings().OnBatteryPreset;
        OnBatteryPreset.Name = OnBatteryName;
        CustomPresets ??= new();
        CustomPresets.RemoveAll(p => string.IsNullOrWhiteSpace(p?.Name));
        foreach (var preset in CustomPresets.Append(PluggedInPreset).Append(OnBatteryPreset))
            preset.Percent = Math.Clamp(preset.Percent, BrightnessPreset.MinPercent, 100);
        return this;
    }

    public static Color ParseColor(string value, Color fallback)
    {
        try { return ColorTranslator.FromHtml(value); }
        catch (Exception) { return fallback; }
    }

    public static string ToHex(Color c) => $"#{c.R:X2}{c.G:X2}{c.B:X2}";
}
