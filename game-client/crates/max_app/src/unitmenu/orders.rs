//! Unit orders issued from the menu: upgrade-all, clear and explode.
//!
//! Split from `unitmenu` under HR-2.2; behaviour-neutral.

use super::*;

/// `Access_GetRemovableRubble` (`access.cpp:1817`): rubble in the cell that
/// the bulldozer can remove. `LRGRUBLE` requires the other three cells of the 2×2
/// to be passable for `BULLDOZR` (`Access_IsAccessible` with
/// `AccessModifier_SameClassBlocks`).
pub fn removable_rubble(
    state: StateRef<'_>,
    team: max_core::team::TeamId,
    grid: Point,
) -> Option<UnitId> {
    for id in state.units_at(grid).iter().copied() {
        let Some(unit) = state.unit(id) else {
            continue;
        };

        match unit.unit_type {
            UnitType::SmallRubble => return Some(id),
            UnitType::LargeRubble => {
                for y in unit.grid.y..=unit.grid.y + 1 {
                    for x in unit.grid.x..=unit.grid.x + 1 {
                        if x == grid.x && y == grid.y {
                            continue;
                        }

                        if state.is_accessible(
                            UnitType::Bulldozer,
                            team,
                            Point::new(x, y),
                            max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                        ) == 0
                        {
                            return None;
                        }
                    }
                }

                return Some(id);
            }
            _ => {}
        }
    }

    None
}

/// `ORDER_CLEAR` order for the bulldozer — `UnitsManager_Popup_OnClick_StopRemove`
/// (`units_manager.cpp:1082-1121`).
///
/// The caller stages the parent and `build_time` first (`:1098-1109`, exactly as
/// C++ does before `UnitsManager_SetNewOrder`). `ORDER_CLEAR` is processor 4
/// (`Remote_Init`, `remote.cpp:686-692`), so [`order_for_unit`] builds the packet
/// at P4 and the staged pair rides the build tail
/// (`Remote_OrderProcessor4_Write`, `:484-500`) instead of being lost.
pub fn clear_order(state: StateRef<'_>, selected: UnitId) -> Option<max_core::input::Command> {
    order_for_unit(state, selected, UnitOrder::Clear, UnitOrderState::Init)
}

/// The "mark number" line — `UnitInfo::GetVersion` (`unitinfo.cpp:915-925`):
/// Roman numerals of the `UnitValues` version (`Mk I`, `Mk II`, …).
///
/// The exact `CalcRomanDigit` port lives in [`crate::unit_names::roman_version`]
/// (one implementation for the display names and this message).
pub fn roman_version(version: u16) -> String {
    crate::unit_names::roman_version(u32::from(version))
}

/// Result of `Upg. All` — orders and the message (`UnitsManager_Popup_OnClick_UpgradeAll`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UpgradeAllReport {
    /// `ORDER_UPGRADE`/`EXECUTING_ORDER` (P2) to each upgraded building.
    pub commands: Vec<max_core::input::Command>,
    /// How many buildings were upgraded.
    pub count: usize,
    /// Raw material spent by complexes.
    pub material_cost: i32,
    /// Message to the player (`_(a0ee)`/`_(8967)`/`_(2693)`).
    pub message: String,
}

/// `UnitsManager_Popup_OnClick_UpgradeAll` (`units_manager.cpp:414-496`):
/// upgrade **all** buildings of own team of the same type as the selected one, by
/// complexes, debiting the cost from the complex materials (`GetCargoInfo`).
///
/// `get_normal_rate_build_cost(unit) / 4` — `UnitInfo::GetUpgradeCost()`.
pub fn upgrade_all_orders(state: StateRef<'_>, unit_id: UnitId) -> Option<UpgradeAllReport> {
    let unit = state.unit(unit_id)?;
    let team = unit.team;
    let unit_type = unit.unit_type;
    let upgrade_cost = max_core::victory::get_normal_rate_build_cost(unit) / 4;

    let ids: Vec<UnitId> = state
        .unit_list(max_core::unit::UnitListKind::Stationary)
        .to_vec();
    let mut complexes: Vec<max_core::team::ComplexId> = Vec::new();
    let mut costs: Vec<i32> = Vec::new();
    let mut commands = Vec::new();
    let mut material_cost = 0;
    let mut count = 0;
    let mut last: Option<UnitId> = None;

    for id in ids {
        let Some(other) = state.unit(id) else {
            continue;
        };

        if other.team != team
            || other.unit_type != unit_type
            || !is_upgrade_available(state, other)
            || other.state == UnitOrderState::UnitReady
        {
            continue;
        }

        let Some(complex) = other.complex else {
            continue;
        };

        let index = match complexes.iter().position(|known| *known == complex) {
            Some(index) => index,
            None => {
                // `(*it).GetComplex()->GetCargoInfo(materials, capacity)`: in
                // the port the complex aggregate is already recomputed by `OptimizeComplexes`
                // (`GameState::update_complex_resources`), so we take its
                // `raw` field without re-summing the storages.
                let materials = state
                    .complex(team, complex.0 as u16)
                    .map(|complex| i32::from(complex.raw))
                    .unwrap_or(0);

                complexes.push(complex);
                costs.push(materials);

                complexes.len() - 1
            }
        };

        if costs[index] >= upgrade_cost {
            if let Some(command) = p2_order(
                state,
                id,
                UnitOrder::Upgrade,
                UnitOrderState::ExecutingOrder,
                Some(id),
            ) {
                commands.push(command);
            }

            costs[index] -= upgrade_cost;
            material_cost += upgrade_cost;
            count += 1;
            last = Some(id);
        }
    }

    let version = roman_version(
        state
            .team_units()
            .get(team.0 as usize)
            .map(|units| units.current_unit_values(unit_type as u16).version)
            .unwrap_or(1),
    );
    let name = crate::buildmenu::unit_name(unit_type);

    let message = if count == 0 {
        format!("{upgrade_cost} raw material needed to upgrade.")
    } else if count == 1 {
        format!("{name} upgraded to mark {version} for {material_cost} raw material.")
    } else {
        format!("{count} {name} upgraded to mark {version} for {material_cost} raw material.")
    };

    let _ = last;

    Some(UpgradeAllReport {
        commands,
        count,
        material_cost,
        message,
    })
}

/// Building self-destruct order — `UnitsManager_SetNewOrder(unit,
/// ORDER_EXPLODE, ORDER_STATE_EXPLODE)` (`units_manager.cpp:506-511`).
pub fn explode_order(state: StateRef<'_>, unit_id: UnitId) -> Option<max_core::input::Command> {
    p1_order(state, unit_id, UnitOrder::Explode, UnitOrderState::Explode)
}

/// A log line for an item that does nothing (disabled).
pub fn disabled_line(item: &UnitMenuItem) -> String {
    format!("{}: {}", item.caption, item.note)
}

/// A log line about choosing an item (`App::activate_unit_menu_item`).
pub fn activation_line(item: &UnitMenuItem) -> String {
    format!("{} — {}", item.caption, item.id.name())
}

/// Check "the item exists and is enabled" (QA `assert unit-menu-enabled`).
pub fn item_enabled(menu: &UnitMenu, text: &str) -> Option<bool> {
    menu.index_by_text(text)
        .map(|index| menu.items[index].enabled)
}
