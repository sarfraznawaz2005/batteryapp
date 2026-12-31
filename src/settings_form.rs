//! Settings window. Shows the settings, and saves them with the Save button.
use crate::{
    alerts::BatteryState,
    color::{Color, parse_color},
    optional_plan::{self, OptionalPlan},
    render::{Graphics, installed_fonts, render_bitmap},
    settings::AppSettings,
    startup, tray,
    ui::{self, Control, Font, Group, IntField, Kind, Layout, full, row},
    win::{self, guard, scale, wide},
};
use std::{
    cell::{Cell, RefCell},
    ptr::null_mut,
    rc::Rc,
};
use windows_sys::Win32::{
    Foundation::{ERROR_SUCCESS, HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::*,
    System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_DWORD, RegGetValueW},
    UI::{
        Controls::{Dialogs::*, *},
        Input::KeyboardAndMouse::{IsWindowEnabled, SetFocus},
        WindowsAndMessaging::*,
    },
};

const CLASS: &str = "BatteryTraySettings";
const TITLE: &str = "Battery Tray Settings";
const DEFAULT_FONT: &str = "Segoe UI";
const ID_FONT: i32 = 100;
const ID_FONT_SIZE: i32 = 101;
const ID_CHECK: i32 = 102;
const ID_THRESHOLD: i32 = 103;
const ID_NUMBER: i32 = 104;
const ID_PREVIEW: i32 = 105;
/// The color buttons have this id plus their position.
const ID_SWATCH: i32 = 200;
const FONT_SIZE_RANGE: (f32, f32) = (6.0, 64.0);

/// The positions of the colors in `Form::swatches`.
const CHARGING: usize = 0;
const NOT_CHARGING: usize = 1;
const LOW: usize = 2;
const FULL: usize = 3;
const BACKGROUND_TEXT: usize = 4;

