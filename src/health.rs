//! Reads battery health (full charge capacity / design capacity) from the battery driver.
use crate::win::Device;
use std::ptr::null;
use windows_sys::{
    Win32::Devices::DeviceAndDriverInstallation::{
        CM_Get_Device_Interface_List_SizeW, CM_Get_Device_Interface_ListW,
    },
    core::GUID,
};

const IOCTL_QUERY_TAG: u32 = 0x294040;
const IOCTL_QUERY_INFORMATION: u32 = 0x294044;
const SYSTEM_BATTERY: u32 = 0x8000_0000;
const BATTERY_INTERFACE: GUID = GUID::from_u128(0x72631e54_78a4_11d0_bcf7_00aa00b7b32a);

/// Health of all batteries together, 0-100, or None when Windows cannot tell.
pub fn read_percent() -> Option<i32> {
    let (mut design, mut full) = (0u64, 0u64);
    for (d, f) in battery_paths()
        .iter()
        .filter_map(|path| read_capacity(path))
    {
        design += u64::from(d);
        full += u64::from(f);
    }
    percent(design, full)
}

/// A new battery can hold a little more than its design capacity.
pub fn percent(design: u64, full: u64) -> Option<i32> {
    (design != 0).then(|| {
        (full as f64 * 100.0 / design as f64)
            .round_ties_even()
            .min(100.0) as i32
    })
}

/// Design and full charge capacity. None for a UPS, or a battery that does not report them.
fn read_capacity(path: &str) -> Option<(u32, u32)> {
    let battery = Device::open(path)?;
    let mut tag = [0u32; 1];
    battery.control(IOCTL_QUERY_TAG, &[0u32], &mut tag)?;
    // BATTERY_INFORMATION, as 4-byte fields. Query: tag, information level 0, rate (not used).
    let mut info = [0u32; 9];
    battery.control(IOCTL_QUERY_INFORMATION, &[tag[0], 0, 0], &mut info)?;
    let (capabilities, design, full) = (info[0], info[3], info[4]);
    let known = |capacity: u32| capacity != 0 && capacity != u32::MAX;
    (capabilities & SYSTEM_BATTERY != 0 && known(design) && known(full)).then_some((design, full))
}

fn battery_paths() -> Vec<String> {
    let mut length = 0;
    unsafe {
        if CM_Get_Device_Interface_List_SizeW(&mut length, &BATTERY_INTERFACE, null(), 0) != 0 {
            return Vec::new();
        }
        let mut buffer = vec![0u16; length as usize];
        if CM_Get_Device_Interface_ListW(&BATTERY_INTERFACE, null(), buffer.as_mut_ptr(), length, 0)
            != 0
        {
            return Vec::new();
        }
        buffer
            .split(|&c| c == 0)
            .filter(|p| !p.is_empty())
            .map(String::from_utf16_lossy)
            .collect()
    }
}
