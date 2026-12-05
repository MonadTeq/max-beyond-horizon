//! Attack target eligibility and the target searches of `Access_*`.
//! Split from `access` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Attack targets
// ---------------------------------------------------------------------------

/// `Access_GetValidAttackTargetTypes` (`access.cpp:1841`).
pub fn valid_attack_target_types(unit_type: UnitType) -> u32 {
    use UnitType::*;
    match unit_type {
        Scout | Infiltrator | Infantry | Corvette | Gunboat | Submarine | MissileCruiser
        | Bomber | Juggernaut | AlienTank | AlienAssaultGun | Tank | AssaultGun
        | RocketLauncher | MissileCrawler | GunTurret | Artillery | MissileLauncher => {
            MOBILE_SEA_UNIT | MOBILE_LAND_UNIT | STATIONARY
        }
        Escort | Fighter | MobileAntiAir | AntiAir => MOBILE_AIR_UNIT,
        AlienPlane => MOBILE_AIR_UNIT | MOBILE_SEA_UNIT | MOBILE_LAND_UNIT | STATIONARY,
        LandMine | SeaMine => MOBILE_SEA_UNIT | MOBILE_LAND_UNIT,
        _ => 0,
    }
}

/// `Access_IsValidAttackTargetTypeEx` (`access.cpp:1890`).
pub fn is_valid_attack_target_type_ex(
    attacker: UnitType,
    target: UnitType,
    mut target_flags: u32,
) -> bool {
    use UnitType::*;
    match target {
        Bridge | WaterPlatform | SeaMine => target_flags = MOBILE_LAND_UNIT,
        Submarine => match attacker {
            Bomber | Submarine | Corvette | AlienPlane | SeaMine => {}
            _ => return false,
        },
        LargeTape | SmallTape => return false,
        _ => {}
    }

    target_flags & valid_attack_target_types(attacker) != 0
}

/// `Access_IsValidAttackTargetType` (`access.cpp:1939`).
#[inline]
pub fn is_valid_attack_target_type(attacker: UnitType, target: UnitType) -> bool {
    is_valid_attack_target_type_ex(attacker, target, unit_type_flags(target))
}

/// `Access_IsValidAttackTargetEx` (`access.cpp:1922`).
pub(crate) fn is_valid_attack_target_ex(
    state: &GameState,
    attacker: UnitType,
    target: UnitType,
    target_flags: u32,
    point: Point,
) -> bool {
    let surface = surface_type(state, point);

    if (attacker == UnitType::Submarine || attacker == UnitType::Corvette)
        && surface != SURFACE_TYPE_WATER
        && surface != SURFACE_TYPE_COAST
    {
        return false;
    }

    is_valid_attack_target_type_ex(attacker, target, target_flags)
}

/// `Access_IsValidAttackTarget(attacker, target, point)` (`access.cpp:1968`).
pub(crate) fn is_valid_attack_target_point(
    state: &GameState,
    attacker: &UnitInfo,
    target: &UnitInfo,
    point: Point,
) -> bool {
    let mut target_flags = target.flags;
    let mut target_type = target.unit_type;

    if attacker.is_air() && attacker.flags & HOVERING == 0 {
        return false;
    }

    if target.is_air() && target_flags & HOVERING == 0 {
        target_flags &= !MOBILE_AIR_UNIT;
        target_flags |= MOBILE_LAND_UNIT;
    }

    if target_type == UnitType::LargeTape || target_type == UnitType::SmallTape {
        let Some(parent) = target.parent_unit.and_then(|id| state.unit(id)) else {
            return false;
        };
        target_type = parent.unit_type;
    }

    is_valid_attack_target_ex(state, attacker.unit_type, target_type, target_flags, point)
}

/// `Access_IsValidAttackTarget(attacker, target)` (`access.cpp:1995`).
#[inline]
pub(crate) fn is_valid_attack_target(
    state: &GameState,
    attacker: &UnitInfo,
    target: &UnitInfo,
) -> bool {
    is_valid_attack_target_point(state, attacker, target, target.grid)
}

/// `Access_IsUnitBusyAtLocation` (`access.cpp:1949`).
pub(crate) fn is_unit_busy_at_location(state: &GameState, unit: &UnitInfo) -> bool {
    for id in state.units_at(unit.grid).iter().copied() {
        let Some(other) = state.unit(id) else {
            continue;
        };
        if (other.is_sea() || other.is_ground() || other.is_amphibious() || !other.is_mobile())
            && other.flags & GROUND_COVER == 0
            && other.orders != UnitOrder::Idle
        {
            return true;
        }
    }
    false
}

