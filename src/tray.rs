//! Owns the tray icon, the refresh timer and the tray menu, and runs the app.
use crate::{
    alerts::{self, AlertTracker, BatteryState, CHARGED_TITLE, LOW_TITLE},
    backup, brightness,
    color::color_for,
    health,
    log::log,
    menu::{self, Item},
    overlay::Overlay,
    popup::Popup,
    power, power_plans,
    preset_form::{self, Outcome},
    render::{self, Bitmap},
    settings::{self, AppSettings, Preset, PresetId},
    settings_form, startup,
    win::{self, APP_TITLE, guard, message_box, warn, wide},
};
use std::{
    cell::{Cell, OnceCell, RefCell},
    path::PathBuf,
    ptr::{null, null_mut},
    rc::Rc,
    time::Instant,
};
use windows_sys::Win32::{
    Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, LRESULT, WPARAM},
    Globalization::{CompareStringEx, NORM_IGNORECASE},
    Media::Audio::{PlaySoundW, SND_ASYNC, SND_FILENAME, SND_LOOP, SND_NODEFAULT},
    System::{Diagnostics::Debug::MessageBeep, Threading::CreateMutexW},
    UI::{
        Controls::Dialogs::*, Input::KeyboardAndMouse::GetActiveWindow, Shell::*,
        WindowsAndMessaging::*,
    },
};

const CLASS: &str = "BatteryTrayMain";
const WM_TRAY: u32 = WM_APP + 1;
const REFRESH_TIMER: usize = 1;
const BLINK_TIMER: usize = 2;
const BLINK_MS: u32 = 600;
/// Some screens only have steps of 10%, so the real level can differ a little from the preset.
const BRIGHTNESS_TOLERANCE: i32 = 5;

#[derive(Clone, Copy)]
enum Action {
    Apply(PresetId),
    NewPreset,
    Edit(PresetId),
    Settings,
    Export,
    Import,
    ToggleStartup,
    Exit,
}

/// Windows can call back into the app during almost any call, so nothing here stays borrowed
/// while a window, message or menu is shown.
struct App {
    hwnd: HWND,
    /// Explorer sends this when the taskbar was made again, for example after a crash.
    taskbar_created: u32,
    started: Instant,
    /// Read once at app start: battery health changes over weeks, not minutes.
    health: Option<i32>,
    settings: RefCell<AppSettings>,
    tracker: RefCell<AlertTracker>,
    icon: Cell<HICON>,
    blank_icon: Cell<(HICON, i32)>,
    last_drawn: RefCell<Option<(Option<String>, BatteryState)>>,
    tooltip: RefCell<String>,
    blinking: Cell<bool>,
    blink_hidden: Cell<bool>,
    sound_on: Cell<bool>,
    overlay: OnceCell<Overlay>,
    popup: OnceCell<Popup>,
    active_preset: Cell<Option<PresetId>>,
    /// None until the first check.
    on_battery: Cell<Option<bool>>,
    /// An export or import window is open.
    backup_open: Cell<bool>,
    is_second_click: Cell<bool>,
}

thread_local! {
    static APP: RefCell<Option<Rc<App>>> = const { RefCell::new(None) };
}

fn app() -> Option<Rc<App>> {
    APP.with_borrow(Clone::clone)
}

pub fn current_settings() -> AppSettings {
    app()
        .map(|a| a.settings.borrow().clone())
        .unwrap_or_default()
}

pub fn use_settings(settings: AppSettings) {
    if let Some(app) = app() {
        app.use_settings(settings);
    }
}

