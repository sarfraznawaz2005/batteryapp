//! Big "Battery Full!" text that floats above the tray area while the battery is full.
//! The text has a dark outline so it is easy to read on any background. The window has no
//! background (per-pixel transparency) and mouse clicks go through it to what is below.
use crate::{
    color::Color,
    render::{Bitmap, FontFamily, Path},
    win,
};
use std::{cell::Cell, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, SIZE},
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};

const MESSAGE: &str = "Battery Full!";
const CLASS: &str = "BatteryTrayFullText";

pub struct Overlay {
    hwnd: HWND,
    bitmap: Cell<HBITMAP>,
    size: Cell<(i32, i32)>,
    position: Cell<(i32, i32)>,
    blink_on: Cell<bool>,
}

impl Overlay {
    pub fn new() -> Self {
        win::register_class(CLASS, Some(DefWindowProcW), 0, IDC_ARROW, null_mut());
        let ex =
            WS_EX_TOPMOST | WS_EX_TRANSPARENT | WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOACTIVATE;
        Overlay {
            hwnd: win::create_window(ex, CLASS, "", WS_POPUP, null_mut(), 0),
            bitmap: Cell::new(null_mut()),
            size: Cell::default(),
            position: Cell::default(),
            blink_on: Cell::new(true),
        }
    }

    /// Shows the text right above the taskbar, at the right side (near the tray).
    pub fn show_above_tray(&self, fill: Color) {
        let s = win::primary_dpi() as f32 / 96.0;
        let bitmap = render(fill, s);
        let work = win::work_area();
        let margin = (8.0 * s) as i32;
        let x = (work.left + margin).max(work.right - bitmap.width - margin);
        self.position.set((x, work.bottom - bitmap.height));
        self.size.set((bitmap.width, bitmap.height));
        unsafe { DeleteObject(self.bitmap.replace(bitmap.to_hbitmap())) };
        self.apply();
        unsafe { ShowWindow(self.hwnd, SW_SHOWNOACTIVATE) };
    }

    pub fn hide(&self) {
        unsafe { ShowWindow(self.hwnd, SW_HIDE) };
    }

    /// The top of the text, or None when it is hidden.
    pub fn visible_top(&self) -> Option<i32> {
        (unsafe { IsWindowVisible(self.hwnd) } != 0).then(|| self.position.get().1)
    }

    /// For blinking: false makes the text fully see-through, true shows it again.
    pub fn set_blink_on(&self, on: bool) {
        if self.blink_on.replace(on) != on {
            self.apply();
        }
    }

    /// Puts the text back on top if another always-on-top window covered it.
    pub fn keep_on_top(&self) {
        if self.visible_top().is_some() {
            unsafe {
                SetWindowPos(
                    self.hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOSIZE | SWP_NOMOVE | SWP_NOACTIVATE,
                )
            };
        }
    }

    /// Puts the bitmap on screen, keeping its transparent parts see-through.
    fn apply(&self) {
        if self.bitmap.get().is_null() {
            return;
        }
        let ((x, y), (cx, cy)) = (self.position.get(), self.size.get());
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: if self.blink_on.get() { 255 } else { 0 },
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        unsafe {
            let screen = GetDC(null_mut());
            let memory = CreateCompatibleDC(screen);
            let old = SelectObject(memory, self.bitmap.get());
            let (target, size, source) = (POINT { x, y }, SIZE { cx, cy }, POINT { x: 0, y: 0 });
            UpdateLayeredWindow(
                self.hwnd, screen, &target, &size, memory, &source, 0, &blend, ULW_ALPHA,
            );
            SelectObject(memory, old);
            DeleteDC(memory);
            ReleaseDC(null_mut(), screen);
        }
    }
}

impl Default for Overlay {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for Overlay {
    fn drop(&mut self) {
        unsafe {
            DestroyWindow(self.hwnd);
            DeleteObject(self.bitmap.get());
        }
    }
}

/// `s`: the scale of the screen, 1 at 96 DPI.
pub fn render(fill: Color, s: f32) -> Bitmap {
    let outline = 5.0 * s;
    let path = Path::new();
    path.add_text(MESSAGE, &FontFamily::new("Segoe UI"), true, 32.0 * s);
    let b = path.bounds();
    let pad = (outline + 2.0 * s).ceil() as i32;
    let bitmap = Bitmap::new(
        b.Width.ceil() as i32 + 2 * pad,
        b.Height.ceil() as i32 + 2 * pad,
    );
    path.translate(pad as f32 - b.X, pad as f32 - b.Y);
    let g = bitmap.graphics();
    g.draw_path(Color::rgb(20, 20, 20).with_alpha(235), outline, &path);
    g.fill_path(fill, &path);
    drop(g);
    bitmap
}
