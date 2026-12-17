use super::*;
use crate::enums::TeamClan;
use crate::team::TeamId;
use crate::team::TeamKind;

fn state_with_tank() -> (GameState, UnitId) {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    // Tank speed from the attribute table — so path steps are possible.
    let id = state
        .spawn_unit(
            UnitType::Tank,
            TeamId::RED,
            Point::new(10, 10),
            MOBILE_LAND_UNIT | SELECTABLE | UPGRADABLE,
        )
        .expect("spawn");
    (state, id)
}

fn order_move_to(state: &mut GameState, id: UnitId, target: Point) {
    state.set_order_data(
        id,
        OrderData {
            move_to: target,
            fire_on: Point::ZERO,
        },
    );
    state.set_order(id, UnitOrder::Move, UnitOrderState::Init);
}

#[test]
fn straight_line_move_reaches_target_and_restores_await() {
    let (mut state, id) = state_with_tank();
    order_move_to(&mut state, id, Point::new(14, 10));

    let mut ticks = 0;
    loop {
        state.tick();
        ticks += 1;
        let unit = state.unit(id).expect("unit");
        if unit.grid == Point::new(14, 10) && !unit.has_move_order() {
            break;
        }
        assert!(ticks < 64, "юнит не дошёл до цели за 64 тика");
    }

    let unit = state.unit(id).expect("unit");
    assert_eq!(unit.grid, Point::new(14, 10));
    assert_eq!(unit.orders, UnitOrder::Await);
    assert_eq!(unit.state, UnitOrderState::ExecutingOrder);
    assert!(unit.path.is_none(), "путь снимается на завершении");
    // The tank spends 1 speed unit per cell: 4 cells → speed-4.
    assert_eq!(
        unit.speed,
        unit.base_values.get_attribute(ATTRIB_SPEED) as u16 - 4
    );
}

#[test]
fn move_order_is_replaced_by_new_order() {
    let (mut state, id) = state_with_tank();
    order_move_to(&mut state, id, Point::new(30, 10));
    // The first tick places a path request (`NEW_ORDER`), the second applies it
    // (`poll_results` → `IN_PROGRESS`) — as in C++ with `PathsManager`.
    state.tick();
    state.tick();
    assert_eq!(state.unit(id).unwrap().state, UnitOrderState::InProgress);

    // Order change during movement: prior records Move/InProgress.
    state.set_order(id, UnitOrder::Sentry, UnitOrderState::ExecutingOrder);
    let unit = state.unit(id).expect("unit");
    assert_eq!(unit.orders, UnitOrder::Sentry);
    assert_eq!(unit.state, UnitOrderState::ExecutingOrder);
    assert_eq!(unit.prior_orders, UnitOrder::Move);

    // SENTRY does not move the unit.
    let before = state.unit(id).unwrap().grid;
    for _ in 0..4 {
        state.tick();
    }
    assert_eq!(state.unit(id).unwrap().grid, before);
}

#[test]
fn set_new_order_int_keeps_prior_and_explode_override() {
    let mut unit = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::InProgress;

    assert!(!set_new_order_int(
        &mut unit,
        UnitOrder::Fire,
        UnitOrderState::Init
    ));
    assert_eq!(unit.orders, UnitOrder::Fire);
    assert_eq!(unit.prior_orders, UnitOrder::Move);
    assert_eq!(unit.prior_state, UnitOrderState::InProgress);

    // Explosion overrides fire and does not preserve prior.
    assert!(!set_new_order_int(
        &mut unit,
        UnitOrder::Explode,
        UnitOrderState::Init
    ));
    assert_eq!(unit.orders, UnitOrder::Explode);

    // From NEW_ORDER the order returns to AWAIT and asks to remove the path.
    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::NewOrder;
    assert!(set_new_order_int(
        &mut unit,
        UnitOrder::Await,
        UnitOrderState::ExecutingOrder
    ));
    assert_eq!(unit.prior_orders, UnitOrder::Await);
}

#[test]
fn restore_orders_matches_cpp_building_exception() {
    let mut tank = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    tank.orders = UnitOrder::Move;
    tank.state = UnitOrderState::InProgress;
    tank.prior_orders = UnitOrder::Move;
    tank.prior_state = UnitOrderState::InProgress;
    restore_orders(&mut tank);
    assert_eq!(tank.orders, UnitOrder::Await);
    assert_eq!(tank.state, UnitOrderState::ExecutingOrder);

    // For powered buildings the prior/order match is preserved (as in C++).
    let mut tower = UnitInfo::new(UnitType::GoldRefinery, TeamId::RED, UnitId(2));
    tower.orders = UnitOrder::PowerOn;
    tower.state = UnitOrderState::Init;
    tower.prior_orders = UnitOrder::PowerOn;
    tower.prior_state = UnitOrderState::Init;
    restore_orders(&mut tower);
    assert_eq!(tower.orders, UnitOrder::PowerOn);
    assert_eq!(tower.state, UnitOrderState::Init);
}

#[test]
fn all_32_orders_dispatch_without_panic() {
    let (mut state, id) = state_with_tank();
    for order in UnitOrder::ALL {
        state.set_order_data(
            id,
            OrderData {
                move_to: Point::new(12, 10),
                fire_on: Point::new(12, 10),
            },
        );
        state.set_order(id, *order, UnitOrderState::Init);
        state.tick();
    }
    assert!(state.has_unit(id));
}

#[test]
fn path_blocked_without_speed_keeps_order_until_new_turn() {
    let (mut state, id) = state_with_tank();
    order_move_to(&mut state, id, Point::new(14, 10));
    // Zero the speed: the path step does not start, `MoveFinished` resets
    // movement, but the order stays MOVE (as in `GroundPath::Execute` with
    // `speed == 0`: state EXECUTING_ORDER, the path is kept until
    // speed is restored at the start of the turn).
    state.unit_mut(id).unwrap().speed = 0;
    // Tick 1 — path request; tick 2 — path applied and `GroundPath::Execute`
    // with `speed == 0` leaves the order MOVE with state EXECUTING_ORDER.
    state.tick();
    state.tick();
    let unit = state.unit(id).unwrap();
    assert_eq!(unit.orders, UnitOrder::Move);
    assert_eq!(unit.state, UnitOrderState::ExecutingOrder);
    assert!(unit.path.is_some());
    // `MoveFinished` set `delayed_reaction`, but `AssessAttacks` at
    // the end of the same tick (`ProcessOrders`) cleared it: the team has no
    // delayed targets (`UnitsManager_ClearDelayedReactions`).
    assert_eq!(unit.delayed_reaction, 0);
    assert_eq!(unit.moved, 0);

    // The start of the turn restores speed (`UpdateProduction`) — movement
    // continues from the same place.
    let base_speed = state
        .unit(id)
        .unwrap()
        .base_values
        .get_attribute(ATTRIB_SPEED) as u16;
    state.unit_mut(id).unwrap().speed = base_speed;
    state.set_order(id, UnitOrder::Move, UnitOrderState::Init);
    let mut ticks = 0;
    loop {
        state.tick();
        ticks += 1;
        assert!(ticks < 64, "юнит не дошёл до цели после сброса скорости");
        let unit = state.unit(id).unwrap();
        if unit.grid == Point::new(14, 10) && !unit.has_move_order() {
            break;
        }
    }
    assert_eq!(state.unit(id).unwrap().orders, UnitOrder::Await);
}

#[test]
fn air_move_reaches_target_cell() {
    use crate::enums::unit_flags::MOBILE_AIR_UNIT;
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    let id = state
        .spawn_unit(
            UnitType::Fighter,
            TeamId::RED,
            Point::new(5, 5),
            MOBILE_AIR_UNIT,
        )
        .expect("spawn");
    order_move_to(&mut state, id, Point::new(10, 10));

    let mut ticks = 0;
    loop {
        state.tick();
        ticks += 1;
        assert!(ticks < 1024, "самолёт не долетел до цели");
        let unit = state.unit(id).unwrap();
        if unit.grid == Point::new(10, 10) && !unit.has_move_order() {
            break;
        }
    }
    assert_eq!(state.unit(id).unwrap().grid, Point::new(10, 10));
}

#[test]
fn paths_calculate_step_spends_speed() {
    let mut unit = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    unit.speed = 12;
    unit.base_values.set_attribute(ATTRIB_SPEED, 12);
    unit.base_values.set_attribute(ATTRIB_ROUNDS, 2);
    unit.base_values.set_attribute(ATTRIB_MOVE_AND_FIRE, 0);
    unit.shots = 2;

    assert!(paths_calculate_step(&mut unit, 4, false, false, false));
    assert_eq!(unit.speed, 11);
    assert_eq!(unit.move_fraction, 0);
    assert_eq!(unit.max_velocity, 8);

    // The diagonal costs 6: 2 is charged with an empty move_fraction.
    unit.speed = 12;
    assert!(paths_calculate_step(&mut unit, 4, true, false, false));
    assert_eq!(unit.speed, 10);

    // Not enough speed — the step does not start.
    unit.speed = 0;
    assert!(!paths_calculate_step(&mut unit, 4, false, false, false));
}

#[test]
fn paths_angle_and_turn_match_cpp() {
    assert_eq!(paths_get_angle(1, 0), 2);
    assert_eq!(paths_get_angle(1, 1), 3);
    assert_eq!(paths_get_angle(0, 1), 4);
    assert_eq!(paths_get_angle(-1, 1), 5);
    assert_eq!(paths_get_angle(-1, 0), 6);
    assert_eq!(paths_get_angle(-1, -1), 7);
    assert_eq!(paths_get_angle(0, -1), 0);
    assert_eq!(paths_get_angle(1, -1), 1);

    let mut unit = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    unit.angle = 0;
    // One rotation step per call until it matches.
    let mut calls = 0;
    while paths_update_angle(&mut unit, 4) {
        calls += 1;
        assert!(calls < 8);
    }
    assert_eq!(unit.angle, 4);
}

/// Angle 0..7 → step (dx, dy) (`DIRECTION_OFFSETS`, `path.hpp`).
fn step_for_angle(angle: i32) -> PathStep {
    let offset = DIRECTION_OFFSETS[(angle & 7) as usize];
    PathStep::new(offset.x as i8, offset.y as i8)
}

/// A tank with a manually set ground path and a `Move/IN_PROGRESS` order.
fn state_with_path(angle: u8, steps: Vec<PathStep>) -> (GameState, UnitId) {
    let (mut state, id) = state_with_tank();
    state.unit_mut(id).unwrap().angle = angle;
    state.set_order_data(
        id,
        OrderData {
            move_to: Point::new(10, 10),
            fire_on: Point::ZERO,
        },
    );
    state.unit_mut(id).unwrap().path = Some(UnitPath::Ground(GroundPath {
        end_x: 10,
        end_y: 10,
        step_index: 0,
        steps,
    }));
    state.set_order(id, UnitOrder::Move, UnitOrderState::InProgress);
    (state, id)
}

/// Circular angle difference `a - b` in the range −4..=3.
fn angle_delta(a: u8, b: u8) -> i32 {
    ((i32::from(a) - i32::from(b) + 12) & 7) - 4
}

/// C++ `GroundPath::UpdateUnitAngle`: on cell completion — exactly one
/// 45° step toward the next route step; without a next step the angle stays.
#[test]
fn ground_path_update_unit_angle_matches_cpp() {
    let mut unit = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    unit.angle = 2;

    let path = GroundPath {
        end_x: 0,
        end_y: 0,
        step_index: 0,
        steps: vec![PathStep::new(1, 0), PathStep::new(0, -1)],
    };
    assert!(ground_path_update_unit_angle(&mut unit, &path));
    assert_eq!(unit.angle, 1, "E → NE: один шаг к следующему шагу (N)");

    // No next step — rotation does not start (the last cell).
    let last = GroundPath {
        end_x: 0,
        end_y: 0,
        step_index: 1,
        steps: vec![PathStep::new(1, 0), PathStep::new(0, -1)],
    };
    let before = unit.angle;
    assert!(!ground_path_update_unit_angle(&mut unit, &last));
    assert_eq!(unit.angle, before);
}

/// `UnitInfo::UpdateAngle`: the turret rotates with the hull.
#[test]
fn body_turn_rotates_turret_like_cpp_update_angle() {
    let mut turreted = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    turreted.flags |= TURRET_SPRITE;
    turreted.angle = 2;
    turreted.turret_angle = 0;

    assert!(paths_update_angle(&mut turreted, 3));
    assert_eq!(turreted.angle, 3);
    assert_eq!(turreted.turret_angle, 1);

    // Without the turret flag the second field is not touched.
    let mut plain = UnitInfo::new(UnitType::Scout, TeamId::RED, UnitId(2));
    plain.angle = 2;
    plain.turret_angle = 6;
    assert!(paths_update_angle(&mut plain, 3));
    assert_eq!(plain.angle, 3);
    assert_eq!(plain.turret_angle, 6);
}

/// Straight movement in all 8 directions: the unit turns toward the step
/// direction, moves only "facing" the course and keeps the last angle.
#[test]
fn all_eight_directions_move_facing_the_step() {
    for direction in 0..8i32 {
        let step = step_for_angle(direction);
        let start_angle = ((direction + 4) & 7) as u8;
        let (mut state, id) = state_with_path(start_angle, vec![step; 3]);

        let mut previous = state.unit(id).unwrap().grid;
        let mut moves = 0;
        let mut last_angle = start_angle;

        // A cell takes a movement-budget window (15 ticks at 60 Hz), so three cells
        // need about 45 ticks plus the turns (`MOVEMENT_CELLS_PER_SECOND`).
        for _ in 0..200 {
            state.tick();
            let unit = state.unit(id).unwrap();
            let changed = unit.grid != previous;

            if changed {
                let dx = unit.grid.x - previous.x;
                let dy = unit.grid.y - previous.y;
                assert_eq!(
                    paths_get_angle(i32::from(dx), i32::from(dy)),
                    direction,
                    "шаг {direction} ушёл не в ту сторону: {previous:?} → {:?}",
                    unit.grid
                );
                // On a straight line the next step matches — the angle must be
                // the movement direction right after the step.
                assert_eq!(
                    i32::from(unit.angle),
                    direction,
                    "прямой ход {direction}: угол не совпал с шагом"
                );
                moves += 1;
                previous = unit.grid;
            }

            // Rotation — at most one 45° step per tick.
            let delta = angle_delta(unit.angle, last_angle);
            assert!(
                (-1..=1).contains(&delta),
                "поворот {direction}: скачок угла {last_angle} → {} за тик",
                unit.angle
            );
            last_angle = unit.angle;

            if moves == 3 {
                break;
            }
        }

        assert_eq!(moves, 3, "направление {direction}: пройдено не 3 клетки");
        let unit = state.unit(id).unwrap();
        assert_eq!(
            i32::from(unit.angle),
            direction,
            "после остановки угол — последнее направление {direction}"
        );

        // After stopping the angle does not change.
        for _ in 0..8 {
            state.tick();
            assert_eq!(i32::from(state.unit(id).unwrap().angle), direction);
        }
    }
}

