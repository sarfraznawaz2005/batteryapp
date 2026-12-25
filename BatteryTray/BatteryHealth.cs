using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace BatteryTray;

/// <summary>
/// Reads battery health (full charge capacity / design capacity) from the battery driver.
/// The WinRT Battery class has the same data, but it adds a DLL of many MB to this small app.
/// </summary>
internal static class BatteryHealth
{
    private const uint IoctlQueryTag = 0x294040;
    private const uint IoctlQueryInformation = 0x294044;
    private const uint SystemBattery = 0x80000000;
    private const uint UnknownCapacity = 0xFFFFFFFF;

    // Positions in BATTERY_INFORMATION, counted in 4-byte fields.
    private const int Capabilities = 0, DesignedCapacity = 3, FullChargedCapacity = 4, FieldCount = 9;

    private static Guid _batteryInterface = new("72631e54-78a4-11d0-bcf7-00aa00b7b32a");

    /// <summary>Health of all batteries together, 0-100, or null when Windows cannot tell.</summary>
    public static int? ReadPercent()
    {
        ulong design = 0, full = 0;
        foreach (string path in GetBatteryPaths())
        {
            try
            {
                using var battery = File.OpenHandle(path, FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
                var tag = new uint[1];
                var info = new uint[FieldCount];
                // Query fields: tag, information level (0 = BATTERY_INFORMATION), rate (not used).
                if (!Query(battery, IoctlQueryTag, new uint[1], tag)
                    || !Query(battery, IoctlQueryInformation, new uint[] { tag[0], 0, 0 }, info))
                    continue;

                // Skips a UPS, and batteries that do not report their capacity.
                if ((info[Capabilities] & SystemBattery) == 0
                    || info[DesignedCapacity] is 0 or UnknownCapacity
                    || info[FullChargedCapacity] is 0 or UnknownCapacity)
                    continue;

                design += info[DesignedCapacity];
                full += info[FullChargedCapacity];
            }
            catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
            {
                // The battery was removed or cannot be opened.
            }
        }

        // A new battery can hold a little more than its design capacity.
        return design == 0 ? null : (int)Math.Min(100, Math.Round(full * 100.0 / design));
    }

    private static string[] GetBatteryPaths()
    {
        if (CM_Get_Device_Interface_List_Size(out uint length, ref _batteryInterface, null, 0) != 0)
            return [];
        var buffer = new char[length];
        if (CM_Get_Device_Interface_List(ref _batteryInterface, null, buffer, length, 0) != 0)
            return [];
        return new string(buffer).Split('\0', StringSplitOptions.RemoveEmptyEntries);
    }

    private static bool Query(SafeFileHandle device, uint code, uint[] input, uint[] output) =>
        DeviceIoControl(device, code, input, input.Length * sizeof(uint),
            output, output.Length * sizeof(uint), out _, IntPtr.Zero);

    [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode, EntryPoint = "CM_Get_Device_Interface_List_SizeW")]
    private static extern int CM_Get_Device_Interface_List_Size(
        out uint length, ref Guid interfaceClass, string? deviceId, uint flags);

    [DllImport("cfgmgr32.dll", CharSet = CharSet.Unicode, EntryPoint = "CM_Get_Device_Interface_ListW")]
    private static extern int CM_Get_Device_Interface_List(
        ref Guid interfaceClass, string? deviceId, [Out] char[] buffer, uint length, uint flags);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool DeviceIoControl(SafeFileHandle device, uint code, uint[] input, int inputSize,
        [Out] uint[] output, int outputSize, out int bytesReturned, IntPtr overlapped);
}
