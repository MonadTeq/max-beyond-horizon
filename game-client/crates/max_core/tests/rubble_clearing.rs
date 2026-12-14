//! Bulldozer clearing of rubble through the real order machine.
//!
//! Oracle: `UnitsManager_ProcessOrderClear`/`UnitsManager_StartClearing`
//! (`units_manager.cpp:3021-3027`, `:4094-4129`) — the cone/tape fence on the
//! rubble cell, the constructor-style tape drive-in for `LRGTAPE`, the working
//! pose (`DrawSpriteFrame(image_index + 8)`) and the drive-off after
//! `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3441-3487`).

use max_core::enums::{Surface, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use max_core::TeamClan;

fn state() -> GameUniverse {
    let mut state = GameUniverse::default();
    state.set_play_mode(max_core::enums::PlayMode::TurnBased);
    state.set_game_state(max_core::enums::GameStateType::InGame);
    state.teams_mut()[0].team_type = TeamKind::Player;
    state.teams_mut()[1].team_type = TeamKind::Computer;
    state.team_units_table_mut()[0] = TeamUnits::with_clan(TeamClan::Random);
    state.team_units_table_mut()[1] = TeamUnits::with_clan(TeamClan::Random);
    state.ai_mut().all_visible = true;

    for tile in state.map_mut().surface.tiles_mut().iter_mut() {
        *tile = Surface::LAND;
    }

    state
}

fn spawn(
    state: &mut GameUniverse,
    unit_type: UnitType,
    team: TeamId,
    grid: Point,
) -> max_core::UnitId {
    state.spawn_unit(unit_type, team, grid, 0).expect("spawn")
}

fn units_of(state: &GameUniverse, unit_type: UnitType) -> Vec<max_core::UnitId> {
    state
        .snapshot()
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            state
                .snapshot()
                .unit(*id)
                .map(|unit| unit.unit_type == unit_type)
                .unwrap_or(false)
        })
        .collect()
}

