using System.Text.Json;

namespace BatteryTray;

/// <summary>The export file: all settings and profiles, Start with Windows, and the power plans. Plain JSON.</summary>
public sealed class SettingsBackup
{
    private const string AppName = "BatteryTray";
    private const int CurrentVersion = 1;
    private static readonly JsonSerializerOptions JsonOptions = new() { WriteIndented = true };

    // No defaults here: a file without them is not an export of this app.
    public string? App { get; set; }
    public int Version { get; set; }
    public AppSettings? Settings { get; set; }
    public bool StartWithWindows { get; set; }
    public Guid? ActivePlan { get; set; }
    public List<PlanBackup>? PowerPlans { get; set; }

    public static void Export(string path, AppSettings settings)
    {
        var backup = new SettingsBackup
        {
            App = AppName,
            Version = CurrentVersion,
            Settings = settings,
            StartWithWindows = StartupManager.IsEnabled(),
            ActivePlan = BatteryTray.PowerPlans.ReadActive(),
            PowerPlans = PlanBackup.ReadAll(),
        };
        File.WriteAllText(path, JsonSerializer.Serialize(backup, JsonOptions));
    }

    /// <summary>Reads and checks a file. Changes nothing yet. Throws InvalidDataException if it is not usable.</summary>
    public static SettingsBackup Read(string path)
    {
        SettingsBackup? backup;
        try { backup = JsonSerializer.Deserialize<SettingsBackup>(File.ReadAllText(path)); }
        catch (JsonException) { backup = null; }

        if (backup is not { App: AppName, Settings: not null, PowerPlans: not null }
            || backup.PowerPlans.Any(p => p?.Values == null || p.Name == null || p.Values.Contains(null!)))
            throw new InvalidDataException("This is not a Battery Tray settings file, or it is damaged.");
        if (backup.Version > CurrentVersion)
            throw new InvalidDataException("This file was made by a newer version of Battery Tray.");
        backup.Settings.Normalize();
        return backup;
    }

    /// <summary>
    /// Restores the power plans, then saves the settings. Plans that are not in the file are kept.
    /// Returns what could not be restored.
    /// </summary>
    public List<string> Apply()
    {
        var problems = new List<string>();
        var newIds = new Dictionary<Guid, Guid>();
        foreach (var plan in PowerPlans!)
        {
            if (plan.Restore(out bool complete) is Guid id)
                newIds[plan.Id] = id;
            if (!newIds.ContainsKey(plan.Id))
                problems.Add($"Power plan \"{plan.Name}\": Windows does not allow it on this PC.");
            else if (!complete)
                problems.Add($"Power plan \"{plan.Name}\": Windows refused some of its settings.");
        }

        // The same plan can have another id on this PC.
        foreach (var preset in Settings!.CustomPresets.Append(Settings.PluggedInPreset).Append(Settings.OnBatteryPreset))
        {
            if (preset.PowerPlan is Guid old && newIds.TryGetValue(old, out Guid id))
                preset.PowerPlan = id;
        }

        // Also needed when the plan is active already: Windows uses changed settings after a switch.
        Guid? active = ActivePlan is Guid saved && newIds.TryGetValue(saved, out Guid newActive)
            ? newActive : BatteryTray.PowerPlans.ReadActive();
        if (active is Guid plan2 && !BatteryTray.PowerPlans.TrySet(plan2, ScreenBrightness.Read()))
            problems.Add("Windows could not switch to the power plan that was active.");

        Settings.Save();
        if (StartWithWindows != StartupManager.IsEnabled())
            StartupManager.SetEnabled(StartWithWindows);
        return problems;
    }
}
