//! Construction cancellation is explicit only (`stop`); moving the builder away by an order does not cancel it.
//!
//! Oracle: `game_manager.cpp` `GameManager_GetBuilderUnitCursor` (`:5829-5935`)
//! and `GameManager_SelectBuildSite` (`:3529`), `units_manager.cpp`
//! `UnitsManager_Popup_OnClick_BuildStop` → `UnitsManager_SetNewOrder(unit,
//! ORDER_BUILD, ORDER_STATE_BUILD_CANCEL)` → `UnitInfo::CancelBuilding`
//! (`unitinfo.cpp:4231`, the `!STATIONARY` branch).
//!
//! In C++ a map movement order is not issued to a builder in `BUILD_IN_PROGRESS`
//! at all: for all states except `SELECT_SITE` and `UNIT_READY`,
//! `GameManager_GetBuilderUnitCursor` returns `CURSOR_UNIT_NO_GO`
//! (`:5927-5931`). An order arriving another way (packet 08/38, AI, group)
//! **does not cancel** construction: `CancelBuilding` is called only from
//! `UnitsManager_ProcessOrderHaltBuilding` on an explicit `stop`
//! (`units_manager.cpp:3142-3148`). The port repeats this behavior — the former
//! "auto-cancel on move-away" contradicted the oracle.
//!
//! A completed site (`ORDER_STATE_UNIT_READY`) is a separate case: the building is
//! already complete, the exit is allowed (`ORDER_ACTIVATE`) and does not cancel construction.

use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::input::{Command, Packet38Move};
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::{TeamClan, UnitId};

fn state_with_gold(gold: u32) -> max_core::universe::GameUniverse {
    let mut state = max_core::universe::GameUniverse::default();
    state.teams_mut()[0].team_type = TeamKind::Player;
    state.team_units_table_mut()[0] = TeamUnits::with_clan(TeamClan::Random);
    state.team_units_table_mut()[0].set_gold(gold);
    state
}

fn count_type(state: &max_core::universe::GameUniverse, unit_type: UnitType) -> usize {
    state
        .snapshot()
        .unit_ids_in_order()
        .into_iter()
        .filter(|id| {
            state
                .snapshot()
                .unit(*id)
                .is_some_and(|unit| unit.unit_type == unit_type)
        })
        .count()
}

/// `TRAINHAL` order by the constructor: the site stands, the order is `ORDER_BUILD`.
fn start_training_hall_build(state: &mut max_core::universe::GameUniverse) -> (UnitId, Point) {
    let constructor = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(10, 10), 0)
        .expect("constructor");
    // Landing gives the constructor raw material (`DEFAULT_MISSION_LOADOUT`, 40);
    // `UnitsManager_DeployUnit` zeroes the new unit's storage.
    state.unit_mut(constructor).expect("constructor").storage = 40;

    let mut manager = state.production_manager(TeamId::RED);
    manager
        .enqueue(constructor, UnitType::TrainingHall)
        .expect("constructor builds training halls");
    let report = manager.commit(constructor).expect("site found");
    drop(manager);

    (constructor, report.site)
}

/// Signs of a **live** construction: queue, progress and site utilities are in place.
fn assert_build_intact(state: &max_core::universe::GameUniverse, builder: UnitId, site: Point) {
    let unit = state.snapshot().unit(builder).expect("builder alive");

    assert_eq!(
        unit.build_list,
        vec![UnitType::TrainingHall],
        "очередь стройки не тронута"
    );
    assert!(unit.build_time > 0, "прогресс стройки сохранён");
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, site)
            .is_some(),
        "лента площадки на месте"
    );
}

/// Signs of a cancelled construction (C++ `CancelBuilding` mobile branch).
fn assert_build_cancelled(state: &max_core::universe::GameUniverse, builder: UnitId, site: Point) {
    let unit = state.snapshot().unit(builder).expect("builder alive");

    assert!(unit.build_list.is_empty(), "очередь стройки очищена");
    assert_eq!(unit.build_time, 0, "прогресс сброшен");
    assert!(
        unit.path.is_none(),
        "путь к площадке снят (`path = nullptr`)"
    );
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, site)
            .is_none(),
        "лента площадки снята с карты"
    );
    for id in state.snapshot().units_at(site).iter().copied() {
        let unit_type = state.snapshot().unit(id).map(|unit| unit.unit_type);
        assert!(
            !matches!(
                unit_type,
                Some(UnitType::LargeTape)
                    | Some(UnitType::SmallTape)
                    | Some(UnitType::LargeCones)
                    | Some(UnitType::SmallCones)
                    | Some(UnitType::LargeSlab)
                    | Some(UnitType::SmallSlab)
            ),
            "утилиты площадки должны быть удалены, осталось {unit_type:?}"
        );
    }
}