/// Owner defect (save4.dta): clearing **large** rubble must be a
/// constructor-style drive onto the rubble centre, fence the area with
/// `LRGCONES` + `LRGTAPE` and play the clearing pose.
///
/// Oracle: `UnitsManager_StartClearing` (`units_manager.cpp:4094-4129`) deploys
/// the cone/tape pair on the rubble cell, parents the tape to the bulldozer,
/// drives it into the tape centre (`AWAIT_TAPE_POSITIONING`/`POSITIONING_INIT`)
/// and switches the working pose (`DrawSpriteFrame(image_index + 8)`). On
/// completion `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3441-3487`) demolishes the
/// rubble, removes the utilities, returns the idle pose (`- 8`) and — for a
/// building wreck — drives the bulldozer back out of the tape centre
/// (`AWAIT_TAPE_POSITIONING`/`DEINIT`).
#[test]
fn large_rubble_clearing_fences_the_site_and_drives_into_the_tape() {
    let mut state = state();
    state.set_active_turn_team(TeamId::RED);

    let cell = Point::new(16, 16);
    let rubble = spawn(&mut state, UnitType::LargeRubble, TeamId::RED, cell);
    let bulldozer = spawn(&mut state, UnitType::Bulldozer, TeamId::RED, cell);
    let idle_image_index = state
        .snapshot()
        .unit(bulldozer)
        .expect("bulldozer")
        .image_index;

    // `UnitsManager_Popup_OnClick_StopRemove` (`units_manager.cpp:1098-1109`):
    // parent + `build_time = 4` (a building wreck) before `ORDER_CLEAR`/`INIT`.
    {
        let mut unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
        unit.parent_unit = Some(rubble);
        unit.build_time = 4;
        unit.orders = UnitOrder::Clear;
        unit.state = UnitOrderState::Init;
        state.write_unit(bulldozer, unit);
    }

    // `UnitsManager_ProcessOrderClear`/`INIT` → `UnitsManager_StartClearing`.
    state.process_orders();

    let unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
    assert_eq!(
        (unit.orders, unit.state),
        (
            UnitOrder::AwaitTapePositioning,
            UnitOrderState::TapePositioningInit
        ),
        "the large tape starts the constructor-style drive-in"
    );
    assert_eq!(
        unit.image_index,
        idle_image_index.saturating_add(8),
        "StartClearing: DrawSpriteFrame(image_index + 8)"
    );

    let cones = units_of(&state, UnitType::LargeCones);
    let tapes = units_of(&state, UnitType::LargeTape);
    assert_eq!(cones.len(), 1, "the clearing area is fenced with LRGCONES");
    assert_eq!(tapes.len(), 1, "the clearing area is marked with LRGTAPE");
    let cones = state.snapshot().unit(cones[0]).expect("cones");
    let tape = state.snapshot().unit(tapes[0]).expect("tape");
    assert_eq!(cones.grid, cell, "the fence stands on the rubble cell");
    assert_eq!(tape.grid, cell, "the zone marker stands on the rubble cell");
    assert_eq!(
        tape.parent_unit,
        Some(bulldozer),
        "StartClearing: tape_unit->SetParent(unit)"
    );

    // The drive-in: four 8 px steps, then `RestoreOrders` back to the clearing
    // order — the bulldozer works in the middle of the 2×2 wreck.
    for _ in 0..8 {
        state.process_orders();
        if state
            .snapshot()
            .unit(bulldozer)
            .is_some_and(|unit| unit.orders == UnitOrder::Clear)
        {
            break;
        }
    }
    let unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Clear, UnitOrderState::InProgress),
        "PositionInTape restores the clearing order"
    );
    assert_eq!(
        unit.grid, cell,
        "the bulldozer's cell stays on the rubble anchor"
    );

    // `GameManager_SpawnNewUnits` (`game_manager.cpp:8076-8094`): four turns at
    // rate 1, then `SpawnNewUnit`.
    for _ in 0..4 {
        state.progress_build_state(TeamId::RED);
    }

    assert!(
        state.snapshot().unit(rubble).is_none(),
        "the large rubble is demolished"
    );
    assert!(
        units_of(&state, UnitType::LargeCones).is_empty()
            && units_of(&state, UnitType::LargeTape).is_empty(),
        "the clearing utilities are removed"
    );
    let unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
    assert_eq!(
        unit.image_index, idle_image_index,
        "SpawnNewUnit: DrawSpriteFrame(image_index - 8)"
    );
    assert_eq!(
        (unit.orders, unit.state),
        (
            UnitOrder::AwaitTapePositioning,
            UnitOrderState::TapePositioningDeinit
        ),
        "for building rubble the constructor-style drive-off starts"
    );
    assert_eq!(unit.parent_unit, None, "SpawnNewUnit clears the parent");
    assert_eq!(
        state.snapshot().order_data(bulldozer).move_to,
        cell,
        "move_to_grid = grid_x/grid_y"
    );

    // The drive-off: the bulldozer leaves the tape centre NW, the cell it
    // started from does not change.
    for _ in 0..16 {
        state.process_orders();
    }
    let unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Await, UnitOrderState::ExecutingOrder),
        "the drive-off restores AWAIT/EXECUTING_ORDER"
    );
    assert_eq!(unit.grid, cell, "the drive-off does not shift the cell");
}

/// Small rubble uses the 1×1 cone/tape pair and no tape positioning
/// (`StartClearing` only drives in for `LRGTAPE`, `units_manager.cpp:4120-4122`).
#[test]
fn small_rubble_clearing_uses_the_small_fence_without_positioning() {
    let mut state = state();
    state.set_active_turn_team(TeamId::RED);

    let cell = Point::new(18, 18);
    let rubble = spawn(&mut state, UnitType::SmallRubble, TeamId::RED, cell);
    let bulldozer = spawn(&mut state, UnitType::Bulldozer, TeamId::RED, cell);

    {
        let mut unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
        unit.parent_unit = Some(rubble);
        unit.build_time = 1;
        unit.orders = UnitOrder::Clear;
        unit.state = UnitOrderState::Init;
        state.write_unit(bulldozer, unit);
    }

    state.process_orders();

    let unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Clear, UnitOrderState::InProgress),
        "a small tape does not start tape positioning"
    );
    assert_eq!(units_of(&state, UnitType::SmallCones).len(), 1);
    assert_eq!(units_of(&state, UnitType::SmallTape).len(), 1);
    assert!(units_of(&state, UnitType::LargeTape).is_empty());
    assert!(units_of(&state, UnitType::LargeCones).is_empty());

    state.progress_build_state(TeamId::RED);

    assert!(state.snapshot().unit(rubble).is_none());
    let unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Await, UnitOrderState::ExecutingOrder),
        "no drive-off for a non-building parent"
    );
    assert!(units_of(&state, UnitType::SmallTape).is_empty());
    assert!(units_of(&state, UnitType::SmallCones).is_empty());
}
