//! Catalog of actions the mock reports as triggerable, mirroring the engine action ids the
//! real game exposes through `ListTriggerableActions`.

use sc_proto::TriggerableAction;

/// One entry of the action catalog.
#[derive(Debug, Clone, Copy)]
pub struct ActionDef {
    /// Stable engine action id (e.g. `v_lights`).
    pub name: &'static str,
    /// Category shown to the user.
    pub category: &'static str,
    /// Whether `hold_ms` may be used with this action.
    pub holdable: bool,
}

const fn a(name: &'static str, category: &'static str, holdable: bool) -> ActionDef {
    ActionDef { name, category, holdable }
}

/// All actions known to the mock.
pub const CATALOG: &[ActionDef] = &[
    a("v_flightready", "Vehicle - Power", false),
    a("v_power_toggle", "Vehicle - Power", false),
    a("v_power_toggle_shields", "Vehicle - Power", false),
    a("v_power_toggle_weapons", "Vehicle - Power", false),
    a("v_power_toggle_engines", "Vehicle - Power", false),
    a("v_deploy_landing_system", "Vehicle - Flight", false),
    a("v_toggle_vtol", "Vehicle - Flight", false),
    a("v_ifcs_toggle_esp", "Vehicle - Flight", false),
    a("v_ifcs_toggle_gsafe", "Vehicle - Flight", false),
    a("v_ifcs_toggle_cruise_control", "Vehicle - Flight", false),
    a("v_ifcs_reset_gmeter_max", "Vehicle - Flight", false),
    a("v_master_mode_cycle", "Vehicle - Master Modes", false),
    a("v_master_mode_set_scm", "Vehicle - Master Modes", false),
    a("v_master_mode_set_nav", "Vehicle - Master Modes", false),
    a("v_toggle_quantum_mode", "Vehicle - Quantum", false),
    a("v_lights", "Vehicle - General", false),
    a("v_open_all_doors", "Vehicle - Doors", false),
    a("v_close_all_doors", "Vehicle - Doors", false),
    a("v_lock_all_doors", "Vehicle - Doors", false),
    a("v_unlock_all_doors", "Vehicle - Doors", false),
    a("v_invoke_ping", "Vehicle - Radar", true),
    a("v_weapon_cycle_preset", "Vehicle - Weapons", false),
    a("v_toggle_gimbal_lock", "Vehicle - Weapons", false),
    a("v_launch_decoy", "Vehicle - Countermeasures", true),
    a("v_launch_noise", "Vehicle - Countermeasures", false),
    a("v_toggle_light_amplification", "Vehicle - General", false),
];

/// Looks up an action by its engine id.
pub fn find(name: &str) -> Option<&'static ActionDef> {
    CATALOG.iter().find(|d| d.name == name)
}

/// The catalog as protobuf messages.
pub fn triggerable_actions() -> Vec<TriggerableAction> {
    CATALOG
        .iter()
        .map(|d| TriggerableAction {
            action_name: d.name.to_string(),
            category: d.category.to_string(),
            holdable: d.holdable,
        })
        .collect()
}
