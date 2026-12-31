//! Small window to add or edit one profile.
use crate::{
    guid::Guid,
    power_plans,
    settings::{MIN_BRIGHTNESS, Preset},
    ui::{self, Control, Font, Group, IntField, Kind, Layout, row},
    win::guard,
};
use std::{
    cell::{Cell, RefCell},
    ptr::null_mut,
    rc::Rc,
};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    UI::{
        Controls::EM_SETLIMITTEXT,
        Input::KeyboardAndMouse::{EnableWindow, SetFocus},
        WindowsAndMessaging::*,
    },
};

const CLASS: &str = "BatteryTrayProfile";
const ID_NAME: i32 = 100;
const ID_PERCENT: i32 = 101;
const ID_PLAN: i32 = 102;
const ID_DELETE: i32 = 103;

pub enum Outcome {
    Save {
        name: String,
        percent: i32,
        power_plan: Option<Guid>,
    },
    Delete,
    Cancel,
}

struct Form {
    hwnd: HWND,
    name: Control,
    percent: IntField,
    plan: Control,
    save: Control,
    /// The plan for each line of the list.
    choices: Vec<Option<Guid>>,
    layout: Layout,
    font: RefCell<Option<Font>>,
    outcome: Cell<Option<Outcome>>,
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

/// Shows the window and waits until it closes. `blocked`: a window that cannot be used meanwhile.
pub fn show(
    title: &str,
    preset: &Preset,
    can_rename: bool,
    can_delete: bool,
    blocked: Option<HWND>,
) -> Outcome {
    let form = Rc::new(build(title, preset, can_rename, can_delete));
    FORM.set(Some(form.clone()));
    form.update_layout(None);
    if let Some(other) = blocked {
        unsafe { EnableWindow(other, 0) };
    }
    ui::show_dialog(form.hwnd);
    let first = if can_rename {
        form.name.hwnd
    } else {
        form.percent.control.hwnd
    };
    unsafe {
        SetFocus(first);
        SendMessageW(first, windows_sys::Win32::UI::Controls::EM_SETSEL, 0, -1);
    }

    let outcome = loop {
        if let Some(outcome) = form.outcome.take() {
            break outcome;
        }
        let mut msg = MSG::default();
        unsafe {
            if GetMessageW(&mut msg, null_mut(), 0, 0) <= 0 {
                PostQuitMessage(msg.wParam as i32); // The app exits: the main loop must see it too.
                break Outcome::Cancel;
            }
        }
        crate::tray::dispatch(&msg);
    };

    // Before the window goes away, so that Windows gives the focus back to the other one.
    if let Some(other) = blocked {
        unsafe { EnableWindow(other, 1) };
    }
    FORM.set(None);
    unsafe { DestroyWindow(form.hwnd) };
    outcome
}

fn build(title: &str, preset: &Preset, can_rename: bool, can_delete: bool) -> Form {
    let hwnd = ui::create_dialog(CLASS, title, Some(window_proc), null_mut());
    let name = Control::new(hwnd, Kind::Edit(200), &preset.name, ID_NAME);
    unsafe { SendMessageW(name.hwnd, EM_SETLIMITTEXT, 40, 0) };
    name.set_enabled(can_rename);
    let percent = IntField::new(hwnd, ID_PERCENT, (MIN_BRIGHTNESS, 100), preset.percent);

    let plan = Control::new(hwnd, Kind::Combo(200), "", ID_PLAN);
    let mut choices = vec![None];
    plan.add_items(["Do not change"]);
    for p in power_plans::list() {
        choices.push(Some(p.id));
        plan.add_items([p.name.as_str()]);
    }
    // Keep a plan that Windows no longer has, so an edit of the name does not silently drop it.
    if !choices.contains(&preset.power_plan) {
        choices.push(preset.power_plan);
        plan.add_items(["(not available)"]);
    }
    plan.select(
        choices
            .iter()
            .position(|c| *c == preset.power_plan)
            .unwrap_or(0),
    );

    let rows = vec![
        row(hwnd, "Name", vec![name]),
        row(hwnd, "Brightness (%)", vec![percent.control]),
        row(hwnd, "Power plan", vec![plan]),
    ];
    let mut buttons = Vec::new();
    if can_delete {
        buttons.push(Control::new(hwnd, Kind::Button, "Delete", ID_DELETE));
    }
    let save = Control::new(hwnd, Kind::Button, "Save", IDOK);
    save.set_enabled(!preset.name.trim().is_empty());
    buttons.extend([save, Control::new(hwnd, Kind::Button, "Cancel", IDCANCEL)]);
    let layout = Layout {
        columns: vec![vec![Group::plain(rows)]],
        buttons,
    };
    Form {
        hwnd,
        name,
        percent,
        plan,
        save,
        choices,
        layout,
        font: RefCell::default(),
        outcome: Cell::new(None),
    }
}

impl Form {
    fn update_layout(&self, corner: Option<(i32, i32)>) {
        let (font, width, height) = self.layout.apply(self.hwnd, ui::window_dpi(self.hwnd));
        self.font.replace(Some(font));
        ui::fit_window(self.hwnd, (width, height), corner);
    }

    fn on_command(&self, id: i32, code: u32) {
        let name = || self.name.text().trim().to_string();
        match id {
            ID_NAME if code == EN_CHANGE => self.save.set_enabled(!name().is_empty()),
            ID_PERCENT if code == EN_KILLFOCUS => self.percent.tidy(),
            // Enter also gets here when the button is disabled.
            IDOK if !name().is_empty() => {
                let power_plan = self
                    .plan
                    .selected()
                    .and_then(|i| self.choices.get(i).copied())
                    .flatten();
                self.outcome.set(Some(Outcome::Save {
                    name: name(),
                    percent: self.percent.value(),
                    power_plan,
                }));
            }
            ID_DELETE => self.outcome.set(Some(Outcome::Delete)),
            IDCANCEL => self.outcome.set(Some(Outcome::Cancel)),
            _ => {}
        }
    }
}

unsafe extern "system" fn window_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    guard(0, || unsafe {
        let Some(form) = current().filter(|f| f.hwnd == hwnd) else {
            return DefWindowProcW(hwnd, msg, wp, lp);
        };
        match msg {
            WM_COMMAND => form.on_command((wp & 0xFFFF) as i32, (wp >> 16 & 0xFFFF) as u32),
            WM_CLOSE => form.outcome.set(Some(Outcome::Cancel)),
            WM_DPICHANGED => {
                let r = &*(lp as *const RECT);
                form.update_layout(Some((r.left, r.top)));
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    })
}
