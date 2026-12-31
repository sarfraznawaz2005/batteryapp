//! Helpers for the Settings and profile windows: controls and their layout, built in code.
//! All sizes are logical 96-DPI pixels, scaled for the monitor that the window is on.
use crate::win::{self, from_wide, instance, scale, wide};
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, POINT, RECT},
    Graphics::Gdi::*,
    UI::{
        Controls::*, HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::EnableWindow,
        WindowsAndMessaging::*,
    },
};

/// A font that is deleted when dropped.
pub struct Font(pub HFONT);

impl Font {
    /// Segoe UI in points.
    pub fn points(size: i32, bold: bool, dpi: i32) -> Self {
        let weight = if bold { FW_BOLD } else { FW_NORMAL } as i32;
        let height = -((size * dpi + 36) / 72);
        Font(unsafe {
            CreateFontW(
                height,
                0,
                0,
                0,
                weight,
                0,
                0,
                0,
                DEFAULT_CHARSET as u32,
                0,
                0,
                CLEARTYPE_QUALITY as u32,
                0,
                wide("Segoe UI").as_ptr(),
            )
        })
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        unsafe { DeleteObject(self.0) };
    }
}

/// The size of a text, not wider than `max_width` when the format has DT_WORDBREAK.
pub fn measure(text: &str, font: &Font, max_width: i32, format: DRAW_TEXT_FORMAT) -> (i32, i32) {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: max_width,
        bottom: 0,
    };
    unsafe {
        let dc = GetDC(null_mut());
        let old = SelectObject(dc, font.0);
        DrawTextW(dc, wide(text).as_ptr(), -1, &mut r, format | DT_CALCRECT);
        SelectObject(dc, old);
        ReleaseDC(null_mut(), dc);
    }
    (r.right, r.bottom)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Label,
    CheckBox,
    /// Width in logical pixels.
    Combo(i32),
    /// A number field with up and down arrows.
    Number,
    Edit(i32),
    Swatch,
    Button,
    Fixed(i32, i32),
}

/// One control. Number fields have their arrows as the second window.
#[derive(Clone, Copy)]
pub struct Control {
    pub hwnd: HWND,
    arrows: HWND,
    kind: Kind,
}

/// The unscaled width of a number field.
const NUMBER_WIDTH: i32 = 70;
const FIELD_HEIGHT: i32 = 23;
// Static control styles that windows-sys keeps in another module.
const SS_OWNERDRAW: u32 = 0x0D;
const SS_NOPREFIX: u32 = 0x80;

impl Control {
    pub fn new(parent: HWND, kind: Kind, text: &str, id: i32) -> Self {
        let tab = WS_TABSTOP | WS_GROUP;
        let (class, style, ex) = match kind {
            Kind::Label => ("STATIC", SS_NOPREFIX, 0),
            Kind::CheckBox => ("BUTTON", tab | BS_AUTOCHECKBOX as u32, 0),
            Kind::Combo(_) => ("COMBOBOX", tab | WS_VSCROLL | CBS_DROPDOWNLIST as u32, 0),
            Kind::Number | Kind::Edit(_) => ("EDIT", tab | ES_AUTOHSCROLL as u32, WS_EX_CLIENTEDGE),
            Kind::Swatch => ("BUTTON", tab | BS_LEFT as u32, 0),
            Kind::Button => (
                "BUTTON",
                tab | if id == IDOK {
                    BS_DEFPUSHBUTTON as u32
                } else {
                    0
                },
                0,
            ),
            Kind::Fixed(..) => ("STATIC", SS_OWNERDRAW, 0),
        };
        let hwnd = win::create_window(ex, class, text, WS_CHILD | WS_VISIBLE | style, parent, id);
        Control {
            hwnd,
            arrows: null_mut(),
            kind,
        }
    }

    /// A field for whole numbers.
    pub fn number(parent: HWND, id: i32, min: i32, max: i32) -> Self {
        Self::with_arrows(parent, id, min, max, UDS_SETBUDDYINT)
    }

    /// A field where the window itself handles the arrows (UDN_DELTAPOS), for steps of 0.5.
    pub fn decimal(parent: HWND, id: i32) -> Self {
        Self::with_arrows(parent, id, 0, 1000, 0)
    }

    fn with_arrows(parent: HWND, id: i32, min: i32, max: i32, extra: u32) -> Self {
        let mut c = Self::new(parent, Kind::Number, "", id);
        let style =
            WS_CHILD | WS_VISIBLE | UDS_ALIGNRIGHT | UDS_ARROWKEYS | UDS_NOTHOUSANDS | extra;
        c.arrows = win::create_window(0, "msctls_updown32", "", style, parent, id);
        unsafe {
            SendMessageW(c.arrows, UDM_SETBUDDY, c.hwnd as usize, 0);
            SendMessageW(c.arrows, UDM_SETRANGE32, min as usize, max as isize);
        }
        c
    }

