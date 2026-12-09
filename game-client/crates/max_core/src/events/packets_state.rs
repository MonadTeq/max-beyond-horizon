//! Authoritative state, upgrade, rename, supply and team-state packets (54/10/20/43/12/57/09).
//! Split from `events` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// 54 — authoritative team state (P23 record + economy tail)
// ---------------------------------------------------------------------------

/// Port of `Remote_ApplyUnitState` (`remote.cpp:4383-4512`) for one unit.
///
/// Accepts only a unit of its own team and type; nonexistent/exploded
/// units and orders outside `ORDER_COUNT_MAX` are ignored — as in C++.
pub(crate) fn apply_unit_state(
    state: &mut GameState,
    team: TeamId,
    unit_id: UnitId,
    data: &UnitStatePacket,
) -> ApplyOutcome {
    let Some(mut unit) = state.unit(unit_id).cloned() else {
        // `Remote_ApplyUnitState`: «unit ... does not exist locally».
        return ApplyOutcome::UnknownUnit;
    };

    if unit.team != team || unit.unit_type as u16 != data.unit_type {
        return ApplyOutcome::Ignored;
    }
    if unit.flags & crate::enums::unit_flags::EXPLODING != 0 {
        return ApplyOutcome::Ignored;
    }

    let (Ok(orders), Ok(order_state), Ok(prior_orders), Ok(prior_state)) = (
        UnitOrder::try_from(data.orders),
        UnitOrderState::try_from(data.state),
        UnitOrder::try_from(data.prior_orders),
        UnitOrderState::try_from(data.prior_state),
    ) else {
        return ApplyOutcome::Malformed;
    };

    unit.orders = orders;
    unit.state = order_state;
    unit.prior_orders = prior_orders;
    unit.prior_state = prior_state;
    unit.disabled_reaction_fire = data.disabled_reaction_fire;

    // `SetParent`/`SetEnemy` in C++ take the unit from `Hash_UnitHash`; a missing
    // id gives `nullptr`, so here — `None`.
    unit.parent_unit = if data.parent_unit_id == 0 {
        None
    } else {
        state
            .unit(UnitId(data.parent_unit_id))
            .map(|parent| parent.id)
    };
    unit.enemy_unit = if data.enemy_unit_id == 0 {
        None
    } else {
        state.unit(UnitId(data.enemy_unit_id)).map(|enemy| enemy.id)
    };

    unit.experience = data.experience;
    unit.transfer_cargo = data.transfer_cargo;
    unit.stealth_dice_roll = data.stealth_dice_roll;
    unit.total_mining = data.total_mining;
    unit.raw_mining = data.raw_mining;
    unit.fuel_mining = data.fuel_mining;
    unit.gold_mining = data.gold_mining;
    unit.build_time = data.build_time;
    unit.build_rate = data.build_rate;
    unit.unit_id = data.unit_id;
    unit.hits = data.hits;
    unit.speed = data.speed;
    unit.shots = data.shots;
    unit.storage = data.storage;
    unit.ammo = data.ammo;

    // Movement/fire points in Rust live in `OrderData` (`unit.target_grid`
    // mirrors `move_to`, as in packet 08 P3).
    let mut order_data = state.order_data(unit_id);
    order_data.move_to = Point::new(data.move_to_grid_x, data.move_to_grid_y);
    order_data.fire_on = Point::new(data.fire_on_grid_x, data.fire_on_grid_y);
    unit.target_grid = order_data.move_to;
    state.set_order_data(unit_id, order_data);

    // `Remote_RelocateUnit`: at the receiver the unit stands on the owner's cell;
    // `write_unit` moves it into `Hash_MapHash`. The **pixel** follows the synced
    // cell (`UnitInfo::SetPosition`, `unitinfo.cpp:1301`): `x/y` is a simulation
    // field and the frame draws the sprite on it (`visual_target`), so a `54` that
    // wrote only the grid left the peer's sprite on the old pixel — the unit was
    // drawn several cells away from the cell its own grid reported and the two
    // players saw it in different places.
    let grid = Point::new(data.grid_x, data.grid_y);
    if unit.grid != grid {
        unit.grid = grid;
        unit_order::update_grid_position(&mut unit);
    }

    state.write_unit(unit_id, unit);
    ApplyOutcome::Applied
}

