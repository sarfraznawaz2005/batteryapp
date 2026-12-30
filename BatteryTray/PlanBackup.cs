using System.Runtime.InteropServices;

namespace BatteryTray;

/// <summary>
/// One power plan as saved in an export file. Only the settings that differ from the Windows defaults
/// are saved, so on another PC the rest keeps the defaults of that PC. "powercfg /export" is not used
/// because it needs admin rights.
/// </summary>
public sealed class PlanBackup
{
    /// <summary>A null value means that this setting could not be read.</summary>
    public sealed record Value(Guid Group, Guid Setting, uint? PluggedIn, uint? OnBattery);

    public Guid Id { get; set; }
    public string Name { get; set; } = "";
    public string? Description { get; set; }

    /// <summary>Name of the OptionalPlan that this is, or null for Balanced and the user's own plans.</summary>
    public string? Kind { get; set; }

    /// <summary>The Windows plan (Balanced, High performance or Power saver) that gives the defaults.</summary>
    public Guid BasePlan { get; set; }

    public List<Value> Values { get; set; } = new();

    private const uint AccessSubGroup = 17, AccessSetting = 18;
    private static readonly Guid _noSubGroup = new("fea3413e-7e05-4911-9a71-700331f1c294");
    private static readonly Guid _personality = new("245d8541-3943-4422-b025-13a784f679b7");
    private static readonly Guid _saver = new("a1841308-3541-4fab-bc81-f71556f20b4a");
    private static readonly Guid _high = new("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c");

    public static List<PlanBackup> ReadAll() =>
        PowerPlans.List().AsParallel().AsOrdered().Select(Read).ToList(); // Slow one by one.

    private static PlanBackup Read(PowerPlans.Plan plan)
    {
        // The "personality" of a plan tells which Windows plan its defaults come from.
        Guid basePlan = ReadValue(plan.Id, _noSubGroup, _personality, onBattery: false) switch
        {
            0 => _saver,
            1 => _high,
            _ => PowerPlans.Balanced,
        };
        var backup = new PlanBackup
        {
            Id = plan.Id,
            Name = plan.Name,
            Description = PowerPlans.ReadDescription(plan.Id),
            Kind = OptionalPlan.FindInstalled(plan.Id)?.Name,
            BasePlan = basePlan,
        };
        foreach (var (group, setting) in _allSettings.Value)
        {
            uint? ac = ReadValue(plan.Id, group, setting, onBattery: false);
            uint? dc = ReadValue(plan.Id, group, setting, onBattery: true);
            if (ac != ReadDefault(basePlan, group, setting, onBattery: false)
                || dc != ReadDefault(basePlan, group, setting, onBattery: true))
                backup.Values.Add(new(group, setting, ac, dc));
        }
        return backup;
    }

    /// <summary>
    /// Adds the plan if Windows does not have it, and gives it the saved settings. Returns the id it
    /// has on this PC, or null when it cannot be added. "complete" is false if a setting was refused.
    /// </summary>
    public Guid? Restore(out bool complete)
    {
        complete = false;
        if (FindOrAdd() is not Guid id)
            return null;

        complete = true;
        var saved = new Dictionary<(Guid, Guid), Value>();
        foreach (var value in Values)
            saved[(value.Group, value.Setting)] = value;
        // Settings that this PC does not have (other hardware) are skipped.
        foreach (var (group, setting) in _allSettings.Value)
        {
            saved.TryGetValue((group, setting), out var value);
            foreach (bool onBattery in new[] { false, true })
            {
                uint? wanted = value == null ? ReadDefault(BasePlan, group, setting, onBattery)
                    : onBattery ? value.OnBattery : value.PluggedIn;
                if (wanted is uint v && v != ReadValue(id, group, setting, onBattery))
                    complete &= PowerPlans.TryWriteValue(id, group, setting, v, onBattery);
            }
        }
        return id;
    }

    private Guid? FindOrAdd()
    {
        if (PowerPlans.List().Any(p => p.Id == Id))
            return Id;
        if (OptionalPlan.FindByName(Kind) is OptionalPlan optional)
            return optional.AddOrFallback();
        if (!PowerPlans.TryCopy(BasePlan, Id))
            return null;
        // Windows can accept the copy but not list it; then it cannot be used.
        if (PowerPlans.TryRename(Id, Name, Description ?? "") && PowerPlans.List().Any(p => p.Id == Id))
            return Id;
        PowerPlans.TryDelete(Id);
        return null;
    }

    // Read once per app run: listing them is slow, and they only change with drivers or Windows updates.
    private static readonly Lazy<List<(Guid Group, Guid Setting)>> _allSettings = new(ReadAllSettings);

    private static List<(Guid Group, Guid Setting)> ReadAllSettings()
    {
        var all = new List<(Guid, Guid)>();
        foreach (var group in PowerPlans.Enumerate(null, AccessSubGroup).Append(_noSubGroup).Distinct())
            all.AddRange(PowerPlans.Enumerate(group, AccessSetting).Select(setting => (group, setting)));
        return all;
    }

    private static uint? ReadValue(Guid plan, Guid group, Guid setting, bool onBattery)
    {
        uint result = onBattery
            ? PowerReadDCValueIndex(IntPtr.Zero, ref plan, ref group, ref setting, out uint value)
            : PowerReadACValueIndex(IntPtr.Zero, ref plan, ref group, ref setting, out value);
        return result == 0 ? value : null;
    }

    private static uint? ReadDefault(Guid basePlan, Guid group, Guid setting, bool onBattery)
    {
        uint result = onBattery
            ? PowerReadDCDefaultIndex(IntPtr.Zero, ref basePlan, ref group, ref setting, out uint value)
            : PowerReadACDefaultIndex(IntPtr.Zero, ref basePlan, ref group, ref setting, out value);
        return result == 0 ? value : null;
    }

    [DllImport("powrprof.dll")]
    private static extern uint PowerReadACValueIndex(IntPtr root, ref Guid scheme, ref Guid subGroup, ref Guid setting, out uint value);

    [DllImport("powrprof.dll")]
    private static extern uint PowerReadDCValueIndex(IntPtr root, ref Guid scheme, ref Guid subGroup, ref Guid setting, out uint value);

    [DllImport("powrprof.dll")]
    private static extern uint PowerReadACDefaultIndex(IntPtr root, ref Guid basePlan, ref Guid subGroup, ref Guid setting, out uint value);

    [DllImport("powrprof.dll")]
    private static extern uint PowerReadDCDefaultIndex(IntPtr root, ref Guid basePlan, ref Guid subGroup, ref Guid setting, out uint value);
}