/// `Access_GetAttackTarget` (`access.cpp:1999`).
pub(crate) fn get_attack_target(
    state: &GameState,
    unit: &UnitInfo,
    grid: Point,
    mode: bool,
) -> Option<UnitId> {
    let mut normal_unit = false;
    let mut result = None;

    if grid.x < 0
        || grid.y < 0
        || grid.x >= crate::geo::MAP_WIDTH
        || grid.y >= crate::geo::MAP_HEIGHT
    {
        return None;
    }

    for id in state.units_at(grid).iter().copied() {
        let Some(other) = state.unit(id) else {
            continue;
        };

        if other.team == unit.team {
            if other.flags & crate::enums::unit_flags::MISSILE_UNIT == 0 {
                normal_unit = true;
            }
        } else if other.flags & SELECTABLE != 0
            && other.orders != UnitOrder::Explode
            && other.state != UnitOrderState::Destroy
            && other.orders != UnitOrder::Idle
            && is_valid_attack_target_point(state, unit, other, grid)
        {
            if mode {
                // `mode == true`: SpotByTeam is performed by the caller layer
                // (C++ does it here; Rust needs a mutable reference).
            }

            if other.is_visible_to_team(unit.team) {
                result = Some(id);
                break;
            }
        }
    }

    if let Some(id) = result {
        let unit_ref = state.unit(id)?;
        if unit_ref.unit_type == UnitType::LargeTape || unit_ref.unit_type == UnitType::SmallTape {
            return unit_ref.parent_unit;
        }
        if normal_unit && unit_ref.flags & GROUND_COVER != 0 {
            return None;
        }
    }

    result
}

/// `Access_GetAttackTarget2` (`access.cpp:2077`) — a target not yet visible
/// to the attacker (spotting on fire).
pub(crate) fn get_attack_target2(
    state: &GameState,
    unit: &UnitInfo,
    grid: Point,
) -> Option<UnitId> {
    if grid.x < 0
        || grid.y < 0
        || grid.x >= crate::geo::MAP_WIDTH
        || grid.y >= crate::geo::MAP_HEIGHT
    {
        return None;
    }

    for id in state.units_at(grid).iter().copied() {
        let Some(other) = state.unit(id) else {
            continue;
        };
        if other.team != unit.team
            && !other.is_visible_to_team(unit.team)
            && other.orders != UnitOrder::Idle
            && is_valid_attack_target(state, unit, other)
        {
            return Some(id);
        }
    }

    None
}

/// `Access_GetTeamUnit` (`access.cpp:1804`).
pub(crate) fn get_team_unit(
    state: &GameState,
    grid: Point,
    team: TeamId,
    flags: u32,
) -> Option<UnitId> {
    get_team_unit_matching(state, grid, team, |other| other.flags & flags != 0)
}

/// [`get_team_unit`] with a typed environment filter instead of the raw
/// `MOBILE_*` mask — the same `Access_GetTeamUnit` (`access.cpp:1804`).
///
/// A unit matches if its environment (instance classification by `unit.flags`,
/// [`UnitInfo::environment`]) is among `environments`. For flags from `SC_UNITS`
/// this is bit-for-bit the same as the C++ raw mask: the `MOBILE_LAND_UNIT` bit is
/// `[Environment::Ground, Environment::Amphibious]` (it includes amphibians),
/// the `MOBILE_SEA_UNIT` bit — `[Environment::Sea, Environment::Amphibious]`, the
/// `MOBILE_AIR_UNIT` bit — `[Environment::Air]`. At the same time `[Environment::Ground]`
/// is **narrower** than the bit: pure ground units only, without amphibians.
///
/// A divergence from the raw mask is possible only with manually assembled
/// contradictory flags (for example `MOBILE_AIR_UNIT` together with
/// `MOBILE_LAND_UNIT`): the classification gives priority to `Air`, while the
/// `MOBILE_LAND_UNIT` bit would match in C++. In `SC_UNITS` and at runtime such flags
/// do not occur (`HOVERING` is a separate flight bit), so in-game behavior does not
/// change.
pub(crate) fn get_team_unit_by_environments(
    state: &GameState,
    grid: Point,
    team: TeamId,
    environments: &[Environment],
) -> Option<UnitId> {
    get_team_unit_matching(state, grid, team, |other| {
        other
            .environment()
            .is_some_and(|environment| environments.contains(&environment))
    })
}

