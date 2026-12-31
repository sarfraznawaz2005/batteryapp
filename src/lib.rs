//! BatteryTray: a small, offline battery indicator for the Windows system tray.
//! The logic lives in this library so that the checks against the C# original run the same code.
#![cfg(windows)]

pub mod alerts;
pub mod backup;
pub mod brightness;
pub mod color;
pub mod guid;
pub mod health;
pub mod json;
mod log;
mod menu;
pub mod optional_plan;
pub mod overlay;
pub mod plan_backup;
mod popup;
pub mod power;
pub mod power_plans;
mod preset_form;
pub mod render;
pub mod settings;
mod settings_form;
mod startup;
pub mod steps;
pub mod tray;
mod ui;
mod win;
