//! The tray menu, shown as a native Windows popup menu.
use crate::win::wide;
use std::ptr::null;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub enum Item<A> {
    Separator,
    Action {
        text: String,
        action: A,
        checked: bool,
        is_default: bool,
    },
    Submenu(String, Vec<Item<A>>),
}

impl<A> Item<A> {
    pub fn new(text: impl Into<String>, action: A) -> Self {
        Item::Action {
            text: text.into(),
            action,
            checked: false,
            is_default: false,
        }
    }

    pub fn checked(text: impl Into<String>, action: A, checked: bool) -> Self {
        Item::Action {
            text: text.into(),
            action,
            checked,
            is_default: false,
        }
    }

    /// Shown in bold.
    pub fn default(text: impl Into<String>, action: A) -> Self {
        Item::Action {
            text: text.into(),
            action,
            checked: false,
            is_default: true,
        }
    }
}

/// Shows the menu at the mouse and waits. Returns what the user picked.
pub fn show<A: Copy>(owner: HWND, items: &[Item<A>]) -> Option<A> {
    // A command id is the position in this list plus 1.
    let mut commands = Vec::new();
    unsafe {
        let menu = CreatePopupMenu();
        fill(menu, items, &mut commands);
        // Required so the menu closes when the user clicks elsewhere.
        SetForegroundWindow(owner);
        let mut pt = Default::default();
        GetCursorPos(&mut pt);
        let flags = TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY;
        let command = TrackPopupMenuEx(menu, flags, pt.x, pt.y, owner, null());
        PostMessageW(owner, WM_NULL, 0, 0);
        DestroyMenu(menu); // Also destroys the submenus.
        usize::try_from(command - 1)
            .ok()
            .and_then(|i| commands.get(i).copied())
    }
}

/// Closes the menu if it is open.
pub fn close() {
    unsafe { EndMenu() };
}

unsafe fn fill<A: Copy>(menu: HMENU, items: &[Item<A>], commands: &mut Vec<A>) {
    // Windows reads a single & as "underline the next letter".
    let label = |text: &str| wide(&text.replace('&', "&&"));
    for item in items {
        unsafe {
            match item {
                Item::Separator => {
                    AppendMenuW(menu, MF_SEPARATOR, 0, null());
                }
                Item::Submenu(text, children) => {
                    let submenu = CreatePopupMenu();
                    fill(submenu, children, commands);
                    AppendMenuW(menu, MF_POPUP, submenu as usize, label(text).as_ptr());
                }
                Item::Action {
                    text,
                    action,
                    checked,
                    is_default,
                } => {
                    commands.push(*action);
                    let id = commands.len();
                    let check = if *checked { MF_CHECKED } else { 0 };
                    AppendMenuW(menu, MF_STRING | check, id, label(text).as_ptr());
                    if *is_default {
                        SetMenuDefaultItem(menu, id as u32, 0);
                    }
                }
            }
        }
    }
}