/// The common `Access_GetTeamUnit` walk: `matches` replaces the
/// `other.flags & flags != 0` check, two passes and tape handling — as in C++.
pub(crate) fn get_team_unit_matching(
    state: &GameState,
    grid: Point,
    team: TeamId,
    matches: impl Fn(&UnitInfo) -> bool,
) -> Option<UnitId> {
    if grid.x < 0
        || grid.y < 0
        || grid.x >= crate::geo::MAP_WIDTH
        || grid.y >= crate::geo::MAP_HEIGHT
    {
        return None;
    }

    let mut result = None;

    for id in state.units_at(grid).iter().copied() {
        let Some(other) = state.unit(id) else {
            continue;
        };
        if other.team == team
            && matches(other)
            && other.orders != UnitOrder::Idle
            && !other.id.is_no_id()
            && other.unit_type != UnitType::LargeTape
            && other.unit_type != UnitType::SmallTape
            && other.flags & GROUND_COVER == 0
        {
            result = Some(id);
            break;
        }
    }

    if result.is_none() {
        for id in state.units_at(grid).iter().copied() {
            let Some(other) = state.unit(id) else {
                continue;
            };
            if other.team == team
                && matches(other)
                && other.orders != UnitOrder::Idle
                && !other.id.is_no_id()
            {
                result = Some(id);
                break;
            }
        }
    }

    if let Some(id) = result {
        let unit = state.unit(id)?;
        if unit.unit_type == UnitType::LargeTape || unit.unit_type == UnitType::SmallTape {
            return unit.parent_unit;
        }
    }

    result
}

/// `Access_GetActiveUnitWithFlags` (`access.cpp:1492`).
pub(crate) fn get_active_unit_with_flags(
    state: &GameState,
    grid: Point,
    flags: u32,
) -> Option<UnitId> {
    if grid.x < 0
        || grid.y < 0
        || grid.x >= crate::geo::MAP_WIDTH
        || grid.y >= crate::geo::MAP_HEIGHT
    {
        return None;
    }

    for id in state.units_at(grid).iter().copied() {
        let Some(unit) = state.unit(id) else { continue };
        if unit.flags & flags != 0
            && unit.flags & GROUND_COVER == 0
            && unit.orders != UnitOrder::Idle
        {
            return Some(id);
        }
    }

    None
}

/// `Access_GetBridge` (`access.cpp:1533`) — the bridge standing on the cell.
///
/// `UnitsManager_ActivateUnit` uses it for a naval unit released onto a bridge
/// cell: the bridge is raised (`ORDER_MOVE`/`ORDER_STATE_ELEVATE`) so the ship
/// can pass underneath (`units_manager.cpp:3891-3897`).
pub(crate) fn get_bridge(state: &GameState, grid: Point) -> Option<UnitId> {
    if grid.x < 0
        || grid.y < 0
        || grid.x >= crate::geo::MAP_WIDTH
        || grid.y >= crate::geo::MAP_HEIGHT
    {
        return None;
    }

    state.units_at(grid).iter().copied().find(|id| {
        state
            .unit(*id)
            .is_some_and(|unit| unit.unit_type == UnitType::Bridge)
    })
}

/// `Access_GetEnemyMineOnSentry` (`access.cpp:2050`).
pub(crate) fn get_enemy_mine_on_sentry(
    state: &GameState,
    team: TeamId,
    grid: Point,
) -> Option<UnitId> {
    for id in state.units_at(grid).iter().copied() {
        let Some(unit) = state.unit(id) else { continue };
        if (unit.unit_type == UnitType::LandMine || unit.unit_type == UnitType::SeaMine)
            && unit.team != team
            && unit.orders == UnitOrder::Sentry
        {
            return Some(id);
        }
    }
    None
}

/// `Access_TriggerEnemyMine` (`access.cpp:2068`): a detected mine explodes.
pub(crate) fn trigger_enemy_mine(state: &mut GameState, team: TeamId, grid: Point) {
    let Some(mine) = get_enemy_mine_on_sentry(state, team, grid) else {
        return;
    };

    state.set_order(mine, UnitOrder::Explode, UnitOrderState::Explode);
    if let Some(unit) = state.unit_mut(mine) {
        unit.set_visible_to_team(team, true);
    }
    if let Some(mut unit) = state.unit(mine).cloned() {
        unit.spot_by_team(team);
        state.write_unit(mine, unit);
    }
}