/// L-route: on completing the current cell the hull makes one step toward
/// the next one (`GroundPath::UpdateUnitAngle`), then finishes turning in
/// `Execute` and only after that moves. Movement is always along the course.
///
/// The simulation paces the route by the movement budget
/// (`MOVEMENT_CELLS_PER_SECOND`): a cell is entered every budget window, so the
/// test drives the ticks until each cell boundary instead of assuming a cell per
/// tick.
#[test]
fn turn_at_cell_boundary_precedes_the_next_step() {
    /// Ticks until the unit enters `target`; returns the tick number.
    fn tick_until(state: &mut GameState, id: UnitId, target: Point, limit: usize) -> usize {
        for tick in 1..=limit {
            state.tick();
            if state.unit(id).unwrap().grid == target {
                return tick;
            }
        }

        panic!("юнит не вошёл в клетку {target:?} за {limit} тиков");
    }

    let (mut state, id) = state_with_path(
        2,
        vec![
            PathStep::new(1, 0),
            PathStep::new(1, 0),
            PathStep::new(0, -1),
            PathStep::new(0, -1),
        ],
    );

    // The first cell is entered on the first budget window: the angle is already
    // east and the next step is still east, so at the boundary there is no rotation.
    tick_until(&mut state, id, Point::new(11, 10), 16);
    let unit = state.unit(id).unwrap();
    assert_eq!(unit.grid, Point::new(11, 10));
    assert_eq!(unit.angle, 2);

    // The next budget window crosses the border of (12,10); the hull keeps its
    // eastward course while it walks the rest of the cell, and the rotation toward
    // the next step (north) starts on the cell center (`Move()` at `moved == 64`):
    // E → NE.
    tick_until(&mut state, id, Point::new(12, 10), 32);
    for _ in 0..32 {
        if state.unit(id).unwrap().x == 12 * 64 + 32 {
            break;
        }
        state.tick();
    }
    let unit = state.unit(id).unwrap();
    assert_eq!(unit.grid, Point::new(12, 10));
    assert_eq!(unit.x, 12 * 64 + 32, "клетка пройдена до центра");
    assert_eq!(unit.angle, 1, "на центре клетки — один шаг 45° к северу");

    // The next pass finishes turning NE → N without movement
    // (as `GroundPath::Execute`).
    let mut turned = 0;
    while state.unit(id).unwrap().angle != 0 {
        state.tick();
        turned += 1;
        assert!(turned < 32, "корпус не довернулся на север");
    }
    let unit = state.unit(id).unwrap();
    assert_eq!(unit.grid, Point::new(12, 10));
    assert_eq!(unit.angle, 0);

    // The following budget window moves north.
    tick_until(&mut state, id, Point::new(12, 9), 32);
    let unit = state.unit(id).unwrap();
    assert_eq!(unit.grid, Point::new(12, 9));
    assert_eq!(unit.angle, 0);

    // On every moving tick the angle matches the transition direction
    // (tolerance ±1 — only a rotation started at the cell center toward the next step).
    let mut previous = unit.grid;
    for _ in 0..100 {
        state.tick();
        let unit = state.unit(id).unwrap();
        if unit.grid != previous {
            let dx = i32::from(unit.grid.x) - i32::from(previous.x);
            let dy = i32::from(unit.grid.y) - i32::from(previous.y);
            let moved_angle = paths_get_angle(dx, dy) as u8;
            assert!(
                angle_delta(unit.angle, moved_angle).abs() <= 1,
                "кадр/сим повернулся на 45°+ против движения: {:?} → {:?}, angle {}",
                previous,
                unit.grid,
                unit.angle
            );
            previous = unit.grid;
        }
        if !unit.has_move_order() {
            break;
        }
    }

    assert_eq!(state.unit(id).unwrap().grid, Point::new(12, 8));
    assert_eq!(state.unit(id).unwrap().angle, 0);
}

/// Two identical L-route runs give byte-identical snapshots on
/// every tick: `angle` is part of the state and changes deterministically.
#[test]
fn angle_updates_deterministically_in_snapshot() {
    let steps = vec![
        PathStep::new(1, 0),
        PathStep::new(1, -1),
        PathStep::new(0, -1),
        PathStep::new(0, -1),
    ];
    let (mut first, first_id) = state_with_path(7, steps.clone());
    let (mut second, second_id) = state_with_path(7, steps);
    assert_eq!(first_id, second_id);

    let mut angle_changed = false;
    for tick in 0..24 {
        first.tick();
        second.tick();
        assert_eq!(
            first.snapshot_bytes(),
            second.snapshot_bytes(),
            "снапшот разошёлся на тике {tick}"
        );
        angle_changed |= first.unit(first_id).unwrap().angle != 7;
    }

    assert!(angle_changed, "тест обязан пройти через смену угла");

    // `angle` enters the snapshot (state CRC).
    let before = first.snapshot_bytes();
    first.unit_mut(first_id).unwrap().angle ^= 1;
    assert_ne!(before, first.snapshot_bytes());
}

#[test]
fn land_and_take_animation_counters() {
    let mut unit = UnitInfo::new(UnitType::Fighter, TeamId::RED, UnitId(1));
    unit.moved = 0;
    let mut calls = 0;
    while !take(&mut unit) {
        calls += 1;
        assert!(calls < 8);
    }
    assert_eq!(unit.moved, 5);
    assert_ne!(unit.flags & HOVERING, 0);

    let mut calls = 0;
    while !land(&mut unit) {
        calls += 1;
        assert!(calls < 16);
    }
    assert_eq!(unit.moved, 9);
    assert_eq!(unit.flags & HOVERING, 0);
}

#[test]
fn order_move_to_unit_stores_into_idle() {
    let (mut state, id) = state_with_tank();
    // Parent transport and passenger.
    let carrier = state
        .spawn_unit(
            UnitType::ArmouredPersonnelCarrier,
            TeamId::RED,
            Point::new(10, 10),
            MOBILE_SEA_UNIT | MOBILE_LAND_UNIT,
        )
        .expect("carrier");
    state.unit_mut(id).unwrap().parent_unit = Some(carrier);
    state.unit_mut(carrier).unwrap().storage = 0;

    state.set_order(id, UnitOrder::Idle, UnitOrderState::PrepareStore);
    state.set_order(id, UnitOrder::Load, UnitOrderState::Init);
    for _ in 0..24 {
        state.tick();
    }
    let unit = state.unit(id).unwrap();
    // `ProcessLoading` completes boarding: the passenger in AWAIT, without a parent.
    assert_eq!(unit.orders, UnitOrder::Await);
    assert!(unit.parent_unit.is_none());
    assert!(state.unit(carrier).unwrap().storage >= 0);
}

/// `Paths_FinishMove` (`airpath.cpp:430-443`): the air transport reached the
/// passenger it was sent to load — `CURSOR_LOAD` gives it `ORDER_MOVE/INIT` to the
/// passenger cell with `parent = passenger` (`game_manager.cpp:6814-6818`). On
/// arrival the transport takes `ORDER_LOAD/INIT` (not merely `BlockedOnPathRequest`)
/// and the passenger goes into the cargo bay.
#[test]
fn air_transport_loads_passenger_on_arrival() {
    let (mut state, passenger, transport) = state_with_air_transport_and_passenger();
    state.unit_mut(transport).unwrap().parent_unit = Some(passenger);
    order_move_to(&mut state, transport, Point::new(10, 10));

    let mut saw_load = false;
    for _ in 0..160 {
        state.tick();
        let transport_unit = state.unit(transport).expect("transport");
        saw_load |= transport_unit.orders == UnitOrder::Load;
    }

    assert!(
        saw_load,
        "the air transport must take ORDER_LOAD on arrival at the passenger cell"
    );

    let transport_unit = state.unit(transport).expect("transport");
    assert_eq!(transport_unit.storage, 1, "passenger occupies a cargo bay");
    assert_eq!(transport_unit.orders, UnitOrder::Await);
    assert_eq!(transport_unit.state, UnitOrderState::ExecutingOrder);
    assert!(
        transport_unit.parent_unit.is_none(),
        "`ProcessLoading` clears the transport parent"
    );

    let passenger_unit = state.unit(passenger).expect("passenger");
    assert_eq!(
        passenger_unit.parent_unit,
        Some(transport),
        "passenger parent is the transport"
    );
    assert_eq!(passenger_unit.orders, UnitOrder::Idle);
    assert!(
        !state.units_at(Point::new(10, 10)).contains(&passenger),
        "`Hash_MapHash.Remove(parent)` takes the stored unit off the map"
    );

    // And the other direction of the same mechanism: `RepairShopMenu::Activate`
    // releases the passenger with `ORDER_UNLOAD/INIT`, which puts it back on the
    // transport cell (defect "activate cargo of an air transport").
    state.set_order_data(
        transport,
        OrderData {
            move_to: Point::new(10, 10),
            fire_on: Point::ZERO,
        },
    );
    state.unit_mut(transport).expect("transport").parent_unit = Some(passenger);
    state.set_order(transport, UnitOrder::Unload, UnitOrderState::Init);

    let mut unloaded = false;
    for _ in 0..240 {
        state.tick();
        unloaded |= state.unit(passenger).is_some_and(|unit| {
            unit.orders == UnitOrder::Await
                && state.units_at(Point::new(10, 10)).contains(&passenger)
        });
        if unloaded {
            break;
        }
    }

    assert!(unloaded, "the loaded passenger must be releasable");
    assert_eq!(
        state.unit(transport).expect("transport").storage,
        0,
        "the cargo bay is empty again"
    );
}

/// `UnitsManager_ProgressUnloading` (`units_manager.cpp:4035-4069`): the released
/// cargo goes back into `Hash_MapHash` on the **transport's** cell (the unit was
/// removed from the hash when it was stored), takes the terrain pose and gets
/// `AWAIT`. The transport gives one cargo bay back.
///
/// Before the fix the port reused the stale loading cell: the released unit
/// stayed outside the hash at its old place, so it was invisible and did not
/// block paths — the "activate cargo" mechanism was broken.
#[test]
fn unloading_puts_the_cargo_back_on_the_transport_cell() {
    let (mut state, passenger, transport) = state_with_air_transport_and_passenger();

    // Stored state as left by `ProcessLoading`: the cargo is `ORDER_IDLE`, its
    // parent is the transport and it is out of the map hash; the transport holds
    // it and has already flown to the cargo cell (10, 10).
    let cargo_grid = state.unit(passenger).expect("passenger").grid;
    let cargo_flags = state.unit(passenger).expect("passenger").flags;
    state.map_hash_remove(passenger, cargo_grid, cargo_flags);

    {
        let cargo = state.unit_mut(passenger).expect("passenger");
        cargo.orders = UnitOrder::Idle;
        cargo.state = UnitOrderState::Store;
        cargo.parent_unit = Some(transport);
    }
    {
        let mut carrier = state.unit(transport).expect("transport").clone();
        carrier.grid = cargo_grid;
        carrier.target_grid = cargo_grid;
        carrier.storage = 1;
        carrier.parent_unit = None;
        state.write_unit(transport, carrier);
    }

    // `RepairShopMenu::Activate` for `AIRTRANS`: the carrier gets
    // `ORDER_UNLOAD/INIT` with the released unit as its parent
    // (`repairshopmenu.cpp:661-678`).
    state.set_order_data(
        transport,
        OrderData {
            move_to: cargo_grid,
            fire_on: Point::ZERO,
        },
    );
    state.set_order(transport, UnitOrder::Unload, UnitOrderState::Init);
    state.unit_mut(transport).expect("transport").parent_unit = Some(passenger);

    let mut unloaded = false;
    for _ in 0..240 {
        state.tick();
        unloaded |= state.unit(passenger).is_some_and(|unit| {
            unit.orders == UnitOrder::Await && state.units_at(cargo_grid).contains(&passenger)
        });
        if unloaded {
            break;
        }
    }

    assert!(unloaded, "the passenger must leave the hold");

    let passenger_unit = state.unit(passenger).expect("passenger").clone();
    assert_eq!(
        passenger_unit.grid, cargo_grid,
        "released on the carrier cell"
    );
    assert!(
        state.units_at(cargo_grid).contains(&passenger),
        "the released unit is back in Hash_MapHash"
    );
    assert_eq!(
        state
            .units_at(cargo_grid)
            .iter()
            .filter(|id| **id == passenger)
            .count(),
        1,
        "the released unit is in the hash exactly once"
    );
    assert_eq!(
        state.unit(transport).expect("transport").storage,
        0,
        "one cargo bay was given back"
    );
}

/// A carrier of `container_type` with one stored passenger — the hold state
/// `UnitInfo::ProcessLoading` (`unitinfo.cpp:5161`) leaves behind: the passenger
/// is `ORDER_IDLE`/`STORE`, its parent is the carrier and it is out of
/// `Hash_MapHash`.
fn state_with_stored_cargo(
    container_type: UnitType,
    container_flags: u32,
    passenger_type: UnitType,
    passenger_flags: u32,
) -> (GameState, UnitId, UnitId) {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);

    let carrier_grid = Point::new(10, 10);
    let carrier = state
        .spawn_unit(container_type, TeamId::RED, carrier_grid, container_flags)
        .expect("carrier");
    let passenger = state
        .spawn_unit(passenger_type, TeamId::RED, carrier_grid, passenger_flags)
        .expect("passenger");

    let cargo_grid = state.unit(passenger).expect("passenger").grid;
    let cargo_flags = state.unit(passenger).expect("passenger").flags;
    state.map_hash_remove(passenger, cargo_grid, cargo_flags);

    {
        let cargo = state.unit_mut(passenger).expect("passenger");
        cargo.orders = UnitOrder::Idle;
        cargo.state = UnitOrderState::Store;
        cargo.parent_unit = Some(carrier);
    }
    state.unit_mut(carrier).expect("carrier").storage = 1;

    (state, carrier, passenger)
}

