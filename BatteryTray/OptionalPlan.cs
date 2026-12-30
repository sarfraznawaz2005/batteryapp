using System.Runtime.InteropServices;

namespace BatteryTray;

/// <summary>
/// A power plan that Windows does not always list, but that can often be added. None of this needs
/// admin rights. Some PCs (for example with Modern Standby) or company policies do not allow it.
/// </summary>
internal sealed class OptionalPlan
{
    // An added plan always gets the same id (AddedId), so a profile that uses the plan works again
    // when the plan is removed and added back.
    private static readonly OptionalPlan _ultimate = new("Ultimate Performance",
        source: new("e9a42b02-d5df-448d-aa00-03f14749eb61"), addedId: new("a8bf01c3-109b-40eb-92cc-4976cb3dc217"));
    private static readonly OptionalPlan _high = new("High performance",
        source: new("8c5e7fda-e8bf-4a96-9a85-a6e23a8c635c"), addedId: new("5d0f3c1e-7b52-4e0a-9c68-2f4b8a91d7e3"));
    private static readonly OptionalPlan _saver = new("Power saver",
        source: new("a1841308-3541-4fab-bc81-f71556f20b4a"), addedId: new("c27e94b6-13da-4f85-a0b9-6e8d5c42f170"));
    // Not a Windows plan: a copy of Balanced that keeps the processor cooler, so the fan is quieter.
    private static readonly OptionalPlan _quiet = new("Quiet",
        source: PowerPlans.Balanced, addedId: new("09279e00-9427-492a-8fd6-d37cc30f6fcc"));

    private static readonly Guid _processor = new("54533251-82be-4824-96c1-47b60b740d00");
    private static readonly Guid _turboBoost = new("be337238-0d82-4146-a960-4f3749d470c7");
    private static readonly Guid _coolingPolicy = new("94d3a615-a899-4ac5-ae2b-e4d8f634367f");

    private readonly Guid _source;
    private readonly Guid _addedId;
    private bool? _canAdd;

    public string Name { get; }

    private bool IsQuiet => this == _quiet;

    private OptionalPlan(string name, Guid source, Guid addedId)
    {
        Name = name;
        _source = source;
        _addedId = addedId;
    }

    /// <summary>
    /// The plans to offer on this PC: those that are installed or can be added. High performance is
    /// only offered when Ultimate Performance is not possible.
    /// </summary>
    public static List<OptionalPlan> Supported()
    {
        var performance = _ultimate.IsSupported() ? _ultimate : _high;
        return new[] { performance, _saver, _quiet }.Where(p => p.IsSupported()).ToList();
    }

    public static OptionalPlan? FindByName(string? name) =>
        new[] { _ultimate, _high, _saver, _quiet }.FirstOrDefault(p => p.Name == name);

    /// <summary>Tells which of these plans an id in the Windows list is, or null.</summary>
    public static OptionalPlan? FindInstalled(Guid id) =>
        new[] { _ultimate, _high, _saver, _quiet }.FirstOrDefault(p => p.InstalledIds().Contains(id));

    /// <summary>
    /// Adds the plan if needed and returns its id, or null if not possible. High performance takes
    /// the place of Ultimate Performance where that is not possible.
    /// </summary>
    public Guid? AddOrFallback() =>
        TryAdd() ? InstalledIds()[0] : this == _ultimate ? _high.AddOrFallback() : null;

    /// <summary>The ids of this plan in the Windows list. Can be more than one if the user made copies.</summary>
    public List<Guid> InstalledIds()
    {
        // The name of the Windows original is in the language of the user, and so is that of a copy.
        string? name = IsQuiet ? Name : PowerPlans.ReadName(_source);
        return PowerPlans.List()
            .Where(p => p.Id == _addedId || (!IsQuiet && p.Id == _source)
                        || string.Equals(p.Name, name, StringComparison.OrdinalIgnoreCase))
            .Select(p => p.Id).ToList();
    }

    public bool IsInstalled() => InstalledIds().Count > 0;

    /// <summary>Windows cannot tell if a plan can be added, so add it for a moment, once per app run.</summary>
    private bool IsSupported()
    {
        if (IsInstalled())
            return true;
        if (_canAdd == null)
        {
            _canAdd = TryAdd();
            if (_canAdd == true)
                TryRemove();
        }
        return _canAdd.Value;
    }

    public bool TryAdd()
    {
        if (IsInstalled())
            return true;

        Guid source = _source;
        // If the user deleted the Windows original, get it back. Windows may then list it by itself.
        if (PowerPlans.ReadName(source) == null
            && (PowerRestoreIndividualDefaultPowerScheme(ref source) != 0 || IsInstalled()))
            return IsInstalled();

        if (!PowerPlans.TryCopy(source, _addedId))
            return false;
        // Windows can accept the copy but not list it; then it cannot be used.
        if ((!IsQuiet || TryMakeQuiet(_addedId)) && IsInstalled())
            return true;
        PowerPlans.TryDelete(_addedId);
        return false;
    }

    public bool TryRemove()
    {
        var ids = InstalledIds();
        // Windows does not delete the active plan.
        if (PowerPlans.ReadActive() is Guid active && ids.Contains(active)
            && !PowerPlans.TrySet(PowerPlans.Balanced, ScreenBrightness.Read()))
            return false;

        bool removed = true;
        foreach (var id in ids)
            removed &= PowerPlans.TryDelete(id);
        return removed;
    }

    /// <summary>Turbo boost off, and slow the processor down before the fan speeds up (passive cooling).</summary>
    private static bool TryMakeQuiet(Guid plan) =>
        PowerPlans.TryRename(plan, "Quiet", "Balanced with turbo off")
        && PowerPlans.TryWriteValue(plan, _processor, _turboBoost, 0)
        && PowerPlans.TryWriteValue(plan, _processor, _coolingPolicy, 0);

    [DllImport("powrprof.dll")]
    private static extern uint PowerRestoreIndividualDefaultPowerScheme(ref Guid scheme);
}
