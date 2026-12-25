using System.Runtime.InteropServices;

namespace BatteryTray;

/// <summary>
/// The tray menu, shown as a native Win32 popup menu. Unlike ContextMenuStrip it is
/// fully DPI-aware (the check-mark column scales correctly) and uses the Windows 11 menu style.
/// </summary>
internal sealed class TrayMenu : IDisposable
{
    /// <summary>An item with Children opens a submenu; its OnClick is not used.</summary>
    public sealed record Item(string Text, Action? OnClick, bool Checked = false, bool IsDefault = false,
        IReadOnlyList<Item?>? Children = null);

    /// <summary>Use null in the list for a separator.</summary>
    public delegate IReadOnlyList<Item?> ItemsProvider();

    private readonly ItemsProvider _getItems;
    private readonly NativeWindow _owner = new();

    public TrayMenu(ItemsProvider getItems)
    {
        _getItems = getItems;
        // An invisible window to own the menu; TrackPopupMenuEx needs one.
        _owner.CreateHandle(new CreateParams());
    }

    public void Show()
    {
        // A command id is the position in this list plus 1.
        var commands = new List<Item>();
        IntPtr menu = CreatePopupMenu();
        try
        {
            Fill(menu, _getItems(), commands);

            // Required so the menu closes when the user clicks elsewhere.
            SetForegroundWindow(_owner.Handle);
            var pt = Cursor.Position;
            int command = TrackPopupMenuEx(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY,
                pt.X, pt.Y, _owner.Handle, IntPtr.Zero);
            PostMessageW(_owner.Handle, WM_NULL, IntPtr.Zero, IntPtr.Zero);

            if (command > 0)
                commands[command - 1].OnClick?.Invoke();
        }
        finally
        {
            DestroyMenu(menu); // Also destroys the submenus.
        }
    }

    private static void Fill(IntPtr menu, IReadOnlyList<Item?> items, List<Item> commands)
    {
        foreach (var item in items)
        {
            if (item == null)
            {
                AppendMenuW(menu, MF_SEPARATOR, UIntPtr.Zero, null);
                continue;
            }
            // Windows reads a single & as "underline the next letter".
            string text = item.Text.Replace("&", "&&");
            if (item.Children != null)
            {
                IntPtr submenu = CreatePopupMenu();
                Fill(submenu, item.Children, commands);
                AppendMenuW(menu, MF_POPUP, (UIntPtr)(ulong)submenu, text);
                continue;
            }
            commands.Add(item);
            uint id = (uint)commands.Count;
            AppendMenuW(menu, MF_STRING | (item.Checked ? MF_CHECKED : 0), (UIntPtr)id, text);
            if (item.IsDefault)
                SetMenuDefaultItem(menu, id, 0); // Shown in bold.
        }
    }

    /// <summary>Closes the menu if it is open.</summary>
    public static void Close() => EndMenu();

    public void Dispose() => _owner.DestroyHandle();

    private const uint MF_STRING = 0x0000;
    private const uint MF_CHECKED = 0x0008;
    private const uint MF_POPUP = 0x0010;
    private const uint MF_SEPARATOR = 0x0800;
    private const uint TPM_RIGHTBUTTON = 0x0002;
    private const uint TPM_NONOTIFY = 0x0080;
    private const uint TPM_RETURNCMD = 0x0100;
    private const uint WM_NULL = 0x0000;

    [DllImport("user32.dll")]
    private static extern IntPtr CreatePopupMenu();

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    private static extern bool AppendMenuW(IntPtr hMenu, uint uFlags, UIntPtr uIDNewItem, string? lpNewItem);

    [DllImport("user32.dll")]
    private static extern bool SetMenuDefaultItem(IntPtr hMenu, uint uItem, uint fByPos);

    [DllImport("user32.dll")]
    private static extern int TrackPopupMenuEx(IntPtr hMenu, uint uFlags, int x, int y, IntPtr hwnd, IntPtr lptpm);

    [DllImport("user32.dll")]
    private static extern bool EndMenu();

    [DllImport("user32.dll")]
    private static extern bool DestroyMenu(IntPtr hMenu);

    [DllImport("user32.dll")]
    private static extern bool SetForegroundWindow(IntPtr hWnd);

    [DllImport("user32.dll")]
    private static extern bool PostMessageW(IntPtr hWnd, uint msg, IntPtr wParam, IntPtr lParam);
}
