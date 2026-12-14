//! The bulldozer clearing sprite shift — `UnitInfo::PositionInTape` for
//! `ORDER_CLEAR` (`units_manager.cpp:4094-4129`, `unitinfo.cpp:4414-4483`).
//!
//! `UnitsManager_StartClearing` parents the large tape to the bulldozer and
//! drives it into the tape centre; after the rubble is demolished the utilities
//! are already removed (`UnitInfo::SpawnNewUnit`, `unitinfo.cpp:3464`) while the
//! sprite still glides back out of the centre. The clear starts on the rubble's
//! anchor cell (`TaskRemoveRubble::Execute`, `taskremoverubble.cpp:102`), which
//! is the tape's NW corner.

use max_app::buildsite::tape_center_offset;
use max_core::enums::{unit_flags, UnitOrder, UnitOrderState, UnitType};
use max_core::game::OrderData;
use max_core::geo::Point;
use max_core::team::TeamId;
use max_core::universe::GameUniverse;

#[test]
fn tape_center_offset_applies_to_the_bulldozer_clearing() {
    let mut state = GameUniverse::default();
    let grid = Point::new(20, 20);
    let bulldozer = state
        .spawn_unit(
            UnitType::Bulldozer,
            TeamId::RED,
            grid,
            unit_flags::MOBILE_LAND_UNIT,
        )
        .expect("bulldozer");
    let tape = state
        .spawn_unit(UnitType::LargeTape, TeamId::RED, grid, 0)
        .expect("clearing tape");
    state.unit_mut(tape).expect("tape").parent_unit = Some(bulldozer);
    state.unit_mut(bulldozer).expect("bulldozer").orders = UnitOrder::Clear;
    state.unit_mut(bulldozer).expect("bulldozer").state = UnitOrderState::InProgress;

    let unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
    assert_eq!(
        tape_center_offset(state.snapshot(), &unit),
        (32, 32),
        "the clearing bulldozer works in the middle of the 2×2 wreck"
    );

    // The drive-in also shifts the sprite (`AWAIT_TAPE_POSITIONING`).
    state.unit_mut(bulldozer).expect("bulldozer").orders = UnitOrder::AwaitTapePositioning;
    state.unit_mut(bulldozer).expect("bulldozer").state = UnitOrderState::TapePositioningDeinit;
    state.unit_mut(bulldozer).expect("bulldozer").moved = 0;
    let unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
    assert_eq!(
        tape_center_offset(state.snapshot(), &unit),
        (32, 32),
        "the drive-in starts from the tape centre"
    );

    // The drive-off: the utilities are already removed
    // (`UnitInfo::SpawnNewUnit`, `unitinfo.cpp:3464`), but the sprite glides NW.
    state.destroy_unit(tape);
    state.set_order_data(
        bulldozer,
        OrderData {
            move_to: grid,
            fire_on: Point::ZERO,
        },
    );
    state.unit_mut(bulldozer).expect("bulldozer").state = UnitOrderState::TapePositioningLeave;
    for moved in 0..=4u8 {
        state.unit_mut(bulldozer).expect("bulldozer").moved = moved;
        let unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
        let step = i32::from(moved);
        assert_eq!(
            tape_center_offset(state.snapshot(), &unit),
            (32 - 8 * step, 32 - 8 * step),
            "step {moved}: the bulldozer drives back NW out of the tape centre"
        );
    }
}