struct Form {
    hwnd: HWND,
    fonts: Vec<String>,
    font_combo: Control,
    font_size: Control,
    last_font_size: Cell<f32>,
    bold: Control,
    shrink: Control,
    swatches: [(Control, Cell<Color>); 5],
    use_background: Control,
    plug_when_full: Control,
    threshold: IntField,
    low_alert: Control,
    charge_alert: Control,
    charge_percent: IntField,
    full_text: Control,
    charged_sound: Control,
    step_alert: Control,
    jump_alert: Control,
    trend_alert: Control,
    trend_minutes: IntField,
    interval: IntField,
    startup: Control,
    /// One check box for each plan that this PC supports. Checked = in the Windows list.
    plans: Vec<(&'static OptionalPlan, Control)>,
    preview: Control,
    layout: Layout,
    font: RefCell<Option<Font>>,
}

thread_local! {
    static FORM: RefCell<Option<Rc<Form>>> = const { RefCell::new(None) };
}

fn current() -> Option<Rc<Form>> {
    FORM.with_borrow(Clone::clone)
}

pub fn window() -> Option<HWND> {
    current().map(|f| f.hwnd)
}

pub fn close() {
    if let Some(hwnd) = window() {
        unsafe { DestroyWindow(hwnd) };
    }
}

/// Opens the window, or brings it to the front when it is open.
pub fn show(settings: &AppSettings) {
    if let Some(hwnd) = window() {
        return ui::activate(hwnd);
    }
    let form = Rc::new(build(settings));
    FORM.set(Some(form.clone()));
    form.update_enabled();
    form.update_layout(None);
    ui::show_dialog(form.hwnd);
    // Start with focus on Save so no field shows as selected when the window opens.
    unsafe { SetFocus(form.layout.buttons[0].hwnd) };
}

fn build(s: &AppSettings) -> Form {
    let hwnd = ui::create_dialog(CLASS, TITLE, Some(window_proc), null_mut());
    ui::set_app_icon(hwnd);
    let caption = |text| Control::new(hwnd, Kind::Label, text, -1);
    let check = |text: &str, on: bool| {
        let c = Control::new(hwnd, Kind::CheckBox, text, ID_CHECK);
        c.set_checked(on);
        c
    };
    let swatch = |index: usize, value: &str, fallback| {
        let color = parse_color(value, fallback);
        (
            Control::new(
                hwnd,
                Kind::Swatch,
                &swatch_text(color),
                ID_SWATCH + index as i32,
            ),
            Cell::new(color),
        )
    };

    // The controls are made in the order of the Tab key.
    let fonts = installed_fonts();
    let font_combo = Control::new(hwnd, Kind::Combo(200), "", ID_FONT);
    font_combo.add_items(fonts.iter().map(String::as_str));
    let find = |name: &str| fonts.iter().position(|f| f == name);
    font_combo.select(
        find(&s.font_family)
            .or_else(|| find(DEFAULT_FONT))
            .unwrap_or(0),
    );
    let font_size = Control::decimal(hwnd, ID_FONT_SIZE);
    font_size.set_text(&format!("{:.1}", s.font_size_px));
    let bold = check("Bold", s.bold);
    let shrink = check("Shrink text to fit the icon", s.shrink_to_fit);
    let text = Group::framed(
        hwnd,
        "Text",
        vec![
            row(hwnd, "Font", vec![font_combo]),
            row(hwnd, "Size", vec![font_size, caption("px"), bold]),
            full(vec![shrink]),
        ],
    );

    let state_colors = [
        swatch(CHARGING, &s.charging_color, Color::GREEN),
        swatch(NOT_CHARGING, &s.on_battery_color, Color::BLACK),
        swatch(LOW, &s.low_color, Color::RED),
        swatch(FULL, &s.full_color, Color::ORANGE),
    ];
    let use_background = check("Use a colored background", s.use_background);
    let background_text = swatch(BACKGROUND_TEXT, &s.background_text_color, Color::WHITE);
    let plug_when_full = check(
        "Show a plug when full and plugged in",
        s.show_plug_when_full,
    );
    let [charging, not_charging, low, full_color] = state_colors;
    let colors = Group::framed(
        hwnd,
        "Colors",
        vec![
            row(hwnd, "Charging", vec![charging.0]),
            row(hwnd, "Not charging", vec![not_charging.0]),
            row(hwnd, "Low battery", vec![low.0]),
            row(hwnd, "Full", vec![full_color.0]),
            full(vec![use_background]),
            row(hwnd, "Text on background", vec![background_text.0]),
            full(vec![plug_when_full]),
        ],
    );

    let plans: Vec<_> = optional_plan::supported()
        .into_iter()
        .map(|p| (p, check(p.name, p.is_installed())))
        .collect();
    let mut left = vec![text, colors];
    if !plans.is_empty() {
        let rows = plans.iter().map(|(_, c)| full(vec![*c])).collect();
        left.push(Group::framed(hwnd, "Power plans to have in Windows", rows));
    }

    let threshold = IntField::new(hwnd, ID_THRESHOLD, (1, 99), s.low_threshold);
    let low_alert = check("Alert me when the battery is low", s.low_alert_enabled);
    let charge_alert = check("Alert me when charged to", s.charge_alert_enabled);
    let charge_percent = IntField::new(hwnd, ID_NUMBER, (50, 100), s.charge_alert_percent);
    let full_text = check(
        "Blink the icon and \"Battery Full!\" text at that level",
        s.full_text_enabled,
    );
    let charged_sound = check(
        "Play an alarm sound at that level until unplugged",
        s.charged_sound_enabled,
    );
    let step_alert = check(
        "Alert me at every 10% (100, 90 ... 10)",
        s.step_alert_enabled,
    );
    let jump_alert = check(
        "Alert me when the level jumps by more than 2%",
        s.jump_alert_enabled,
    );
    let trend_alert = check("Tell me how much changed, every", s.trend_alert_enabled);
    let trend_minutes = IntField::new(hwnd, ID_NUMBER + 10, (1, 240), s.trend_alert_minutes);
    let alerts = Group::framed(
        hwnd,
        "Low battery and alerts",
        vec![
            row(
                hwnd,
                "Low battery level",
                vec![threshold.control, caption("%")],
            ),
            full(vec![low_alert]),
            full(vec![charge_alert, charge_percent.control, caption("%")]),
            full(vec![full_text]),
            full(vec![charged_sound]),
            full(vec![step_alert]),
            full(vec![jump_alert]),
            full(vec![trend_alert, trend_minutes.control, caption("minutes")]),
        ],
    );

    let interval = IntField::new(hwnd, ID_NUMBER + 11, (1, 300), s.update_interval_seconds);
    let startup = check("Start with Windows", startup::is_enabled());
    let general = Group::framed(
        hwnd,
        "General",
        vec![
            row(
                hwnd,
                "Check every",
                vec![interval.control, caption("seconds")],
            ),
            full(vec![startup]),
        ],
    );

    let preview = Control::new(hwnd, Kind::Fixed(300, 76), "", ID_PREVIEW);
    let preview_group = Group::framed(hwnd, "Preview", vec![full(vec![preview])]);

    let buttons = vec![
        Control::new(hwnd, Kind::Button, "Save", IDOK),
        Control::new(hwnd, Kind::Button, "Cancel", IDCANCEL),
    ];
    Form {
        hwnd,
        fonts,
        font_combo,
        font_size,
        last_font_size: Cell::new(s.font_size_px),
        bold,
        shrink,
        swatches: [charging, not_charging, low, full_color, background_text],
        use_background,
        plug_when_full,
        threshold,
        low_alert,
        charge_alert,
        charge_percent,
        full_text,
        charged_sound,
        step_alert,
        jump_alert,
        trend_alert,
        trend_minutes,
        interval,
        startup,
        plans,
        preview,
        layout: Layout {
            columns: vec![left, vec![alerts, general, preview_group]],
            buttons,
        },
        font: RefCell::default(),
    }
}

/// The spaces at the start leave room for the color square.
fn swatch_text(color: Color) -> String {
    format!("       {}", color.to_hex())
}

impl Form {
    fn update_layout(&self, corner: Option<(i32, i32)>) {
        let (font, width, height) = self.layout.apply(self.hwnd, ui::window_dpi(self.hwnd));
        self.font.replace(Some(font));
        ui::fit_window(self.hwnd, (width, height), corner);
        unsafe { InvalidateRect(self.hwnd, null_mut(), 1) };
    }

