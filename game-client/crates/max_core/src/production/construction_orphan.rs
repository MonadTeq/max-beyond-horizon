//! Orphan construction-site repair (the empty-frame cleanup).
//!
//! Split from `construction_site.rs` under HR-2.2: the turn-close cleanup grew a
//! second driver (the reference AI re-tasks builders) and the parent file was over
//! the 800-line production lock.

use super::*;

/// Whether a mobile builder is still actively constructing at `site`:
/// `ORDER_BUILD`/`HALT_BUILDING*`/`AWAIT_TAPE_POSITIONING` on its own footprint, or
/// a finished builder still parented to its building. A stale `build_list` on an
/// idle or moving builder does not keep a site alive.
fn builder_is_actively_constructing(builder: &UnitInfo, site: Point, tape: &UnitInfo) -> bool {
    if builder.hits == 0 {
        return false;
    }

    if builder.parent_unit.is_some() {
        return true;
    }

    let ordered = matches!(
        builder.orders,
        UnitOrder::Build
            | UnitOrder::HaltBuilding
            | UnitOrder::HaltBuilding2
            | UnitOrder::AwaitTapePositioning
    );

    ordered
        && (!builder.build_list.is_empty()
            || site_covers(tape.unit_type, tape.grid, builder.grid)
            || builder.target_grid == site)
}

/// Whether a mobile builder without the tape parent link is still working this
/// specific site: a construction order and a position (or movement goal) inside the
/// tape footprint. A builder that is merely constructing something somewhere else
/// must not keep this orphan alive.
fn builder_is_working_site(builder: &UnitInfo, site: Point, tape: &UnitInfo) -> bool {
    if builder.hits == 0 {
        return false;
    }

    let ordered = matches!(
        builder.orders,
        UnitOrder::Build
            | UnitOrder::HaltBuilding
            | UnitOrder::HaltBuilding2
            | UnitOrder::AwaitTapePositioning
    );

    ordered && (site_covers(tape.unit_type, tape.grid, builder.grid) || builder.target_grid == site)
}

/// Removes construction-site utilities whose builder is no longer building: the
/// tape, cones and slab of a site that has no building and no active constructor.
///
/// The tape's parent is the builder that owns the site. A missing, dead or
/// other-team parent is an orphan, and so is an idle or moving builder that still
/// carries the stale `build_list` of an abandoned order (a new order does not clear
/// the list, so testing it alone kept the tape forever — the empty frame left after
/// the reference AI re-tasked a builder). A live site is kept only while its
/// builder is in a construction order (`ORDER_BUILD`, `HALT_BUILDING*`,
/// `AWAIT_TAPE_POSITIONING`), is parented to a finished building, or when a
/// building stands on the footprint. Runs on load and at each team's turn close for
/// every driver, so the reference AI's re-tasked builders cannot leave a ribbon
/// behind.
pub(crate) fn clear_orphaned_construction_sites(state: &mut GameState, team: TeamId) {
    let mut sites = Vec::new();

    for id in state.unit_list(UnitListKind::GroundCover).to_vec() {
        let Some(tape) = state.unit(id).cloned() else {
            continue;
        };

        if tape.team != team || !matches!(tape.unit_type, UnitType::LargeTape | UnitType::SmallTape)
        {
            continue;
        }

        let size: i16 = if tape.unit_type == UnitType::LargeTape {
            2
        } else {
            1
        };
        let building_on_site = (0..size).any(|dy| {
            (0..size).any(|dx| {
                let cell = Point::new(tape.grid.x + dx, tape.grid.y + dy);
                state.units_at(cell).iter().any(|id| {
                    state.unit(*id).is_some_and(|unit| {
                        unit.team == team
                            && unit.is_building()
                            && !matches!(
                                unit.unit_type,
                                UnitType::LargeTape
                                    | UnitType::SmallTape
                                    | UnitType::LargeSlab
                                    | UnitType::SmallSlab
                                    | UnitType::LargeCones
                                    | UnitType::SmallCones
                            )
                    })
                })
            })
        });

        let builder_active = tape
            .parent_unit
            .and_then(|parent| state.unit(parent))
            .filter(|builder| builder.team == team)
            .is_some_and(|builder| builder_is_actively_constructing(builder, tape.grid, &tape));

        // A parent link can be lost while the builder is still working the site; a
        // live builder in a construction order on (or walking to) the footprint
        // keeps the utilities, even without the tape's parent pointer.
        let other_active_builder = !builder_active
            && !building_on_site
            && state
                .unit_list(UnitListKind::MobileLandSea)
                .iter()
                .any(|id| {
                    state.unit(*id).is_some_and(|builder| {
                        builder.team == team && builder_is_working_site(builder, tape.grid, &tape)
                    })
                });

        if !building_on_site && !builder_active && !other_active_builder {
            sites.push(tape.grid);
        }
    }

    for site in sites {
        crate::access::destroy_utilities(state, site, true, false, false, false);
    }
}
