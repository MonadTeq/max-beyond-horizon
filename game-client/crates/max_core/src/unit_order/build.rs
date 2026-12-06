//! Building start and cancel, build site and build list.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

/// `UnitInfo::PowerUp` (`unitinfo.cpp:5094`).
///
/// TODO(P3): `Cargo_UpdateResourceLevels` (complex mining/power levels).
pub fn power_up(unit: &mut UnitInfo, _factor: i32) {
    unit.state = UnitOrderState::ExecutingOrder;
}

/// `UnitInfo::PowerDown` (`unitinfo.cpp:5123`).
pub(crate) fn power_down(state: &mut GameState, unit: &mut UnitInfo) {
    ai_task_flag(state, "Power Down");
    power_up(unit, 1);

    if unit.unit_type == UnitType::ResearchCentre {
        // TODO(risk 1): ResearchMenu_UpdateResearchProgress(team, topic, -1).
    }
}

/// `UnitInfo::StartBuilding` (`unitinfo.cpp:2751`).
///
/// For a mobile builder it places the construction site — [`crate::production::
/// deploy_construction_site`] (`DeployConstructionSiteUtilities` +
/// `PrepareConstructionSite`): tape/cones/slab on the `target_grid` cell.
/// The function is idempotent: `ProductionManager::commit` (the `Done` click in
/// `BuildMenu`) and `events::apply_command` (packet 08/P4 after a map click)
/// already place the site synchronously, so here on the next tick there is no
/// repeated spawn — only `ORDER_STATE_BUILD_IN_PROGRESS` and `PositionInTape`.
pub(crate) fn start_building(state: &mut GameState, unit: &mut UnitInfo) {
    // `SDL_assert(build_list.GetCount() > 0)`: the first type in the queue.
    let Some(unit_to_build) = unit.build_list.first().copied() else {
        return;
    };

    if !unit.is_mobile() {
        // TODO(P3): charging the complex's materials/power/workers
        // (`Cargo_GetRawConsumptionRate`, `Cargo_GetPowerConsumptionRate`,
        // `Cargo_GetLifeConsumptionRate`).
        unit.state = UnitOrderState::ExecutingOrder;
    } else {
        // `DeployConstructionSiteUtilities(unit_to_build)` +
        // `PrepareConstructionSite`: the site on the `move_to`/`target_grid` cell.
        let _ =
            production::deploy_construction_site(state, unit.id, unit_to_build, unit.target_grid);

        unit.moved = 0;
        unit.state = UnitOrderState::BuildInProgress;

        if unit.unit_type == UnitType::Constructor {
            set_new_order_int(
                unit,
                UnitOrder::AwaitTapePositioning,
                UnitOrderState::TapePositioningInit,
            );
        } else {
            // `DrawSpriteFrame(image_index + 16)` — the engineer's working pose;
            // the frame is chosen by `max_app::render::unit_frame_index` from
            // `ORDER_BUILD`/`BUILD_IN_PROGRESS`.
        }

        // `ClearUnitList()` — removing the group order (P5 access).
    }
}

/// `UnitInfo::CancelBuilding` (`unitinfo.cpp:4231`).
pub fn cancel_building(unit: &mut UnitInfo) {
    if !unit.is_mobile() {
        if unit.orders == UnitOrder::Build {
            if unit.state == UnitOrderState::BuildCancel {
                unit.orders = UnitOrder::HaltBuilding;
            } else {
                unit.orders = UnitOrder::HaltBuilding2;
            }
            unit.state = UnitOrderState::ExecutingOrder;
            // TODO(P3): Cargo_UpdateResourceLevels(this, 1).
        } else {
            unit.orders = UnitOrder::Await;
            unit.state = UnitOrderState::ExecutingOrder;
            unit.build_list.clear();
            unit.build_time = 0;
        }
    } else {
        unit.build_list.clear();
        unit.build_time = 0;
        // `Access_DestroyUtilities` requires `GameState`; it is called by
        // the order processor (`cancel_building` is a pure operation).
        unit.path = None;
        unit.moved = 0;
        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;

        if unit.unit_type == UnitType::Constructor {
            // C++ `CancelBuilding` (`unitinfo.cpp:4280-4286`), CONSTRCT branch:
            // `move_to_grid = grid` and `ORDER_AWAIT_TAPE_POSITIONING` /
            // `TAPE_POSITIONING_DEINIT` — the constructor smoothly drives the 32 px
            // back that it drove in at `StartBuilding`. `prior` is the
            // `ORDER_AWAIT`/`EXECUTING_ORDER` set just above, so `RestoreOrders`
            // at the end of LEAVE lands exactly there (the order processors set
            // `move_to` to the own cell — `OrderData` is not reachable here).
            set_new_order_int(
                unit,
                UnitOrder::AwaitTapePositioning,
                UnitOrderState::TapePositioningDeinit,
            );
        }

        // TODO(P3/P5): returning the constructor/bulldozer to complex logic.
    }
}

/// Active construction of a mobile builder: the site cell (`target_grid`).
///
/// C++ `ORDER_BUILD` of a mobile builder passes states
/// `INIT → IN_PROGRESS → BUILD_IN_PROGRESS`, and the constructor also
/// `ORDER_AWAIT_TAPE_POSITIONING` with `TAPE_POSITIONING_*` states. The site by
/// that moment already stands (`UnitInfo::StartBuilding`), progress is in
/// `build_list`/`build_time`. `SELECT_SITE`/`UNIT_READY` are not included:
/// in the first there is no site yet (the `GameManager_TempTape` ghost), in the second the building
/// is already built and the builder waits for an order to leave.
///
/// Returns `None` if the unit is not a mobile builder or construction is not running.
pub fn active_build_site(unit: &UnitInfo) -> Option<Point> {
    if !production::is_mobile_builder(unit.unit_type) {
        return None;
    }

    if !matches!(
        unit.orders,
        UnitOrder::Build | UnitOrder::AwaitTapePositioning
    ) {
        return None;
    }

    if matches!(
        unit.state,
        UnitOrderState::SelectSite
            | UnitOrderState::UnitReady
            | UnitOrderState::BuildCancel
            | UnitOrderState::BuildAbort
    ) {
        return None;
    }

    // Construction progress lives in the queue: `SpawnNewUnit` clears it on
    // completion, `CancelBuilding` — on cancellation. An empty queue means that
    // `AWAIT_TAPE_POSITIONING` is already the builder **leaving** a completed site
    // (`TAPE_POSITIONING_DEINIT`, `ActivateEngineer`), not construction: utilities and the slab
    // under the completed building must not be removed.
    if unit.build_list.is_empty() {
        return None;
    }

    Some(unit.target_grid)
}

/// `UnitInfo::ClearBuildListAndPath` (`unitinfo.cpp:1681`).
pub fn clear_build_list_and_path(unit: &mut UnitInfo) {
    unit.path = None;

    if unit.parent_unit.is_some() {
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::UnitReady;
    } else {
        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;
    }

    unit.build_list.clear();
}
