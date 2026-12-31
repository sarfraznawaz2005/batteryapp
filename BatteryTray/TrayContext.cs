using Microsoft.Win32;

namespace BatteryTray;

/// <summary>Owns the tray icon, the refresh timer and the context menu.</summary>
internal sealed class TrayContext : ApplicationContext
{
    private readonly NotifyIcon _notifyIcon;
    private readonly System.Windows.Forms.Timer _timer;
    private readonly TrayMenu _menu;
    private AppSettings _settings;
    private SettingsForm? _settingsForm;
    private Icon? _currentIcon;
    private string _lastKey = "";
    private bool _lowAlertShown;
    private bool _chargeAlertShown;
    private const int UnknownPercent = -1;
    private readonly StepTracker _steps = new();
    private readonly List<(string Title, string Message, BatteryState? Color)> _newAlerts = new();
    private AlertPopup? _alertPopup;
    private const string LowTitle = "Battery low", ChargedTitle = "Battery charged";
    private const int JumpThreshold = 2;
    private int _lastPercent = UnknownPercent;
    private DateTime _trendStartTime;
    private int _trendStartPercent = UnknownPercent;
    private const int BlinkIntervalMs = 600;
    private readonly System.Windows.Forms.Timer _blinkTimer;
    private Icon? _blankIcon;
    private bool _blinkHidden;
    private FullTextOverlay? _fullText;
    private System.Media.SoundPlayer? _sound;
    private bool _soundOn;
    // Windows often reports two levels in turns (for example 100% and 99%). Stay "charged" until
    // the level falls this much below the "charged to" level, so the blinking does not stop and
    // start each time.
    private const int ChargedReleaseMargin = 3;
    private bool _isCharged;
    // Read once at app start: battery health changes over weeks, not minutes.
    private static readonly int? _healthPercent = BatteryHealth.ReadPercent();
    // Some screens only have steps of 10%, so the real level can differ a little from the preset.
    private const int BrightnessTolerance = 5;
    private BrightnessPreset? _activePreset;
    private PresetForm? _presetForm;
    private bool _backupOpen; // An export or import window is open.
    private bool? _onBattery; // Null until the first check.

    public TrayContext()
    {
        _settings = AppSettings.Load();

        // Settings is the default (bold) item, matching the double-click action.
        _menu = new TrayMenu(() => new TrayMenu.Item?[]
        {
            new("Profiles", null, Children: BuildProfileItems()),
            null,
            new("Settings...", ShowSettings, IsDefault: true),
            new("Export Settings...", ExportSettings),
            new("Import Settings...", ImportSettings),
            new("Start with Windows", ToggleStartup, Checked: StartupManager.IsEnabled()),
            null,
            new("Exit", ExitThread),
        });

        _notifyIcon = new NotifyIcon { Visible = true };
        _notifyIcon.DoubleClick += (_, _) =>
        {
            TrayMenu.Close(); // The first click opened it.
            ShowSettings();
        };
        // The second click of a double-click must not open the menu again over the Settings window.
        // MouseClick should skip it, but does not when the menu was open during the double-click.
        bool isSecondClick = false;
        _notifyIcon.MouseDown += (_, e) => isSecondClick = e.Clicks == 2;
        _notifyIcon.MouseUp += (_, e) =>
        {
            if (!isSecondClick && e.Button is (MouseButtons.Left or MouseButtons.Right))
                _menu.Show();
        };

        _timer = new System.Windows.Forms.Timer();
        _timer.Tick += (_, _) => UpdateIcon();
        ApplyTimerInterval();
        _timer.Start();

        // While full, the icon and the "Battery Full!" text blink so they are easy to notice.
        _blinkTimer = new System.Windows.Forms.Timer { Interval = BlinkIntervalMs };
        _blinkTimer.Tick += (_, _) => OnBlinkTick();

        // React at once to plug/unplug and to DPI or theme changes.
        // SystemEvents runs handlers through the SynchronizationContext that is current when they
        // are added. Here (before Application.Run) there is none, so they would run on a
        // background thread and touch the icon at the same time as the blink timer (crash).
        // With the WinForms context, they run on this UI thread.
        SynchronizationContext.SetSynchronizationContext(new WindowsFormsSynchronizationContext());
        SystemEvents.PowerModeChanged += OnPowerModeChanged;
        SystemEvents.DisplaySettingsChanged += OnForceRedraw;
        SystemEvents.UserPreferenceChanged += OnForceRedraw;

        UpdateIcon(force: true);
    }