/// The click that follows `RepairShopMenu::Activate`: the carrier receives
/// `ORDER_ACTIVATE`/`EXECUTING_ORDER` with the passenger as its parent and the
/// pointed cell in `move_to` (`game_manager.cpp:6936-6946`).
fn order_transport_activate(
    state: &mut GameState,
    carrier: UnitId,
    passenger: UnitId,
    drop: Point,
) {
    state.set_order_data(
        carrier,
        OrderData {
            move_to: drop,
            fire_on: Point::ZERO,
        },
    );
    state.unit_mut(carrier).expect("carrier").parent_unit = Some(passenger);
    state.set_order(carrier, UnitOrder::Activate, UnitOrderState::ExecutingOrder);
}

/// The CLNTRANS unloading defect: `RepairShopMenu::Activate` on a personnel
/// carrier selects the stored passenger (`game_manager.cpp:661-690` /
/// `GameManager_EnableMainMenu`), the player points at a cell
/// (`GameManager_GetAirUnitCursor` → `CURSOR_ACTIVATE`), and the carrier gets
/// `ORDER_ACTIVATE`/`EXECUTING_ORDER` for `UnitsManager_ActivateUnit`
/// (`units_manager.cpp:3826-3913`): the passenger is set down on **that** cell,
/// one bay is given back and the carrier returns to `AWAIT`.
#[test]
fn personnel_carrier_activate_sets_the_passenger_down_on_the_chosen_cell() {
    let container_grid = Point::new(10, 10);
    let drop = Point::new(11, 10);
    let (mut state, carrier, passenger) = state_with_stored_cargo(
        UnitType::ArmouredPersonnelCarrier,
        MOBILE_SEA_UNIT | MOBILE_LAND_UNIT | SELECTABLE,
        UnitType::Infantry,
        MOBILE_LAND_UNIT | SELECTABLE,
    );

    // `Access_FindReachableSpot(passenger type, passenger, carrier grid, 1, 0, 0)`.
    let carrier_info = state.unit(carrier).expect("carrier").clone();
    let passenger_info = state.unit(passenger).expect("passenger").clone();
    assert_eq!(
        stored_passenger(&state, carrier),
        Some(passenger),
        "the popup takes the stored passenger from the hold"
    );
    assert!(
        transport_drop_possible(&state, &carrier_info, &passenger_info),
        "an open land cell next to the carrier is a valid drop site"
    );

    order_transport_activate(&mut state, carrier, passenger, drop);

    let mut unloaded = false;
    for _ in 0..16 {
        state.tick();
        unloaded |= state
            .unit(passenger)
            .is_some_and(|unit| unit.orders == UnitOrder::Await);
        if unloaded {
            break;
        }
    }

    assert!(unloaded, "the passenger must leave the hold");

    let cargo = state.unit(passenger).expect("passenger");
    assert_eq!(cargo.grid, drop, "the unit is set down on the pointed cell");
    assert!(cargo.parent_unit.is_none(), "the hold link is cleared");
    assert!(
        state.units_at(drop).contains(&passenger),
        "the released unit is in Hash_MapHash at the drop cell"
    );
    assert!(
        !state.units_at(container_grid).contains(&passenger),
        "it is no longer on the carrier cell"
    );

    let carrier_unit = state.unit(carrier).expect("carrier");
    assert_eq!(carrier_unit.storage, 0, "one cargo bay was given back");
    assert!(
        carrier_unit.parent_unit.is_none(),
        "the carrier no longer points at the released unit"
    );
    assert_eq!(carrier_unit.orders, UnitOrder::Await);
    assert_eq!(carrier_unit.state, UnitOrderState::ExecutingOrder);
}

/// `RepairShopMenu` lists the hold as slots: one `Activate` releases exactly one
/// stored unit (`RepairShopSlot_OnClick_Activate`, `repairshopmenu.cpp:737-745`),
/// and the next popup call takes the next one. The port has no slot screen, so
/// `stored_passenger` moves down the hold on every activation — the units leave
/// **one by one**, each on the cell the player points at.
///
/// The slot order is the oracle's: `RepairShopMenu::Init` walks
/// `UnitsManager_MobileLandSeaUnits` from `Begin()`, and that list is
/// `PushFront`-ed, so the first slot is the most recently deployed held unit.
#[test]
fn repeated_activate_unloads_the_stored_units_one_by_one() {
    let container_grid = Point::new(10, 10);
    let first_drop = Point::new(11, 10);
    let second_drop = Point::new(10, 9);
    let (mut state, carrier, older) = state_with_stored_cargo(
        UnitType::ArmouredPersonnelCarrier,
        MOBILE_SEA_UNIT | MOBILE_LAND_UNIT | SELECTABLE,
        UnitType::Infantry,
        MOBILE_LAND_UNIT | SELECTABLE,
    );

    // The second passenger: the same hold state, two bays in use.
    let newer = state
        .spawn_unit(
            UnitType::Infantry,
            TeamId::RED,
            container_grid,
            MOBILE_LAND_UNIT | SELECTABLE,
        )
        .expect("second passenger");
    let newer_flags = state.unit(newer).expect("second").flags;
    state.map_hash_remove(newer, container_grid, newer_flags);
    {
        let cargo = state.unit_mut(newer).expect("second passenger");
        cargo.orders = UnitOrder::Idle;
        cargo.state = UnitOrderState::Store;
        cargo.parent_unit = Some(carrier);
    }
    state.unit_mut(carrier).expect("carrier").storage = 2;

    // The C++ slot list is the draw-list order: `PushFront` puts the most
    // recently deployed unit first (`UnitInfo::AddToDrawList`).
    let first_slot = stored_passenger(&state, carrier).expect("a stored unit");
    assert_eq!(first_slot, newer, "the newest held unit is the first slot");
    let second_slot = if first_slot == newer { older } else { newer };
    let (first_cell, second_cell) = if first_slot == newer {
        (first_drop, second_drop)
    } else {
        (second_drop, first_drop)
    };

    order_transport_activate(&mut state, carrier, first_slot, first_cell);
    for _ in 0..16 {
        state.tick();
        if state
            .unit(first_slot)
            .is_some_and(|unit| unit.orders == UnitOrder::Await)
        {
            break;
        }
    }

    assert_eq!(
        state.unit(first_slot).expect("first slot").grid,
        first_cell,
        "the first slot unit is set down on the first pointed cell"
    );
    assert_eq!(
        stored_passenger(&state, carrier),
        Some(second_slot),
        "the next activation takes the next stored unit"
    );

    order_transport_activate(&mut state, carrier, second_slot, second_cell);
    for _ in 0..16 {
        state.tick();
        if state
            .unit(second_slot)
            .is_some_and(|unit| unit.orders == UnitOrder::Await)
        {
            break;
        }
    }

    assert_eq!(
        state.unit(second_slot).expect("second slot").grid,
        second_cell,
        "the second unit is set down on the second pointed cell"
    );
    assert_eq!(stored_passenger(&state, carrier), None, "the hold is empty");
    assert_eq!(
        state.unit(carrier).expect("carrier").storage,
        0,
        "both bays were given back"
    );
}

/// The same mechanism for the sea transport (SEATRANS): the passenger lands on
/// the pointed shore cell while the carrier stays in the water. The drop site is
/// still a cell next to the carrier (`GameManager_IsUnitNextToPosition`,
/// `game_manager.cpp:3208`) and must be enterable for the **passenger**
/// (`Access_IsAccessible`, `units_manager.cpp:3835`).
#[test]
fn sea_transport_activate_sets_the_passenger_down_on_the_shore() {
    let water = Point::new(10, 10);
    let shore = Point::new(11, 10);
    let (mut state, carrier, passenger) = state_with_stored_cargo(
        UnitType::SeaTransport,
        MOBILE_SEA_UNIT | SELECTABLE,
        UnitType::Tank,
        MOBILE_LAND_UNIT | SELECTABLE,
    );

    state
        .map
        .surface
        .set(water.x, water.y, crate::enums::Surface::WATER);
    state
        .map
        .surface
        .set(shore.x, shore.y, crate::enums::Surface::LAND);

    let carrier_info = state.unit(carrier).expect("carrier").clone();
    let passenger_info = state.unit(passenger).expect("passenger").clone();
    assert!(
        transport_drop_possible(&state, &carrier_info, &passenger_info),
        "the shore cell accepts the tank"
    );

    order_transport_activate(&mut state, carrier, passenger, shore);

    let mut unloaded = false;
    for _ in 0..16 {
        state.tick();
        unloaded |= state
            .unit(passenger)
            .is_some_and(|unit| unit.orders == UnitOrder::Await);
        if unloaded {
            break;
        }
    }

    assert!(unloaded, "the tank must leave the sea transport");

    let cargo = state.unit(passenger).expect("passenger");
    assert_eq!(cargo.grid, shore, "the tank stands on the shore cell");
    assert!(
        state.units_at(shore).contains(&passenger),
        "the released unit is in Hash_MapHash at the shore"
    );
    assert_eq!(state.unit(carrier).expect("carrier").storage, 0);
}

/// A pointed cell the passenger cannot enter (water for a land unit) leaves the
/// hold untouched: `UnitsManager_ActivateUnit` restores the deferred orders
/// (`units_manager.cpp:3911`) instead of placing the unit.
#[test]
fn transport_activate_keeps_the_passenger_aboard_on_an_impassable_cell() {
    let water = Point::new(10, 10);
    let other_water = Point::new(10, 11);
    let (mut state, carrier, passenger) = state_with_stored_cargo(
        UnitType::SeaTransport,
        MOBILE_SEA_UNIT | SELECTABLE,
        UnitType::Tank,
        MOBILE_LAND_UNIT | SELECTABLE,
    );

    // Open water around the carrier: no neighbouring cell accepts a land unit.
    for dy in -1..=1 {
        for dx in -1..=1 {
            state.map.surface.set(
                water.x.wrapping_add(dx),
                water.y.wrapping_add(dy),
                crate::enums::Surface::WATER,
            );
        }
    }

    // `Access_FindReachableSpot` over a carrier on open water finds no cell for
    // a tank — `RepairShopMenu::Activate` refuses to select the passenger then
    // (`_(a1f0)`).
    let carrier_info = state.unit(carrier).expect("carrier").clone();
    let passenger_info = state.unit(passenger).expect("passenger").clone();
    assert!(
        !transport_drop_possible(&state, &carrier_info, &passenger_info),
        "no adjacent cell accepts a tank"
    );

    let prior = state.unit(carrier).expect("carrier").orders;
    order_transport_activate(&mut state, carrier, passenger, other_water);

    for _ in 0..16 {
        state.tick();
    }

    let cargo = state.unit(passenger).expect("passenger");
    assert_eq!(
        cargo.orders,
        UnitOrder::Idle,
        "the passenger stays in the hold"
    );
    assert_eq!(cargo.parent_unit, Some(carrier));
    assert_eq!(cargo.grid, water, "the passenger did not move");
    assert!(
        !state.units_at(other_water).contains(&passenger),
        "nothing was placed on the reported cell"
    );

    let carrier_unit = state.unit(carrier).expect("carrier");
    assert_eq!(carrier_unit.storage, 1, "the cargo bay is still in use");
    assert_eq!(
        carrier_unit.orders, prior,
        "`RestoreOrders` returns the carrier to its deferred order"
    );
}

/// `UnitsManager_LoadUnit` (`units_manager.cpp:5027`), the first branch of
/// `Paths_FinishMove` (`airpath.cpp:430`): an aircraft that finishes its path over
/// an own landing pad starts landing (`ORDER_LAND/INIT`) instead of stopping.
#[test]
fn air_unit_lands_on_landing_pad_after_move() {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);

    state
        .spawn_unit(
            UnitType::LandingPad,
            TeamId::RED,
            Point::new(10, 10),
            STATIONARY | SELECTABLE,
        )
        .expect("landing pad");
    let aircraft = state
        .spawn_unit(
            UnitType::Fighter,
            TeamId::RED,
            Point::new(10, 13),
            MOBILE_AIR_UNIT | SELECTABLE | UPGRADABLE,
        )
        .expect("aircraft");

    order_move_to(&mut state, aircraft, Point::new(10, 10));

    let mut saw_land = false;
    for _ in 0..160 {
        state.tick();
        saw_land |= state.unit(aircraft).map(|unit| unit.orders) == Some(UnitOrder::Land);
    }

    assert!(saw_land, "the aircraft must take ORDER_LAND over the pad");
}

fn state_with_air_transport_and_passenger() -> (GameState, UnitId, UnitId) {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);

    let passenger = state
        .spawn_unit(
            UnitType::Tank,
            TeamId::RED,
            Point::new(10, 10),
            MOBILE_LAND_UNIT | SELECTABLE | UPGRADABLE,
        )
        .expect("passenger");
    let transport = state
        .spawn_unit(
            UnitType::AirTransport,
            TeamId::RED,
            Point::new(10, 13),
            MOBILE_AIR_UNIT | SELECTABLE | UPGRADABLE,
        )
        .expect("transport");

    (state, passenger, transport)
}

#[test]
fn explode_of_dying_infantry_reaches_destroy() {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    let id = state
        .spawn_unit(
            UnitType::Infantry,
            TeamId::RED,
            Point::new(3, 3),
            MOBILE_LAND_UNIT | SELECTABLE,
        )
        .expect("spawn");
    {
        let unit = state.unit_mut(id).unwrap();
        unit.hits = 0;
        unit.orders = UnitOrder::Explode;
        unit.state = UnitOrderState::Init;
    }
    state.tick();
    let unit = state.unit(id).unwrap();
    assert_eq!(unit.state, UnitOrderState::Destroy);
    // `units_manager.cpp:3932-3946`: its own 8-frame death animation
    // (`image_base = 168 + (angle / 2) * 8`, `image_index_max = base + 7`).
    assert_eq!(unit.image_base, 168);
    assert_eq!(unit.image_index_max, 175);
    // The animation advances one frame per `EXPLOSION_FRAME_STEPS` (5) simulation
    // steps — the oracle's two order ticks (`units_manager.cpp:4030`), so the
    // 8-frame death animation takes `5 × 7 + 1 = 36` steps; then the unit is destroyed.
    let mut destroyed = false;
    for _ in 0..48 {
        state.tick();
        if !state.has_unit(id) {
            destroyed = true;
            break;
        }
    }
    assert!(destroyed);
}

#[test]
fn await_scaling_expand_decrements_adjust() {
    let (mut state, id) = state_with_tank();
    {
        let unit = state.unit_mut(id).unwrap();
        unit.orders = UnitOrder::AwaitScaling;
        unit.state = UnitOrderState::Expand;
        unit.prior_orders = UnitOrder::Move;
        unit.prior_state = UnitOrderState::InProgress;
        unit.scaler_adjust = 2;
    }
    state.tick();
    assert_eq!(state.unit(id).unwrap().scaler_adjust, 1);
    state.tick();
    state.tick();
    // scale to zero → RestoreOrders returns Move/InProgress.
    assert_eq!(state.unit(id).unwrap().orders, UnitOrder::Move);
}

