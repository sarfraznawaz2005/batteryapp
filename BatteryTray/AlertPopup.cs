using System.Runtime.InteropServices;

namespace BatteryTray;

/// <summary>
/// Small window above the tray that shows the latest alert for some seconds, or until the user clicks
/// it. Used instead of Windows notifications, which can be hidden by Do Not Disturb.
/// It never takes the keyboard focus. Sizes are logical 96-DPI pixels, as in SettingsForm.
/// </summary>
internal sealed class AlertPopup : Form
{
    // Light, like the other windows of the app.
    private static readonly Color _textColor = Color.FromArgb(32, 32, 32);
    private static readonly Color _infoColor = Color.FromArgb(37, 99, 235);

    private const int ShowMs = 10_000;
    private readonly System.Windows.Forms.Timer _closeTimer = new() { Interval = ShowMs };

    private readonly Panel _stripe = new() { Width = 5, Dock = DockStyle.Left };
    private readonly Label _title = TextLabel(11f, FontStyle.Bold, _textColor);
    private readonly Label _message = TextLabel(10f, FontStyle.Regular, _textColor);

    /// <summary>The title of the alert on screen, or null when there is none.</summary>
    public string? OpenTitle => Visible ? _title.Text : null;

    public AlertPopup()
    {
        SuspendLayout();
        AutoScaleDimensions = new SizeF(96F, 96F);
        AutoScaleMode = AutoScaleMode.Dpi;

        Text = "Battery Tray alert";
        FormBorderStyle = FormBorderStyle.None;
        ShowInTaskbar = false;
        StartPosition = FormStartPosition.Manual;
        Location = new Point(-32000, -32000); // Off screen until PlaceAboveTray.
        BackColor = Color.White;
        AutoSize = true;
        AutoSizeMode = AutoSizeMode.GrowAndShrink;

        var rows = new TableLayoutPanel
        {
            ColumnCount = 1,
            AutoSize = true,
            AutoSizeMode = AutoSizeMode.GrowAndShrink,
            MinimumSize = new Size(280, 0),
            Padding = new Padding(12, 10, 12, 10),
            Location = new Point(5, 0), // Right of the stripe.
        };
        rows.Controls.Add(_title);
        rows.Controls.Add(_message);
        Controls.Add(rows);
        Controls.Add(_stripe);

        // A click on a label does not reach the window, so listen on every part.
        foreach (Control part in new Control[] { this, _stripe, rows, _title, _message })
        {
            part.Cursor = Cursors.Hand;
            part.Click += (_, _) => Hide();
        }

        _closeTimer.Tick += (_, _) => Hide();
        VisibleChanged += (_, _) => _closeTimer.Enabled = Visible;

        ResumeLayout(false);
        PerformLayout();
    }

    protected override bool ShowWithoutActivation => true;

    protected override CreateParams CreateParams
    {
        get
        {
            const int WS_EX_TOPMOST = 0x8, WS_EX_TOOLWINDOW = 0x80, WS_EX_NOACTIVATE = 0x08000000,
                WS_BORDER = 0x800000, CS_DROPSHADOW = 0x20000;
            var cp = base.CreateParams;
            cp.ExStyle |= WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            // So that it stands out on top of a white window.
            cp.Style |= WS_BORDER;
            cp.ClassStyle |= CS_DROPSHADOW;
            return cp;
        }
    }

    /// <summary>Shows an alert. It takes the place of one that is still open.</summary>
    /// <param name="stripeColor">Color of the stripe at the left, or null for the normal blue.</param>
    public void ShowAlert(string title, string message, Color? stripeColor)
    {
        _title.Text = title;
        _message.Text = message;
        _stripe.BackColor = stripeColor ?? _infoColor;
        if (!Visible)
            Show();
        // Start the time again when this alert replaces an open one.
        _closeTimer.Stop();
        _closeTimer.Start();
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
            _closeTimer.Dispose();
        base.Dispose(disposing);
    }

    /// <summary>Puts the window near the tray, on top of other windows.</summary>
    /// <param name="above">Something else shown near the tray that must stay visible, or null.</param>
    public void PlaceAboveTray(Form? above)
    {
        if (!Visible)
            return;
        Rectangle work = (Screen.PrimaryScreen ?? Screen.AllScreens[0]).WorkingArea;
        int margin = LogicalToDeviceUnits(12);
        int bottom = above is { Visible: true } ? above.Top : work.Bottom;
        SetWindowPos(Handle, HWND_TOPMOST, work.Right - Width - margin, bottom - Height - margin, 0, 0,
            SWP_NOSIZE | SWP_NOACTIVATE);
    }

    private static Label TextLabel(float size, FontStyle style, Color color) => new()
    {
        AutoSize = true,
        MaximumSize = new Size(340, 0), // Longer text wraps.
        Margin = new Padding(0, 0, 0, 4),
        Font = new Font("Segoe UI", size, style),
        ForeColor = color,
        UseMnemonic = false,
    };

    private static readonly IntPtr HWND_TOPMOST = new(-1);
    private const uint SWP_NOSIZE = 0x1, SWP_NOACTIVATE = 0x10;

    [DllImport("user32.dll")]
    private static extern bool SetWindowPos(IntPtr hWnd, IntPtr hWndInsertAfter, int x, int y, int cx, int cy, uint flags);
}
