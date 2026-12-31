//! Lists and switches the Windows power plans (the same list as "powercfg /list").
use crate::{guid::Guid, win::wide};
use std::ptr::{null, null_mut};
use windows_sys::{
    Win32::{Foundation::LocalFree, System::Power::*},
    core::GUID,
};

#[derive(Clone, Debug)]
pub struct Plan {
    pub id: Guid,
    pub name: String,
}

pub const BALANCED: Guid = Guid(0x381b4222_f694_41f0_9685_ff5bb260df2e);
pub const HIGH: Guid = Guid(0x8c5e7fda_e8bf_4a96_9a85_a6e23a8c635c);
pub const SAVER: Guid = Guid(0xa1841308_3541_4fab_bc81_f71556f20b4a);
pub const ULTIMATE: Guid = Guid(0xe9a42b02_d5df_448d_aa00_03f14749eb61);
const VIDEO_SETTINGS: Guid = Guid(0x7516b95f_f776_4464_8c53_06167f40cc99);
const BRIGHTNESS: Guid = Guid(0xaded5e82_b909_4619_9949_f5d71dac0bcb);

pub fn list() -> Vec<Plan> {
    enumerate(None, ACCESS_SCHEME)
        .into_iter()
        .map(|id| Plan {
            id,
            name: read_name(id).unwrap_or_else(|| id.to_string()),
        })
        .collect()
}

pub fn exists(id: Guid) -> bool {
    enumerate(None, ACCESS_SCHEME).contains(&id)
}

/// Lists the ids of all plans, setting groups, or settings in a group ("access" tells which).
pub fn enumerate(group: Option<Guid>, access: POWER_DATA_ACCESSOR) -> Vec<Guid> {
    let group = group.map(Guid::to_win);
    let group = group.as_ref().map_or(null(), |g| g as *const GUID);
    let next = |index| {
        let mut id = GUID::from_u128(0);
        let mut size = size_of::<GUID>() as u32;
        let result = unsafe {
            PowerEnumerate(
                null_mut(),
                null(),
                group,
                access,
                index,
                (&raw mut id).cast(),
                &mut size,
            )
        };
        (result == 0).then(|| Guid::from_win(&id))
    };
    (0..).map_while(next).collect()
}

/// Switches to a plan. Windows keeps a brightness for each plan and applies it on the switch, so
/// the wanted brightness is stored in the plan first. Otherwise the screen could go dark.
/// Use None if the brightness is not known. Returns false when Windows does not have the plan.
pub fn try_set(plan: Guid, brightness: Option<i32>) -> bool {
    if !exists(plan) {
        return false;
    }
    if let Some(percent) = brightness {
        try_write_both(plan, VIDEO_SETTINGS, BRIGHTNESS, percent as u32);
    }
    unsafe { PowerSetActiveScheme(null_mut(), &plan.to_win()) == 0 }
}

/// Changes one setting of a plan, both for plugged in (AC) and on battery (DC).
pub fn try_write_both(plan: Guid, group: Guid, setting: Guid, value: u32) -> bool {
    try_write_value(plan, group, setting, value, false)
        && try_write_value(plan, group, setting, value, true)
}

pub fn try_write_value(
    plan: Guid,
    group: Guid,
    setting: Guid,
    value: u32,
    on_battery: bool,
) -> bool {
    let (plan, group, setting) = (plan.to_win(), group.to_win(), setting.to_win());
    unsafe {
        if on_battery {
            PowerWriteDCValueIndex(null_mut(), &plan, &group, &setting, value) == 0
        } else {
            PowerWriteACValueIndex(null_mut(), &plan, &group, &setting, value) == 0
        }
    }
}

/// Adds a copy of a plan with the given id. Fails if that id is in use.
pub fn try_copy(source: Guid, new_id: Guid) -> bool {
    let mut id = new_id.to_win();
    let mut target = &raw mut id; // Windows writes the id there and keeps the pointer.
    unsafe { PowerDuplicateScheme(null_mut(), &source.to_win(), &mut target) == 0 }
}

/// Fails for the active plan.
pub fn try_delete(plan: Guid) -> bool {
    unsafe { PowerDeleteScheme(null_mut(), &plan.to_win()) == 0 }
}

/// If the user deleted a plan of Windows itself, gets it back.
pub fn try_restore_default(plan: Guid) -> bool {
    unsafe { PowerRestoreIndividualDefaultPowerScheme(&plan.to_win()) == 0 }
}

pub fn try_rename(plan: Guid, name: &str, description: &str) -> bool {
    let plan = plan.to_win();
    let (name, description) = (wide(name), wide(description));
    let (name_size, description_size) = (
        size_of_val(&name[..]) as u32,
        size_of_val(&description[..]) as u32,
    );
    unsafe {
        PowerWriteFriendlyName(
            null_mut(),
            &plan,
            null(),
            null(),
            name.as_ptr().cast(),
            name_size,
        ) == 0
            && PowerWriteDescription(
                null_mut(),
                &plan,
                null(),
                null(),
                description.as_ptr().cast(),
                description_size,
            ) == 0
    }
}

pub fn read_active() -> Option<Guid> {
    let mut id = null_mut();
    unsafe {
        if PowerGetActiveScheme(null_mut(), &mut id) != 0 {
            return None;
        }
        let guid = Guid::from_win(&*id);
        LocalFree(id.cast());
        Some(guid)
    }
}

/// Also works for plans that Windows has but does not list. None if there is no such plan.
pub fn read_name(plan: Guid) -> Option<String> {
    read_text(1024, |buffer, size| unsafe {
        PowerReadFriendlyName(null_mut(), &plan.to_win(), null(), null(), buffer, size)
    })
}

pub fn read_description(plan: Guid) -> Option<String> {
    read_text(4096, |buffer, size| unsafe {
        PowerReadDescription(null_mut(), &plan.to_win(), null(), null(), buffer, size)
    })
}

fn read_text(bytes: usize, read: impl FnOnce(*mut u8, *mut u32) -> u32) -> Option<String> {
    let mut buffer = vec![0u16; bytes / 2];
    let mut size = bytes as u32;
    let result = read(buffer.as_mut_ptr().cast(), &mut size);
    let text = buffer.get(..size as usize / 2)?;
    (result == 0).then(|| {
        String::from_utf16_lossy(text)
            .trim_end_matches('\0')
            .to_string()
    })
}
