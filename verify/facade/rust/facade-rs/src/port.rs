//! The Rust side of `Facade.cs`. It has no logic of its own: it calls the code of the app, so the
//! comparison with the C# original is about the code that ships.

#![forbid(unsafe_code)]

use batterytray::{
    alerts::{AlertTracker, BatteryState, Reading},
    color::{Color, parse_color as app_parse_color},
    json, overlay,
    render::{self, Bitmap},
    settings::AppSettings,
    steps::StepTracker,
};
use std::{sync::Once, time::Duration};

/// Turns any number into one from 0 up to (not including) count.
fn wrap(value: i64, count: i32) -> i32 {
    (value as i32).wrapping_rem_euclid(count)
}

fn parse(json: &str) -> AppSettings {
    AppSettings::from_json(json).unwrap_or_default()
}

fn start_drawing() {
    static START: Once = Once::new();
    START.call_once(render::start);
}

fn pixels(bitmap: &Bitmap) -> String {
    bitmap.pixels().iter().map(|p| format!("{p:08x}")).collect()
}

/// Port of `Steps`: the 10% step told for each level, or 0 for none.
pub fn steps(levels: Vec<i64>) -> Result<Vec<i64>, String> {
    let mut tracker = StepTracker::default();
    Ok(levels
        .into_iter()
        .map(|l| tracker.update(wrap(l, 101)).unwrap_or(0).into())
        .collect())
}

/// Port of `ParseColor`: 0xAARRGGBB, or -1 when it cannot be read.
pub fn parse_color(value: String) -> Result<i64, String> {
    let fallback = Color(0x0102_0304);
    let color = app_parse_color(&value, fallback);
    Ok(if color == fallback {
        -1
    } else {
        color.0.into()
    })
}

/// Port of `Settings`: loads settings, repairs them and gives the text that would be saved.
pub fn settings(json: String) -> Result<String, String> {
    json::to_string(&parse(&json)).map_err(|e| e.to_string())
}

/// Port of `Icon`: the pixels of an icon as hex. An empty text draws the plug.
pub fn icon(text: String, state: i64, settings: String, size: i64) -> Result<String, String> {
    start_drawing();
    let state = match wrap(state, 4) {
        0 => BatteryState::Charging,
        1 => BatteryState::Full,
        2 => BatteryState::OnBattery,
        _ => BatteryState::Low,
    };
    let text = (!text.is_empty()).then_some(text.as_str());
    Ok(pixels(&render::render_bitmap(
        text,
        state,
        &parse(&settings),
        16 + wrap(size - 16, 25),
    )))
}

/// Port of `FullText`: the size and a hash of the pixels of the "Battery Full!" text.
pub fn full_text(argb: i64, dpi: i64) -> Result<String, String> {
    start_drawing();
    let bitmap = overlay::render(Color(argb as u32), (96 + wrap(dpi - 96, 145)) as f32 / 96.0);
    let hash = pixels(&bitmap)
        .bytes()
        .fold(14_695_981_039_346_656_037u64, |h, b| {
            (h ^ u64::from(b)).wrapping_mul(1_099_511_628_211)
        });
    Ok(format!("{}x{}:{hash:016x}", bitmap.width, bitmap.height))
}

/// Port of `Alerts`: the alerts of each reading (percent, plugged in, minutes since the last).
pub fn alerts(settings: String, readings: Vec<i64>) -> Result<Vec<String>, String> {
    let settings = parse(&settings);
    let mut tracker = AlertTracker::default();
    let mut now = Duration::ZERO;
    let mut check = |r: &[i64]| {
        let reading = Reading {
            percent: Some(wrap(r[0], 101)),
            plugged_in: wrap(r[1], 2) == 1,
            ..Reading::default()
        };
        now += Duration::from_secs(60 * wrap(r[2], 60) as u64);
        let alerts = tracker.check(&reading, &settings, now);
        let line = |a: &batterytray::alerts::Alert| {
            format!(
                "{}|{}|{}",
                a.title,
                a.message,
                a.color.map(|c| format!("{c:?}")).unwrap_or_default()
            )
        };
        alerts.iter().map(line).collect::<Vec<_>>().join("\n")
    };
    Ok(readings
        .as_chunks::<3>()
        .0
        .iter()
        .map(|r| check(r))
        .collect())
}

/// Port of `Tooltip`. Seconds and health below 0 mean unknown.
pub fn tooltip(
    known: bool,
    percent: i64,
    plugged: bool,
    charging: bool,
    seconds: i64,
    health: i64,
) -> Result<String, String> {
    let reading = Reading {
        percent: known.then_some(percent as i32),
        plugged_in: plugged,
        charging,
        seconds_left: u32::try_from(seconds).ok(),
    };
    Ok(reading.tooltip(i32::try_from(health).ok().filter(|&h| h >= 0)))
}