pub fn run() {
    // Only one copy of the app may run at a time. The C# version uses the same name.
    let test = if settings::test_folder().is_some() {
        ".Test"
    } else {
        ""
    };
    let name = wide(&format!(r"Local\BatteryTray.SingleInstance{test}"));
    unsafe {
        let mutex = CreateMutexW(null(), 1, name.as_ptr());
        if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return;
        }
    }

    std::panic::set_hook(Box::new(|info| log(&format!("Error: {info}"))));
    log("Started");
    render::start();
    win::register_class(CLASS, Some(window_proc), 0, IDC_ARROW, null_mut());
    // A normal (hidden) window, because Windows sends power and display changes only to those.
    let hwnd = win::create_window(WS_EX_TOOLWINDOW, CLASS, APP_TITLE, WS_POPUP, null_mut(), 0);
    let app = Rc::new(App {
        hwnd,
        taskbar_created: unsafe { RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()) },
        started: Instant::now(),
        health: health::read_percent(),
        settings: RefCell::new(AppSettings::load()),
        tracker: RefCell::default(),
        icon: Cell::new(null_mut()),
        blank_icon: Cell::new((null_mut(), 0)),
        last_drawn: RefCell::default(),
        tooltip: RefCell::default(),
        blinking: Cell::new(false),
        blink_hidden: Cell::new(false),
        sound_on: Cell::new(false),
        overlay: OnceCell::new(),
        popup: OnceCell::new(),
        active_preset: Cell::new(None),
        on_battery: Cell::new(None),
        backup_open: Cell::new(false),
        is_second_click: Cell::new(false),
    });
    APP.set(Some(app.clone()));
    app.start_timer();
    guard((), || app.update_icon(true));

    let mut msg = MSG::default();
    while unsafe { GetMessageW(&mut msg, null_mut(), 0, 0) } > 0 {
        dispatch(&msg);
    }

    settings_form::close();
    app.set_charged_sound(false);
    app.notify(NIM_DELETE, null_mut());
    APP.set(None);
    log("Exited");
}

/// Handles one message, with the Tab, Enter and Esc keys for the open windows.
pub fn dispatch(msg: &MSG) {
    unsafe {
        for window in [preset_form::window(), settings_form::window()]
            .into_iter()
            .flatten()
        {
            if IsDialogMessageW(window, msg) != 0 {
                return;
            }
        }
        TranslateMessage(msg);
        DispatchMessageW(msg);
    }
}

impl App {
    fn start_timer(&self) {
        let ms = self.settings.borrow().update_interval_seconds as u32 * 1000;
        unsafe { SetTimer(self.hwnd, REFRESH_TIMER, ms, None) };
    }

    fn use_settings(&self, settings: AppSettings) {
        self.settings.replace(settings);
        self.start_timer();
        self.update_icon(true);
    }

    // ---- Icon and alerts ----------------------------------------------------------------

    fn update_icon(&self, force: bool) {
        let (reading, on_battery) = power::read();
        self.auto_apply_preset(on_battery);
        let s = self.settings.borrow().clone();
        let state = reading.state(&s);
        let charged = self.tracker.borrow_mut().update_charged(&reading, &s);

        // The user did what the open alert asked for: plugged in when low, or unplugged when charged.
        if let Some(popup) = self.popup.get().filter(|_| reading.percent.is_some()) {
            popup.hide_if_title(if reading.plugged_in {
                LOW_TITLE
            } else {
                CHARGED_TITLE
            });
        }
        let new_alerts = self
            .tracker
            .borrow_mut()
            .check(&reading, &s, self.started.elapsed());

        let show_full_text = charged && s.full_text_enabled;
        self.set_blinking(show_full_text);
        self.set_charged_sound(charged && s.charged_sound_enabled);
        if show_full_text {
            self.overlay
                .get_or_init(Overlay::new)
                .show_above_tray(color_for(BatteryState::Full, &s));
        } else if let Some(overlay) = self.overlay.get() {
            overlay.hide();
        }

        let above = self.overlay.get().and_then(Overlay::visible_top);
        if let Some((alert, warning)) = alerts::combine(new_alerts) {
            let stripe = alert.color.map(|c| color_for(c, &s));
            self.popup
                .get_or_init(Popup::new)
                .show(&alert.title, &alert.message, stripe, above);
            unsafe {
                MessageBeep(if warning {
                    MB_ICONWARNING
                } else {
                    MB_ICONINFORMATION
                })
            };
        } else if let Some(popup) = self.popup.get() {
            popup.place_above_tray(above);
        }

        let tooltip = reading.tooltip(self.health);
        let new_tooltip = *self.tooltip.borrow() != tooltip;
        self.tooltip.replace(tooltip);

        let drawn = Some((reading.icon_text(&s), state));
        if force || *self.last_drawn.borrow() != drawn {
            let text = reading.icon_text(&s);
            let icon =
                render::render_bitmap(text.as_deref(), state, &s, win::small_icon_size()).to_icon();
            self.last_drawn.replace(drawn);
            self.blink_hidden.set(false);
            self.show_icon(icon);
            unsafe { DestroyIcon(self.icon.replace(icon)) };
        } else if new_tooltip {
            self.show_icon(self.visible_icon());
        }
    }

