//! One power plan as saved in an export file. Only the settings that differ from the Windows
//! defaults are saved, so on another PC the rest keeps the defaults of that PC. "powercfg /export"
//! is not used because it needs admin rights.
use crate::{
    guid::Guid,
    optional_plan,
    power_plans::{self, BALANCED, HIGH, Plan, SAVER},
};
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, ptr::null_mut, sync::OnceLock};
use windows_sys::Win32::System::Power::*;

/// A None value means that this setting could not be read.
#[derive(Clone, Copy, Serialize, Deserialize, Debug, Default)]
#[serde(rename_all = "PascalCase", default)]
pub struct Value {
    pub group: Guid,
    pub setting: Guid,
    pub plugged_in: Option<u32>,
    pub on_battery: Option<u32>,
}

#[derive(Clone, Serialize, Deserialize, Debug)]
#[serde(rename_all = "PascalCase", default)]
pub struct PlanBackup {
    pub id: Guid,
    pub name: Option<String>,
    pub description: Option<String>,
    /// Name of the OptionalPlan that this is, or None for Balanced and the user's own plans.
    pub kind: Option<String>,
    /// The Windows plan (Balanced, High performance or Power saver) that gives the defaults.
    pub base_plan: Guid,
    pub values: Vec<Value>,
}

impl Default for PlanBackup {
    fn default() -> Self {
        PlanBackup {
            id: Guid::default(),
            name: Some(String::new()),
            description: None,
            kind: None,
            base_plan: Guid::default(),
            values: Vec::new(),
        }
    }
}

const NO_SUBGROUP: Guid = Guid(0xfea3413e_7e05_4911_9a71_700331f1c294);
const PERSONALITY: Guid = Guid(0x245d8541_3943_4422_b025_13a784f679b7);

/// The plans at the same time, because reading them one by one is slow.
pub fn read_all() -> Vec<PlanBackup> {
    let plans = power_plans::list();
    std::thread::scope(|scope| {
        let readers: Vec<_> = plans
            .iter()
            .map(|plan| scope.spawn(|| read(plan)))
            .collect();
        readers
            .into_iter()
            .map(|r| r.join().expect("reading a power plan does not panic"))
            .collect()
    })
}

fn read(plan: &Plan) -> PlanBackup {
    // The "personality" of a plan tells which Windows plan its defaults come from.
    let base_plan = match read_value(plan.id, NO_SUBGROUP, PERSONALITY, false) {
        Some(0) => SAVER,
        Some(1) => HIGH,
        _ => BALANCED,
    };
    let values = all_settings().iter().filter_map(|&(group, setting)| {
        let read = |on_battery| read_value(plan.id, group, setting, on_battery);
        let default = |on_battery| read_default(base_plan, group, setting, on_battery);
        let (plugged_in, on_battery) = (read(false), read(true));
        (plugged_in != default(false) || on_battery != default(true)).then_some(Value {
            group,
            setting,
            plugged_in,
            on_battery,
        })
    });
    PlanBackup {
        id: plan.id,
        name: Some(plan.name.clone()),
        description: power_plans::read_description(plan.id),
        kind: optional_plan::find_installed(plan.id).map(|p| p.name.to_string()),
        base_plan,
        values: values.collect(),
    }
}

impl PlanBackup {
    pub fn display_name(&self) -> &str {
        self.name.as_deref().unwrap_or_default()
    }

    /// Adds the plan if Windows does not have it, and gives it the saved settings. Returns the id it
    /// has on this PC, or None when it cannot be added. The bool is false if a setting was refused.
    pub fn restore(&self) -> Option<(Guid, bool)> {
        let id = self.find_or_add()?;
        let saved: HashMap<_, _> = self
            .values
            .iter()
            .map(|v| ((v.group, v.setting), v))
            .collect();
        let mut complete = true;
        // Settings that this PC does not have (other hardware) are skipped.
        for &(group, setting) in all_settings() {
            for on_battery in [false, true] {
                let wanted = match saved.get(&(group, setting)) {
                    None => read_default(self.base_plan, group, setting, on_battery),
                    Some(value) if on_battery => value.on_battery,
                    Some(value) => value.plugged_in,
                };
                if let Some(v) =
                    wanted.filter(|_| wanted != read_value(id, group, setting, on_battery))
                {
                    complete &= power_plans::try_write_value(id, group, setting, v, on_battery);
                }
            }
        }
        Some((id, complete))
    }

    fn find_or_add(&self) -> Option<Guid> {
        if power_plans::exists(self.id) {
            return Some(self.id);
        }
        if let Some(optional) = optional_plan::find_by_name(self.kind.as_deref()) {
            return optional.add_or_fallback();
        }
        if !power_plans::try_copy(self.base_plan, self.id) {
            return None;
        }
        // Windows can accept the copy but not list it; then it cannot be used.
        let description = self.description.as_deref().unwrap_or_default();
        if power_plans::try_rename(self.id, self.display_name(), description)
            && power_plans::exists(self.id)
        {
            return Some(self.id);
        }
        power_plans::try_delete(self.id);
        None
    }
}

/// Every (group, setting). Read once per app run: listing them is slow, and they only change with
/// drivers or Windows updates.
fn all_settings() -> &'static [(Guid, Guid)] {
    static ALL: OnceLock<Vec<(Guid, Guid)>> = OnceLock::new();
    ALL.get_or_init(|| {
        let mut groups = power_plans::enumerate(None, ACCESS_SUBGROUP);
        if !groups.contains(&NO_SUBGROUP) {
            groups.push(NO_SUBGROUP);
        }
        let settings = |group| power_plans::enumerate(Some(group), ACCESS_INDIVIDUAL_SETTING);
        groups
            .into_iter()
            .flat_map(|g| settings(g).into_iter().map(move |s| (g, s)))
            .collect()
    })
}

fn read_value(plan: Guid, group: Guid, setting: Guid, on_battery: bool) -> Option<u32> {
    let (plan, group, setting) = (plan.to_win(), group.to_win(), setting.to_win());
    let mut value = 0;
    let result = unsafe {
        if on_battery {
            PowerReadDCValueIndex(null_mut(), &plan, &group, &setting, &mut value)
        } else {
            PowerReadACValueIndex(null_mut(), &plan, &group, &setting, &mut value)
        }
    };
    (result == 0).then_some(value)
}

fn read_default(base_plan: Guid, group: Guid, setting: Guid, on_battery: bool) -> Option<u32> {
    let (plan, group, setting) = (base_plan.to_win(), group.to_win(), setting.to_win());
    let mut value = 0;
    let result = unsafe {
        if on_battery {
            PowerReadDCDefaultIndex(null_mut(), &plan, &group, &setting, &mut value)
        } else {
            PowerReadACDefaultIndex(null_mut(), &plan, &group, &setting, &mut value)
        }
    };
    (result == 0).then_some(value)
}
