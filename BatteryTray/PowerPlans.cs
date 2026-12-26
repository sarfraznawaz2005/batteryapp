using System.Runtime.InteropServices;
using System.Text;

namespace BatteryTray;

/// <summary>Lists and switches the Windows power plans (the same list as "powercfg /list").</summary>
internal static class PowerPlans
{
    public sealed record Plan(Guid Id, string Name);

    private const uint AccessScheme = 16;
    private static Guid _videoSettings = new("7516b95f-f776-4464-8c53-06167f40cc99");
    private static Guid _brightness = new("aded5e82-b909-4619-9949-f5d71dac0bcb");

    public static List<Plan> List()
    {
        var plans = new List<Plan>();
        var id = new byte[16];
        uint size = 16;
        for (uint i = 0; PowerEnumerate(IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, AccessScheme, i, id, ref size) == 0; i++)
        {
            var plan = new Guid(id);
            plans.Add(new(plan, ReadName(plan)));
            size = 16;
        }
        return plans;
    }

    /// <summary>
    /// Switches to a plan. Windows keeps a brightness for each plan and applies it on the switch, so
    /// the wanted brightness is stored in the plan first. Otherwise the screen could go dark.
    /// Returns false when Windows does not have the plan.
    /// </summary>
    public static bool TrySet(Guid plan, int brightness)
    {
        if (List().All(p => p.Id != plan))
            return false;
        PowerWriteACValueIndex(IntPtr.Zero, ref plan, ref _videoSettings, ref _brightness, (uint)brightness);
        PowerWriteDCValueIndex(IntPtr.Zero, ref plan, ref _videoSettings, ref _brightness, (uint)brightness);
        return PowerSetActiveScheme(IntPtr.Zero, ref plan) == 0;
    }

    public static Guid? ReadActive()
    {
        if (PowerGetActiveScheme(IntPtr.Zero, out IntPtr id) != 0)
            return null;
        try { return Marshal.PtrToStructure<Guid>(id); }
        finally { Marshal.FreeHGlobal(id); } // LocalFree, as the API asks for.
    }

    private static string ReadName(Guid plan)
    {
        var name = new byte[1024];
        uint size = (uint)name.Length;
        return PowerReadFriendlyName(IntPtr.Zero, ref plan, IntPtr.Zero, IntPtr.Zero, name, ref size) == 0
            ? Encoding.Unicode.GetString(name, 0, (int)size).TrimEnd('\0')
            : plan.ToString();
    }

    [DllImport("powrprof.dll")]
    private static extern uint PowerEnumerate(IntPtr root, IntPtr scheme, IntPtr subGroup, uint access,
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