    /// <summary>
    /// Applies the "Plugged in" or "On battery" preset at app start and each time the charger is
    /// plugged in or unplugged. No message if something cannot be set.
    /// </summary>
    private void AutoApplyPreset(PowerLineStatus power)
    {
        // Windows can say "unknown" for a moment, for example after sleep. That is not a change.
        bool onBattery = power == PowerLineStatus.Unknown ? _onBattery ?? false : power == PowerLineStatus.Offline;
        if (_onBattery == onBattery)
            return;
        _onBattery = onBattery;
        TryApplyPreset(onBattery ? _settings.OnBatteryPreset : _settings.PluggedInPreset);
    }

    private TrayMenu.Item?[] BuildProfileItems()
    {
        // The two automatic presets are always first; the user's own are in alphabetical order.
        BrightnessPreset[] automatic = [_settings.PluggedInPreset, _settings.OnBatteryPreset];
        var custom = _settings.CustomPresets.OrderBy(p => p.Name, StringComparer.CurrentCultureIgnoreCase).ToList();

        // No check mark after the user changed the brightness or plan in another way (keys, Windows settings).
        bool activeStillSet = _activePreset != null && ScreenBrightness.Read() is int now
                              && Math.Abs(now - _activePreset.Percent) <= BrightnessTolerance
                              && (_activePreset.PowerPlan == null || _activePreset.PowerPlan == PowerPlans.ReadActive());

        TrayMenu.Item ApplyItem(BrightnessPreset p) => new($"{p.Name} ({p.Percent}%)", () => ApplyPreset(p),
            Checked: activeStillSet && p == _activePreset);

        var items = new List<TrayMenu.Item?>(automatic.Select(ApplyItem)) { null };
        if (custom.Count > 0)
        {
            items.AddRange(custom.Select(ApplyItem));
            items.Add(null);
        }
        items.Add(new("New Profile...", NewPreset));
        // Not in a third menu level: near the screen edge it would open on top of the main menu.
        items.AddRange(automatic.Concat(custom).Select(p => new TrayMenu.Item($"Edit {p.Name}...", () => EditPreset(p))));
        return items.ToArray();
    }

    private void ApplyPreset(BrightnessPreset preset)
    {
        if (TryApplyPreset(preset) is string problem)
            MessageBox.Show(problem, "Battery Tray", MessageBoxButtons.OK, MessageBoxIcon.Warning);
    }

    /// <summary>Applies as much as possible. Returns what went wrong, or null.</summary>
    private string? TryApplyPreset(BrightnessPreset preset)
    {
        bool planSet = preset.PowerPlan is not Guid plan || PowerPlans.TrySet(plan, preset.Percent);
        // After the plan: the brightness belongs to the plan that is active.
        bool brightnessSet = ScreenBrightness.TrySet(preset.Percent);
        _activePreset = planSet && brightnessSet ? preset : null;
        return !planSet ? "Windows cannot switch to the power plan of this profile. Edit the profile to pick another plan."
            : !brightnessSet ? "Windows cannot change the brightness of this screen."
            : null;
    }

    private void NewPreset()
    {
        var preset = new BrightnessPreset { Percent = ScreenBrightness.Read() is int now and >= BrightnessPreset.MinPercent ? now : 50 };
        if (ShowPresetForm("New Profile", preset, canRename: true, canDelete: false) != DialogResult.OK)
            return;
        _settings.CustomPresets.Add(preset);
        SavePresets();
    }

    private void EditPreset(BrightnessPreset preset)
    {
        bool isCustom = _settings.CustomPresets.Contains(preset);
        var result = ShowPresetForm("Edit Profile", preset, canRename: isCustom, canDelete: isCustom);
        if (result == DialogResult.Abort)
            _settings.CustomPresets.Remove(preset);
        else if (result != DialogResult.OK)
            return;
        SavePresets();

        // Show the new value at once, but only when this preset is the one in use.
        if (result == DialogResult.OK && preset == _activePreset)
            ApplyPreset(preset);
    }

