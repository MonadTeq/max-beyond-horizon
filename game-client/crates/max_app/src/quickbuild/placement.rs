//! Placement validation of the quick-build preview (`quickbuild.cpp:353-481`).
//!
//! Split from `quickbuild` under HR-2.2; behaviour-neutral.

use super::*;

/// `QuickBuild_GetTargetUnit` (`quickbuild.cpp:514-563`): the unit a right-click
/// build order goes to.
///
/// The scan skips the preview, takes a team unit with `GROUND_COVER`,
/// `HARVSTER`/`WALDO`, or any non-idle/stationary one. An ALIEN target is only one
/// of its special types.
pub(crate) fn target_unit(
    state: &StateRef<'_>,
    preview: Option<max_core::unit::UnitId>,
    cell: Point,
    team: TeamId,
) -> Option<max_core::unit::UnitId> {
    state.map().index(cell.x, cell.y)?;

    for id in state.units_at(cell).iter().copied() {
        if Some(id) == preview {
            continue;
        }
        let Some(unit) = state.unit(id) else {
            continue;
        };
        if unit.team != team {
            continue;
        }

        let unit_type = unit.unit_type;

        if team == TeamId(4)
            && matches!(
                unit_type,
                UnitType::MonopoleMine
                    | UnitType::SupportPlant
                    | UnitType::RecreationCenter
                    | UnitType::AlienTank
                    | UnitType::AlienAssaultGun
                    | UnitType::AlienPlane
            )
        {
            return Some(id);
        }

        if unit.flags & unit_flags::GROUND_COVER != 0
            || matches!(unit_type, UnitType::Harvester | UnitType::DeadWaldo)
        {
            return Some(id);
        }

        if unit.orders != UnitOrder::Idle || unit.flags & unit_flags::STATIONARY != 0 {
            return Some(id);
        }
    }

    None
}

/// `QuickBuild_IsPlacementValid` (`quickbuild.cpp:353-481`).
///
/// The map hash is not modified: the preview unit is a normal unit and is skipped
/// by the scan, so the oracle's temporary `Hash_MapHash.Remove` is not needed here.
pub fn is_placement_valid(
    state: &StateRef<'_>,
    unit_type: UnitType,
    team: TeamId,
    cell: Point,
) -> bool {
    let flags = max_core::access::unit_type_flags(unit_type);
    let building = flags & unit_flags::BUILDING != 0;
    let accessible = |point: Point| {
        state.is_accessible(
            unit_type,
            team,
            point,
            max_core::access::ACCESS_MODIFIER_IGNORE_VISIBILITY
                | max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
        ) != 0
    };
    let in_map = |point: Point| state.map().index(point.x, point.y).is_some();

    let mut result = if building {
        let size = 2;

        in_map(cell)
            && (0..size).all(|dy| {
                (0..size).all(|dx| {
                    let point = Point::new(cell.x + dx, cell.y + dy);

                    in_map(point) && accessible(point)
                })
            })
    } else {
        if state.modified_surface_type(cell, false) == max_core::access::SURFACE_TYPE_AIR {
            false
        } else if matches!(unit_type, UnitType::LandMine | UnitType::SeaMine) {
            let mut has_cover = false;
            let mut has_blocker = false;

            for id in state.units_at(cell).iter().copied() {
                let Some(other) = state.unit(id) else {
                    continue;
                };
                let other_type = other.unit_type;

                match unit_type {
                    UnitType::LandMine => {
                        if matches!(
                            other_type,
                            UnitType::Bridge
                                | UnitType::Road
                                | UnitType::LargeRubble
                                | UnitType::SmallRubble
                        ) {
                            has_cover = true;
                        }
                    }
                    UnitType::SeaMine => {
                        if other_type == UnitType::Bridge {
                            has_cover = true;
                        }
                    }
                    _ => {}
                }

                if matches!(other_type, UnitType::LandMine | UnitType::SeaMine) {
                    has_blocker = true;
                    break;
                }
                if (other.orders != UnitOrder::Idle || other.flags & unit_flags::STATIONARY != 0)
                    && !matches!(
                        other_type,
                        UnitType::Bridge
                            | UnitType::Road
                            | UnitType::LargeRubble
                            | UnitType::SmallRubble
                            | UnitType::WaterPlatform
                            | UnitType::Connector
                    )
                {
                    has_blocker = true;
                    break;
                }
            }

            if has_cover && !has_blocker {
                true
            } else {
                accessible(cell)
            }
        } else {
            accessible(cell)
        }
    };

    // Landed aircraft need a landing pad (`quickbuild.cpp:433-454`).
    if result
        && unit_type != UnitType::LandingPad
        && flags & unit_flags::MOBILE_AIR_UNIT != 0
        && flags & unit_flags::HOVERING == 0
    {
        let occupied = !state.units_at(cell).is_empty();

        if occupied {
            let pad = state.units_at(cell).iter().copied().any(|id| {
                state.unit(id).is_some_and(|unit| {
                    unit.unit_type == UnitType::LandingPad
                        && (unit.orders != UnitOrder::Idle
                            || unit.flags & unit_flags::STATIONARY != 0)
                })
            });

            if !pad {
                result = false;
            }
        }
    }

    // No placement on enemy mines (`quickbuild.cpp:457-472`).
    if result {
        if building {
            for dy in 0..2 {
                for dx in 0..2 {
                    if state.has_enemy_mine_on_sentry(team, Point::new(cell.x + dx, cell.y + dy)) {
                        result = false;
                    }
                }
            }
        } else if state.has_enemy_mine_on_sentry(team, cell) {
            result = false;
        }
    }

    result
}