    fn visible_icon(&self) -> HICON {
        if self.blink_hidden.get() {
            self.blank_icon.get().0
        } else {
            self.icon.get()
        }
    }

    /// Changes the tray icon, or adds it when the taskbar does not have it (yet).
    fn show_icon(&self, icon: HICON) {
        if !self.notify(NIM_MODIFY, icon) {
            self.notify(NIM_ADD, icon);
        }
    }

    fn notify(&self, message: NOTIFY_ICON_MESSAGE, icon: HICON) -> bool {
        let mut data: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
        data.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
        data.hWnd = self.hwnd;
        data.uID = 1;
        data.uFlags = NIF_MESSAGE | NIF_ICON | NIF_TIP;
        data.uCallbackMessage = WM_TRAY;
        data.hIcon = icon;
        // One less than the buffer, for the zero at the end.
        for (to, from) in data.szTip[..127]
            .iter_mut()
            .zip(self.tooltip.borrow().encode_utf16())
        {
            *to = from;
        }
        unsafe { Shell_NotifyIconW(message, &data) != 0 }
    }

    /// While charged, the icon and the "Battery Full!" text blink so they are easy to notice.
    fn set_blinking(&self, on: bool) {
        if self.blinking.replace(on) == on {
            return;
        }
        if on {
            unsafe { SetTimer(self.hwnd, BLINK_TIMER, BLINK_MS, None) };
            return;
        }
        unsafe { KillTimer(self.hwnd, BLINK_TIMER) };
        if self.blink_hidden.replace(false) {
            self.show_icon(self.icon.get());
        }
        if let Some(overlay) = self.overlay.get() {
            overlay.set_blink_on(true);
        }
    }

    /// Switches between the normal icon and an empty one.
    fn on_blink_tick(&self) {
        let size = win::small_icon_size();
        if self.blank_icon.get().1 != size {
            let (old, _) = self
                .blank_icon
                .replace((Bitmap::new(size, size).to_icon(), size));
            unsafe { DestroyIcon(old) };
        }
        let hidden = !self.blink_hidden.get();
        self.blink_hidden.set(hidden);
        self.show_icon(self.visible_icon());
        // The big text blinks together with the icon, and stays above other windows.
        if let Some(overlay) = self.overlay.get() {
            overlay.set_blink_on(!hidden);
            overlay.keep_on_top();
        }
    }

