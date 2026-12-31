//! Small helpers around the Windows API.
use std::{ffi::c_void, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE, RECT, SYSTEMTIME},
    Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
    Storage::FileSystem::{CreateFileW, FILE_SHARE_READ, FILE_SHARE_WRITE, OPEN_EXISTING},
    System::{
        IO::DeviceIoControl, LibraryLoader::GetModuleHandleW, SystemInformation::GetLocalTime,
    },
    UI::{
        HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
        Input::KeyboardAndMouse::GetActiveWindow,
        WindowsAndMessaging::*,
    },
};

pub const APP_TITLE: &str = "Battery Tray";
const GENERIC_READ: u32 = 0x8000_0000;

/// UTF-16 with a zero at the end.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// The text up to the first zero.
pub fn from_wide(s: &[u16]) -> String {
    String::from_utf16_lossy(s.split(|&c| c == 0).next().unwrap_or_default())
}

pub fn instance() -> *mut c_void {
    unsafe { GetModuleHandleW(null_mut()) }
}

pub fn local_time() -> SYSTEMTIME {
    let mut t = SYSTEMTIME::default();
    unsafe { GetLocalTime(&mut t) };
    t
}

/// Shows a message on top of the active window of the app and returns the button.
pub fn message_box(text: &str, title: &str, style: MESSAGEBOX_STYLE) -> MESSAGEBOX_RESULT {
    unsafe {
        MessageBoxW(
            GetActiveWindow(),
            wide(text).as_ptr(),
            wide(title).as_ptr(),
            style,
        )
    }
}

pub fn warn(text: &str) {
    message_box(text, APP_TITLE, MB_ICONWARNING);
}

/// The primary screen without the taskbar.
pub fn work_area() -> RECT {
    let mut r = RECT::default();
    unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&raw mut r).cast(), 0) };
    r
}

pub fn primary_dpi() -> i32 {
    let (mut x, mut y) = (96, 96);
    unsafe {
        let monitor = MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY);
        GetDpiForMonitor(monitor, MDT_EFFECTIVE_DPI, &mut x, &mut y);
    }
    x as i32
}

/// Logical 96-DPI pixels to pixels of the screen.
pub fn scale(value: i32, dpi: i32) -> i32 {
    (value * dpi + 48) / 96
}

/// The width of a tray icon.
pub fn small_icon_size() -> i32 {
    unsafe { GetSystemMetrics(SM_CXSMICON) }
}

/// Registers a window class. Doing it again does nothing.
pub fn register_class(
    name: &str,
    proc: WNDPROC,
    style: WNDCLASS_STYLES,
    cursor: *const u16,
    background: *mut c_void,
) {
    let name = wide(name);
    unsafe {
        let class = WNDCLASSW {
            style,
            lpfnWndProc: proc,
            hInstance: instance(),
            hCursor: LoadCursorW(null_mut(), cursor),
            hbrBackground: background,
            lpszClassName: name.as_ptr(),
            ..std::mem::zeroed()
        };
        RegisterClassW(&class);
    }
}

pub fn create_window(
    ex: WINDOW_EX_STYLE,
    class: &str,
    title: &str,
    style: WINDOW_STYLE,
    parent: HWND,
    id: i32,
) -> HWND {
    unsafe {
        CreateWindowExW(
            ex,
            wide(class).as_ptr(),
            wide(title).as_ptr(),
            style,
            0,
            0,
            0,
            0,
            parent,
            id as isize as HMENU,
            instance(),
            null_mut(),
        )
    }
}

/// Runs window code. An error is logged by the panic hook and the app keeps running.
pub fn guard<T>(fallback: T, f: impl FnOnce() -> T) -> T {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)).unwrap_or(fallback)
}

/// A device that is open for reading. Closed when dropped.
pub struct Device(HANDLE);

impl Device {
    pub fn open(path: &str) -> Option<Self> {
        let share = FILE_SHARE_READ | FILE_SHARE_WRITE;
        let path = wide(path);
        let handle = unsafe {
            CreateFileW(
                path.as_ptr(),
                GENERIC_READ,
                share,
                null_mut(),
                OPEN_EXISTING,
                0,
                null_mut(),
            )
        };
        (handle != INVALID_HANDLE_VALUE).then_some(Device(handle))
    }

    /// Sends a request to the driver. Returns how many bytes it wrote to `output`.
    pub fn control<I: Copy, O: Copy>(
        &self,
        code: u32,
        input: &[I],
        output: &mut [O],
    ) -> Option<usize> {
        let mut count = 0;
        let ok = unsafe {
            DeviceIoControl(
                self.0,
                code,
                input.as_ptr().cast(),
                size_of_val(input) as u32,
                output.as_mut_ptr().cast(),
                size_of_val(output) as u32,
                &mut count,
                null_mut(),
            )
        };
        (ok != 0).then_some(count as usize)
    }
}

impl Drop for Device {
    fn drop(&mut self) {
        unsafe { CloseHandle(self.0) };
    }
}