    /// <summary>Shows the window and, on OK, writes the new values into the preset.</summary>
    private DialogResult ShowPresetForm(string title, BrightnessPreset preset, bool canRename, bool canDelete)
    {
        // The tray menu still works while the window is open; allow only one window.
        if (_presetForm != null)
        {
            _presetForm.Activate();
            return DialogResult.Cancel;
        }
        if (_backupOpen)
            return DialogResult.Cancel;
        using var form = _presetForm = new PresetForm(title, preset, canRename, canDelete);
        try
        {
            var result = form.ShowDialog();
            if (result == DialogResult.OK)
            {
                preset.Name = form.PresetName;
                preset.Percent = form.Percent;
                preset.PowerPlan = form.PowerPlan;
            }
            return result;
        }
        finally
        {
            _presetForm = null;
        }
    }

    private void SavePresets()
    {
        try
        {
            _settings.Save();
        }
        catch (Exception ex) when (ex is IOException or UnauthorizedAccessException)
        {
            MessageBox.Show($"Could not save the profiles.\n\n{ex.Message}", "Battery Tray",
                MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
    }

    private void OnPowerModeChanged(object? sender, PowerModeChangedEventArgs e)
    {
        // The level can change a lot while the PC sleeps, so do not call that a jump.
        if (e.Mode == PowerModes.Resume)
        {
            _lastPercent = UnknownPercent;
            _trendStartPercent = UnknownPercent;
        }
        UpdateIcon(force: true);
    }

    private void OnForceRedraw(object? sender, EventArgs e) => UpdateIcon(force: true);

    private void ApplyTimerInterval() => _timer.Interval = _settings.UpdateIntervalSeconds * 1000;

    private void UpdateIcon(bool force = false)
    {
        var status = SystemInformation.PowerStatus;
        bool hasBattery = !status.BatteryChargeStatus.HasFlag(BatteryChargeStatus.NoSystemBattery)
                          && !status.BatteryChargeStatus.HasFlag(BatteryChargeStatus.Unknown);
        float fraction = status.BatteryLifePercent;
        bool known = hasBattery && fraction is >= 0f and <= 1f;
        int percent = known ? (int)Math.Round(fraction * 100) : -1;
        bool pluggedIn = status.PowerLineStatus == PowerLineStatus.Online;
        AutoApplyPreset(status.PowerLineStatus);

        // The charger can be plugged in while the battery rests (Windows then drops this flag).
        bool charging = pluggedIn && status.BatteryChargeStatus.HasFlag(BatteryChargeStatus.Charging);

        BatteryState state = pluggedIn && known && percent >= 100 ? BatteryState.Full
            : charging ? BatteryState.Charging
            : known && percent <= _settings.LowThreshold ? BatteryState.Low
            : BatteryState.OnBattery;

        // Charged: plugged in and at or above the "Alert me when charged to" level (also 100%).
        int chargedLevel = _settings.ChargeAlertPercent;
        _isCharged = known && pluggedIn
                     && (percent >= chargedLevel || (_isCharged && percent >= chargedLevel - ChargedReleaseMargin));
        CheckAlerts(known, percent, pluggedIn);
        SetBlinking(_isCharged && _settings.FullTextEnabled);
        SetChargedSound(_isCharged && _settings.ChargedSoundEnabled);
        if (_isCharged && _settings.FullTextEnabled)
            ShowFullText();
        else
            _fullText?.Hide();
        _alertPopup?.PlaceAboveTray(_fullText);
        _notifyIcon.Text = BuildTooltip(known, percent, pluggedIn, charging, status);

        // null text means "draw the plug symbol".
        string? text = !known ? "--"
            : pluggedIn && percent >= 100 && _settings.ShowPlugWhenFull ? null
            : percent.ToString();
        string key = $"{text ?? "plug"}|{state}";
        if (!force && key == _lastKey)
            return;
        _lastKey = key;

        int size = SystemInformation.SmallIconSize.Width;
        var newIcon = IconRenderer.RenderIcon(text, state, _settings, size);
        _notifyIcon.Icon = newIcon;
        _blinkHidden = false;
        _currentIcon?.Dispose();
        _currentIcon = newIcon;
    }

    private void SetBlinking(bool on)
    {
        if (_blinkTimer.Enabled == on)
            return;
        _blinkTimer.Enabled = on;
        if (!on && _blinkHidden)
        {
            _blinkHidden = false;
            _notifyIcon.Icon = _currentIcon;
        }
        if (!on)
            _fullText?.SetBlinkOn(true);
    }

    /// <summary>
    /// Plays the Windows alarm sound over and over while charged, and stops it otherwise. It plays
    /// the file directly, so it also works when the Windows sound scheme is "No Sounds".
    /// </summary>
    private void SetChargedSound(bool on)
    {
        if (_soundOn == on)
            return;
        _soundOn = on;
        if (!on)
        {
            _sound?.Stop();
            return;
        }
        try
        {
            // Kept in a field: the sound plays in the background and needs the player to stay alive.
            _sound ??= new System.Media.SoundPlayer(Path.Combine(
                Environment.GetFolderPath(Environment.SpecialFolder.Windows), "Media", "Alarm05.wav"));
            _sound.PlayLooping();
        }
        catch (Exception ex) when (ex is IOException or InvalidOperationException or UnauthorizedAccessException)
        {
            // The sound file is missing or broken; the blinking still shows.
        }
    }

    /// <summary>Switches between the normal icon and an empty one.</summary>
    private void OnBlinkTick()
    {
        int size = SystemInformation.SmallIconSize.Width;
        if (_blankIcon == null || _blankIcon.Width != size)
        {
            _blankIcon?.Dispose();
            _blankIcon = IconRenderer.RenderBlankIcon(size);
        }
        _blinkHidden = !_blinkHidden;
        _notifyIcon.Icon = _blinkHidden ? _blankIcon : _currentIcon;

        // The big text blinks together with the icon, and stays above other windows.
        if (_fullText != null)
        {
            _fullText.SetBlinkOn(!_blinkHidden);
            _fullText.KeepOnTop();
        }
    }

    /// <summary>Shows the big "Battery Full!" text above the tray area.</summary>
    private void ShowFullText()
    {
        _fullText ??= new FullTextOverlay();
        _fullText.ShowAboveTray(IconRenderer.ColorFor(BatteryState.Full, _settings));
    }

    /// <summary>
    /// Shows each alert once; it re-arms when the charger state or level moves back.
    /// </summary>
    private void CheckAlerts(bool known, int percent, bool pluggedIn)
    {
        if (!known)
            return;

        // The user did what the open alert asked for: plugged in when low, or unplugged when charged.
        if (_alertPopup?.OpenTitle == (pluggedIn ? LowTitle : ChargedTitle))
            _alertPopup.Hide();

        bool alertShown = false;

        if (pluggedIn || percent > _settings.LowThreshold)
        {
            _lowAlertShown = false;
        }
        else if (_settings.LowAlertEnabled && !_lowAlertShown)
        {
            _lowAlertShown = true;
            alertShown = true;
            AddAlert(LowTitle, $"Battery is at {percent}%. Plug in the charger.", BatteryState.Low);
        }

        if (!pluggedIn)
        {
            _chargeAlertShown = false;
        }
        else if (_settings.ChargeAlertEnabled && !_chargeAlertShown && percent >= _settings.ChargeAlertPercent)
        {
            _chargeAlertShown = true;
            alertShown = true;
            AddAlert(ChargedTitle,
                $"Battery is at {percent}%. You can unplug the charger to help the battery last longer.", BatteryState.Charging);
        }

        if (CheckJump(percent))
            alertShown = true;

        // Always updated, so that turning the alert on later does not tell about an old step.
        int? step = _steps.Update(percent);
        if (step != null && _settings.StepAlertEnabled && !alertShown)
            AddAlert("Battery level", step == percent ? $"Battery is at {percent}%."
                : $"Battery passed {step}% and is now at {percent}%.");

        CheckTrend(percent);
        ShowNewAlerts();
    }

    /// <summary>Every N minutes, shows how much the level changed since the last report.</summary>
    private void CheckTrend(int percent)
    {
        if (!_settings.TrendAlertEnabled)
        {
            _trendStartPercent = UnknownPercent;
            return;
        }

        var now = DateTime.UtcNow;
        if (_trendStartPercent == UnknownPercent)
        {
            _trendStartTime = now;
            _trendStartPercent = percent;
            return;
        }

        var elapsed = now - _trendStartTime;
        if (elapsed < TimeSpan.FromMinutes(_settings.TrendAlertMinutes))
            return;

        int change = percent - _trendStartPercent;
        string sign = change > 0 ? "+" : change < 0 ? "-" : "";
        AddAlert($"Battery level at {percent}%",
            $"{sign}{Math.Abs(change)}% past {elapsed.TotalMinutes:0.#} minutes from {_trendStartPercent}%");

        _trendStartTime = now;
        _trendStartPercent = percent;
    }

    /// <summary>Shows a notice when the level moves by more than 2% since the last check.</summary>
    private bool CheckJump(int percent)
    {
        int previous = _lastPercent;
        _lastPercent = percent;

        if (!_settings.JumpAlertEnabled || previous == UnknownPercent || Math.Abs(percent - previous) <= JumpThreshold)
            return false;

        AddAlert("Battery level jumped", $"Battery went from {previous}% to {percent}%.", BatteryState.Low);
        return true;
    }

    /// <summary>Adds an alert to the ones of this check.</summary>
    /// <param name="color">The state whose color to use (Low for a warning), or null for the normal color.</param>
    private void AddAlert(string title, string message, BatteryState? color = null) =>
        _newAlerts.Add((title, message, color));

    /// <summary>Shows the alerts of this check together in one popup, the most important as its title.</summary>
    private void ShowNewAlerts()
    {
        if (_newAlerts.Count == 0)
            return;
        var first = _newAlerts[0];
        string message = string.Join("\n",
            _newAlerts.Skip(1).Select(a => $"{a.Title}: {a.Message}").Prepend(first.Message));
        bool warning = _newAlerts.Any(a => a.Color == BatteryState.Low);
        BatteryState? color = warning ? BatteryState.Low : first.Color;
        _newAlerts.Clear();

        _alertPopup ??= new AlertPopup();
        _alertPopup.ShowAlert(first.Title, message,
            color is BatteryState state ? IconRenderer.ColorFor(state, _settings) : null);
        (warning ? System.Media.SystemSounds.Exclamation : System.Media.SystemSounds.Asterisk).Play();
    }

    private static string BuildTooltip(bool known, int percent, bool pluggedIn, bool charging, PowerStatus status)
    {
        if (!known)
            return "Battery: not found";

        string tip = $"Battery: {percent}%";
        if (pluggedIn)
        {
            tip += charging ? " - plugged in, charging" : " - plugged in, not charging";
        }
        else if (status.BatteryLifeRemaining > 0)
        {
            var left = TimeSpan.FromSeconds(status.BatteryLifeRemaining);
            tip += $" - {(int)left.TotalHours} h {left.Minutes:D2} min left";
        }
        else
        {
            tip += " - on battery";
        }
        if (_healthPercent is int health)
            tip += $" (Health: {health}%)";
        return tip.Length > 127 ? tip[..127] : tip;
    }

    private void ToggleStartup()
    {
        try
        {
            StartupManager.SetEnabled(!StartupManager.IsEnabled());
        }
        catch (Exception ex) when (ex is UnauthorizedAccessException or System.Security.SecurityException or IOException)
        {
            MessageBox.Show($"Could not change the startup setting.\n\n{ex.Message}", "Battery Tray",
                MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
    }

    private void ShowSettings()
    {
        if (_backupOpen)
            return;
        if (_settingsForm is { IsDisposed: false })
        {
            _settingsForm.Activate();
            return;
        }

        _settingsForm = new SettingsForm(_settings.Clone());
        _settingsForm.SettingsSaved += UseSettings;
        _settingsForm.FormClosed += (_, _) => _settingsForm = null;
        _settingsForm.Show();
        _settingsForm.Activate();
    }

    private void UseSettings(AppSettings settings)
    {
        _settings = settings;
        ApplyTimerInterval();
        UpdateIcon(force: true);
    }

    private const string BackupFilter = "Battery Tray settings (*.json)|*.json";

    private void ExportSettings() => RunBackup(() =>
    {
        using var dialog = new SaveFileDialog
        {
            Title = "Export Settings",
            Filter = BackupFilter,
            FileName = $"BatteryTray-settings-{DateTime.Now:yyyy-MM-dd}.json",
        };
        if (dialog.ShowDialog() != DialogResult.OK)
            return;
        SettingsBackup.Export(dialog.FileName, _settings);
        MessageBox.Show("Settings, profiles and power plans are exported.", "Battery Tray",
            MessageBoxButtons.OK, MessageBoxIcon.Information);
    });

    private void ImportSettings() => RunBackup(() =>
    {
        using var dialog = new OpenFileDialog { Title = "Import Settings", Filter = BackupFilter };
        if (dialog.ShowDialog() != DialogResult.OK)
            return;
        var backup = SettingsBackup.Read(dialog.FileName);
        if (MessageBox.Show("This replaces your settings and all profiles, and changes these Windows power plans "
                + "to how they were when exported:\n\n" + string.Join("\n", backup.PowerPlans!.Select(p => p.Name))
                + "\n\nOther power plans are kept. Continue?", "Battery Tray",
                MessageBoxButtons.YesNo, MessageBoxIcon.Warning, MessageBoxDefaultButton.Button2) != DialogResult.Yes)
            return;

        // It shows the old settings, and a Save there would bring them back.
        _settingsForm?.Close();
        var problems = backup.Apply();
        _activePreset = null;
        _onBattery = null; // Apply the profile for "plugged in" or "on battery", as at app start.
        UseSettings(backup.Settings!);
        MessageBox.Show(problems.Count == 0 ? "Everything is imported."
                : "Imported, except for:\n\n" + string.Join("\n", problems), "Battery Tray",
            MessageBoxButtons.OK, problems.Count == 0 ? MessageBoxIcon.Information : MessageBoxIcon.Warning);
    });

    /// <summary>Runs an export or import, one at a time: the tray menu still works while a window is open.</summary>
    private void RunBackup(Action action)
    {
        if (_presetForm != null)
        {
            _presetForm.Activate(); // Finish editing the profile first; an import would replace it.
            return;
        }
        if (_backupOpen)
            return;
        _backupOpen = true;
        try
        {
            action();
        }
        catch (Exception ex) when (ex is IOException or InvalidDataException or UnauthorizedAccessException or System.Security.SecurityException)
        {
            MessageBox.Show($"The export or import did not work.\n\n{ex.Message}", "Battery Tray",
                MessageBoxButtons.OK, MessageBoxIcon.Warning);
        }
        finally
        {
            _backupOpen = false;
        }
    }

    protected override void ExitThreadCore()
    {
        SystemEvents.PowerModeChanged -= OnPowerModeChanged;
        SystemEvents.DisplaySettingsChanged -= OnForceRedraw;
        SystemEvents.UserPreferenceChanged -= OnForceRedraw;
        _timer.Stop();
        _blinkTimer.Stop();
        _fullText?.Close();
        _alertPopup?.Close();
        _settingsForm?.Close();
        _presetForm?.Close();
        _notifyIcon.Visible = false;
        base.ExitThreadCore();
    }

    protected override void Dispose(bool disposing)
    {
        if (disposing)
        {
            _timer.Dispose();
            _blinkTimer.Dispose();
            _fullText?.Dispose();
            _alertPopup?.Dispose();
            _notifyIcon.Dispose();
            _menu.Dispose();
            _currentIcon?.Dispose();
            _blankIcon?.Dispose();
            _sound?.Stop();
            _sound?.Dispose();
        }
        base.Dispose(disposing);
    }
}