    /// Plays the Windows alarm sound over and over while charged, and stops it otherwise. It plays
    /// the file directly, so it also works when the Windows sound scheme is "No Sounds".
    fn set_charged_sound(&self, on: bool) {
        if self.sound_on.replace(on) == on {
            return;
        }
        unsafe {
            if !on {
                PlaySoundW(null(), null_mut(), 0);
                return;
            }
            let windows = PathBuf::from(
                std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()),
            );
            let file = wide(&windows.join(r"Media\Alarm05.wav").to_string_lossy());
            PlaySoundW(
                file.as_ptr(),
                null_mut(),
                SND_FILENAME | SND_ASYNC | SND_LOOP | SND_NODEFAULT,
            );
        }
    }

    // ---- Profiles -----------------------------------------------------------------------

    /// Applies the "Plugged in" or "On battery" preset at app start and each time the charger is
    /// plugged in or unplugged. No message if something cannot be set.
    fn auto_apply_preset(&self, on_battery: Option<bool>) {
        // Windows can say "unknown" for a moment, for example after sleep. That is not a change.
        let on_battery = on_battery.or(self.on_battery.get()).unwrap_or(false);
        if self.on_battery.replace(Some(on_battery)) == Some(on_battery) {
            return;
        }
        let s = self.settings.borrow().clone();
        let _ = self.try_apply_preset(if on_battery {
            &s.on_battery_preset
        } else {
            &s.plugged_in_preset
        });
    }

    /// Applies as much as possible. The error says what went wrong.
    fn try_apply_preset(&self, preset: &Preset) -> Result<(), &'static str> {
        let plan_set = preset
            .power_plan
            .is_none_or(|plan| power_plans::try_set(plan, Some(preset.percent)));
        // After the plan: the brightness belongs to the plan that is active.
        let brightness_set = brightness::try_set(preset.percent);
        self.active_preset
            .set((plan_set && brightness_set).then_some(preset.id));
        if !plan_set {
            Err(
                "Windows cannot switch to the power plan of this profile. Edit the profile to pick another plan.",
            )
        } else if !brightness_set {
            Err("Windows cannot change the brightness of this screen.")
        } else {
            Ok(())
        }
    }

    fn apply_preset(&self, id: PresetId) {
        let preset = self.settings.borrow().preset(id).cloned();
        if let Some(Err(problem)) = preset.map(|p| self.try_apply_preset(&p)) {
            warn(problem);
        }
    }

    fn new_preset(&self) {
        let percent = brightness::read()
            .filter(|&now| now >= settings::MIN_BRIGHTNESS)
            .unwrap_or(50);
        let mut preset = Preset {
            percent,
            ..Preset::default()
        };
        if let Outcome::Save {
            name,
            percent,
            power_plan,
        } = self.show_preset_form("New Profile", &preset, true, false)
        {
            (preset.name, preset.percent, preset.power_plan) = (name, percent, power_plan);
            self.settings.borrow_mut().custom_presets.push(preset);
            self.save_presets();
        }
    }

    fn edit_preset(&self, id: PresetId) {
        let s = self.settings.borrow().clone();
        let Some(preset) = s.preset(id) else { return };
        let is_custom = s.custom_presets.iter().any(|p| p.id == id);
        match self.show_preset_form("Edit Profile", preset, is_custom, is_custom) {
            Outcome::Cancel => {}
            Outcome::Delete => {
                self.settings
                    .borrow_mut()
                    .custom_presets
                    .retain(|p| p.id != id);
                self.save_presets();
            }
            Outcome::Save {
                name,
                percent,
                power_plan,
            } => {
                if let Some(p) = self
                    .settings
                    .borrow_mut()
                    .presets_mut()
                    .find(|p| p.id == id)
                {
                    (p.name, p.percent, p.power_plan) = (name, percent, power_plan);
                }
                self.save_presets();
                // Show the new value at once, but only when this preset is the one in use.
                if self.active_preset.get() == Some(id) {
                    self.apply_preset(id);
                }
            }
        }
    }

    fn show_preset_form(
        &self,
        title: &str,
        preset: &Preset,
        can_rename: bool,
        can_delete: bool,
    ) -> Outcome {
        // The tray menu still works while the window is open; allow only one window.
        if let Some(open) = preset_form::window() {
            crate::ui::activate(open);
            return Outcome::Cancel;
        }
        if self.backup_open.get() {
            return Outcome::Cancel;
        }
        preset_form::show(
            title,
            preset,
            can_rename,
            can_delete,
            settings_form::window(),
        )
    }

    fn save_presets(&self) {
        let result = self.settings.borrow().save();
        if let Err(e) = result {
            warn(&format!("Could not save the profiles.\n\n{e}"));
        }
    }

    // ---- Menu ---------------------------------------------------------------------------

    fn show_menu(&self) {
        let items = [
            Item::Submenu("Profiles".into(), self.profile_items()),
            Item::Separator,
            Item::default("Settings...", Action::Settings), // Also what a double-click does.
            Item::new("Export Settings...", Action::Export),
            Item::new("Import Settings...", Action::Import),
            Item::checked(
                "Start with Windows",
                Action::ToggleStartup,
                startup::is_enabled(),
            ),
            Item::Separator,
            Item::new("Exit", Action::Exit),
        ];
        match menu::show(self.hwnd, &items) {
            None => {}
            Some(Action::Apply(id)) => self.apply_preset(id),
            Some(Action::NewPreset) => self.new_preset(),
            Some(Action::Edit(id)) => self.edit_preset(id),
            Some(Action::Settings) => self.show_settings(),
            Some(Action::Export) => self.run_backup(Self::export_settings),
            Some(Action::Import) => self.run_backup(Self::import_settings),
            Some(Action::ToggleStartup) => {
                if let Err(e) = startup::set_enabled(!startup::is_enabled()) {
                    warn(&format!("Could not change the startup setting.\n\n{e}"));
                }
            }
            Some(Action::Exit) => unsafe { PostQuitMessage(0) },
        }
    }

    fn profile_items(&self) -> Vec<Item<Action>> {
        let s = self.settings.borrow().clone();
        // The two automatic presets are always first; the user's own are in alphabetical order.
        let automatic = [&s.plugged_in_preset, &s.on_battery_preset];
        let mut custom: Vec<_> = s.custom_presets.iter().collect();
        custom.sort_by(|a, b| compare_names(&a.name, &b.name));

        // No check mark after the user changed the brightness or plan in another way (keys, Windows settings).
        let active = self
            .active_preset
            .get()
            .and_then(|id| s.preset(id))
            .filter(|p| {
                brightness::read()
                    .is_some_and(|now| (now - p.percent).abs() <= BRIGHTNESS_TOLERANCE)
                    && (p.power_plan.is_none() || p.power_plan == power_plans::read_active())
            });
        let apply = |p: &&Preset| {
            let checked = active.is_some_and(|a| a.id == p.id);
            Item::checked(
                format!("{} ({}%)", p.name, p.percent),
                Action::Apply(p.id),
                checked,
            )
        };

        let mut items: Vec<_> = automatic.iter().map(apply).collect();
        items.push(Item::Separator);
        if !custom.is_empty() {
            items.extend(custom.iter().map(apply));
            items.push(Item::Separator);
        }
        items.push(Item::new("New Profile...", Action::NewPreset));
        // Not in a third menu level: near the screen edge it would open on top of the main menu.
        let edit = |p: &&Preset| Item::new(format!("Edit {}...", p.name), Action::Edit(p.id));
        items.extend(automatic.iter().chain(&custom).map(edit));
        items
    }

    fn show_settings(&self) {
        if !self.backup_open.get() {
            settings_form::show(&current_settings());
        }
    }

    fn on_tray_mouse(&self, event: u32) {
        match event {
            WM_LBUTTONDBLCLK | WM_RBUTTONDBLCLK | WM_MBUTTONDBLCLK => {
                // The second click of a double-click must not open the menu again over the Settings window.
                self.is_second_click.set(true);
                menu::close(); // The first click opened it.
                self.show_settings();
            }
            WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => self.is_second_click.set(false),
            WM_LBUTTONUP | WM_RBUTTONUP if !self.is_second_click.get() => self.show_menu(),
            _ => {}
        }
    }

    // ---- Export and import --------------------------------------------------------------

    /// Runs an export or import, one at a time: the tray menu still works while a window is open.
    fn run_backup(&self, action: fn(&Self) -> Result<(), String>) {
        if let Some(open) = preset_form::window() {
            crate::ui::activate(open); // Finish editing the profile first; an import would replace it.
            return;
        }
        if self.backup_open.replace(true) {
            return;
        }
        let result = guard(Ok(()), || action(self));
        if let Err(e) = result {
            warn(&format!("The export or import did not work.\n\n{e}"));
        }
        self.backup_open.set(false);
    }

    fn export_settings(&self) -> Result<(), String> {
        let t = win::local_time();
        let name = format!(
            "BatteryTray-settings-{:04}-{:02}-{:02}.json",
            t.wYear, t.wMonth, t.wDay
        );
        let Some(path) = pick_file("Export Settings", &name, true) else {
            return Ok(());
        };
        backup::export(&path, &current_settings()).map_err(|e| e.to_string())?;
        message_box(
            "Settings, profiles and power plans are exported.",
            APP_TITLE,
            MB_ICONINFORMATION,
        );
        Ok(())
    }

    fn import_settings(&self) -> Result<(), String> {
        let Some(path) = pick_file("Import Settings", "", false) else {
            return Ok(());
        };
        let mut backup = backup::read(&path)?;
        let names: Vec<_> = backup
            .power_plans
            .iter()
            .map(|p| p.display_name())
            .collect();
        let question = format!(
            "This replaces your settings and all profiles, and changes these Windows power plans to how they were \
             when exported:\n\n{}\n\nOther power plans are kept. Continue?",
            names.join("\n")
        );
        if message_box(
            &question,
            APP_TITLE,
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2,
        ) != IDYES
        {
            return Ok(());
        }

        // It shows the old settings, and a Save there would bring them back.
        settings_form::close();
        let problems = backup.apply().map_err(|e| e.to_string())?;
        self.active_preset.set(None);
        self.on_battery.set(None); // Apply the profile for "plugged in" or "on battery", as at app start.
        self.use_settings(backup.settings);
        if problems.is_empty() {
            message_box("Everything is imported.", APP_TITLE, MB_ICONINFORMATION);
        } else {
            warn(&format!("Imported, except for:\n\n{}", problems.join("\n")));
        }
        Ok(())
    }
}