    fn update_enabled(&self) {
        let background = self.use_background.is_checked();
        self.swatches[BACKGROUND_TEXT].0.set_enabled(background);
        // With a background the text is sized automatically to fill the box.
        self.font_size.set_enabled(!background);
        self.shrink.set_enabled(!background);
        // The level is used by the charged alert, the blinking text and the alarm sound.
        let uses_level = [&self.charge_alert, &self.full_text, &self.charged_sound]
            .iter()
            .any(|c| c.is_checked());
        self.charge_percent.control.set_enabled(uses_level);
        self.trend_minutes
            .control
            .set_enabled(self.trend_alert.is_checked());
    }

    fn font_size(&self) -> f32 {
        if let Ok(v) = self
            .font_size
            .text()
            .trim()
            .replace(',', ".")
            .parse::<f32>()
            && v.is_finite()
        {
            self.last_font_size
                .set(v.clamp(FONT_SIZE_RANGE.0, FONT_SIZE_RANGE.1));
        }
        self.last_font_size.get()
    }

    fn set_font_size(&self, value: f32) {
        self.font_size.set_text(&format!(
            "{:.1}",
            value.clamp(FONT_SIZE_RANGE.0, FONT_SIZE_RANGE.1)
        ));
    }

    /// The settings as shown now. The profiles are edited from the tray menu, not here, so they
    /// are taken from the settings in use.
    fn read_values(&self) -> AppSettings {
        let color = |index: usize| self.swatches[index].1.get().to_hex();
        let font = self.font_combo.selected().and_then(|i| self.fonts.get(i));
        AppSettings {
            font_family: font.cloned().unwrap_or_else(|| DEFAULT_FONT.into()),
            font_size_px: self.font_size(),
            bold: self.bold.is_checked(),
            shrink_to_fit: self.shrink.is_checked(),
            charging_color: color(CHARGING),
            on_battery_color: color(NOT_CHARGING),
            low_color: color(LOW),
            full_color: color(FULL),
            use_background: self.use_background.is_checked(),
            background_text_color: color(BACKGROUND_TEXT),
            show_plug_when_full: self.plug_when_full.is_checked(),
            low_threshold: self.threshold.value(),
            low_alert_enabled: self.low_alert.is_checked(),
            charge_alert_enabled: self.charge_alert.is_checked(),
            full_text_enabled: self.full_text.is_checked(),
            charged_sound_enabled: self.charged_sound.is_checked(),
            step_alert_enabled: self.step_alert.is_checked(),
            jump_alert_enabled: self.jump_alert.is_checked(),
            charge_alert_percent: self.charge_percent.value(),
            trend_alert_enabled: self.trend_alert.is_checked(),
            trend_alert_minutes: self.trend_minutes.value(),
            update_interval_seconds: self.interval.value(),
            ..tray::current_settings()
        }
    }

