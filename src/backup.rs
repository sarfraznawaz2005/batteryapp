//! The export file: all settings and profiles, Start with Windows, and the power plans. Plain JSON,
//! the same format as the C# version.
use crate::{
    brightness,
    guid::Guid,
    json,
    plan_backup::{self, PlanBackup},
    power_plans,
    settings::AppSettings,
    startup,
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, io, path::Path};

const APP_NAME: &str = "BatteryTray";
const CURRENT_VERSION: i32 = 1;

#[derive(Serialize, Deserialize, Default)]
#[serde(rename_all = "PascalCase", default)]
struct BackupFile {
    // No defaults here: a file without them is not an export of this app.
    app: Option<String>,
    version: i32,
    settings: Option<AppSettings>,
    start_with_windows: bool,
    active_plan: Option<Guid>,
    power_plans: Option<Vec<PlanBackup>>,
}

/// A file that was read and checked.
pub struct Backup {
    pub settings: AppSettings,
    start_with_windows: bool,
    active_plan: Option<Guid>,
    pub power_plans: Vec<PlanBackup>,
}

pub fn export(path: &Path, settings: &AppSettings) -> io::Result<()> {
    let file = BackupFile {
        app: Some(APP_NAME.into()),
        version: CURRENT_VERSION,
        settings: Some(settings.clone()),
        start_with_windows: startup::is_enabled(),
        active_plan: power_plans::read_active(),
        power_plans: Some(plan_backup::read_all()),
    };
    std::fs::write(path, json::to_string(&file)?)
}

/// Reads and checks a file. Changes nothing yet.
pub fn read(path: &Path) -> Result<Backup, String> {
    parse(&json::read_text(path).map_err(|e| e.to_string())?)
}

pub fn parse(text: &str) -> Result<Backup, String> {
    let file: BackupFile = json::from_str(text).unwrap_or_default();
    let (Some(APP_NAME), Some(mut settings), Some(power_plans)) =
        (file.app.as_deref(), file.settings, file.power_plans)
    else {
        return Err("This is not a Battery Tray settings file, or it is damaged.".into());
    };
    if power_plans.iter().any(|p| p.name.is_none()) {
        return Err("This is not a Battery Tray settings file, or it is damaged.".into());
    }
    if file.version > CURRENT_VERSION {
        return Err("This file was made by a newer version of Battery Tray.".into());
    }
    settings.normalize();
    Ok(Backup {
        settings,
        start_with_windows: file.start_with_windows,
        active_plan: file.active_plan,
        power_plans,
    })
}

impl Backup {
    /// Restores the power plans, then saves the settings. Plans that are not in the file are kept.
    /// Returns what could not be restored.
    pub fn apply(&mut self) -> io::Result<Vec<String>> {
        let mut problems = Vec::new();
        let mut new_ids = HashMap::new();
        for plan in &self.power_plans {
            let restored = plan.restore();
            if let Some((id, _)) = restored {
                new_ids.insert(plan.id, id);
            }
            let name = plan.display_name();
            if !new_ids.contains_key(&plan.id) {
                problems.push(format!(
                    "Power plan \"{name}\": Windows does not allow it on this PC."
                ));
            } else if !restored.is_some_and(|(_, complete)| complete) {
                problems.push(format!(
                    "Power plan \"{name}\": Windows refused some of its settings."
                ));
            }
        }

        // The same plan can have another id on this PC.
        for preset in self.settings.presets_mut() {
            if let Some(&id) = preset.power_plan.and_then(|old| new_ids.get(&old)) {
                preset.power_plan = Some(id);
            }
        }

        // Also needed when the plan is active already: Windows uses changed settings after a switch.
        let saved = self
            .active_plan
            .and_then(|saved| new_ids.get(&saved).copied());
        if let Some(active) = saved.or_else(power_plans::read_active)
            && !power_plans::try_set(active, brightness::read())
        {
            problems.push("Windows could not switch to the power plan that was active.".into());
        }

        self.settings.save()?;
        if self.start_with_windows != startup::is_enabled() {
            startup::set_enabled(self.start_with_windows)?;
        }
        Ok(problems)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn refuses_files_that_are_not_an_export() {
        let ok = r#"{"App":"BatteryTray","Version":1,"Settings":{},"PowerPlans":[]}"#;
        assert!(parse(ok).is_ok());
        for bad in [
            "",
            "{}",
            &ok.replace("BatteryTray", "Other"),
            &ok.replace("{}", "null"),
            &ok.replace("[]", "null"),
            &ok.replace("[]", "[null]"),
            &ok.replace("[]", r#"[{"Name":null}]"#),
            &ok.replace("[]", r#"[{"Values":null}]"#),
            &ok.replace("[]", r#"[{"Values":[null]}]"#),
        ] {
            assert!(
                parse(bad).is_err_and(|e| e.contains("not a Battery Tray")),
                "{bad}"
            );
        }
        let newer = parse(&ok.replace(":1", ":2"));
        assert!(newer.is_err_and(|e| e.contains("newer version")));
    }
}