/// Alphabetical in the language of the user; capital letters do not matter.
fn compare_names(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (wide(a), wide(b));
    // The result is 1, 2 or 3 for less, equal and greater.
    let result = unsafe {
        CompareStringEx(
            null(),
            NORM_IGNORECASE,
            a.as_ptr(),
            -1,
            b.as_ptr(),
            -1,
            null(),
            null(),
            0,
        )
    };
    (result as i32).cmp(&2)
}

/// Asks for a .json file to save or open.
fn pick_file(title: &str, name: &str, save: bool) -> Option<PathBuf> {
    let mut path = vec![0u16; 32_768];
    path[..name.len()].copy_from_slice(&wide(name)[..name.len()]);
    let filter = wide("Battery Tray settings (*.json)\0*.json\0");
    let (title, extension) = (wide(title), wide("json"));
    let mut dialog: OPENFILENAMEW = unsafe { std::mem::zeroed() };
    dialog.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    dialog.hwndOwner = unsafe { GetActiveWindow() };
    dialog.lpstrFilter = filter.as_ptr();
    dialog.lpstrFile = path.as_mut_ptr();
    dialog.nMaxFile = path.len() as u32;
    dialog.lpstrTitle = title.as_ptr();
    dialog.lpstrDefExt = extension.as_ptr();
    dialog.Flags = OFN_EXPLORER | OFN_HIDEREADONLY | OFN_NOCHANGEDIR | OFN_PATHMUSTEXIST;
    let picked = unsafe {
        if save {
            dialog.Flags |= OFN_OVERWRITEPROMPT;
            GetSaveFileNameW(&mut dialog)
        } else {
            dialog.Flags |= OFN_FILEMUSTEXIST;
            GetOpenFileNameW(&mut dialog)
        }
    };
    use std::os::windows::ffi::OsStringExt;
    let length = path.iter().position(|&c| c == 0)?;
    (picked != 0).then(|| std::ffi::OsString::from_wide(&path[..length]).into())
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    guard(0, || {
        let default = || unsafe { DefWindowProcW(hwnd, msg, wp, lp) };
        let Some(app) = app() else {
            return default();
        };
        match msg {
            WM_TRAY => app.on_tray_mouse(lp as u32),
            WM_TIMER if wp == REFRESH_TIMER => app.update_icon(false),
            WM_TIMER if wp == BLINK_TIMER => app.on_blink_tick(),
            WM_POWERBROADCAST => {
                if matches!(
                    wp as u32,
                    PBT_APMRESUMESUSPEND | PBT_APMRESUMECRITICAL | PBT_APMRESUMESTANDBY
                ) {
                    app.tracker.borrow_mut().on_resume();
                }
                app.update_icon(true);
                return 1;
            }
            // The size, colors or place of the taskbar can be different now.
            WM_DISPLAYCHANGE | WM_SETTINGCHANGE | WM_THEMECHANGED | WM_SYSCOLORCHANGE => {
                app.update_icon(true);
                return default();
            }
            WM_CLOSE => unsafe { PostQuitMessage(0) },
            _ if msg == app.taskbar_created => app.update_icon(true),
            _ => return default(),
        }
        0
    })
}
