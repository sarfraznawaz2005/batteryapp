//! User settings, stored as JSON in %AppData%\BatteryTray\settings.json. The same file and format
//! as the C# version.
use crate::{guid::Guid, json};
use serde::{Deserialize, Deserializer, Serialize};
use std::{
    io,
    path::PathBuf,
    sync::atomic::{AtomicU64, Ordering},
};

/// Tells profiles apart while the app runs, also after a rename. Not saved.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct PresetId(u64);

impl Default for PresetId {
    fn default() -> Self {
        static NEXT: AtomicU64 = AtomicU64::new(1);
        PresetId(NEXT.fetch_add(1, Ordering::Relaxed))
    }
}

/// A saved screen brightness and power plan that the user can apply from the tray menu. The user
/// sees it as a "profile"; the code keeps the older name, which is also used in settings.json.
#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "PascalCase", default)]
pub struct Preset {
    #[serde(skip)]
    pub id: PresetId,
    #[serde(deserialize_with = "null_as_default")]
    pub name: String,
    pub percent: i32,
    /// The Windows power plan to switch to, or None to leave the plan as it is.
    pub power_plan: Option<Guid>,
}

/// Not 0: some screens go fully black there.
pub const MIN_BRIGHTNESS: i32 = 1;
const PLUGGED_IN_NAME: &str = "Plugged in";
const ON_BATTERY_NAME: &str = "On battery";

impl Default for Preset {
    fn default() -> Self {
        Preset {
            id: PresetId::default(),
            name: String::new(),
            percent: 85,
            power_plan: None,
        }
    }
}

fn plugged_in_default() -> Preset {
    Preset {
        name: PLUGGED_IN_NAME.into(),
        ..Preset::default()
    }
}

fn on_battery_default() -> Preset {
    Preset {
        name: ON_BATTERY_NAME.into(),
        percent: 60,
        ..Preset::default()
    }
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "PascalCase", default)]
pub struct AppSettings {
    #[serde(deserialize_with = "null_as_default")]
    pub font_family: String,
    pub font_size_px: f32,
    pub bold: bool,
    /// Shrink the text when it is wider than the icon (e.g. "100").
    pub shrink_to_fit: bool,
    #[serde(deserialize_with = "null_as_default")]
    pub charging_color: String,
    #[serde(deserialize_with = "null_as_default")]
    pub on_battery_color: String,
    #[serde(deserialize_with = "null_as_default")]
    pub low_color: String,
    #[serde(deserialize_with = "null_as_default")]
    pub full_color: String,
    /// Opt-in: fill a rounded box with the state color and draw the text on top.
    pub use_background: bool,
    #[serde(deserialize_with = "null_as_default")]
    pub background_text_color: String,
    /// Show a plug symbol instead of "100" when full and plugged in.
    pub show_plug_when_full: bool,
    pub low_threshold: i32,
    pub update_interval_seconds: i32,
    pub low_alert_enabled: bool,
    pub charge_alert_enabled: bool,
    pub charge_alert_percent: i32,
    /// Show big blinking "Battery Full!" text above the tray while plugged in and at or above
    /// charge_alert_percent. The tray icon blinks then too.
    pub full_text_enabled: bool,
    /// Play an alarm sound over and over while charged to charge_alert_percent or more.
    pub charged_sound_enabled: bool,
    pub step_alert_enabled: bool,
    pub jump_alert_enabled: bool,
    /// Opt-in: every N minutes, tell how much the level changed.
    pub trend_alert_enabled: bool,
    pub trend_alert_minutes: i32,
    /// Applied when the charger is plugged in. Older versions saved it as "Default".
    #[serde(rename = "DefaultPreset", deserialize_with = "plugged_in_or_default")]
    pub plugged_in_preset: Preset,
    /// Applied when the charger is unplugged.
    #[serde(deserialize_with = "on_battery_or_default")]
    pub on_battery_preset: Preset,
    /// Presets the user added. Applied only when the user clicks them.
    #[serde(deserialize_with = "without_nulls")]
    pub custom_presets: Vec<Preset>,
}