    pub fn text(&self) -> String {
        let mut buffer = [0u16; 512];
        unsafe { GetWindowTextW(self.hwnd, buffer.as_mut_ptr(), buffer.len() as i32) };
        from_wide(&buffer)
    }

    pub fn set_text(&self, text: &str) {
        if self.text() != text {
            unsafe { SetWindowTextW(self.hwnd, wide(text).as_ptr()) };
        }
    }

    pub fn is_checked(&self) -> bool {
        unsafe { SendMessageW(self.hwnd, BM_GETCHECK, 0, 0) == BST_CHECKED as isize }
    }

    pub fn set_checked(&self, on: bool) {
        unsafe { SendMessageW(self.hwnd, BM_SETCHECK, usize::from(on), 0) };
    }

    pub fn set_enabled(&self, on: bool) {
        unsafe {
            EnableWindow(self.hwnd, on.into());
            if !self.arrows.is_null() {
                EnableWindow(self.arrows, on.into());
            }
        }
    }

    pub fn add_items<'a>(&self, items: impl IntoIterator<Item = &'a str>) {
        for item in items {
            unsafe { SendMessageW(self.hwnd, CB_ADDSTRING, 0, wide(item).as_ptr() as LPARAM) };
        }
    }

    pub fn select(&self, index: usize) {
        unsafe { SendMessageW(self.hwnd, CB_SETCURSEL, index, 0) };
    }

    pub fn selected(&self) -> Option<usize> {
        usize::try_from(unsafe { SendMessageW(self.hwnd, CB_GETCURSEL, 0, 0) }).ok()
    }

    fn size(&self, font: &Font, dpi: i32) -> (i32, i32) {
        let px = |v| scale(v, dpi);
        let text = || measure(&self.text(), font, 0, DT_SINGLELINE | DT_NOPREFIX);
        match self.kind {
            Kind::Label => text(),
            Kind::CheckBox => {
                let (w, h) = text();
                (w + px(21), h.max(px(15)) + px(4))
            }
            Kind::Combo(w) => {
                let mut r = RECT::default();
                unsafe { GetWindowRect(self.hwnd, &mut r) };
                (px(w), r.bottom - r.top) // The font decides the height.
            }
            Kind::Number => (px(NUMBER_WIDTH), px(FIELD_HEIGHT)),
            Kind::Edit(w) => (px(w), px(FIELD_HEIGHT)),
            Kind::Swatch => {
                let (w, h) = text();
                ((w + px(16)).max(px(110)), h + px(10))
            }
            Kind::Button => {
                let (w, h) = text();
                ((w + px(28)).max(px(88)), h + px(14))
            }
            Kind::Fixed(w, h) => (px(w), px(h)),
        }
    }

    fn place(&self, x: i32, y: i32, (w, h): (i32, i32), dpi: i32) {
        // For a combo box, the height is that of the open list.
        let h = if matches!(self.kind, Kind::Combo(_)) {
            h + scale(200, dpi)
        } else {
            h
        };
        unsafe {
            SetWindowPos(
                self.hwnd,
                null_mut(),
                x,
                y,
                w,
                h,
                SWP_NOZORDER | SWP_NOACTIVATE,
            );
            if !self.arrows.is_null() {
                SendMessageW(self.arrows, UDM_SETBUDDY, self.hwnd as usize, 0); // Moves the arrows along.
            }
        }
    }
}

/// A whole number field: keeps the last good value while the text is not a number.
pub struct IntField {
    pub control: Control,
    range: (i32, i32),
    last: Cell<i32>,
}

impl IntField {
    pub fn new(parent: HWND, id: i32, range: (i32, i32), value: i32) -> Self {
        let field = IntField {
            control: Control::number(parent, id, range.0, range.1),
            range,
            last: Cell::new(value.clamp(range.0, range.1)),
        };
        field.tidy();
        field
    }

    pub fn value(&self) -> i32 {
        if let Ok(v) = self.control.text().trim().parse::<i32>() {
            self.last.set(v.clamp(self.range.0, self.range.1));
        }
        self.last.get()
    }

    /// Shows the value that counts, when the user leaves the field.
    pub fn tidy(&self) {
        self.control.set_text(&self.value().to_string());
    }
}

/// One line in a group: a label with controls, or controls over the full width.
pub struct Row {
    label: Option<Control>,
    controls: Vec<Control>,
}