// -----------------------------------------------------------------------
// Projectiles: a pixel line (`AirPath::Execute`, airpath.cpp:175-295)
// -----------------------------------------------------------------------

/// A missile at (10,10) flies to (13,14): dx=3, dy=4 — the line goes **not** along
/// the 8-direction route (the old port walked cells and wobbled).
fn state_with_missile_in_flight() -> (GameState, UnitId, UnitId, (i32, i32)) {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.teams[1].team_type = TeamKind::Computer;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    state.team_units[1] = crate::team::TeamUnits::with_clan(TeamClan::Random);

    let target = state
        .spawn_unit(
            UnitType::Tank,
            TeamId::GREEN,
            Point::new(13, 14),
            MOBILE_LAND_UNIT | SELECTABLE,
        )
        .expect("target");
    let attacker = state
        .spawn_unit(
            UnitType::MissileCrawler,
            TeamId::RED,
            Point::new(10, 10),
            MOBILE_LAND_UNIT | SELECTABLE,
        )
        .expect("attacker");
    let missile = state
        .spawn_unit(UnitType::Rocket, TeamId::RED, Point::new(10, 10), 0)
        .expect("rocket");
    let start = {
        let unit = state.unit(missile).expect("rocket");
        (i32::from(unit.x), i32::from(unit.y))
    };
    let mut unit = state.unit(missile).expect("rocket").clone();
    unit.parent_unit = Some(attacker);
    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::Init;
    state.write_unit(missile, unit);
    state.set_order_data(
        missile,
        OrderData {
            move_to: Point::new(13, 14),
            fire_on: Point::new(13, 14),
        },
    );
    state.set_order_data(
        attacker,
        OrderData {
            move_to: Point::new(13, 14),
            fire_on: Point::new(13, 14),
        },
    );

    (state, missile, target, start)
}

/// Perpendicular distance from a point to the line `start → end` (pixels).
///
/// The crate-wide `float_arithmetic` deny guards the deterministic simulation;
/// this test-only measurement of the rendered missile path is a local exception.
#[allow(clippy::float_arithmetic)]
fn distance_to_line(point: (i32, i32), start: (i32, i32), end: (i32, i32)) -> f64 {
    let dx = f64::from(end.0 - start.0);
    let dy = f64::from(end.1 - start.1);
    let length = (dx * dx + dy * dy).sqrt();
    if length == 0.0 {
        return 0.0;
    }
    let px = f64::from(point.0 - start.0);
    let py = f64::from(point.1 - start.1);
    (px * dy - py * dx).abs() / length
}

#[test]
fn missile_flies_a_pixel_straight_line() {
    let (mut state, missile, _target, start) = state_with_missile_in_flight();
    // The aim point is the cell center (13,14).
    let end = (
        13 * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2,
        14 * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2,
    );

    let mut samples = Vec::new();
    for _ in 0..12 {
        state.tick();
        let Some(unit) = state.unit(missile) else {
            break;
        };
        samples.push((i32::from(unit.x), i32::from(unit.y)));
    }

    assert!(samples.len() >= 3, "снаряд должен лететь несколько тиков");
    // The first point is still at the launch site, then strictly along the line.
    for point in &samples {
        let distance = distance_to_line(*point, start, end);
        assert!(
            distance <= 1.5,
            "точка {point:?} не на прямой {start:?}→{end:?}: отклонение {distance:.2} px"
        );
    }
    // The position really changes from tick to tick (a pixel step, not
    // "a cell per tick to the center").
    let unique: std::collections::BTreeSet<_> = samples.iter().collect();
    assert!(unique.len() >= 3, "снаряд должен двигаться попиксельно");
    // And it arrives at the target cell (the last live point — near the center).
    let last = *samples.last().expect("точки");
    assert!(
        distance_to_line(last, start, end) <= 1.5
            && (last.0 - end.0).abs() <= GFX_MAP_TILE_SIZE
            && (last.1 - end.1).abs() <= GFX_MAP_TILE_SIZE,
        "снаряд не дошёл до цели: {last:?}"
    );
}

#[test]
fn missile_trail_particles_lie_on_the_line() {
    let (mut state, missile, _target, start) = state_with_missile_in_flight();
    let end = (
        13 * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2,
        14 * GFX_MAP_TILE_SIZE + GFX_MAP_TILE_SIZE / 2,
    );

    // One tick: the projectile traverses the first cell and leaves three particles behind.
    state.tick();
    state.tick();
    let particles: Vec<_> = state
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| state.unit(id).cloned())
        .filter(|unit| unit.unit_type == UnitType::RocketSmoke)
        .collect();

    assert!(
        particles.len() >= 3,
        "Paths_DrawMissile: три частицы на покинутую клетку, найдено {}",
        particles.len()
    );
    for particle in &particles {
        let point = (i32::from(particle.x), i32::from(particle.y));
        let distance = distance_to_line(point, start, end);
        assert!(
            distance <= 1.5,
            "частица следа {point:?} не на прямой (отклонение {distance:.2} px)"
        );
    }
    let _ = missile;
}

#[test]
fn missile_impact_uses_the_engine_cell_and_destroys_the_round() {
    let (mut state, missile, target, _start) = state_with_missile_in_flight();

    let mut impact_cell = None;
    let mut destroyed = false;
    for _ in 0..24 {
        state.tick();

        if impact_cell.is_none() {
            impact_cell = state.unit_ids_in_order().into_iter().find_map(|id| {
                state.unit(id).and_then(|unit| {
                    matches!(
                        unit.unit_type,
                        UnitType::HitExplosion
                            | UnitType::LandExplosion
                            | UnitType::BuildingExplosion
                            | UnitType::AirExplosion
                            | UnitType::SeaExplosion
                    )
                    .then_some(unit.grid)
                })
            });
        }

        if !state.has_unit(missile) {
            destroyed = true;

            // The explosion is placed on the next tick (`ProcessOrderExplode`/`INIT`
            // → `UnitsManager_StartExplosion`), so we collect frames.
            if impact_cell.is_some() {
                break;
            }
        }
    }

    assert!(destroyed, "по `m_length == 0` снаряд уничтожается");
    // `Paths_FinishMove` strikes the target cell (`13,14`) — the explosion
    // `HITEXPLD`/`LNDEXPLD` appears exactly there.
    assert_eq!(
        impact_cell,
        Some(Point::new(13, 14)),
        "`parent->Attack(grid_x, grid_y)`: удар в клетке цели"
    );
    // And the target took damage.
    let tank = state.unit(target).expect("танк");
    assert!(
        tank.hits == 0
            || tank.hits
                < tank
                    .base_values
                    .get_attribute(crate::unit_values::ATTRIB_HITS) as u16,
        "попадание должно нанести урон"
    );
}

// -----------------------------------------------------------------------
// State-machine boundaries: waiting, stopping, order override, building
// -----------------------------------------------------------------------

/// `UnitInfo::MovementWaitCount`: saturates at `MOVEMENT_WAIT_LIMIT`, reports
/// `true` from that point on and never wraps; `ClearMovementWait` resets it.
#[test]
fn movement_wait_limit_saturates() {
    let mut unit = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    assert_eq!(unit.movement_wait_count, 0);
    assert!(!register_movement_wait(&mut unit));

    // One step before the limit becomes the timed-out state.
    unit.movement_wait_count = MOVEMENT_WAIT_LIMIT - 1;
    assert!(register_movement_wait(&mut unit));
    assert_eq!(unit.movement_wait_count, MOVEMENT_WAIT_LIMIT);

    // At the limit every further call reports the timeout and keeps the count.
    assert!(register_movement_wait(&mut unit));
    assert!(register_movement_wait(&mut unit));
    assert_eq!(unit.movement_wait_count, MOVEMENT_WAIT_LIMIT, "no wrap");

    clear_movement_wait(&mut unit);
    assert_eq!(unit.movement_wait_count, 0);
    assert!(!register_movement_wait(&mut unit));
}

/// `UnitInfo::StopMove` only converts movement orders to a stopped `MOVE`;
/// other orders and their counters are untouched.
#[test]
fn stop_move_affects_only_move_orders() {
    for order in [
        UnitOrder::Move,
        UnitOrder::MoveToUnit,
        UnitOrder::MoveToAttack,
    ] {
        let mut unit = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
        unit.orders = order;
        unit.state = UnitOrderState::InProgress;
        unit.path = Some(UnitPath::Ground(GroundPath::default()));
        unit.moved = 5;
        unit.velocity = 7;
        unit.in_transit = true;

        stop_move(&mut unit, false);
        assert_eq!(unit.orders, UnitOrder::Move, "{order:?}");
        assert_eq!(unit.state, UnitOrderState::ExecutingOrder, "{order:?}");
        assert_eq!(unit.moved, 0);
        assert_eq!(unit.velocity, 0);
        assert!(!unit.in_transit);
        assert_eq!(unit.delayed_reaction, 0, "mode=false");
    }

    let mut awaiting = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(2));
    awaiting.moved = 3;
    stop_move(&mut awaiting, true);
    assert_eq!(awaiting.orders, UnitOrder::Await);
    assert_eq!(awaiting.moved, 3, "non-movement order is not reset");

    let mut firing = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(3));
    firing.orders = UnitOrder::Fire;
    firing.state = UnitOrderState::FireInProgress;
    stop_move(&mut firing, true);
    assert_eq!(firing.orders, UnitOrder::Fire);
    assert_eq!(firing.state, UnitOrderState::FireInProgress);
}

/// `UnitInfo::StopMovement` (emergency stop): `IN_PROGRESS` blocks the route,
/// `IN_TRANSITION` truncates it to a zero step; other states are left alone.
#[test]
fn stop_movement_handles_in_progress_and_in_transition() {
    let path = || {
        Some(UnitPath::Ground(GroundPath {
            end_x: 5,
            end_y: 5,
            step_index: 1,
            steps: vec![PathStep::new(1, 0), PathStep::new(0, 1)],
        }))
    };

    let mut moving = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    moving.orders = UnitOrder::Move;
    moving.state = UnitOrderState::InProgress;
    moving.path = path();
    stop_movement(&mut moving, false);
    assert_eq!(moving.orders, UnitOrder::Await);
    assert_eq!(moving.state, UnitOrderState::ExecutingOrder);
    assert!(moving.path.is_none());
    assert_eq!(moving.delayed_reaction, 1);

    let mut transitioning = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(2));
    transitioning.orders = UnitOrder::Move;
    transitioning.state = UnitOrderState::InTransition;
    transitioning.path = path();
    stop_movement(&mut transitioning, false);
    assert_eq!(transitioning.orders, UnitOrder::Move);
    assert_eq!(transitioning.state, UnitOrderState::InTransition);
    match transitioning.path.as_ref() {
        Some(UnitPath::Ground(path)) => {
            assert_eq!(path.step_index, 0);
            assert_eq!(path.steps, vec![PathStep::new(0, 0)]);
        }
        other => panic!("expected a truncated ground path, got {other:?}"),
    }

    // No path — nothing to stop.
    let mut idle = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(3));
    idle.orders = UnitOrder::Move;
    idle.state = UnitOrderState::InProgress;
    stop_movement(&mut idle, false);
    assert_eq!(idle.orders, UnitOrder::Move);

    // Wrong order keeps the path.
    let mut awaiting = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(4));
    awaiting.orders = UnitOrder::Await;
    awaiting.state = UnitOrderState::InProgress;
    awaiting.path = path();
    stop_movement(&mut awaiting, false);
    assert!(awaiting.path.is_some());

    // `disable_fire` suppresses the delayed reaction.
    let mut quiet = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(5));
    quiet.orders = UnitOrder::Move;
    quiet.state = UnitOrderState::InProgress;
    quiet.path = path();
    stop_movement(&mut quiet, true);
    assert_eq!(quiet.delayed_reaction, 0);
}

/// `AirPath::CancelMovement` (`airpath.cpp:118-171`): an emergency stop of an
/// aircraft settles it on a **cell centre**, never on a grid corner over several
/// cells. The reported AWAC defect: the sprite straddled four cells after a stop.
#[test]
fn an_emergency_stop_settles_an_aircraft_on_a_cell_centre() {
    let mut unit = UnitInfo::new(UnitType::Awac, TeamId::RED, UnitId(1));
    unit.x = 100; // cell 1, 4 px past its centre (96), flying east
    unit.y = 96; // cell 1 centre
    unit.angle = 2;
    unit.max_velocity = 4;
    unit.speed = 10;
    unit.orders = UnitOrder::Move;
    unit.state = UnitOrderState::InProgress;
    unit.path = Some(UnitPath::Air(AirPath {
        length: 16,
        angle: 2,
        start_x: 100,
        start_y: 96,
        end_x: 20,
        end_y: 6,
        step_x: 0,
        step_y: 0,
        delta_x: 1 << 16,
        delta_y: 0,
    }));

    stop_movement(&mut unit, false);

    // The stop is applied at once: one cell centre, no pending path.
    assert!(unit.path.is_none());
    assert_eq!(unit.orders, UnitOrder::Await);
    assert_eq!(unit.state, UnitOrderState::ExecutingOrder);
    assert_eq!((unit.x, unit.y), (2 * 64 + 32, 64 + 32));
    assert_eq!(unit.grid, Point::new(2, 1));

    // Moving west (delta_x < 0) settles on the current cell's centre.
    let mut west = UnitInfo::new(UnitType::Awac, TeamId::RED, UnitId(2));
    west.x = 100;
    west.y = 96;
    west.angle = 6;
    west.max_velocity = 4;
    west.speed = 10;
    west.orders = UnitOrder::Move;
    west.state = UnitOrderState::InProgress;
    west.path = Some(UnitPath::Air(AirPath {
        length: 16,
        angle: 6,
        start_x: 100,
        start_y: 96,
        end_x: 0,
        end_y: 1,
        delta_x: -1,
        delta_y: 0,
        ..AirPath::default()
    }));

    stop_movement(&mut west, false);
    assert!(west.path.is_none());
    assert_eq!(
        (west.x, west.y),
        (64 + 32, 64 + 32),
        "west: the current cell"
    );
    assert_eq!(west.grid, Point::new(1, 1));

    // The aircraft is still turning (`angle != path.angle`): C++ drops the path and
    // blocks it (`airpath.cpp:158-166`); no mid-cell settle is possible.
    let mut turning = UnitInfo::new(UnitType::Awac, TeamId::RED, UnitId(3));
    turning.x = 100;
    turning.y = 96;
    turning.angle = 3;
    turning.orders = UnitOrder::Move;
    turning.state = UnitOrderState::InProgress;
    turning.path = Some(UnitPath::Air(AirPath {
        length: 16,
        angle: 2,
        ..AirPath::default()
    }));
    stop_movement(&mut turning, false);
    assert!(turning.path.is_none());
    assert_eq!(turning.orders, UnitOrder::Await);
    assert_eq!(turning.state, UnitOrderState::ExecutingOrder);
}