    fn save(&self) {
        let updated = self.read_values();
        let changed: Vec<_> = self
            .plans
            .iter()
            .filter(|(p, c)| c.is_checked() != p.is_installed())
            .collect();
        let removed = changed
            .iter()
            .filter(|(_, c)| !c.is_checked())
            .map(|(p, _)| *p);
        if !confirm_plan_removal(&updated, removed) {
            return;
        }
        let saved = updated.save().and_then(|()| {
            let on = self.startup.is_checked();
            if on != startup::is_enabled() {
                startup::set_enabled(on)
            } else {
                Ok(())
            }
        });
        if let Err(e) = saved {
            win::message_box(
                &format!("Could not save settings.\n\n{e}"),
                TITLE,
                MB_ICONWARNING,
            );
            return;
        }
        let change = |p: &OptionalPlan, c: &Control| {
            if c.is_checked() {
                p.try_add()
            } else {
                p.try_remove()
            }
        };
        let failed: Vec<_> = changed
            .iter()
            .filter(|(p, c)| !change(p, c))
            .map(|(p, _)| p.name)
            .collect();
        if !failed.is_empty() {
            let text = format!("Windows could not add or remove: {}", failed.join(", "));
            win::message_box(&text, TITLE, MB_ICONWARNING);
        }
        tray::use_settings(updated);
        close();
    }

    fn redraw_preview(&self) {
        unsafe { InvalidateRect(self.preview.hwnd, null_mut(), 0) };
    }

    fn pick_color(&self, index: usize) {
        let (button, color) = &self.swatches[index];
        thread_local!(static CUSTOM: Cell<[u32; 16]> = const { Cell::new([0xFF_FFFF; 16]) });
        let mut custom = CUSTOM.get();
        let mut dialog = CHOOSECOLORW {
            lStructSize: size_of::<CHOOSECOLORW>() as u32,
            hwndOwner: self.hwnd,
            rgbResult: color.get().colorref(),
            lpCustColors: custom.as_mut_ptr(),
            Flags: CC_RGBINIT | CC_FULLOPEN | CC_ANYCOLOR,
            ..Default::default()
        };
        let picked = unsafe { ChooseColorW(&mut dialog) } != 0;
        CUSTOM.set(custom);
        if picked {
            color.set(Color::from_colorref(dialog.rgbResult));
            button.set_text(&swatch_text(color.get()));
            self.redraw_preview();
        }
    }

    fn on_command(&self, id: i32, code: u32) {
        match (id, code) {
            (IDOK, _) => self.save(),
            (IDCANCEL, _) => close(),
            (ID_CHECK, BN_CLICKED) => {
                self.update_enabled();
                self.redraw_preview();
            }
            (ID_SWATCH.., BN_CLICKED) => self.pick_color((id - ID_SWATCH) as usize),
            (ID_FONT, CBN_SELCHANGE) | (ID_FONT_SIZE | ID_THRESHOLD, EN_CHANGE) => {
                self.redraw_preview()
            }
            (ID_FONT_SIZE, EN_KILLFOCUS) => self.set_font_size(self.font_size()),
            (_, EN_KILLFOCUS) => {
                for field in [
                    &self.threshold,
                    &self.charge_percent,
                    &self.trend_minutes,
                    &self.interval,
                ] {
                    field.tidy();
                }
            }
            _ => {}
        }
    }

    unsafe fn on_notify(&self, header: *const NMHDR) -> LRESULT {
        unsafe {
            let id = (*header).idFrom as i32;
            match (*header).code {
                UDN_DELTAPOS if id == ID_FONT_SIZE => {
                    let steps = (*header.cast::<NMUPDOWN>()).iDelta;
                    self.set_font_size(self.font_size() + steps as f32 * 0.5);
                    1 // The arrows themselves do not need to keep a position.
                }
                NM_CUSTOMDRAW if id >= ID_SWATCH => {
                    let draw = &*header.cast::<NMCUSTOMDRAW>();
                    if draw.dwDrawStage == CDDS_PREPAINT {
                        self.draw_swatch(draw.hdc, (id - ID_SWATCH) as usize);
                    }
                    CDRF_DODEFAULT as LRESULT
                }
                _ => 0,
            }
        }
    }

    /// The color square on a color button.
    fn draw_swatch(&self, dc: HDC, index: usize) {
        let Some((button, color)) = self.swatches.get(index) else {
            return;
        };
        let dpi = ui::window_dpi(self.hwnd);
        let mut r = RECT::default();
        let enabled = unsafe {
            GetClientRect(button.hwnd, &mut r);
            IsWindowEnabled(button.hwnd) != 0
        };
        let side = (r.bottom - scale(12, dpi)).max(8);
        let system = |index| Color::from_colorref(unsafe { GetSysColor(index) });
        let (fill, border) = if enabled {
            (color.get(), system(COLOR_BTNSHADOW))
        } else {
            (color.get().with_alpha(90), system(COLOR_3DLIGHT))
        };
        Graphics::from_dc(dc).draw_swatch(fill, border, scale(8, dpi), (r.bottom - side) / 2, side);
    }

