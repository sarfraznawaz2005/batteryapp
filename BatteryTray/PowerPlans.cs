using System.Runtime.InteropServices;
using System.Text;

namespace BatteryTray;

/// <summary>Lists and switches the Windows power plans (the same list as "powercfg /list").</summary>
internal static class PowerPlans
{
    public sealed record Plan(Guid Id, string Name);

    public static readonly Guid Balanced = new("381b4222-f694-41f0-9685-ff5bb260df2e");

    private const uint AccessScheme = 16;
    private static readonly Guid _videoSettings = new("7516b95f-f776-4464-8c53-06167f40cc99");
    private static readonly Guid _brightness = new("aded5e82-b909-4619-9949-f5d71dac0bcb");

    public static List<Plan> List()
    {
        return Enumerate(null, AccessScheme).Select(id => new Plan(id, ReadName(id) ?? id.ToString())).ToList();
    }

    /// <summary>Lists the ids of all plans, setting groups, or settings in a group ("access" tells which).</summary>
    public static List<Guid> Enumerate(Guid? subGroup, uint access)
    {
        var ids = new List<Guid>();
        var id = new byte[16];
        uint size = 16;
        byte[]? group = subGroup?.ToByteArray();
        for (uint i = 0; PowerEnumerate(IntPtr.Zero, IntPtr.Zero, group, access, i, id, ref size) == 0; i++)
        {
            ids.Add(new Guid(id));
            size = 16;
        }
        return ids;
    }

    /// <summary>
    /// Switches to a plan. Windows keeps a brightness for each plan and applies it on the switch, so
    /// the wanted brightness is stored in the plan first. Otherwise the screen could go dark.
    /// Use null if the brightness is not known. Returns false when Windows does not have the plan.
    /// </summary>
    public static bool TrySet(Guid plan, int? brightness)
    {
        if (List().All(p => p.Id != plan))
            return false;
        if (brightness is int percent)
            TryWriteValue(plan, _videoSettings, _brightness, (uint)percent);
        return PowerSetActiveScheme(IntPtr.Zero, ref plan) == 0;
    }

    /// <summary>Changes one setting of a plan, both for plugged in (AC) and on battery (DC).</summary>
    public static bool TryWriteValue(Guid plan, Guid subGroup, Guid setting, uint value) =>
        TryWriteValue(plan, subGroup, setting, value, onBattery: false)
        && TryWriteValue(plan, subGroup, setting, value, onBattery: true);

    public static bool TryWriteValue(Guid plan, Guid subGroup, Guid setting, uint value, bool onBattery) =>
        (onBattery ? PowerWriteDCValueIndex(IntPtr.Zero, ref plan, ref subGroup, ref setting, value)
            : PowerWriteACValueIndex(IntPtr.Zero, ref plan, ref subGroup, ref setting, value)) == 0;

    /// <summary>Adds a copy of a plan with the given id. Fails if that id is in use.</summary>
    public static bool TryCopy(Guid source, Guid newId)
    {
        IntPtr idPtr = Marshal.AllocHGlobal(Marshal.SizeOf<Guid>());
        try
        {
            Marshal.StructureToPtr(newId, idPtr, false);
            IntPtr target = idPtr; // Windows writes the id there and keeps the pointer.
            return PowerDuplicateScheme(IntPtr.Zero, ref source, ref target) == 0;
        }
        finally
        {
            Marshal.FreeHGlobal(idPtr);
        }
    }

    /// <summary>Fails for the active plan.</summary>
    public static bool TryDelete(Guid plan) => PowerDeleteScheme(IntPtr.Zero, ref plan) == 0;

    public static bool TryRename(Guid plan, string name, string description)
    {
        byte[] nameBytes = Encoding.Unicode.GetBytes(name + "\0");
        byte[] descriptionBytes = Encoding.Unicode.GetBytes(description + "\0");
        return PowerWriteFriendlyName(IntPtr.Zero, ref plan, IntPtr.Zero, IntPtr.Zero, nameBytes, (uint)nameBytes.Length) == 0
            && PowerWriteDescription(IntPtr.Zero, ref plan, IntPtr.Zero, IntPtr.Zero, descriptionBytes, (uint)descriptionBytes.Length) == 0;
    }

    public static Guid? ReadActive()
    {
        if (PowerGetActiveScheme(IntPtr.Zero, out IntPtr id) != 0)
            return null;
        try { return Marshal.PtrToStructure<Guid>(id); }
        finally { Marshal.FreeHGlobal(id); } // LocalFree, as the API asks for.
    }

    /// <summary>Also works for plans that Windows has but does not list. Null if there is no such plan.</summary>
    public static string? ReadName(Guid plan)
    {
        var name = new byte[1024];
        uint size = (uint)name.Length;
        return PowerReadFriendlyName(IntPtr.Zero, ref plan, IntPtr.Zero, IntPtr.Zero, name, ref size) == 0
            ? Encoding.Unicode.GetString(name, 0, (int)size).TrimEnd('\0')
            : null;
    }

    public static string? ReadDescription(Guid plan)
    {
        var text = new byte[4096];
        uint size = (uint)text.Length;
        return PowerReadDescription(IntPtr.Zero, ref plan, IntPtr.Zero, IntPtr.Zero, text, ref size) == 0
            ? Encoding.Unicode.GetString(text, 0, (int)size).TrimEnd('\0')
            : null;
    }

    [DllImport("powrprof.dll")]
    private static extern uint PowerReadDescription(IntPtr root, ref Guid scheme, IntPtr subGroup,
        IntPtr setting, [Out] byte[] buffer, ref uint size);

    [DllImport("powrprof.dll")]
    private static extern uint PowerDuplicateScheme(IntPtr root, ref Guid source, ref IntPtr target);

    [DllImport("powrprof.dll")]
    private static extern uint PowerDeleteScheme(IntPtr root, ref Guid scheme);

    [DllImport("powrprof.dll")]
    private static extern uint PowerWriteFriendlyName(IntPtr root, ref Guid scheme, IntPtr subGroup,
        IntPtr setting, byte[] buffer, uint size);

    [DllImport("powrprof.dll")]
    private static extern uint PowerWriteDescription(IntPtr root, ref Guid scheme, IntPtr subGroup,
        IntPtr setting, byte[] buffer, uint size);

    [DllImport("powrprof.dll")]
    private static extern uint PowerEnumerate(IntPtr root, IntPtr scheme, byte[]? subGroup, uint access,
        uint index, [Out] byte[] buffer, ref uint size);

    [DllImport("powrprof.dll")]
    private static extern uint PowerReadFriendlyName(IntPtr root, ref Guid scheme, IntPtr subGroup,
        IntPtr setting, [Out] byte[] buffer, ref uint size);

    [DllImport("powrprof.dll")]
    private static extern uint PowerGetActiveScheme(IntPtr root, out IntPtr scheme);

    [DllImport("powrprof.dll")]
    private static extern uint PowerSetActiveScheme(IntPtr root, ref Guid scheme);

    [DllImport("powrprof.dll")]
    private static extern uint PowerWriteACValueIndex(IntPtr root, ref Guid scheme, ref Guid subGroup,
        ref Guid setting, uint value);

    [DllImport("powrprof.dll")]
    private static extern uint PowerWriteDCValueIndex(IntPtr root, ref Guid scheme, ref Guid subGroup,
        ref Guid setting, uint value);
}