pub struct Group {
    frame: Option<HWND>,
    rows: Vec<Row>,
}

impl Group {
    /// A frame with a title.
    pub fn framed(parent: HWND, title: &str, rows: Vec<Row>) -> Self {
        let style = WS_CHILD | WS_VISIBLE | WS_GROUP | BS_GROUPBOX as u32;
        Group {
            frame: Some(win::create_window(0, "BUTTON", title, style, parent, -1)),
            rows,
        }
    }

    pub fn plain(rows: Vec<Row>) -> Self {
        Group { frame: None, rows }
    }
}

pub fn row(parent: HWND, label: &str, controls: Vec<Control>) -> Row {
    Row {
        label: Some(Control::new(parent, Kind::Label, label, -1)),
        controls,
    }
}

pub fn full(controls: Vec<Control>) -> Row {
    Row {
        label: None,
        controls,
    }
}

/// Everything in a window: columns of groups, with buttons at the bottom right.
pub struct Layout {
    pub columns: Vec<Vec<Group>>,
    pub buttons: Vec<Control>,
}

struct Measured {
    label_width: i32,
    row_heights: Vec<i32>,
    size: (i32, i32),
}

const PADDING: i32 = 12;
const GROUP_MARGIN: i32 = 6;
const ITEM_GAP: i32 = 6;

impl Layout {
    /// Places all controls and returns the size of the window contents. The caller keeps the font
    /// for as long as the window exists.
    pub fn apply(&self, hwnd: HWND, dpi: i32) -> (Font, i32, i32) {
        let font = Font::points(9, false, dpi);
        unsafe extern "system" fn set_font(child: HWND, font: LPARAM) -> i32 {
            unsafe { SendMessageW(child, WM_SETFONT, font as usize, 1) };
            1
        }
        unsafe { EnumChildWindows(hwnd, Some(set_font), font.0 as LPARAM) };

        let px = |v| scale(v, dpi);
        let line = measure("Ag", &font, 0, DT_SINGLELINE).1;
        // Space between the frame of a group and its rows: left, top, bottom.
        let inset = |g: &Group| {
            if g.frame.is_some() {
                (px(12), line + px(8), px(10))
            } else {
                (0, 0, 0)
            }
        };
        let margin = |g: &Group| {
            if g.frame.is_some() {
                px(GROUP_MARGIN)
            } else {
                0
            }
        };
        let line_width = |controls: &[Control]| -> i32 {
            controls.iter().map(|c| c.size(&font, dpi).0).sum::<i32>()
                + px(ITEM_GAP) * (controls.len() as i32 - 1)
        };

        let measure_group = |g: &Group| {
            let label = |r: &Row| r.label.map(|l| l.size(&font, dpi));
            let label_width = g
                .rows
                .iter()
                .filter_map(label)
                .map(|(w, _)| w + px(19))
                .max()
                .unwrap_or(0);
            let width = |r: &Row| {
                line_width(&r.controls) + px(6) + if r.label.is_some() { label_width } else { 0 }
            };
            let height = |r: &Row| {
                r.controls
                    .iter()
                    .chain(&r.label)
                    .map(|c| c.size(&font, dpi).1)
                    .max()
                    .unwrap_or(0)
                    + px(8)
            };
            let row_heights: Vec<i32> = g.rows.iter().map(height).collect();
            let (left, top, bottom) = inset(g);
            let width = g.rows.iter().map(width).max().unwrap_or(0) + 2 * left;
            let height = row_heights.iter().sum::<i32>() + top + bottom;
            Measured {
                label_width,
                row_heights,
                size: (width, height),
            }
        };

        let measured: Vec<Vec<Measured>> = self
            .columns
            .iter()
            .map(|c| c.iter().map(measure_group).collect())
            .collect();
        let column_height = |i: usize| -> i32 {
            measured[i]
                .iter()
                .zip(&self.columns[i])
                .map(|(m, g)| m.size.1 + 2 * margin(g))
                .sum()
        };
        let body = (0..self.columns.len())
            .map(column_height)
            .max()
            .unwrap_or(0);

        let mut x = px(PADDING);
        for (i, column) in self.columns.iter().enumerate() {
            let width = measured[i].iter().map(|m| m.size.0).max().unwrap_or(0);
            // The last group of a shorter column fills the space that is left.
            let spare = body - column_height(i);
            let mut y = px(PADDING);
            let mut outer = 0;
            for (j, (group, m)) in column.iter().zip(&measured[i]).enumerate() {
                let edge = margin(group);
                outer = outer.max(width + 2 * edge);
                let height = m.size.1 + if j + 1 == column.len() { spare } else { 0 };
                let (gx, gy) = (x + edge, y + edge);
                if let Some(frame) = group.frame {
                    unsafe {
                        SetWindowPos(frame, HWND_BOTTOM, gx, gy, width, height, SWP_NOACTIVATE)
                    };
                }
                let (left, top, _) = inset(group);
                let mut row_y = gy + top;
                for (row, &row_height) in group.rows.iter().zip(&m.row_heights) {
                    let mut cx = gx + left + px(3);
                    let put = |c: &Control, cx: i32| {
                        let size = c.size(&font, dpi);
                        c.place(cx, row_y + (row_height - size.1) / 2, size, dpi);
                        size.0
                    };
                    if let Some(label) = &row.label {
                        put(label, cx);
                        cx += m.label_width;
                    }
                    for c in &row.controls {
                        cx += put(c, cx) + px(ITEM_GAP);
                    }
                    row_y += row_height;
                }
                y += height + 2 * edge;
            }
            x += outer;
        }

        let buttons_width = line_width(&self.buttons) + px(6);
        let width = x.max(buttons_width + 2 * px(PADDING) - px(PADDING));
        let top = px(PADDING) + body + px(11);
        let mut bx = width - buttons_width + px(3);
        let mut button_height = 0;
        for b in &self.buttons {
            let size = b.size(&font, dpi);
            b.place(bx, top, size, dpi);
            bx += size.0 + px(ITEM_GAP);
            button_height = size.1;
        }
        (
            font,
            width + px(PADDING),
            top + button_height + px(3) + px(PADDING),
        )
    }
}