/// `UnitsManager_SetNewOrder` (AI, group, direct call) does not cancel construction.
#[test]
fn set_order_move_does_not_cancel_the_unfinished_build() {
    let mut state = state_with_gold(100);
    let (builder, site) = start_training_hall_build(&mut state);

    state.set_order(builder, UnitOrder::Move, UnitOrderState::InProgress);

    let unit = state.snapshot().unit(builder).expect("builder alive");
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Move, UnitOrderState::InProgress),
        "приказ применён, но стройка не снята"
    );
    assert_build_intact(&state, builder, site);
}

/// Packet **38** (movement with a path) — the network path of a player order.
#[test]
fn packet_38_move_does_not_cancel_the_unfinished_build() {
    let mut state = state_with_gold(100);
    let (builder, site) = start_training_hall_build(&mut state);
    let grid = state.snapshot().unit(builder).expect("builder").grid;

    let packet = Packet38Move {
        unit: builder,
        order: UnitOrder::Move,
        state: UnitOrderState::InProgress,
        grid,
        move_to: Point::new(20, 20),
        group_speed: 0,
        path: None,
    };
    state.apply_now(Command::Move(packet));

    let unit = state.snapshot().unit(builder).expect("builder alive");
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Move, UnitOrderState::InProgress)
    );
    assert_eq!(unit.target_grid, Point::new(20, 20));
    assert_build_intact(&state, builder, site);
}

/// Packet **08** (`UnitsManager_SetNewOrder` of a remote player): `prior` from
/// the packet is preserved, construction is not cancelled.
#[test]
fn packet_08_move_does_not_cancel_the_unfinished_build() {
    use max_core::input::{OrderPayload, Packet08Order, PayloadP1};

    let mut state = state_with_gold(100);
    let (builder, site) = start_training_hall_build(&mut state);

    let order = Packet08Order {
        unit: builder,
        payload: OrderPayload::P1(PayloadP1 {
            order: UnitOrder::Move,
            state: UnitOrderState::Init,
            prior_order: UnitOrder::Build,
            prior_state: UnitOrderState::BuildInProgress,
            disabled_reaction_fire: false,
        }),
    };
    state.apply_now(Command::Order(order));

    let unit = state.snapshot().unit(builder).expect("builder alive");
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Move, UnitOrderState::Init)
    );
    assert_eq!(unit.prior_orders, UnitOrder::Build);
    assert_eq!(unit.prior_state, UnitOrderState::BuildInProgress);
    assert_build_intact(&state, builder, site);
}

/// A completed site: the builder's exit (`UNIT_READY` → `ORDER_ACTIVATE` →
/// `AWAIT_TAPE_POSITIONING`/`TAPE_POSITIONING_DEINIT`) does **not** cancel construction
/// and does not remove the slab under the completed building.
#[test]
fn leaving_a_finished_site_keeps_the_foundation() {
    let mut state = state_with_gold(100);
    let (builder, site) = start_training_hall_build(&mut state);

    // `PositionInTape` drives the builder onto the site; the production-only
    // harness stands it on the site cell before the completion lookup.
    if let Some(mut unit) = state.snapshot().unit(builder).cloned() {
        unit.grid = site;
        unit.target_grid = site;
        state.write_unit(builder, unit);
    }

    for _ in 0..10 {
        state.manage_economy(TeamId::RED);
        state.progress_build_state(TeamId::RED);
    }

    let unit = state.snapshot().unit(builder).expect("builder alive");
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Build, UnitOrderState::UnitReady)
    );
    assert!(unit.build_list.is_empty(), "очередь очищена достройкой");

    let slab_at_site = |state: &max_core::universe::GameUniverse| {
        state.snapshot().units_at(site).iter().any(|id| {
            state.snapshot().unit(*id).is_some_and(|unit| {
                matches!(unit.unit_type, UnitType::LargeSlab | UnitType::SmallSlab)
            })
        })
    };
    assert!(slab_at_site(&state), "плита под зданием стоит");

    // Exit order: `ORDER_ACTIVATE`/`IN_TRANSITION` → `PositionInTape` LEAVE.
    state.set_order(builder, UnitOrder::Activate, UnitOrderState::InTransition);
    state.tick();
    let unit = state.snapshot().unit(builder).expect("builder alive");
    assert_eq!(unit.orders, UnitOrder::AwaitTapePositioning);
    assert_eq!(unit.state, UnitOrderState::TapePositioningDeinit);

    // A new order during the exit does not "cancel construction".
    state.set_order(builder, UnitOrder::Move, UnitOrderState::Init);
    assert!(
        slab_at_site(&state),
        "плита не должна сниматься при уходе с готовой площадки"
    );
    assert_eq!(
        count_type(&state, UnitType::TrainingHall),
        1,
        "здание остаётся на карте"
    );
}