    /// Shows the four icon states on a taskbar-colored strip.
    fn draw_preview(&self, target: HDC, r: RECT) {
        let s = self.read_values();
        let (back, caption) = if is_light_taskbar() {
            (Color::rgb(243, 243, 243), Color::rgb(96, 96, 96))
        } else {
            (Color::rgb(32, 32, 32), Color::rgb(200, 200, 200))
        };
        let threshold = s.low_threshold.to_string();
        let full = (!s.show_plug_when_full).then_some("100");
        let samples = [
            (Some("85"), BatteryState::Charging, "Charging"),
            (full, BatteryState::Full, "Full"),
            (Some("64"), BatteryState::OnBattery, "Not charging"),
            (Some(threshold.as_str()), BatteryState::Low, "Low"),
        ];
        let dpi = ui::window_dpi(self.hwnd);
        // Two times the real tray icon size, so details are easy to see.
        let size = scale(32, dpi);
        let top = scale(10, dpi);
        let cell = r.right / samples.len() as i32;
        unsafe {
            // Drawn in memory first, so that it does not flicker.
            let dc = CreateCompatibleDC(target);
            let buffer = CreateCompatibleBitmap(target, r.right, r.bottom);
            let old_bitmap = SelectObject(dc, buffer);
            let brush = CreateSolidBrush(back.colorref());
            FillRect(dc, &r, brush);
            DeleteObject(brush);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, caption.colorref());
            let font = self.font.borrow().as_ref().map_or(null_mut(), |f| f.0);
            let old_font = SelectObject(dc, font);
            for (i, (text, state, label)) in samples.into_iter().enumerate() {
                let left = i as i32 * cell;
                let icon = render_bitmap(text, state, &s, size);
                Graphics::from_dc(dc).draw_image(&icon, left + (cell - size) / 2, top);
                let label_top = top + size + scale(4, dpi);
                let mut area = RECT {
                    left,
                    top: label_top,
                    right: left + cell,
                    bottom: r.bottom,
                };
                let format = DT_CENTER | DT_SINGLELINE | DT_END_ELLIPSIS;
                DrawTextW(dc, wide(label).as_ptr(), -1, &mut area, format);
            }
            BitBlt(target, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
            SelectObject(dc, old_font);
            SelectObject(dc, old_bitmap);
            DeleteObject(buffer);
            DeleteDC(dc);
        }
    }
}

/// Asks first when a profile uses a plan that is about to be removed.
fn confirm_plan_removal(
    settings: &AppSettings,
    plans: impl Iterator<Item = &'static OptionalPlan>,
) -> bool {
    let mut used = Vec::new();
    for plan in plans {
        let ids = plan.installed_ids();
        let users = settings
            .presets()
            .filter(|p| p.power_plan.is_some_and(|id| ids.contains(&id)));
        used.extend(users.map(|p| format!("{} - used by the profile \"{}\"", plan.name, p.name)));
    }
    if used.is_empty() {
        return true;
    }
    let text = format!(
        "These power plans are in use:\n\n{}\n\nWithout the plan, the profile can only set the brightness. \
         Remove anyway?",
        used.join("\n")
    );
    win::message_box(&text, TITLE, MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES
}

fn is_light_taskbar() -> bool {
    let key = wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize");
    let name = wide("SystemUsesLightTheme");
    let (mut value, mut size) = (0u32, 4u32);
    let result = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            key.as_ptr(),
            name.as_ptr(),
            RRF_RT_REG_DWORD,
            null_mut(),
            (&raw mut value).cast(),
            &mut size,
        )
    };
    result == ERROR_SUCCESS && value != 0
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    guard(0, || unsafe {
        let Some(form) = current().filter(|f| f.hwnd == hwnd) else {
            return DefWindowProcW(hwnd, msg, wp, lp);
        };
        match msg {
            WM_COMMAND => form.on_command((wp & 0xFFFF) as i32, (wp >> 16 & 0xFFFF) as u32),
            WM_NOTIFY => return form.on_notify(lp as *const NMHDR),
            WM_DRAWITEM => {
                let item = &*(lp as *const DRAWITEMSTRUCT);
                form.draw_preview(item.hDC, item.rcItem);
                return 1;
            }
            WM_DPICHANGED => {
                let r = &*(lp as *const RECT);
                form.update_layout(Some((r.left, r.top)));
            }
            WM_CLOSE => close(),
            WM_DESTROY => FORM.set(None),
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    })
}
