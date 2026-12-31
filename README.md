# BatteryTray

A small, offline battery indicator for the Windows system tray, built with WinForms on .NET 8.

It shows the current battery percentage as a number right in the tray, colored by state.

## Features

- Battery percentage shown as a number in the tray icon, updated automatically. Plugging in
  or unplugging the charger updates it at once; otherwise it checks every 10 seconds
  (configurable).
- Colors by state, all configurable:
  - **Green** while charging.
  - **Dark** while not charging: on battery, or plugged in while the battery rests.
  - **Red** at or below the low battery level (default 30%).
  - **Orange** when full and plugged in.
- Shows a plug symbol instead of "100" when full and plugged in (optional, on by default).
- Optional colored background: the number is drawn on a rounded box in the state color, sized
  automatically to fill the box. Off by default.
- When plugged in and charged to the "Alert me when charged to" level or more (default 90%,
  including 100%), the tray icon and big "Battery Full!" text above the tray area blink together
  until you unplug. An alarm sound (Windows Alarm05.wav) plays over and
  over until you unplug, also when the Windows sound scheme is "No Sounds". This is not a Windows
  notification, so Windows cannot hide it. The blinking and the sound can each be turned off in Settings (on by default).
- Alerts, each shown once and re-armed when the state changes. They show in the app's own small popup
  above the tray, which closes after 10 seconds or when you click it. "Battery low" also closes when
  you plug in, and "Battery charged" when you unplug. It is not a Windows notification, so Do Not
  Disturb does not hide it:
  - Battery low - when on battery and at or below the low battery level.
  - Battery charged - when plugged in and charged to 90% (configurable, 50-100%), to help
    the battery last longer.
  - Battery level - at every 10% step (100, 90 ... 10), once per step (optional, on by default). A step
    that is skipped, or passed while the PC sleeps, is told too.
  - Battery level jumped - when the level changes by more than 2% between two checks, for example "52% to 40%" (optional, on by default).
    The low and charged alerts win when they show at the same time.
- Font, font size and bold are configurable. Long numbers such as "100" shrink to fit.
- Hover the icon for details, e.g. `Battery: 64% - 3 h 12 min left (Health: 80%)` or
  `Battery: 96% - plugged in, not charging (Health: 80%)`. Health is how much a full charge
  holds now, compared to when the battery was new. It is read once, when the app starts.
- Profiles, in the tray menu under **Profiles**. Each sets the brightness of the built-in screen
  and, if you want, the Windows power plan (Balanced, High performance, ...):
  - **Plugged in** (85%) and **On battery** (60%) are always there. The app applies the right one
    when it starts and each time you plug in or unplug the charger. You can change them, but not
    rename or delete them.
  - Add your own with **New Profile...**. They are applied only when you click them, and stay
    until the charger is plugged in or unplugged, or the app starts again.
  - Change a profile, or delete your own, with **Edit (name)...**. Most external monitors are not supported.
- Add or remove Windows power plans in Settings: **Ultimate Performance** (or **High performance**
  if the PC does not allow Ultimate), **Power saver** and **Quiet** (a copy of Balanced with turbo
  boost off, for a cooler and quieter PC). Only plans that the PC allows are shown. To find out, the
  app adds a missing plan for a moment and removes it again when Settings first opens. Removing a
  plan also removes changes you made to it. Balanced always stays.
- **Export Settings...** and **Import Settings...** in the tray menu save everything to one JSON file
  and bring it back, also on another PC: all settings, all profiles, Start with Windows, and the
  Windows power plans with their own settings. An import adds missing power plans and keeps plans
  that are not in the file. Power settings that the PC does not have are skipped.
- Start with Windows (optional, off by default).
- Sharp at any display scale (tested at 250%), including the Settings window.

## Usage

- **Double-click** the tray icon to open Settings.
- **Click** the tray icon (left or right) for Profiles, Settings, Export and Import,
  Start with Windows, and Exit.

Tip: Windows may hide new tray icons behind the `^` arrow. Drag the icon onto the taskbar to
keep it always visible.

## What this app does not do

- No network access of any kind. Nothing is sent anywhere, ever.
- No telemetry, analytics, or update checks.

## Data and privacy

All data stays on your machine, under your own user account:

- Settings: `%APPDATA%\BatteryTray\settings.json`, plain JSON, human-readable. Delete it to go
  back to the defaults.
- "Start with Windows" writes one value under
  `HKEY_CURRENT_USER\Software\Microsoft\Windows\CurrentVersion\Run`. No admin rights are used
  or required, and the app writes nothing to `HKEY_LOCAL_MACHINE` itself (Windows keeps its power
  plans there). The app never registers itself
  on its own - only the menu item, an explicit Save in Settings, or an import changes it.
- An export file is written only where you choose. It is plain JSON and is not encrypted.

## Building

Requires the .NET 8 SDK, 8.0.400 or later (`dotnet --version` should report 8.x). `global.json` makes
the build use it even when a newer SDK is also installed.

- `build.bat` (or `build.ps1`) - stops any running instance, cleans, then publishes a slim,
  framework-dependent, single-file production exe to `publish\BatteryTray.exe`.
  "Framework-dependent" means it needs the .NET 8 Desktop Runtime already on the machine that
  runs it - that's what keeps it small (about 300 KB) instead of bundling the whole runtime.
- `run.bat` (or `run.ps1`) - stops any already-running instance, cleans, then runs the app
  straight from source in dev mode (`dotnet run`, Debug config).

## Project layout

```
BatteryTray/             the app (WinForms, .NET 8)
  Program.cs              entry point, single-instance guard
  TrayContext.cs          tray icon, refresh timer, alerts
  TrayMenu.cs             tray menu (native Windows menu, DPI-aware)
  AlertPopup.cs           small popup for the alerts, closes by itself
  StepTracker.cs          finds out when a 10% step is reached or passed
  FullTextOverlay.cs      big "Battery Full!" text shown above the tray area
  BatteryHealth.cs        reads battery health from the battery driver
  IconRenderer.cs         draws the number / plug / background into the icon
  ScreenBrightness.cs     reads and sets the screen brightness (display driver)
  PowerPlans.cs           lists and switches the Windows power plans
  OptionalPlan.cs         adds and removes the extra power plans
  SettingsBackup.cs       export and import of everything, as one JSON file
  PlanBackup.cs           reads and restores one power plan for the export file
  PresetForm.cs           window to add or edit a profile
  AppSettings.cs          settings model, load/save as JSON
  SettingsForm.cs         Settings window (built in code, DPI-aware)
  ColorSwatchButton.cs    color picker button used in Settings
  StartupManager.cs       Start with Windows (HKCU Run key)
  app.ico                 exe and window icon
tools/
  make-icon.ps1           regenerates BatteryTray/app.ico from code
```

## License

MIT - see [LICENSE](LICENSE).