/// An explicit `stop` (`ORDER_BUILD`/`BUILD_CANCEL`) goes through the normal order
/// machine path: `ProcessOrderHaltBuilding` → `CancelBuilding` starts the
/// constructor's tape drive-back (`unitinfo.cpp:4280-4286`) and removes the site
/// when the drive-back ends.
#[test]
fn explicit_stop_cancels_the_build() {
    let mut state = state_with_gold(100);
    let (builder, site) = start_training_hall_build(&mut state);

    // `UnitsManager_Popup_OnClick_BuildStop` → `GameManager_SelectBuildSite`
    // → `UnitsManager_SetNewOrder(unit, ORDER_BUILD, BUILD_CANCEL)`.
    state.set_order(builder, UnitOrder::Build, UnitOrderState::BuildCancel);
    let unit = state.snapshot().unit(builder).expect("builder alive");
    assert_eq!(unit.orders, UnitOrder::Build);
    assert_eq!(unit.state, UnitOrderState::BuildCancel);
    let original_grid = unit.grid;

    // Order machine: `ProcessOrderBuild`/`BUILD_CANCEL` → `CancelBuilding`.
    state.tick();

    let unit = state.snapshot().unit(builder).expect("builder alive");
    assert_eq!(
        (unit.orders, unit.state),
        (
            UnitOrder::AwaitTapePositioning,
            UnitOrderState::TapePositioningDeinit
        ),
        "the CONSTRCT branch of CancelBuilding requests the tape DEINIT"
    );
    assert_eq!(
        state.snapshot().order_data(builder).move_to,
        original_grid,
        "move_to_grid is the builder's own cell (unitinfo.cpp:4284-4285)"
    );
    assert!(
        unit.build_list.is_empty() && unit.build_time == 0,
        "queue and progress are dropped at the cancel"
    );
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, site)
            .is_some(),
        "the tape still anchors the DEINIT/LEAVE sprite shift"
    );

    // DEINIT → LEAVE (4 × 8 px) → RestoreOrders; the site goes away at the end.
    let mut ticks = 0;
    while state
        .snapshot()
        .unit(builder)
        .is_some_and(|unit| unit.orders != UnitOrder::Await)
    {
        state.tick();
        ticks += 1;
        assert!(ticks <= 10, "the drive-back must finish within 10 ticks");
    }
    assert_eq!(
        state.snapshot().unit(builder).map(|unit| unit.state),
        Some(UnitOrderState::ExecutingOrder),
        "RestoreOrders lands on AWAIT/EXECUTING_ORDER (prior set by CancelBuilding)"
    );
    assert_eq!(
        state.snapshot().unit(builder).map(|unit| unit.grid),
        Some(original_grid),
        "the constructor is back on its original cell"
    );
    assert_build_cancelled(&state, builder, site);
}

/// The cancel cleanup is bound to the **builder's cell** (C++
/// `Access_DestroyUtilities(grid_x, grid_y, …)`, `unitinfo.cpp:4269`), not to
/// `target_grid`: a `target_grid` that drifted away from the site must not leave
/// the tape behind (the stale site that later captured the next build's sprite).
#[test]
fn explicit_stop_removes_the_site_when_the_builder_target_drifted() {
    let mut state = state_with_gold(100);
    let (builder, site) = start_training_hall_build(&mut state);

    // Simulate the drift: the movement goal no longer points at the site.
    if let Some(mut unit) = state.snapshot().unit(builder).cloned() {
        unit.target_grid = Point::new(site.x.wrapping_add(3), site.y.wrapping_add(3));
        state.write_unit(builder, unit);
    }
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, site)
            .is_some(),
        "the site is live before the cancel"
    );

    state.set_order(builder, UnitOrder::Build, UnitOrderState::BuildCancel);

    let mut ticks = 0;
    while state
        .snapshot()
        .unit(builder)
        .is_some_and(|unit| unit.orders != UnitOrder::Await)
    {
        state.tick();
        ticks += 1;
        assert!(ticks <= 10, "the drive-back must finish within 10 ticks");
    }

    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, site)
            .is_none(),
        "C++ CancelBuilding: Access_DestroyUtilities(builder->grid_x, builder->grid_y) — \
         the tape at the site must be removed even when target_grid drifted"
    );
    assert!(
        !state
            .snapshot()
            .unit_ids_in_order()
            .into_iter()
            .any(|id| state.snapshot().unit(id).is_some_and(|unit| {
                matches!(
                    unit.unit_type,
                    UnitType::LargeTape
                        | UnitType::SmallTape
                        | UnitType::LargeCones
                        | UnitType::SmallCones
                )
            })),
        "no construction decals survive the cancelled site"
    );
}
