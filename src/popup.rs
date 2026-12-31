//! Small window above the tray that shows the latest alert for some seconds, or until the user
//! clicks it. Used instead of Windows notifications, which Do Not Disturb can hide.
//! It never takes the keyboard focus. Sizes are logical 96-DPI pixels.
use crate::{
    color::Color,
    ui::{Font, measure},
    win::{self, guard, scale, wide},
};
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};

const CLASS: &str = "BatteryTrayAlert";
const TEXT_COLOR: Color = Color::rgb(32, 32, 32);
const INFO_COLOR: Color = Color::rgb(37, 99, 235);
const SHOW_MS: u32 = 10_000;
const CLOSE_TIMER: usize = 1;

const STRIPE: i32 = 5;
const PAD_X: i32 = 12;
const PAD_Y: i32 = 10;
const GAP: i32 = 4;
const MIN_WIDTH: i32 = 280;
const MAX_TEXT_WIDTH: i32 = 340; // Longer text wraps.
const TEXT_FORMAT: DRAW_TEXT_FORMAT = DT_NOPREFIX | DT_WORDBREAK;

struct Content {
    title: String,
    message: String,
    stripe: Color,
    title_font: Font,
    message_font: Font,
    title_height: i32,
    dpi: i32,
}

thread_local! {
    static CONTENT: RefCell<Option<Content>> = const { RefCell::new(None) };
}

pub struct Popup {
    hwnd: HWND,
}

impl Popup {
    pub fn new() -> Self {
        let white = unsafe { GetStockObject(WHITE_BRUSH) };
        win::register_class(CLASS, Some(window_proc), CS_DROPSHADOW, IDC_HAND, white);
        let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        // The border makes it stand out on top of a white window.
        let style = WS_POPUP | WS_BORDER;
        Popup {
            hwnd: win::create_window(ex, CLASS, "Battery Tray alert", style, null_mut(), 0),
        }
    }

    fn is_visible(&self) -> bool {
        unsafe { IsWindowVisible(self.hwnd) != 0 }
    }

    /// Hides the popup if it shows the alert with this title.
    pub fn hide_if_title(&self, title: &str) {
        let same = CONTENT.with_borrow(|c| c.as_ref().is_some_and(|c| c.title == title));
        if same {
            hide(self.hwnd);
        }
    }

    /// Shows an alert. It takes the place of one that is still open.
    /// `stripe`: color of the stripe at the left, or None for the normal blue.
    /// `above`: top of something else near the tray that must stay visible.
    pub fn show(&self, title: &str, message: &str, stripe: Option<Color>, above: Option<i32>) {
        let dpi = win::primary_dpi();
        let title_font = Font::points(11, true, dpi);
        let message_font = Font::points(10, false, dpi);
        let max = scale(MAX_TEXT_WIDTH, dpi);
        let (title_width, title_height) = measure(title, &title_font, max, TEXT_FORMAT);
        let (message_width, message_height) = measure(message, &message_font, max, TEXT_FORMAT);
        let inner =
            (title_width.max(message_width) + 2 * scale(PAD_X, dpi)).max(scale(MIN_WIDTH, dpi));
        let width = scale(STRIPE, dpi) + inner + 2;
        let height =
            title_height + message_height + 2 * scale(PAD_Y, dpi) + 2 * scale(GAP, dpi) + 2;

        CONTENT.set(Some(Content {
            title: title.into(),
            message: message.into(),
            stripe: stripe.unwrap_or(INFO_COLOR),
            title_font,
            message_font,
            title_height,
            dpi,
        }));
        unsafe {
            SetWindowPos(
                self.hwnd,
                null_mut(),
                0,
                0,
                width,
                height,
                SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
            self.place(above);
            InvalidateRect(self.hwnd, null_mut(), 1);
            ShowWindow(self.hwnd, SW_SHOWNOACTIVATE);
            // Starts the time again when this alert replaces an open one.
            SetTimer(self.hwnd, CLOSE_TIMER, SHOW_MS, None);
        }
    }

    /// Keeps the window near the tray, on top of other windows.
    pub fn place_above_tray(&self, above: Option<i32>) {
        if self.is_visible() {
            self.place(above);
        }
    }

    fn place(&self, above: Option<i32>) {
        let work = win::work_area();
        let margin = scale(12, win::primary_dpi());
        let mut r = RECT::default();
        unsafe {
            GetWindowRect(self.hwnd, &mut r);
            let x = work.right - (r.right - r.left) - margin;
            let y = above.unwrap_or(work.bottom) - (r.bottom - r.top) - margin;
            SetWindowPos(
                self.hwnd,
                HWND_TOPMOST,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOACTIVATE,
            );
        }
    }
}

impl Default for Popup {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Popup {
    fn drop(&mut self) {
        unsafe { DestroyWindow(self.hwnd) };
    }
}

fn hide(hwnd: HWND) {
    unsafe {
        KillTimer(hwnd, CLOSE_TIMER);
        ShowWindow(hwnd, SW_HIDE);
    }
}

fn paint(dc: HDC, height: i32, c: &Content) {
    let px = |v| scale(v, c.dpi);
    let left = px(STRIPE) + px(PAD_X);
    unsafe {
        let brush = CreateSolidBrush(c.stripe.colorref());
        FillRect(
            dc,
            &RECT {
                left: 0,
                top: 0,
                right: px(STRIPE),
                bottom: height,
            },
            brush,
        );
        DeleteObject(brush);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, TEXT_COLOR.colorref());
        let line = |text: &str, font: &Font, top: i32| {
            let mut r = RECT {
                left,
                top,
                right: left + px(MAX_TEXT_WIDTH),
                bottom: height,
            };
            let old = SelectObject(dc, font.0);
            DrawTextW(dc, wide(text).as_ptr(), -1, &mut r, TEXT_FORMAT);
            SelectObject(dc, old);
        };
        line(&c.title, &c.title_font, px(PAD_Y));
        line(
            &c.message,
            &c.message_font,
            px(PAD_Y) + c.title_height + px(GAP),
        );
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    guard(0, || unsafe {
        match msg {
            WM_TIMER | WM_LBUTTONUP | WM_RBUTTONUP => hide(hwnd),
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                let dc = BeginPaint(hwnd, &mut ps);
                let mut r = RECT::default();
                GetClientRect(hwnd, &mut r);
                CONTENT.with_borrow(|c| c.iter().for_each(|c| paint(dc, r.bottom, c)));
                EndPaint(hwnd, &ps);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    })
}