/// A completed air move lands **on the target cell centre** — one cell, no
/// straddling of four cells.
#[test]
fn a_completed_air_move_ends_on_the_target_cell_centre() {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    let id = state
        .spawn_unit(
            UnitType::Awac,
            TeamId::RED,
            Point::new(10, 10),
            MOBILE_AIR_UNIT | SELECTABLE,
        )
        .expect("awac");
    order_move_to(&mut state, id, Point::new(14, 10));

    for _ in 0..600 {
        state.tick();
        let unit = state.unit(id).expect("awac");
        if unit.grid == Point::new(14, 10) && unit.path.is_none() {
            break;
        }
    }

    let unit = state.unit(id).expect("awac");
    assert_eq!(unit.grid, Point::new(14, 10));
    assert_eq!(
        (i32::from(unit.x), i32::from(unit.y)),
        (14 * 64 + 32, 10 * 64 + 32),
        "the air path snaps the final pixel to the target cell centre"
    );
    assert!(unit.path.is_none());
    assert!(!unit.has_move_order());
}

/// The same stop through the real order loop: an AWAC mid-flight is settled on a
/// cell centre, and its `grid` is exactly `x >> 6` — one cell, not four.
#[test]
fn an_aircraft_stopped_in_flight_finishes_on_a_single_cell() {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    let id = state
        .spawn_unit(
            UnitType::Awac,
            TeamId::RED,
            Point::new(10, 10),
            MOBILE_AIR_UNIT | SELECTABLE,
        )
        .expect("awac");
    order_move_to(&mut state, id, Point::new(30, 10));

    // Fly until the aircraft is between cells: an off-centre pixel position.
    let mut stopped = false;
    for _ in 0..600 {
        state.tick();
        let unit = state.unit(id).expect("awac");
        if unit.path.is_some() && (i32::from(unit.x) % 64 != 32 || i32::from(unit.y) % 64 != 32) {
            // The player's Stop button: packet 50 → `EmergencyStop` → the same
            // `StopMovement` path as the intercept.
            crate::events::apply_command(
                &mut state,
                &crate::input::Command::Stop(crate::input::Packet50StopUnit { unit: id }),
            );
            state.tick();
            stopped = true;
            break;
        }
    }
    assert!(stopped, "the AWAC did not reach a mid-cell position");

    // The emergency stop may run a short settle path; wait until it is over.
    for _ in 0..120 {
        if state.unit(id).is_some_and(|unit| unit.path.is_none()) {
            break;
        }
        state.tick();
    }

    let unit = state.unit(id).expect("awac");
    assert_eq!(
        (i32::from(unit.x) % 64, i32::from(unit.y) % 64),
        (32, 32),
        "the stopped aircraft must stand on a cell centre, not on a grid corner"
    );
    assert_eq!(
        unit.grid,
        Point::new(unit.x as i16 / 64, unit.y as i16 / 64),
        "the pixel and grid cell agree"
    );
}

/// `UnitsManager_SetNewOrderInt`: an active `FIRE` (and terminal `EXPLODE`/`DESTROY`)
/// cannot be replaced, `NEW_ALLOCATE` does not become the prior order, and
/// `NEW_ORDER` collapses to `AWAIT` first.
#[test]
fn set_new_order_int_override_boundaries() {
    // A unit that is firing ignores a non-EXPLODE order (`units_manager.cpp:1945`).
    let mut firing = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    firing.orders = UnitOrder::Fire;
    firing.state = UnitOrderState::FireInProgress;
    firing.prior_orders = UnitOrder::Await;
    assert!(!set_new_order_int(
        &mut firing,
        UnitOrder::Move,
        UnitOrderState::Init
    ));
    assert_eq!(firing.orders, UnitOrder::Fire);
    assert_eq!(firing.state, UnitOrderState::FireInProgress);

    // EXPLODE is always accepted but keeps the firing order's prior.
    assert!(!set_new_order_int(
        &mut firing,
        UnitOrder::Explode,
        UnitOrderState::Init
    ));
    assert_eq!(firing.orders, UnitOrder::Explode);

    // Terminal states are frozen.
    let mut exploding = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(2));
    exploding.orders = UnitOrder::Explode;
    exploding.state = UnitOrderState::Destroy;
    assert!(!set_new_order_int(
        &mut exploding,
        UnitOrder::Await,
        UnitOrderState::ExecutingOrder
    ));
    assert_eq!(exploding.orders, UnitOrder::Explode);
    assert_eq!(exploding.state, UnitOrderState::Destroy);

    // `NEW_ALLOCATE` is not recorded as the prior order.
    let mut allocating = UnitInfo::new(UnitType::GoldRefinery, TeamId::RED, UnitId(3));
    allocating.orders = UnitOrder::NewAllocate;
    allocating.state = UnitOrderState::Init;
    allocating.prior_orders = UnitOrder::Await;
    allocating.prior_state = UnitOrderState::ExecutingOrder;
    assert!(!set_new_order_int(
        &mut allocating,
        UnitOrder::Move,
        UnitOrderState::Init
    ));
    assert_eq!(allocating.orders, UnitOrder::Move);
    assert_eq!(
        allocating.prior_orders,
        UnitOrder::Await,
        "NewAllocate kept out of prior"
    );
}

/// A dying constructor in `ORDER_BUILD` keeps `orders == prior_orders == Build`
/// after `UnitsManager_StartExplosion` (`units_manager.cpp:3993`).
///
/// The port used to assign `orders = prior_orders` *and then* call
/// `restore_orders`: the second call saw `prior == orders` and, because a
/// `CONSTRCT` is not in the C++ exception list (`unitinfo.cpp:3784`), reset both to
/// `AWAIT`/`EXECUTING_ORDER`. `UnitsManager_BuildClearing` reads the dead
/// builder's order to remove its construction site (`units_manager.cpp:3759`), so
/// the site outlived the builder — the "site stays after the builder dies" defect.
#[test]
fn a_dying_builder_keeps_the_build_order_after_start_explosion() {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);

    let id = state
        .spawn_unit(
            UnitType::Constructor,
            TeamId::RED,
            Point::new(10, 10),
            MOBILE_LAND_UNIT | SELECTABLE,
        )
        .expect("spawn");

    {
        let unit = state.unit_mut(id).expect("constructor");
        unit.orders = UnitOrder::Build;
        unit.state = UnitOrderState::BuildInProgress;
        unit.build_time = 10;
        unit.target_grid = Point::new(11, 10);
        // `UnitInfo::AttackUnit`: the lethal hit zeroes `hits` before the order change.
        unit.hits = 0;
    }

    // The death path: `UnitInfo::AttackUnit` (`unitinfo.cpp:1612-1616`) puts the
    // unit into `ORDER_EXPLODE`/`ORDER_STATE_INIT`; `SetNewOrderInt` records the
    // running construction as the prior order.
    state.set_order(id, UnitOrder::Explode, UnitOrderState::Init);
    assert_eq!(
        state.unit(id).expect("constructor").prior_orders,
        UnitOrder::Build,
        "SetNewOrderInt records the running construction"
    );

    state.tick();

    let unit = state
        .unit(id)
        .expect("the dead builder stays until BuildClearing");
    assert_eq!(unit.state, UnitOrderState::Destroy);
    assert_eq!(
        unit.orders,
        UnitOrder::Build,
        "one RestoreOrders call, as C++: the builder keeps ORDER_BUILD"
    );
    assert_eq!(
        unit.prior_orders,
        UnitOrder::Build,
        "the C++ special case must not fire (prior != orders before the restore)"
    );
    assert_eq!(unit.state, UnitOrderState::Destroy);
}

/// `UnitInfo::RestoreOrders` exception list: powered buildings keep a prior
/// equal to the current order; every other type resets it to `AWAIT`.
#[test]
fn restore_orders_building_exception_table() {
    for unit_type in [
        UnitType::GoldRefinery,
        UnitType::MiningStation,
        UnitType::Habitat,
        UnitType::PowerGenerator,
        UnitType::PowerStation,
        UnitType::ResearchCentre,
    ] {
        let mut unit = UnitInfo::new(unit_type, TeamId::RED, UnitId(1));
        unit.orders = UnitOrder::Move;
        unit.state = UnitOrderState::InProgress;
        unit.prior_orders = UnitOrder::Move;
        unit.prior_state = UnitOrderState::InProgress;
        restore_orders(&mut unit);
        assert_eq!(unit.orders, UnitOrder::Move, "{unit_type:?}");
        assert_eq!(unit.state, UnitOrderState::InProgress, "{unit_type:?}");
    }

    for unit_type in [UnitType::Tank, UnitType::Scout, UnitType::Constructor] {
        let mut unit = UnitInfo::new(unit_type, TeamId::RED, UnitId(1));
        unit.orders = UnitOrder::Move;
        unit.state = UnitOrderState::InProgress;
        unit.prior_orders = UnitOrder::Move;
        unit.prior_state = UnitOrderState::InProgress;
        restore_orders(&mut unit);
        assert_eq!(unit.orders, UnitOrder::Await, "{unit_type:?}");
        assert_eq!(unit.state, UnitOrderState::ExecutingOrder, "{unit_type:?}");
    }

    // A differing prior is never reset, even for a building.
    let mut building = UnitInfo::new(UnitType::Habitat, TeamId::RED, UnitId(2));
    building.orders = UnitOrder::PowerOff;
    building.state = UnitOrderState::Init;
    building.prior_orders = UnitOrder::PowerOn;
    building.prior_state = UnitOrderState::ExecutingOrder;
    restore_orders(&mut building);
    assert_eq!(building.orders, UnitOrder::PowerOn);
    assert_eq!(building.state, UnitOrderState::ExecutingOrder);
}

/// `UnitInfo::CancelBuilding`: a mobile constructor starts the tape drive-back
/// (`unitinfo.cpp:4280-4286`) and drops the queue/route; a stationary structure
/// switches to the halt-building order.
#[test]
fn cancel_building_variants() {
    let mut builder = UnitInfo::new(UnitType::Constructor, TeamId::RED, UnitId(1));
    builder.flags = crate::access::unit_type_flags(UnitType::Constructor);
    builder.orders = UnitOrder::Build;
    builder.state = UnitOrderState::BuildInProgress;
    builder.build_list = vec![UnitType::PowerGenerator];
    builder.build_time = 5;
    builder.path = Some(UnitPath::Ground(GroundPath::default()));
    builder.moved = 4;
    cancel_building(&mut builder);
    assert_eq!(
        builder.orders,
        UnitOrder::AwaitTapePositioning,
        "CONSTRCT: ORDER_AWAIT_TAPE_POSITIONING (unitinfo.cpp:4286)"
    );
    assert_eq!(builder.state, UnitOrderState::TapePositioningDeinit);
    assert_eq!(
        (builder.prior_orders, builder.prior_state),
        (UnitOrder::Await, UnitOrderState::ExecutingOrder),
        "RestoreOrders after LEAVE returns to AWAIT/EXECUTING_ORDER"
    );
    assert!(builder.build_list.is_empty());
    assert_eq!(builder.build_time, 0);
    assert!(builder.path.is_none());
    assert_eq!(builder.moved, 0);

    // An engineer keeps the plain mobile branch: AWAIT immediately.
    let mut engineer = UnitInfo::new(UnitType::Engineer, TeamId::RED, UnitId(3));
    engineer.flags = crate::access::unit_type_flags(UnitType::Engineer);
    engineer.orders = UnitOrder::Build;
    engineer.state = UnitOrderState::BuildInProgress;
    engineer.build_list = vec![UnitType::Connector];
    engineer.build_time = 1;
    cancel_building(&mut engineer);
    assert_eq!(engineer.orders, UnitOrder::Await);
    assert_eq!(engineer.state, UnitOrderState::ExecutingOrder);
    assert!(engineer.build_list.is_empty());
    assert_eq!(engineer.build_time, 0);

    // Stationary structure, cancel requested.
    let mut structure = UnitInfo::new(UnitType::GoldRefinery, TeamId::RED, UnitId(2));
    structure.flags = crate::access::unit_type_flags(UnitType::GoldRefinery);
    structure.orders = UnitOrder::Build;
    structure.state = UnitOrderState::BuildCancel;
    structure.build_list = vec![UnitType::Tank];
    structure.build_time = 3;
    cancel_building(&mut structure);
    assert_eq!(structure.orders, UnitOrder::HaltBuilding);
    assert_eq!(structure.state, UnitOrderState::ExecutingOrder);
    assert_eq!(
        structure.build_list,
        vec![UnitType::Tank],
        "queue kept until halt"
    );
    assert_eq!(structure.build_time, 3);

    // Stationary structure, abort without a cancel request.
    structure.orders = UnitOrder::Build;
    structure.state = UnitOrderState::BuildInProgress;
    cancel_building(&mut structure);
    assert_eq!(structure.orders, UnitOrder::HaltBuilding2);
    assert_eq!(structure.state, UnitOrderState::ExecutingOrder);

    // Any other stationary order just clears the queue.
    structure.orders = UnitOrder::Await;
    structure.state = UnitOrderState::ExecutingOrder;
    cancel_building(&mut structure);
    assert_eq!(structure.orders, UnitOrder::Await);
    assert!(structure.build_list.is_empty());
    assert_eq!(structure.build_time, 0);
}

/// `UnitInfo::ClearBuildListAndPath`: a parented unit waits for `ACTIVATE`,
/// a free one returns to `AWAIT`; both lose the queue and the path.
#[test]
fn clear_build_list_and_path_variants() {
    let mut parented = UnitInfo::new(UnitType::Constructor, TeamId::RED, UnitId(1));
    parented.parent_unit = Some(UnitId(2));
    parented.path = Some(UnitPath::Ground(GroundPath::default()));
    parented.build_list = vec![UnitType::Tank];
    clear_build_list_and_path(&mut parented);
    assert_eq!(parented.orders, UnitOrder::Build);
    assert_eq!(parented.state, UnitOrderState::UnitReady);
    assert!(parented.path.is_none());
    assert!(parented.build_list.is_empty());

    let mut free = UnitInfo::new(UnitType::Constructor, TeamId::RED, UnitId(3));
    free.path = Some(UnitPath::Ground(GroundPath::default()));
    free.build_list = vec![UnitType::Tank];
    clear_build_list_and_path(&mut free);
    assert_eq!(free.orders, UnitOrder::Await);
    assert_eq!(free.state, UnitOrderState::ExecutingOrder);
    assert!(free.path.is_none());
    assert!(free.build_list.is_empty());
}

