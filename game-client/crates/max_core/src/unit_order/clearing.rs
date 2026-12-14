//! Rubble clearing: the fence/zone marker deployment (`UnitsManager_StartClearing`).

use super::*;

/// `UnitsManager_StartClearing` (`units_manager.cpp:4094-4129`): the fence and the
/// zone marker of a rubble-clearing site.
///
/// The cone/tape pair is chosen by the **parent's** `BUILDING` flag — `LRGCONES`/
/// `LRGTAPE` for large (building) rubble, `SMLCONES`/`SMLTAPE` otherwise
/// (`:4102-4109`) — and laid on the rubble's cell. The tape is parented to the
/// clearer (`:4114`): `PositionInTape` reads the site anchor from there.
///
/// The oracle's clearing always starts with the bulldozer standing **on the
/// rubble's anchor cell** (`TaskRemoveRubble::Execute`, `taskremoverubble.cpp:102`;
/// the player path stages the same pair in `UnitsManager_Popup_OnClick_StopRemove`,
/// `units_manager.cpp:1098-1109`), so the large tape's NW corner is the clearer:
/// [`tape_enter_direction`] / [`position_in_tape`] drive it into the tape centre
/// and back out, exactly as a constructor does.
///
/// Returns the tape id and type; the caller issues the tape-positioning drive-in
/// for the large tape (`units_manager.cpp:4120-4122`).
pub(crate) fn deploy_clearing_site(
    state: &mut GameState,
    clearer: UnitId,
    parent_type: UnitType,
    site: Point,
) -> Option<(UnitId, UnitType)> {
    let team = state.unit(clearer)?.team;

    let (tape_type, cone_type) =
        if access::unit_type_flags(parent_type) & crate::enums::unit_flags::BUILDING != 0 {
            (UnitType::LargeTape, UnitType::LargeCones)
        } else {
            (UnitType::SmallTape, UnitType::SmallCones)
        };

    let cones = state.spawn_unit(cone_type, team, site, 0);
    if let Some(id) = cones {
        production::set_site_unit_orders(state, id, None);
    }

    let tape = state.spawn_unit(tape_type, team, site, 0)?;
    if let Some(unit) = state.unit_mut(tape) {
        unit.angle = 0;
        unit.storage = 0;
    }
    production::set_site_unit_orders(state, tape, Some(clearer));

    Some((tape, tape_type))
}