/// Port of `Remote_ReceiveNetPacket_54` (`remote.cpp:4547-4652`).
///
/// Applies the authoritative state of a remote team, deletes units
/// absent on the owner (except buildings — as `Remote_RemoveExtraUnits`), and
/// aligns id counters/gold/research on the last chunk. The
/// round index is written to [`GameState::state_sync_indices`], which closes
/// the 54 barrier.
pub(crate) fn apply_state_sync(state: &mut GameState, packet: &StateSyncPacket) -> ApplyOutcome {
    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }

    let slot = packet.team.0 as usize;
    // "only the owner may dictate the state of its units" — its own state and
    // teams without the remote type are not applied.
    if state.teams[slot].team_type != TeamKind::Remote {
        return ApplyOutcome::Ignored;
    }

    if state.state_sync_receiving_indices[slot] != packet.sync_index {
        state.state_sync_receiving_indices[slot] = packet.sync_index;
        state.state_sync_unit_ids[slot].clear();
    }

    for (unit_id, data) in &packet.units {
        state.state_sync_unit_ids[slot].push(*unit_id);
        apply_unit_state(state, packet.team, *unit_id, data);
    }

    if packet.is_last {
        let Some(tail) = &packet.tail else {
            return ApplyOutcome::Malformed;
        };

        // Id counters — before deleting extra units, as in C++.
        state.teams[slot].number_of_objects_created = tail.number_of_objects_created;
        state.teams[slot].team_unit_counters = tail.unit_counters;

        remove_extra_units(state, packet.team);
        state.state_sync_unit_ids[slot].clear();

        state.team_units[slot].gold = tail.gold;
        state.teams[slot].stats_gold_spent_on_upgrades = tail.gold_spent_on_upgrades;
        state.teams[slot].research_topics = tail.research;
        state.state_sync_indices[slot] = packet.sync_index;
    }

    ApplyOutcome::Applied
}

/// Port of `Remote_RemoveExtraUnits` (`remote.cpp:4517-4545`).
///
/// Team units absent on the owner are deleted; buildings/ground
/// cover (`STATIONARY | GROUND_COVER`) are not deleted — as in C++.
pub(crate) fn remove_extra_units(state: &mut GameState, team: TeamId) {
    use crate::enums::unit_flags::{EXPLODING, GROUND_COVER};

    let mut owner_unit_ids = state.state_sync_unit_ids[team.0 as usize].clone();
    owner_unit_ids.sort_unstable();

    let mut extra = Vec::new();

    for kind in [
        UnitListKind::GroundCover,
        UnitListKind::MobileLandSea,
        UnitListKind::Stationary,
        UnitListKind::MobileAir,
    ] {
        for &id in state.unit_list(kind) {
            let Some(unit) = state.unit(id) else {
                continue;
            };
            if unit.team != team
                || unit.id.is_no_id()
                || unit.flags & EXPLODING != 0
                || owner_unit_ids.binary_search(&unit.id).is_ok()
            {
                continue;
            }
            if !unit.is_mobile() || unit.flags & GROUND_COVER != 0 {
                continue;
            }
            extra.push(unit.id);
        }
    }

    for id in extra {
        state.destroy_unit(id);
    }
}

// ---------------------------------------------------------------------------
// 10 / 20 / 43 / 12 — upgrades, name, supplies
// ---------------------------------------------------------------------------

/// Order of the 13 attributes of packets 10/20 (`docs/protocol.md` §8.4).
///
/// Matches the assignment order in `Remote_ReceiveNetPacket_10/20`.
pub const UPGRADE_ATTRIBUTE_ORDER: [u8; UPGRADE_VALUE_COUNT] = [
    ATTRIB_TURNS,
    ATTRIB_HITS,
    ATTRIB_ARMOR,
    ATTRIB_ATTACK,
    ATTRIB_SPEED,
    ATTRIB_RANGE,
    ATTRIB_ROUNDS,
    ATTRIB_MOVE_AND_FIRE,
    ATTRIB_SCAN,
    ATTRIB_STORAGE,
    ATTRIB_AMMO,
    ATTRIB_ATTACK_RADIUS,
    ATTRIB_AGENT_ADJUST,
];