/// `active_build_site` returns the site only for a mobile builder with a
/// running construction and a non-empty queue; terminal states hide it. The site
/// comes from the construction tape, never from the movement goal.
#[test]
fn active_build_site_boundaries() {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);

    let site = Point::new(7, 8);
    let builder_id = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, site, 0)
        .expect("constructor");
    let mut builder = state.unit(builder_id).expect("constructor").clone();
    builder.flags = crate::access::unit_type_flags(UnitType::Constructor);
    builder.orders = UnitOrder::Build;
    builder.state = UnitOrderState::BuildInProgress;
    builder.build_list = vec![UnitType::TrainingHall];
    // A movement goal that drifted away from the site must not be returned.
    builder.target_grid = Point::new(40, 40);

    assert_eq!(
        active_build_site(&state, &builder),
        None,
        "no tape, no site"
    );

    let tape = state
        .spawn_unit(UnitType::LargeTape, TeamId::RED, site, 0)
        .expect("tape");
    state.unit_mut(tape).expect("tape").parent_unit = Some(builder_id);

    assert_eq!(
        active_build_site(&state, &builder),
        Some(site),
        "the tape cell, not target_grid"
    );

    builder.orders = UnitOrder::AwaitTapePositioning;
    builder.state = UnitOrderState::TapePositioningEnter;
    assert_eq!(active_build_site(&state, &builder), Some(site));

    for state_ in [
        UnitOrderState::SelectSite,
        UnitOrderState::UnitReady,
        UnitOrderState::BuildCancel,
        UnitOrderState::BuildAbort,
    ] {
        builder.state = state_;
        assert_eq!(active_build_site(&state, &builder), None, "{state_:?}");
    }

    builder.state = UnitOrderState::BuildInProgress;
    builder.build_list.clear();
    assert_eq!(active_build_site(&state, &builder), None, "empty queue");

    builder.build_list = vec![UnitType::TrainingHall];
    builder.orders = UnitOrder::Await;
    assert_eq!(
        active_build_site(&state, &builder),
        None,
        "not a build order"
    );

    let tank = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(2));
    assert_eq!(
        active_build_site(&state, &tank),
        None,
        "not a mobile builder"
    );
}

/// A builder that was saved off its tape still reports the tape cell: the site
/// is recovered through the tape's `parent` link, never through `target_grid`.
#[test]
fn active_build_site_recovers_a_drifted_builder_through_the_tape_parent() {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);

    let site = Point::new(7, 8);
    let drifted = Point::new(30, 30);
    let builder_id = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, drifted, 0)
        .expect("constructor");
    let tape = state
        .spawn_unit(UnitType::LargeTape, TeamId::RED, site, 0)
        .expect("tape");
    state.unit_mut(tape).expect("tape").parent_unit = Some(builder_id);

    let mut builder = state.unit(builder_id).expect("constructor").clone();
    builder.orders = UnitOrder::Build;
    builder.state = UnitOrderState::BuildInProgress;
    builder.build_list = vec![UnitType::TrainingHall];
    builder.target_grid = Point::new(31, 30);

    assert_eq!(active_build_site(&state, &builder), Some(site));
}

/// `Paths_CalculateStep` cost classes: `< 4` doubles `max_velocity`, `> 4`
/// halves it; the diagonal costs `cost * 3 / 2`; `move_fraction` carries the
/// remainder and `shots` are reduced only for `MOVE_AND_FIRE == 0`.
#[test]
fn paths_calculate_step_cost_classes_and_fraction() {
    fn tank() -> UnitInfo {
        let mut unit = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
        unit.base_values.set_attribute(ATTRIB_SPEED, 6);
        unit.base_values.set_attribute(ATTRIB_ROUNDS, 2);
        unit.base_values.set_attribute(ATTRIB_MOVE_AND_FIRE, 0);
        unit.shots = 2;
        unit.speed = 12;
        unit.move_fraction = 0;
        unit
    }

    // cost 2: max_velocity 8 → 16, normalized 1, remainder 2.
    let mut cheap = tank();
    assert!(paths_calculate_step(&mut cheap, 2, false, false, false));
    assert_eq!(cheap.max_velocity, 16);
    assert_eq!(cheap.speed, 11);
    assert_eq!(cheap.move_fraction, 2);
    assert_eq!(cheap.shots, 2, "2*11/6 = 3 is not below 2");

    // The carried fraction is consumed by the next step of the same cost:
    // the whole cost is covered by the fraction, so no speed is spent.
    assert!(paths_calculate_step(&mut cheap, 2, false, false, false));
    assert_eq!(cheap.move_fraction, 0);
    assert_eq!(cheap.speed, 11);

    // cost 4: max_velocity 8, normalized 1, no remainder.
    let mut normal = tank();
    assert!(paths_calculate_step(&mut normal, 4, false, false, false));
    assert_eq!(normal.max_velocity, 8);
    assert_eq!(normal.speed, 11);
    assert_eq!(normal.move_fraction, 0);

    // cost 6: max_velocity 4, normalized 2, remainder 2.
    let mut expensive = tank();
    assert!(paths_calculate_step(&mut expensive, 6, false, false, false));
    assert_eq!(expensive.max_velocity, 4);
    assert_eq!(expensive.speed, 10);
    assert_eq!(expensive.move_fraction, 2);

    // Diagonal: cost 4 is charged as 6, but the velocity class follows the
    // raw cost argument.
    let mut diagonal = tank();
    assert!(paths_calculate_step(&mut diagonal, 4, true, false, false));
    assert_eq!(diagonal.max_velocity, 8);
    assert_eq!(diagonal.speed, 10);
    assert_eq!(diagonal.move_fraction, 2);

    // `MOVE_AND_FIRE` units keep their shot count; the others recompute it.
    let mut fire_on_move = tank();
    fire_on_move
        .base_values
        .set_attribute(ATTRIB_MOVE_AND_FIRE, 1);
    fire_on_move.speed = 1;
    assert!(paths_calculate_step(
        &mut fire_on_move,
        4,
        false,
        false,
        false
    ));
    assert_eq!(fire_on_move.speed, 0);
    assert_eq!(fire_on_move.shots, 2);

    let mut stationary_fire = tank();
    stationary_fire.speed = 1;
    assert!(paths_calculate_step(
        &mut stationary_fire,
        4,
        false,
        false,
        false
    ));
    assert_eq!(stationary_fire.shots, 0, "2*0/6 = 0");

    // Not enough speed: the step does not start, the counter is charged into
    // `move_fraction`, the group speed collapses to 1.
    let mut slow = tank();
    slow.speed = 1;
    slow.group_speed = 5;
    assert!(!paths_calculate_step(&mut slow, 6, false, false, false));
    assert_eq!(slow.speed, 0);
    assert_eq!(slow.move_fraction, 4);
    assert_eq!(slow.group_speed, 1);

    // Infantry halves `max_velocity` and records `velocity`.
    let mut infantry = UnitInfo::new(UnitType::Infantry, TeamId::RED, UnitId(2));
    infantry.speed = 4;
    infantry.move_fraction = 0;
    assert!(paths_calculate_step(&mut infantry, 4, false, false, false));
    assert_eq!(infantry.max_velocity, 4);
    assert_eq!(infantry.velocity, 4);
}

/// `Paths_TakeStep` (`airpath.cpp:458`): one `speed` point per air cell, the
/// group speed never drops below 1, shots follow the remaining speed for
/// `MOVE_AND_FIRE == 0`, and `GameManager_RealTime` makes the step free.
#[test]
fn paths_take_step_charges_air_movement() {
    fn fighter() -> UnitInfo {
        let mut unit = UnitInfo::new(UnitType::Fighter, TeamId::RED, UnitId(1));
        unit.base_values.set_attribute(ATTRIB_SPEED, 24);
        unit.base_values.set_attribute(ATTRIB_ROUNDS, 2);
        unit.base_values.set_attribute(ATTRIB_MOVE_AND_FIRE, 1);
        unit.speed = 3;
        unit.shots = 2;
        unit
    }

    // One point per cell: after three cells the aircraft has no speed left.
    let mut unit = fighter();
    for expected in [2, 1, 0] {
        paths_take_step(&mut unit, 1, false);
        assert_eq!(unit.speed, expected);
    }

    // `MOVE_AND_FIRE` units keep their rounds.
    assert_eq!(unit.shots, 2);

    // The group speed is floored at 1 (`airpath.cpp:465-473`).
    let mut group = fighter();
    group.group_speed = 1;
    paths_take_step(&mut group, 1, false);
    assert_eq!(group.group_speed, 1, "group speed never reaches 0");

    // `MOVE_AND_FIRE == 0`: `shots = rounds * speed / speed_attr` only ever
    // decreases (`airpath.cpp:477-484`).
    let mut ground_attack = fighter();
    ground_attack
        .base_values
        .set_attribute(ATTRIB_MOVE_AND_FIRE, 0);
    ground_attack.base_values.set_attribute(ATTRIB_SPEED, 4);
    ground_attack.base_values.set_attribute(ATTRIB_ROUNDS, 4);
    ground_attack.speed = 4;
    ground_attack.shots = 4;
    paths_take_step(&mut ground_attack, 2, false);
    assert_eq!(ground_attack.speed, 2);
    assert_eq!(ground_attack.shots, 2, "4 * 2 / 4");

    // `GameManager_RealTime` (debug): the step costs nothing.
    let mut real_time = fighter();
    real_time.group_speed = 5;
    paths_take_step(&mut real_time, 2, true);
    assert_eq!(real_time.speed, 3, "speed kept");
    assert_eq!(real_time.group_speed, 5, "group speed kept");
}

/// Invariant C5 (concrete scenario): an air unit spends one `speed` per path
/// step; the step is free only under the real-time debug setting.
///
/// Oracle: `origins/max-cpp-port/src/airpath.cpp:458-484` (`Paths_TakeStep`, the
/// `unit->speed -= cost` at `:463` and the `shots` recalculation).
#[test]
fn invariant_c5_air_step_spends_speed() {
    fn aircraft() -> UnitInfo {
        let mut unit = UnitInfo::new(UnitType::Fighter, TeamId::RED, UnitId(1));
        unit.base_values.set_attribute(ATTRIB_SPEED, 8);
        unit.base_values.set_attribute(ATTRIB_ROUNDS, 4);
        unit.base_values.set_attribute(ATTRIB_MOVE_AND_FIRE, 0);
        unit.speed = 8;
        unit.shots = 4;
        unit
    }

    for cost in 1..=8i32 {
        let mut unit = aircraft();
        paths_take_step(&mut unit, cost, false);

        assert_eq!(
            unit.speed,
            (8 - cost) as u16,
            "C5: an air step of {cost} must spend {cost} speed"
        );

        // `shots = rounds * speed / ATTRIB_SPEED`, only decreasing.
        let expected_shots = ((4 * (8 - cost)) / 8).max(0) as u8;
        assert_eq!(
            unit.shots, expected_shots,
            "C5: shots must follow the remaining speed (cost {cost})"
        );
    }

    // The exact-speed boundary lands on zero without wrapping.
    let mut exact = aircraft();
    paths_take_step(&mut exact, 8, false);
    assert_eq!(exact.speed, 0, "C5: spending the exact speed leaves 0");
    assert_eq!(exact.shots, 0, "C5: no speed left means no shots");

    // `GameManager_RealTime`: the step costs nothing.
    let mut real_time = aircraft();
    paths_take_step(&mut real_time, 5, true);
    assert_eq!(real_time.speed, 8, "C5: real-time air movement is free");
    assert_eq!(real_time.shots, 4, "C5: real-time movement keeps shots");
}

/// `UnitInfo::Redraw` (`unitinfo.cpp:1452-1459`): only a hovering aircraft has
/// a non-zero shadow shift, and it is exactly one cell (`GFX_MAP_TILE_SIZE`).
#[test]
fn air_shadow_offset_follows_the_hovering_flag() {
    assert_eq!(air_shadow_offset(0), Point::ZERO);
    assert_eq!(
        air_shadow_offset(MOBILE_AIR_UNIT),
        Point::ZERO,
        "an aircraft on the ground has no shift"
    );
    assert_eq!(
        air_shadow_offset(MOBILE_AIR_UNIT | HOVERING),
        Point::new(-GFX_MAP_TILE_SIZE as i16, -GFX_MAP_TILE_SIZE as i16)
    );
    assert_eq!(
        air_shadow_offset(HOVERING | MOBILE_LAND_UNIT),
        Point::ZERO,
        "a non-air unit never gets the air shadow"
    );
}

/// `UnitInfo::Land`/`Take` animation counters are 6-bit and saturate at the
/// 9th/5th call; `HOVERING` flips exactly on completion.
#[test]
fn land_and_take_boundaries_wrap() {
    let mut unit = UnitInfo::new(UnitType::Fighter, TeamId::RED, UnitId(1));
    unit.moved = 8;
    assert!(land(&mut unit));
    assert_eq!(unit.moved, 9);
    assert_eq!(unit.flags & HOVERING, 0, "landing clears HOVERING");

    unit.moved = 0x3F;
    assert!(!land(&mut unit), "0x3F wraps to 0: animation restarts");
    assert_eq!(unit.moved, 0);

    let mut unit = UnitInfo::new(UnitType::Fighter, TeamId::RED, UnitId(2));
    unit.moved = 3;
    assert!(!take(&mut unit));
    assert_eq!(unit.moved, 4);
    assert!(take(&mut unit));
    assert_eq!(unit.moved, 5);
    assert_ne!(unit.flags & HOVERING, 0, "takeoff sets HOVERING");

    unit.moved = 0x3F;
    assert!(!take(&mut unit));
    assert_eq!(unit.moved, 0);
}

