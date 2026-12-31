//! Reads and sets the brightness of the built-in screen through the Windows display driver.
use crate::win::Device;

const IOCTL_QUERY_SUPPORTED: u32 = 0x230494;
const IOCTL_QUERY: u32 = 0x230498;
const IOCTL_SET: u32 = 0x23049C;

// DISPLAY_BRIGHTNESS is 3 bytes: which power source, level when plugged in, level on battery.
const POLICY_AC: u8 = 1;
const POLICY_BOTH: u8 = 3;
const SCREEN: &str = r"\\.\LCD";

/// Sets the level for both plugged in and on battery. Returns false when there is no screen whose
/// brightness Windows can control.
pub fn try_set(percent: i32) -> bool {
    let set = || {
        let screen = Device::open(SCREEN)?;
        let mut levels = [0u8; 256];
        let count = screen.control::<u8, u8>(IOCTL_QUERY_SUPPORTED, &[], &mut levels)?;
        let level = nearest(&levels[..count], percent)?;
        screen.control::<u8, u8>(IOCTL_SET, &[POLICY_BOTH, level, level], &mut [])
    };
    set().is_some()
}

/// Some screens only have a few steps, so use the nearest one.
fn nearest(levels: &[u8], percent: i32) -> Option<u8> {
    levels
        .iter()
        .copied()
        .min_by_key(|&l| (i32::from(l) - percent).abs())
}

/// The brightness now, 0-100, or None when Windows cannot tell.
pub fn read() -> Option<i32> {
    let mut state = [0u8; 3];
    Device::open(SCREEN)?.control::<u8, u8>(IOCTL_QUERY, &[], &mut state)?;
    Some(i32::from(if state[0] == POLICY_AC {
        state[1]
    } else {
        state[2]
    }))
}
