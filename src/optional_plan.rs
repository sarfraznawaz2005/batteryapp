//! Power plans that Windows does not always list, but that can often be added. None of this needs
//! admin rights. Some PCs (for example with Modern Standby) or company policies do not allow it.
use crate::{
    brightness,
    guid::Guid,
    power_plans::{self, BALANCED, HIGH, SAVER, ULTIMATE},
};
use std::sync::OnceLock;

pub struct OptionalPlan {
    pub name: &'static str,
    source: Guid,
    /// An added plan always gets the same id, so a profile that uses the plan works again when
    /// the plan is removed and added back.
    added_id: Guid,
    can_add: OnceLock<bool>,
}

const fn plan(name: &'static str, source: Guid, added_id: u128) -> OptionalPlan {
    OptionalPlan {
        name,
        source,
        added_id: Guid(added_id),
        can_add: OnceLock::new(),
    }
}

static PLANS: [OptionalPlan; 4] = [
    plan(
        "Ultimate Performance",
        ULTIMATE,
        0xa8bf01c3_109b_40eb_92cc_4976cb3dc217,
    ),
    plan(
        "High performance",
        HIGH,
        0x5d0f3c1e_7b52_4e0a_9c68_2f4b8a91d7e3,
    ),
    plan("Power saver", SAVER, 0xc27e94b6_13da_4f85_a0b9_6e8d5c42f170),
    // Not a Windows plan: a copy of Balanced that keeps the processor cooler, so the fan is quieter.
    plan("Quiet", BALANCED, 0x09279e00_9427_492a_8fd6_d37cc30f6fcc),
];

const PROCESSOR: Guid = Guid(0x54533251_82be_4824_96c1_47b60b740d00);
const TURBO_BOOST: Guid = Guid(0xbe337238_0d82_4146_a960_4f3749d470c7);
const COOLING_POLICY: Guid = Guid(0x94d3a615_a899_4ac5_ae2b_e4d8f634367f);

/// The plans to offer on this PC: those that are installed or can be added. High performance is
/// only offered when Ultimate Performance is not possible.
pub fn supported() -> Vec<&'static OptionalPlan> {
    let [ultimate, high, saver, quiet] = &PLANS;
    let performance = if ultimate.is_supported() {
        ultimate
    } else {
        high
    };
    [performance, saver, quiet]
        .into_iter()
        .filter(|p| p.is_supported())
        .collect()
}

pub fn find_by_name(name: Option<&str>) -> Option<&'static OptionalPlan> {
    PLANS.iter().find(|p| Some(p.name) == name)
}

/// Tells which of these plans an id in the Windows list is, or None.
pub fn find_installed(id: Guid) -> Option<&'static OptionalPlan> {
    PLANS.iter().find(|p| p.installed_ids().contains(&id))
}

impl OptionalPlan {
    fn is_quiet(&self) -> bool {
        self.source == BALANCED
    }

    /// Adds the plan if needed and returns its id, or None if not possible. High performance takes
    /// the place of Ultimate Performance where that is not possible.
    pub fn add_or_fallback(&self) -> Option<Guid> {
        if self.try_add() {
            return self.installed_ids().first().copied();
        }
        if self.source == ULTIMATE {
            PLANS[1].add_or_fallback()
        } else {
            None
        }
    }

    /// The ids of this plan in the Windows list. Can be more than one if the user made copies.
    pub fn installed_ids(&self) -> Vec<Guid> {
        // The name of the Windows original is in the language of the user, and so is that of a copy.
        let name = if self.is_quiet() {
            Some(self.name.to_string())
        } else {
            power_plans::read_name(self.source)
        };
        let name = name.map(|n| n.to_lowercase());
        power_plans::list()
            .into_iter()
            .filter(|p| {
                p.id == self.added_id
                    || (!self.is_quiet() && p.id == self.source)
                    || Some(p.name.to_lowercase()) == name
            })
            .map(|p| p.id)
            .collect()
    }

    pub fn is_installed(&self) -> bool {
        !self.installed_ids().is_empty()
    }

    /// Windows cannot tell if a plan can be added, so add it for a moment, once per app run.
    fn is_supported(&self) -> bool {
        self.is_installed()
            || *self.can_add.get_or_init(|| {
                let added = self.try_add();
                if added {
                    self.try_remove();
                }
                added
            })
    }

    pub fn try_add(&self) -> bool {
        if self.is_installed() {
            return true;
        }
        // If the user deleted the Windows original, get it back. Windows may then list it by itself.
        if power_plans::read_name(self.source).is_none()
            && (!power_plans::try_restore_default(self.source) || self.is_installed())
        {
            return self.is_installed();
        }
        if !power_plans::try_copy(self.source, self.added_id) {
            return false;
        }
        // Windows can accept the copy but not list it; then it cannot be used.
        if (!self.is_quiet() || try_make_quiet(self.added_id)) && self.is_installed() {
            return true;
        }
        power_plans::try_delete(self.added_id);
        false
    }

    pub fn try_remove(&self) -> bool {
        let ids = self.installed_ids();
        // Windows does not delete the active plan.
        if power_plans::read_active().is_some_and(|active| ids.contains(&active))
            && !power_plans::try_set(BALANCED, brightness::read())
        {
            return false;
        }
        // Tries all of them, also after one fails.
        ids.into_iter()
            .filter(|&id| !power_plans::try_delete(id))
            .count()
            == 0
    }
}

/// Turbo boost off, and slow the processor down before the fan speeds up (passive cooling).
fn try_make_quiet(plan: Guid) -> bool {
    power_plans::try_rename(plan, "Quiet", "Balanced with turbo off")
        && power_plans::try_write_both(plan, PROCESSOR, TURBO_BOOST, 0)
        && power_plans::try_write_both(plan, PROCESSOR, COOLING_POLICY, 0)
}