pub(crate) fn apply_packet_10(
    state: &mut GameState,
    packet: &crate::input::Packet10UpgradeUnitType,
) -> ApplyOutcome {
    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }

    let index = packet.unit_type as usize;
    if index >= crate::unit_values::UNIT_COUNT {
        return ApplyOutcome::Malformed;
    }

    let Some(team_units) = state.team_units.get_mut(packet.team.0 as usize) else {
        return ApplyOutcome::Ignored;
    };

    let mut values = team_units.current_values[index];
    values.update_version();
    values.mark_as_not_in_use();

    for (attribute, value) in UPGRADE_ATTRIBUTE_ORDER.iter().zip(packet.values.iter()) {
        values.set_attribute(*attribute, i32::from(*value));
    }

    team_units.current_values[index] = values;
    ApplyOutcome::Applied
}

pub(crate) fn apply_packet_20(
    state: &mut GameState,
    packet: &crate::input::Packet20UpgradeUnit,
) -> ApplyOutcome {
    let Some(mut unit) = state.unit(packet.unit).cloned() else {
        return ApplyOutcome::UnknownUnit;
    };

    // The upgrade lands on a copy: base values are shared per type until the first
    // copy (`Remote_ReceiveNetPacket_20`).
    let mut values = unit.base_values;
    values.update_version();
    values.mark_as_in_use();

    for (attribute, value) in UPGRADE_ATTRIBUTE_ORDER.iter().zip(packet.values.iter()) {
        values.set_attribute(*attribute, i32::from(*value));
    }

    unit.base_values = values;
    state.write_unit(packet.unit, unit);
    ApplyOutcome::Applied
}

pub(crate) fn apply_packet_43(
    state: &mut GameState,
    packet: &crate::input::Packet43Rename,
) -> ApplyOutcome {
    let Some(mut unit) = state.unit(packet.unit).cloned() else {
        return ApplyOutcome::UnknownUnit;
    };
    // `Remote_ReceiveNetPacket_43` → `UnitInfo::SetName`: an empty string clears
    // the own name (the C++ `char*` becomes `nullptr`), it does not store `""`.
    unit.set_name(&packet.name);
    state.write_unit(packet.unit, unit);
    ApplyOutcome::Applied
}

pub(crate) fn apply_packet_12(
    state: &mut GameState,
    packet: &crate::input::Packet12MissionSupply,
) -> ApplyOutcome {
    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }

    state.teams[packet.team.0 as usize].stats_gold_spent_on_upgrades =
        packet.gold_spent_on_upgrades;
    state.mission_supplies[packet.team.0 as usize] = Some(packet.clone());
    ApplyOutcome::Applied
}

