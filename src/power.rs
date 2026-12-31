//! Reads the battery level and the charger state from Windows.
use crate::alerts::Reading;
use windows_sys::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

const FLAG_CHARGING: u8 = 8;
const FLAG_NO_BATTERY: u8 = 128;
const FLAG_UNKNOWN: u8 = 255;

/// The reading, and whether the PC runs on battery (None when Windows cannot tell).
pub fn read() -> (Reading, Option<bool>) {
    if let Some(fake) = fake_reading() {
        return (fake, Some(!fake.plugged_in));
    }
    let mut s = SYSTEM_POWER_STATUS {
        BatteryFlag: FLAG_UNKNOWN,
        ACLineStatus: 255,
        ..Default::default()
    };
    unsafe { GetSystemPowerStatus(&mut s) };
    from_status(&s)
}

pub fn from_status(s: &SYSTEM_POWER_STATUS) -> (Reading, Option<bool>) {
    let has_battery = s.BatteryFlag & FLAG_NO_BATTERY == 0; // Also covers FLAG_UNKNOWN.
    let plugged_in = s.ACLineStatus == 1;
    let reading = Reading {
        percent: (has_battery && s.BatteryLifePercent <= 100)
            .then_some(i32::from(s.BatteryLifePercent)),
        plugged_in,
        charging: plugged_in && s.BatteryFlag & FLAG_CHARGING != 0,
        seconds_left: (s.BatteryLifeTime != u32::MAX).then_some(s.BatteryLifeTime),
    };
    let on_battery = match s.ACLineStatus {
        0 => Some(true),
        1 => Some(false),
        _ => None,
    };
    (reading, on_battery)
}

/// For tests of a debug build: "percent plugged-in charging" (such as "95 1 0") in fake-power.txt.
fn fake_reading() -> Option<Reading> {
    let text =
        std::fs::read_to_string(crate::settings::test_folder()?.join("fake-power.txt")).ok()?;
    let mut parts = text.split_whitespace();
    let percent = parts.next()?.parse().ok();
    let mut flag = || parts.next() == Some("1");
    Some(Reading {
        percent,
        plugged_in: flag(),
        charging: flag(),
        seconds_left: Some(11_520),
    })
}