impl Default for AppSettings {
    fn default() -> Self {
        AppSettings {
            font_family: "Segoe UI".into(),
            font_size_px: 15.0,
            bold: true,
            shrink_to_fit: true,
            charging_color: "#15803D".into(),
            on_battery_color: "#202020".into(),
            low_color: "#DC2626".into(),
            full_color: "#EA580C".into(),
            use_background: false,
            background_text_color: "#FFFFFF".into(),
            show_plug_when_full: true,
            low_threshold: 30,
            update_interval_seconds: 10,
            low_alert_enabled: true,
            charge_alert_enabled: true,
            charge_alert_percent: 90,
            full_text_enabled: true,
            charged_sound_enabled: true,
            step_alert_enabled: true,
            jump_alert_enabled: true,
            trend_alert_enabled: false,
            trend_alert_minutes: 15,
            plugged_in_preset: plugged_in_default(),
            on_battery_preset: on_battery_default(),
            custom_presets: Vec::new(),
        }
    }
}

fn null_as_default<'de, D: Deserializer<'de>>(d: D) -> Result<String, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_default())
}

fn plugged_in_or_default<'de, D: Deserializer<'de>>(d: D) -> Result<Preset, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_else(plugged_in_default))
}

fn on_battery_or_default<'de, D: Deserializer<'de>>(d: D) -> Result<Preset, D::Error> {
    Ok(Option::deserialize(d)?.unwrap_or_else(on_battery_default))
}

fn without_nulls<'de, D: Deserializer<'de>>(d: D) -> Result<Vec<Preset>, D::Error> {
    let list: Option<Vec<Option<Preset>>> = Option::deserialize(d)?;
    Ok(list.unwrap_or_default().into_iter().flatten().collect())
}

/// Debug builds can use another folder, to test next to a running copy with its own settings.
pub fn test_folder() -> Option<PathBuf> {
    if cfg!(debug_assertions) {
        std::env::var_os("BATTERYTRAY_DATA_DIR").map(PathBuf::from)
    } else {
        None
    }
}

pub fn folder_path() -> PathBuf {
    test_folder().unwrap_or_else(|| {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("BatteryTray")
    })
}

impl AppSettings {
    /// Falls back to the defaults when the file is missing or broken.
    pub fn load() -> Self {
        json::read_text(&folder_path().join("settings.json"))
            .ok()
            .and_then(|text| Self::from_json(&text))
            .unwrap_or_default()
    }

    pub fn from_json(text: &str) -> Option<Self> {
        let mut settings: AppSettings = json::from_str(text).ok()?;
        settings.normalize();
        Some(settings)
    }

    pub fn save(&self) -> io::Result<()> {
        std::fs::create_dir_all(folder_path())?;
        std::fs::write(folder_path().join("settings.json"), json::to_string(self)?)
    }

    /// Repairs values that are missing or out of range, for example after an edit by hand.
    pub fn normalize(&mut self) {
        self.font_size_px = self.font_size_px.clamp(6.0, 64.0);
        self.low_threshold = self.low_threshold.clamp(1, 99);
        self.update_interval_seconds = self.update_interval_seconds.clamp(1, 300);
        self.charge_alert_percent = self.charge_alert_percent.clamp(50, 100);
        self.trend_alert_minutes = self.trend_alert_minutes.clamp(1, 240);
        if self.font_family.trim().is_empty() {
            self.font_family = "Segoe UI".into();
        }
        self.plugged_in_preset.name = PLUGGED_IN_NAME.into();
        self.on_battery_preset.name = ON_BATTERY_NAME.into();
        self.custom_presets.retain(|p| !p.name.trim().is_empty());
        for preset in self.presets_mut() {
            preset.percent = preset.percent.clamp(MIN_BRIGHTNESS, 100);
        }
    }

    /// All presets, the two automatic ones first.
    pub fn presets(&self) -> impl Iterator<Item = &Preset> {
        [&self.plugged_in_preset, &self.on_battery_preset]
            .into_iter()
            .chain(&self.custom_presets)
    }

    pub fn presets_mut(&mut self) -> impl Iterator<Item = &mut Preset> {
        [&mut self.plugged_in_preset, &mut self.on_battery_preset]
            .into_iter()
            .chain(&mut self.custom_presets)
    }

    pub fn preset(&self, id: PresetId) -> Option<&Preset> {
        self.presets().find(|p| p.id == id)
    }
}