/// Packet **57** — group selection (BRH extension, see
/// [`crate::input::Packet57GroupSelect`]).
///
/// The oracle's group list is local player input; the port runs one deterministic
/// lockstep simulation on every peer, so the selection itself is replayed here:
/// the rectangle (`Access_MultiSelect`), the Shift+click toggle
/// (`GameManager_UpdateSelection`), the "selected unit becomes the group leader"
/// step (`GameManager_MenuUnitSelect` → `UnitInfo::MoveToFrontInUnitList`) and the
/// group reset (`GameManager_ClickUnit` → `ClearUnitList`).
pub(crate) fn apply_packet_57(
    state: &mut GameState,
    packet: &crate::input::Packet57GroupSelect,
) -> ApplyOutcome {
    use crate::input::GroupSelectMode;

    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }

    match packet.mode {
        GroupSelectMode::Box => {
            crate::access::multi_select(
                state,
                packet.team,
                packet.unit,
                packet.upper,
                packet.lower,
            );
        }
        GroupSelectMode::Toggle => {
            crate::access::toggle_group_member(state, packet.team, packet.unit, packet.member);
        }
        GroupSelectMode::SelectUnit => {
            // Only the owner may reorder its own group (`GameManager_MenuUnitSelect`
            // runs on the unit's owner), so a foreign unit is ignored.
            if let Some(id) = packet.unit {
                if state.unit(id).is_some_and(|unit| unit.team == packet.team) {
                    state.move_to_front_in_group_list(id);
                }
            }
        }
        GroupSelectMode::Dissolve => {
            // Group reset: the oracle clears one unit (`GameManager_ClickUnit` →
            // `unit2->ClearUnitList()`, `game_manager.cpp:6267`); the port drops the
            // whole group of the unit so the selection frame cannot be resumed.
            if let Some(id) = packet.unit {
                if state.unit(id).is_some_and(|unit| unit.team == packet.team) {
                    crate::access::dissolve_group(state, id);
                }
            }
        }
    }

    ApplyOutcome::Applied
}

// ---------------------------------------------------------------------------
// 09 — team state (gold / upgrade spending / research allocation)
// ---------------------------------------------------------------------------

/// `Remote_ReceiveNetPacket_09` (`remote.cpp:2088-2107`).
///
/// Oracle order: validate the team index (`Remote_IsValidTeamIndex`), then assign
/// the absolute gold (`SetGold`), the absolute cumulative
/// `stats_gold_spent_on_upgrades` and the research topics.
///
/// **Research assignment.** Packet 09 is what carries `ResearchMenu_OnClick_Done`
/// over the command channel (the port's UI may not write the simulation): the
/// `allocation` entry of every topic is the **menu target** the player committed,
/// and applying it is exactly the C++ loop
/// ([`GameState::set_research_allocation`]): each powered-on `RESEARCH` center keeps
/// its topic while the count lasts, moves to the first topic with room, or is
/// powered off. `research_level`/`turns_to_complete` are informational here — the
/// same loop recomputes them from the target, so a sender that puts the *resulting*
/// values in those fields (the oracle does) is applied identically.
///
/// The `team_units.gold` / `stats_gold_spent_on_upgrades` / array writes are the
/// oracle's field-by-field assignment; the loop only runs when the packet's array
/// differs from the current one, so a gold-only commit (the upgrade menu copies the
/// team state verbatim) never touches the centers.
///
/// **Team name.** C++ writes the `SmartString` into
/// `settings[menu_team_name_setting[team]]`; the team name is a UI preference, not
/// simulation state, and `max_core` does not own preferences. The field stays in the
/// packet for wire compatibility and is applied by the application layer.
pub(crate) fn apply_packet_09(state: &mut GameState, packet: &Packet09TeamState) -> ApplyOutcome {
    if !is_valid_team_index(packet.team) {
        return ApplyOutcome::Ignored;
    }

    let index = packet.team.0 as usize;

    let Some(team_units) = state.team_units.get_mut(index) else {
        return ApplyOutcome::Ignored;
    };

    team_units.gold = packet.gold;

    let (targets, research_changed) = {
        let Some(team) = state.teams.get_mut(index) else {
            return ApplyOutcome::Ignored;
        };

        team.stats_gold_spent_on_upgrades = packet.gold_spent_on_upgrades;

        let mut targets = [0u32; crate::enums::RESEARCH_TOPIC_COUNT];
        for (slot, incoming) in targets.iter_mut().zip(packet.research.iter()) {
            *slot = incoming.allocation;
        }

        // A packet that repeats the current array is a gold-only commit (the
        // upgrade screen copies the team state verbatim): the loop is skipped, so
        // buying an upgrade never touches the research centers. Any difference
        // (`allocation`, and the level/turns the loop recomputes) is a research
        // commit and takes the `Done` path.
        (targets, team.research_topics != packet.research)
    };

    if research_changed {
        state.set_research_allocation(packet.team, targets);
    }

    ApplyOutcome::Applied
}