/// `GroundPath::Execute` (`groundpath.cpp:327-360`): an amphibious unit changes
/// its sprite block with the terrain — the carrier is submerged on water
/// (`image_base = 0`) and surfaced on land (`8`); `SUBMARNE` keeps its own block.
#[test]
fn carrier_sprite_block_follows_the_terrain() {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);

    let water = Point::new(10, 10);
    let land = Point::new(11, 10);
    state
        .map
        .surface
        .set(water.x, water.y, crate::enums::Surface::WATER);
    state
        .map
        .surface
        .set(land.x, land.y, crate::enums::Surface::LAND);

    let carrier = state
        .spawn_unit(
            UnitType::ArmouredPersonnelCarrier,
            TeamId::RED,
            water,
            MOBILE_SEA_UNIT | MOBILE_LAND_UNIT | SELECTABLE,
        )
        .expect("carrier");

    let carrier_unit = state.unit(carrier).expect("carrier").clone();
    assert_eq!(
        terrain_image_base(&state, &carrier_unit, water),
        0,
        "on water the carrier uses the submerged block"
    );
    assert_eq!(
        terrain_image_base(&state, &carrier_unit, land),
        8,
        "on land the carrier uses the surface block"
    );

    let mut on_land = carrier_unit;
    set_sprite_frame_for_terrain(&state, &mut on_land, land);
    assert_eq!(on_land.image_base, 8);
    assert_eq!(on_land.image_index, 8);
}

/// A ship raises the bridge over its route (`Access_SetUnitDestination` →
/// `ORDER_STATE_ELEVATE`) and the bridge lowers again after the ship has left
/// (`ProcessOrderAwait` → `ORDER_STATE_LOWER`) — `access.cpp:91-100`,
/// `units_manager.cpp:2732-2763`.
#[test]
fn ship_raises_the_bridge_and_it_lowers_after_it_passes() {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);

    // A water lane 8..=12 on row 10 with a bridge in the middle.
    for x in 8..=12 {
        state.map.surface.set(x, 10, crate::enums::Surface::WATER);
    }
    let bridge_grid = Point::new(10, 10);
    let bridge = state
        .spawn_unit(
            UnitType::Bridge,
            TeamId::RED,
            bridge_grid,
            STATIONARY | GROUND_COVER,
        )
        .expect("bridge");
    // A bridge is placed in ORDER_AWAIT (`UnitsManager_DeployUnit`).
    state.set_order(bridge, UnitOrder::Await, UnitOrderState::ExecutingOrder);
    let bridge_max = state.unit(bridge).expect("bridge").image_index_max;

    let ship = state
        .spawn_unit(
            UnitType::Corvette,
            TeamId::RED,
            Point::new(8, 10),
            MOBILE_SEA_UNIT | SELECTABLE,
        )
        .expect("ship");
    order_move_to(&mut state, ship, Point::new(12, 10));

    // The ship's path crosses the bridge cell; the lowered bridge is land for a
    // naval unit with `MovesUnderBridge`, so the step is blocked and the bridge
    // starts raising.
    let mut raised_at = None;
    for tick in 0..200 {
        state.tick();
        let bridge_unit = state.unit(bridge).expect("bridge");
        if is_bridge_elevated(bridge_unit) {
            raised_at = Some(tick);
            break;
        }
    }
    assert!(
        raised_at.is_some(),
        "the bridge must raise for the ship (image_index={}, max={bridge_max})",
        state.unit(bridge).expect("bridge").image_index
    );

    // It finishes raising (`ORDER_AWAIT`/`EXECUTING_ORDER`) and then lowers once
    // no sea unit stands on the cell. The ship is paced by the movement budget
    // (`MOVEMENT_CELLS_PER_SECOND`), so the loop waits for it to walk the rest of
    // the route after the bridge has lowered.
    let mut fully_raised = false;
    let mut lowered = false;
    for _ in 0..2_000 {
        state.tick();
        let bridge_unit = state.unit(bridge).expect("bridge");
        let ship_unit = state.unit(ship).expect("ship");

        if bridge_unit.image_index == bridge_max {
            fully_raised = true;
        }
        if fully_raised
            && ship_unit.grid != bridge_grid
            && !is_bridge_elevated(bridge_unit)
            && bridge_unit.orders == UnitOrder::Await
        {
            lowered = true;
        }
        if lowered && ship_unit.grid == Point::new(12, 10) && !ship_unit.has_move_order() {
            break;
        }
    }

    assert!(fully_raised, "the bridge must reach its top frame");
    assert!(
        lowered,
        "the bridge must lower after the ship leaves (image_index={}, ship={:?})",
        state.unit(bridge).expect("bridge").image_index,
        state.unit(ship).expect("ship").grid
    );
    assert_eq!(
        state.unit(ship).expect("ship").grid,
        Point::new(12, 10),
        "the ship passes under the bridge and reaches the far cell"
    );
}

/// `is_bridge_elevated`: only the bridge type, only while its frame differs
/// from the base frame (`UnitInfo::IsBridgeElevated`).
#[test]
fn bridge_elevation_boundaries() {
    let mut bridge = UnitInfo::new(UnitType::Bridge, TeamId::RED, UnitId(1));
    bridge.image_base = 10;
    bridge.image_index = 10;
    assert!(!is_bridge_elevated(&bridge));
    bridge.image_index = 11;
    assert!(is_bridge_elevated(&bridge));

    let mut tank = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(2));
    tank.image_base = 0;
    tank.image_index = 1;
    assert!(!is_bridge_elevated(&tank));
}

/// `Paths_UpdateAngle` rotates one 45° step the short way, wraps 7↔0 and
/// rotates the turret with the hull.
#[test]
fn paths_update_angle_wraps_between_7_and_0() {
    let mut unit = UnitInfo::new(UnitType::Tank, TeamId::RED, UnitId(1));
    unit.flags = crate::access::unit_type_flags(UnitType::Tank);
    unit.angle = 7;
    unit.turret_angle = 7;
    assert!(paths_update_angle(&mut unit, 0));
    assert_eq!(unit.angle, 0);
    assert_eq!(unit.turret_angle, 0);

    assert!(
        !paths_update_angle(&mut unit, 0),
        "already facing the target"
    );

    unit.angle = 0;
    unit.turret_angle = 0;
    assert!(paths_update_angle(&mut unit, 7));
    assert_eq!(unit.angle, 7);
    assert_eq!(unit.turret_angle, 7);
}

/// `UnitInfo::PowerUp`/`PowerDown` leave the unit in `EXECUTING_ORDER`.
#[test]
fn power_up_and_down_set_executing_order() {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);

    let mut unit = UnitInfo::new(UnitType::PowerGenerator, TeamId::RED, UnitId(1));
    unit.state = UnitOrderState::Init;
    power_up(&mut unit, 1);
    assert_eq!(unit.state, UnitOrderState::ExecutingOrder);

    unit.state = UnitOrderState::Init;
    power_down(&mut state, &mut unit);
    assert_eq!(unit.state, UnitOrderState::ExecutingOrder);
}

/// A diagonal cell costs **two** movement points, an orthogonal one costs one:
/// `Paths_CalculateStep` (`paths.cpp:292-374`) multiplies the quarter-point
/// `Access_IsAccessible` cost by `3 / 2` before the `(cost + 3) / 4` normalization,
/// so a plain land step is `4 -> 1` and a diagonal one `6 -> 2` (the diagonal charge
/// of `groundpath.cpp:199-201/321-323/488-490`).
///
/// Regression for the playtest report "a diagonal step costs 1 movement point":
/// the whole order pipeline (`ORDER_MOVE` -> path request -> `GroundPath::Execute`
/// -> the paced cell transition) is exercised, not just the arithmetic helper.
#[test]
fn a_diagonal_cell_costs_two_movement_points() {
    let (mut state, id) = state_with_tank();
    let start_speed = i32::from(state.unit(id).unwrap().speed);

    // One diagonal cell: (10,10) -> (11,11).
    order_move_to(&mut state, id, Point::new(11, 11));

    for _ in 0..128 {
        state.tick();
        let unit = state.unit(id).expect("unit");
        if unit.grid == Point::new(11, 11) && !unit.has_move_order() {
            break;
        }
    }

    let unit = state.unit(id).expect("unit");
    assert_eq!(
        unit.grid,
        Point::new(11, 11),
        "the tank walked the diagonal"
    );
    assert_eq!(
        start_speed - i32::from(unit.speed),
        2,
        "a diagonal step spends 2 movement points (`(4 * 3 / 2 + 3) / 4`)"
    );
    // The half point left over from `6` on the quarter-point scale is carried into
    // `move_fraction` (`2 * 4 - 6`), exactly like `Paths_CalculateStep`.
    assert_eq!(unit.move_fraction, 2);
}

/// The same rule on an orthogonal route: one movement point per cell.
#[test]
fn an_orthogonal_cell_costs_one_movement_point() {
    let (mut state, id) = state_with_tank();
    let start_speed = i32::from(state.unit(id).unwrap().speed);

    order_move_to(&mut state, id, Point::new(10, 11));

    for _ in 0..128 {
        state.tick();
        let unit = state.unit(id).expect("unit");
        if unit.grid == Point::new(10, 11) && !unit.has_move_order() {
            break;
        }
    }

    let unit = state.unit(id).expect("unit");
    assert_eq!(unit.grid, Point::new(10, 11));
    assert_eq!(start_speed - i32::from(unit.speed), 1);
    assert_eq!(unit.move_fraction, 0);
}

/// A scaling animation whose prior order is `AWAIT_SCALING` itself must still end.
///
/// `NewOrderWhileScaling` (`units_manager.cpp:2529`) resets `scaler_adjust` to 0 when
/// an order arrives during the growth; `SetNewOrderInt` then stores the current order
/// as the prior one — for a unit already in `AWAIT_SCALING/EXPAND` the prior becomes
/// `AWAIT_SCALING`, and `RestoreOrders` (which keeps the pair for buildings) can
/// never leave the animation. `Access_AreTaskEventsPending` counts
/// `ORDER_AWAIT_SCALING`, so the turn-close drain of a match with such a unit never
/// settles (the owner's "the AI turn hangs after a construction"): the finished
/// animation must park the unit in `AWAIT`.
#[test]
fn a_finished_scaling_animation_never_restores_itself() {
    let (mut state, tank) = state_with_tank();
    // The degenerate pair the packet path produces: the prior order is the animation
    // itself and `scaler_adjust` has already been reset by `NewOrderWhileScaling`.
    {
        let unit = state.unit_mut(tank).expect("unit");
        unit.orders = UnitOrder::AwaitScaling;
        unit.state = UnitOrderState::Expand;
        unit.prior_orders = UnitOrder::AwaitScaling;
        unit.prior_state = UnitOrderState::Expand;
        unit.scaler_adjust = 0;
    }

    process_order(&mut state, tank);

    let unit = state.unit(tank).expect("unit");
    assert_ne!(
        unit.orders,
        UnitOrder::AwaitScaling,
        "the finished animation must leave `AWAIT_SCALING`, not restore it"
    );
    assert_eq!(unit.orders, UnitOrder::Await);
    assert_eq!(unit.state, UnitOrderState::ExecutingOrder);
    assert_eq!(unit.scaler_adjust, 0);
}

/// A completed building whose prior order is `IDLE`/`BUILDING_READY` must not grow
/// forever.
///
/// `UnitsManager_BuildingReady` (`units_manager.cpp:4183`) restores the orders and
/// unfolds the building. When the saved pair is the degenerate
/// `IDLE`/`BUILDING_READY` (the completed building was entered through
/// `SpawnNewUnit` twice), the restore re-enters `BuildingReady` after the growth and
/// the animation restarts on every pass — the turn-close drain of a match with such a
/// building never settles. The restore must hand the building the waiting order.
#[test]
fn a_completed_building_with_a_degenerate_prior_stops_growing() {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    let id = state
        .spawn_unit(UnitType::MiningStation, TeamId::RED, Point::new(10, 10), 0)
        .expect("spawn");
    {
        let unit = state.unit_mut(id).expect("unit");
        unit.orders = UnitOrder::Idle;
        unit.state = UnitOrderState::BuildingReady;
        unit.prior_orders = UnitOrder::Idle;
        unit.prior_state = UnitOrderState::BuildingReady;
        unit.parent_unit = None;
        unit.scaler_adjust = 0;
    }

    // Four growth passes plus the restore: the building must settle in `AWAIT`.
    for _ in 0..8 {
        process_order(&mut state, id);
    }

    let unit = state.unit(id).expect("unit");
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Await, UnitOrderState::ExecutingOrder),
        "the completed building must not re-enter BuildingReady"
    );
}

/// A movement order waiting in `NEW_ORDER` whose path request is gone must ask for
/// the path again.
///
/// `Access_AreTaskEventsPending` (`access.cpp:2281-2300`) re-requests the path for a
/// `NEW_ORDER` unit of the player's team; the port's predicate only counted the
/// state, so a unit whose request had been dropped by a newer order waited in
/// `NEW_ORDER` forever and the turn-close drain never settled.
#[test]
fn a_new_order_move_without_a_request_asks_for_the_path_again() {
    let (mut state, id) = state_with_tank();
    order_move_to(&mut state, id, Point::new(13, 10));
    // A path is requested by `INIT`; simulate the lost request: the order waits in
    // `NEW_ORDER` with neither a path nor a queued request.
    state.path_requests.clear();
    {
        let unit = state.unit_mut(id).expect("unit");
        unit.path = None;
        unit.orders = UnitOrder::Move;
        unit.state = UnitOrderState::NewOrder;
    }

    state.tick();
    state.tick();

    let unit = state.unit(id).expect("unit");
    assert_ne!(
        unit.state,
        UnitOrderState::NewOrder,
        "the re-requested path must move the order on (path applied or blocked)"
    );
}

// -----------------------------------------------------------------------
// Pursuit: the live attack-target gate
// -----------------------------------------------------------------------

/// A pursuer and a target two cells apart, both seen by the pursuer's team, with the
/// pursuer already in `MOVE_TO_ATTACK`/`EXECUTING_ORDER` on that target.
///
/// The geometry of the owner defect 2026-12-07 (batch b, item 1): the order was issued
/// while the aircraft stood on the ground; `Take()` then sets `HOVERING`
/// (`unitinfo.cpp:3874`) and the instance flags no longer match a non-AA attacker
/// (`Access_IsValidAttackTarget`, `access.cpp:1968-1993`).
fn pursuit_against(
    attacker: UnitType,
    attacker_flags: u32,
    target: UnitType,
    target_flags: u32,
) -> (GameState, UnitId, UnitId) {
    let mut state = GameState::new();
    state.teams[0].team_type = TeamKind::Player;
    state.teams[1].team_type = TeamKind::Player;
    state.team_units[0] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    state.team_units[1] = crate::team::TeamUnits::with_clan(TeamClan::Random);
    // Visibility is an explicit input of these tests (`nofow`), as in combat_tests.
    state.ai.all_visible = true;

    let hunter = state
        .spawn_unit(attacker, TeamId::RED, Point::new(10, 10), attacker_flags)
        .expect("attacker");
    let enemy = state
        .spawn_unit(target, TeamId::GREEN, Point::new(12, 10), target_flags)
        .expect("target");
    state.update_visibility_status(false);

    let rounds = state
        .unit(hunter)
        .expect("attacker")
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_ROUNDS) as u8;
    let ammo = state
        .unit(hunter)
        .expect("attacker")
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_AMMO) as u8;

    if let Some(unit) = state.unit_mut(hunter) {
        unit.orders = UnitOrder::MoveToAttack;
        unit.state = UnitOrderState::ExecutingOrder;
        unit.enemy_unit = Some(enemy);
        unit.shots = rounds;
        unit.ammo = ammo;
    }

    (state, hunter, enemy)
}