/// The id that build.rs gives to the icon in the exe.
const ICON_ID: usize = 1;

const DIALOG_STYLE: u32 = WS_OVERLAPPED | WS_CAPTION | WS_SYSMENU;

/// Creates a hidden window that cannot be resized, on the monitor with the mouse.
pub fn create_dialog(class: &str, title: &str, proc: WNDPROC, owner: HWND) -> HWND {
    let face = (COLOR_BTNFACE + 1) as usize as HBRUSH;
    win::register_class(class, proc, 0, IDC_ARROW, face);
    let hwnd = win::create_window(WS_EX_DLGMODALFRAME, class, title, DIALOG_STYLE, owner, 0);
    let work = mouse_monitor();
    unsafe {
        SetWindowPos(
            hwnd,
            null_mut(),
            work.left,
            work.top,
            0,
            0,
            SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
        )
    };
    hwnd
}

pub fn set_app_icon(hwnd: HWND) {
    for (which, metric) in [(ICON_SMALL, SM_CXSMICON), (ICON_BIG, SM_CXICON)] {
        unsafe {
            let size = GetSystemMetrics(metric);
            // LR_SHARED: Windows frees it.
            let icon = LoadImageW(
                instance(),
                ICON_ID as *const u16,
                IMAGE_ICON,
                size,
                size,
                LR_SHARED,
            );
            SendMessageW(hwnd, WM_SETICON, which as usize, icon as LPARAM);
        }
    }
}

fn mouse_monitor() -> RECT {
    unsafe {
        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        GetMonitorInfoW(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), &mut info);
        info.rcWork
    }
}

pub fn window_dpi(hwnd: HWND) -> i32 {
    unsafe { GetDpiForWindow(hwnd) as i32 }
}

/// Resizes the window to fit its contents. `corner`: the new top left, or None for the center.
pub fn fit_window(hwnd: HWND, (width, height): (i32, i32), corner: Option<(i32, i32)>) {
    let mut r = RECT {
        left: 0,
        top: 0,
        right: width,
        bottom: height,
    };
    unsafe {
        windows_sys::Win32::UI::HiDpi::AdjustWindowRectExForDpi(
            &mut r,
            DIALOG_STYLE,
            0,
            WS_EX_DLGMODALFRAME,
            window_dpi(hwnd) as u32,
        );
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        let work = mouse_monitor();
        let center = || {
            (
                (work.left + work.right - w) / 2,
                ((work.top + work.bottom - h) / 2).max(work.top),
            )
        };
        let (x, y) = corner.unwrap_or_else(center);
        SetWindowPos(hwnd, null_mut(), x, y, w, h, SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

pub fn show_dialog(hwnd: HWND) {
    unsafe {
        ShowWindow(hwnd, SW_SHOW);
        SetForegroundWindow(hwnd);
    }
}

/// Brings a window that is already open to the front.
pub fn activate(hwnd: HWND) {
    unsafe {
        if IsIconic(hwnd) != 0 {
            ShowWindow(hwnd, SW_RESTORE);
        }
        SetForegroundWindow(hwnd);
    }
}
