using System.Runtime.InteropServices;
using Microsoft.Win32.SafeHandles;

namespace BatteryTray;

/// <summary>
/// Reads and sets the brightness of the built-in screen through the Windows display driver.
/// (WMI can do this too, but through COM only the first call in a process worked.)
/// </summary>
internal static class ScreenBrightness
{
    private const uint IoctlQuerySupported = 0x230494;
    private const uint IoctlQuery = 0x230498;
    private const uint IoctlSet = 0x23049C;

    // DISPLAY_BRIGHTNESS is 3 bytes: which power source, level when plugged in, level on battery.
    private const byte PolicyAc = 1, PolicyBoth = 3;

    /// <summary>
    /// Sets the level for both plugged in and on battery. Returns false when there is no screen
    /// whose brightness Windows can control.
    /// </summary>
    public static bool TrySet(int percent)
    {
        using var screen = Open();
        var levels = new byte[256];
        if (screen == null
            || !DeviceIoControl(screen, IoctlQuerySupported, null, 0, levels, levels.Length, out int count, IntPtr.Zero)
            || count == 0)
            return false;

        // Some screens only have a few steps, so use the nearest one.
        byte level = levels.Take(count).MinBy(l => Math.Abs(l - percent));
        byte[] request = [PolicyBoth, level, level];
        return DeviceIoControl(screen, IoctlSet, request, request.Length, null, 0, out _, IntPtr.Zero);
    }

    /// <summary>The brightness now, 0-100, or null when Windows cannot tell.</summary>
    public static int? Read()
    {
        using var screen = Open();
        var state = new byte[3];
        if (screen == null
            || !DeviceIoControl(screen, IoctlQuery, null, 0, state, state.Length, out _, IntPtr.Zero))
            return null;
        return state[0] == PolicyAc ? state[1] : state[2];
    }

    private static SafeFileHandle? Open()
    {
        try
        {
            return File.OpenHandle(@"\\.\LCD", FileMode.Open, FileAccess.Read, FileShare.ReadWrite);
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            return null; // No built-in screen.
        }
    }

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern bool DeviceIoControl(SafeFileHandle device, uint code, byte[]? input, int inputSize,
        [Out] byte[]? output, int outputSize, out int bytesReturned, IntPtr overlapped);
}