/// The owner defect 2026-12-07 (batch b, item 1): a ground unit must not fire at an
/// aircraft that took off in the middle of the pursuit.
///
/// A **landed** aircraft is reclassified to `MOBILE_LAND_UNIT` and any ground unit may
/// target it; a **hovering** one keeps `MOBILE_AIR_UNIT`, which only the anti-air family
/// has in its valid type set (`Access_GetValidAttackTargetTypes`, `access.cpp:1841-1888`;
/// `Access_IsValidAttackTarget`, `:1968-1993`). The fire chain used to keep the stale
/// order: the shot landed on the cell, dealt no damage and spent a round
/// (`UnitInfo::Attack`, `unitinfo.cpp:2700-2744`). The pursuit is now dropped through
/// `UnitsManager_PursueEnemy`'s null-enemy branch (`units_manager.cpp:3582-3593`).
#[test]
fn a_ground_pursuit_stops_when_the_aircraft_takes_off() {
    // Landed: the tank hits the aircraft.
    let (mut state, _tank, fighter) = pursuit_against(
        UnitType::Tank,
        MOBILE_LAND_UNIT | SELECTABLE,
        UnitType::Fighter,
        crate::enums::unit_flags::MOBILE_AIR_UNIT | SELECTABLE,
    );
    let full_hits = state
        .unit(fighter)
        .expect("fighter")
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_HITS) as u16;
    for _ in 0..20 {
        state.tick();
    }
    assert!(
        state.unit(fighter).expect("fighter").hits < full_hits,
        "a landed aircraft is a land target: the tank's volley must hit it"
    );

    // The aircraft took off: the same order must be dropped before the shot.
    let (mut state, tank, fighter) = pursuit_against(
        UnitType::Tank,
        MOBILE_LAND_UNIT | SELECTABLE,
        UnitType::Fighter,
        crate::enums::unit_flags::MOBILE_AIR_UNIT | SELECTABLE,
    );
    {
        let mut unit = state.unit(fighter).expect("fighter").clone();
        unit.flags |= HOVERING;
        state.write_unit(fighter, unit);
    }
    let full_hits = state
        .unit(fighter)
        .expect("fighter")
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_HITS) as u16;

    // The first order pass drops the pursuit (`AWAIT`/`CLEAR_PATH`, the oracle's
    // null-enemy branch); `CLEAR_PATH` is transient — the next pass clears the path and
    // settles the unit in `AWAIT`/`EXECUTING_ORDER` (`ProcessOrderAwait`).
    state.tick();
    let hunter = state.unit(tank).expect("tank");
    assert_eq!(
        (hunter.orders, hunter.state),
        (UnitOrder::Await, UnitOrderState::ClearPath),
        "`UnitsManager_PursueEnemy`: the pursuit is dropped (`AWAIT`/`CLEAR_PATH`)"
    );
    assert_eq!(hunter.enemy_unit, None, "`SetEnemy(nullptr)`");

    for _ in 0..20 {
        state.tick();
    }
    assert_eq!(
        state.unit(fighter).expect("fighter").hits,
        full_hits,
        "a non-AA ground unit must not shoot at a hovering aircraft"
    );
    let hunter = state.unit(tank).expect("tank");
    assert_eq!(
        (hunter.orders, hunter.state),
        (UnitOrder::Await, UnitOrderState::ExecutingOrder),
        "the dropped pursuit stays in `AWAIT`"
    );
    assert_eq!(
        hunter.grid,
        Point::new(10, 10),
        "the unit does not chase the aircraft it cannot hit"
    );

    // The anti-air path is untouched: a mobile AA still fires at a hovering aircraft.
    let (mut state, _aa, fighter) = pursuit_against(
        UnitType::MobileAntiAir,
        MOBILE_LAND_UNIT | SELECTABLE,
        UnitType::Fighter,
        crate::enums::unit_flags::MOBILE_AIR_UNIT | SELECTABLE,
    );
    {
        let mut unit = state.unit(fighter).expect("fighter").clone();
        unit.flags |= HOVERING;
        state.write_unit(fighter, unit);
    }
    let full_hits = state
        .unit(fighter)
        .expect("fighter")
        .base_values
        .get_attribute(crate::unit_values::ATTRIB_HITS) as u16;
    for _ in 0..20 {
        state.tick();
    }
    assert!(
        state.unit(fighter).expect("fighter").hits < full_hits,
        "`SP_FLAK` keeps `MOBILE_AIR_UNIT` in its valid targets: it must still fire"
    );
}

/// The owner defect 2026-12-07 (batch b, item 2): a pursuer must drop a **mobile**
/// enemy that left the radar/visibility zone and must keep chasing an **immobile** one
/// (a building/turret is pursued blind).
///
/// `UnitsManager_PursueEnemy`'s keep gate (`units_manager.cpp:3528-3530`) is
/// `IsVisibleToTeam(team) || base ATTRIB_SPEED == 0`; the drop branch is
/// `:3582-3593` (`SetEnemy(nullptr)`, `AWAIT`/`CLEAR_PATH`, `ScheduleDelayedTasks`).
/// Both halves are already ported 1:1; this test freezes them so that a future change
/// of the pursuit gates cannot silently reintroduce "chasing through the fog".
#[test]
fn the_pursuit_is_dropped_when_a_mobile_target_leaves_the_radar() {
    // Mobile target, invisible: the order is dropped and the unit stays where it is.
    let (mut state, hunter, enemy) = pursuit_against(
        UnitType::Tank,
        MOBILE_LAND_UNIT | SELECTABLE,
        UnitType::Tank,
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    {
        let mut unit = state.unit(enemy).expect("enemy").clone();
        unit.set_visible_to_team(TeamId::RED, false);
        state.write_unit(enemy, unit);
    }
    assert!(
        state
            .unit(enemy)
            .unwrap()
            .base_values
            .get_attribute(ATTRIB_SPEED)
            > 0,
        "the target is mobile: it must be dropped in the fog"
    );

    state.tick();

    let hunter_unit = state.unit(hunter).expect("pursuer");
    assert_eq!(
        (hunter_unit.orders, hunter_unit.state),
        (UnitOrder::Await, UnitOrderState::ClearPath),
        "a mobile enemy out of sight ends the pursuit"
    );
    assert_eq!(hunter_unit.enemy_unit, None, "`SetEnemy(nullptr)`");
    assert_eq!(
        hunter_unit.grid,
        Point::new(10, 10),
        "the unit must not walk into the fog after the target"
    );

    // Immobile target (a turret), invisible: the pursuit is kept — pursued blind.
    let (mut state, hunter, turret) = pursuit_against(
        UnitType::Tank,
        MOBILE_LAND_UNIT | SELECTABLE,
        UnitType::GunTurret,
        crate::enums::unit_flags::STATIONARY | SELECTABLE,
    );
    {
        let mut unit = state.unit(turret).expect("turret").clone();
        unit.set_visible_to_team(TeamId::RED, false);
        state.write_unit(turret, unit);
    }
    assert_eq!(
        state
            .unit(turret)
            .unwrap()
            .base_values
            .get_attribute(ATTRIB_SPEED),
        0,
        "a turret is immobile: `GetBaseValues()->GetAttribute(ATTRIB_SPEED) == 0`"
    );

    state.tick();

    assert_eq!(
        state.unit(hunter).expect("pursuer").enemy_unit,
        Some(turret),
        "an immobile enemy is pursued without visibility"
    );
    assert_ne!(
        state.unit(hunter).expect("pursuer").orders,
        UnitOrder::Await,
        "the pursuit of an immobile enemy is kept"
    );
}

/// A **computer** pursuer drops the order when the target leaves the weapon
/// attack range (`ATTRIB_RANGE`, never the scan):
/// `UnitsManager_PursueEnemy` (`units_manager.cpp:3531-3538`) nulls
/// `enemy_unit` for `TEAM_TYPE_COMPUTER`, and the null-enemy branch
/// (`:3582-3593`) ends the pursuit.
#[test]
fn a_computer_pursuit_stops_when_the_target_leaves_the_attack_range() {
    let (mut state, hunter, enemy) = pursuit_against(
        UnitType::Tank,
        MOBILE_LAND_UNIT | SELECTABLE,
        UnitType::Tank,
        MOBILE_LAND_UNIT | SELECTABLE,
    );
    state.teams[0].team_type = TeamKind::Computer;

    // The target stays visible (the scan still sees it) but is far beyond the
    // attacker's `ATTRIB_RANGE`: only the attack range may keep the pursuit.
    {
        let mut target = state.unit(enemy).expect("target").clone();
        target.grid = Point::new(40, 40);
        state.write_unit(enemy, target);
    }
    state.update_visibility_status(false);
    assert!(
        state.unit(enemy).unwrap().is_visible_to_team(TeamId::RED),
        "the target must stay visible: the drop is keyed on the attack range"
    );

    state.tick();

    let hunter_unit = state.unit(hunter).expect("pursuer");
    assert_eq!(
        (hunter_unit.orders, hunter_unit.state),
        (UnitOrder::Await, UnitOrderState::ClearPath),
        "out of attack range, a computer drops the pursuit"
    );
    assert_eq!(hunter_unit.enemy_unit, None, "`SetEnemy(nullptr)`");
    assert_eq!(
        hunter_unit.grid,
        Point::new(10, 10),
        "the unit must not walk after the out-of-range target"
    );
}

/// `UnitInfo::PositionInTape` LEAVE with a 2×2 tape: C++
/// `GetTargetUnitAngle` measures `move_to` from the **tape-centre pixel**
/// (`unitinfo.cpp:4147`, `:4473-4481`), not from the builder's corner cell. The
/// four `8 px` steps end on the footprint corner nearest the clicked cell.
/// Regression for the QA exit matrix (`constructor_built_2x2_buildings_...`):
/// a corner-relative direction sent the constructor to another corner.
#[test]
fn tape_leave_parks_on_the_corner_facing_the_target() {
    let anchor = Point::new(30, 30);
    let corners = [
        Point::new(0, 0),
        Point::new(1, 0),
        Point::new(0, 1),
        Point::new(1, 1),
    ];
    let targets = [
        Point::new(-1, -1),
        Point::new(0, -1),
        Point::new(2, -1),
        Point::new(2, 0),
        Point::new(2, 2),
        Point::new(1, 2),
        Point::new(-1, 2),
        Point::new(-1, 1),
        // The cells of the footprint itself (a click C++ rejects, a
        // cancelled/returned build): still measured from the tape centre.
        Point::new(0, 0),
        Point::new(1, 0),
        Point::new(0, 1),
        Point::new(1, 1),
    ];

    for corner in corners {
        for target in targets {
            let mut state = GameState::new();
            let builder_grid = Point::new(anchor.x + corner.x, anchor.y + corner.y);
            let builder = state
                .spawn_unit(UnitType::Constructor, TeamId::RED, builder_grid, 0)
                .expect("constructor");
            let tape = state
                .spawn_unit(UnitType::LargeTape, TeamId::RED, anchor, 0)
                .expect("tape");
            state.unit_mut(tape).expect("tape").parent_unit = Some(builder);

            let mut unit = state.unit(builder).expect("builder").clone();
            unit.orders = UnitOrder::AwaitTapePositioning;
            unit.state = UnitOrderState::TapePositioningDeinit;
            unit.prior_orders = UnitOrder::Activate;
            unit.prior_state = UnitOrderState::BuildInProgress;
            unit.angle = 0;
            unit.moved = 0;

            let move_to = Point::new(anchor.x + target.x, anchor.y + target.y);
            for _ in 0..16 {
                position_in_tape(&mut state, &mut unit, move_to);
                if unit.orders != UnitOrder::AwaitTapePositioning {
                    break;
                }
            }

            assert_eq!(unit.orders, UnitOrder::Activate, "{corner:?} -> {target:?}");
            assert_eq!(
                unit.state,
                UnitOrderState::BuildInProgress,
                "{corner:?} -> {target:?}"
            );
            let expected = Point::new(
                anchor.x + if target.x > 0 { 1 } else { 0 },
                anchor.y + if target.y > 0 { 1 } else { 0 },
            );
            assert_eq!(
                unit.grid, expected,
                "corner {corner:?} -> target {target:?}: the drive-off must end on the \
                 footprint corner nearest the target (C++ measures from the tape centre)"
            );
        }
    }
}

/// A cancelled constructor build (`CancelBuilding` → `move_to` = its own cell)
/// still drives back to the cell it came from: the tape-centre origin makes the
/// direction the opposite diagonal of the entry.
#[test]
fn tape_cancel_drive_back_keeps_the_builder_cell() {
    let anchor = Point::new(30, 30);
    for corner in [
        Point::new(0, 0),
        Point::new(1, 0),
        Point::new(0, 1),
        Point::new(1, 1),
    ] {
        let mut state = GameState::new();
        let builder_grid = Point::new(anchor.x + corner.x, anchor.y + corner.y);
        let builder = state
            .spawn_unit(UnitType::Constructor, TeamId::RED, builder_grid, 0)
            .expect("constructor");
        let tape = state
            .spawn_unit(UnitType::LargeTape, TeamId::RED, anchor, 0)
            .expect("tape");
        state.unit_mut(tape).expect("tape").parent_unit = Some(builder);

        let mut unit = state.unit(builder).expect("builder").clone();
        unit.orders = UnitOrder::AwaitTapePositioning;
        unit.state = UnitOrderState::TapePositioningDeinit;
        unit.prior_orders = UnitOrder::Await;
        unit.prior_state = UnitOrderState::ExecutingOrder;
        unit.angle = 0;
        unit.moved = 0;
        unit.build_list.clear();

        let move_to = builder_grid;
        for _ in 0..16 {
            position_in_tape(&mut state, &mut unit, move_to);
            if unit.orders != UnitOrder::AwaitTapePositioning {
                break;
            }
        }

        assert_eq!(unit.orders, UnitOrder::Await, "{corner:?}");
        assert_eq!(
            unit.grid, builder_grid,
            "{corner:?}: cancel returns to the own cell"
        );
    }
}
