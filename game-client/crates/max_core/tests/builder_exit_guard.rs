//! A mobile builder is never a container.
//!
//! The completed building and its builder are mutual parents while the builder
//! waits for the exit (`UnitInfo::SpawnNewUnit`, `unitinfo.cpp:3536-3586`). An
//! `Activate`/`ExecutingOrder` addressed to the builder must therefore be the
//! builder's exit, not a container release: `UnitsManager_ActivateUnit` applied
//! to the builder would treat its parent building as the "ready unit" and move
//! the **building** to the clicked cell (the owner's "вывод shifts the building,
//! not the builder" defect).

use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::input::{Command, OrderPayload, Packet08Order, PayloadP1, PayloadP2, PayloadP3};
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use max_core::{TeamClan, UnitId};

fn state_with_gold(gold: u32) -> GameUniverse {
    let mut state = GameUniverse::default();
    state.teams_mut()[0].team_type = TeamKind::Player;
    state.team_units_table_mut()[0] = TeamUnits::with_clan(TeamClan::Random);
    state.team_units_table_mut()[0].set_gold(gold);

    for y in 0..MAP_HEIGHT {
        for x in 0..MAP_WIDTH {
            let _ = state
                .map_mut()
                .surface
                .set(x, y, max_core::enums::Surface::LAND);
        }
    }

    state
}

fn find_building(state: &GameUniverse, unit_type: UnitType) -> Option<UnitId> {
    state.snapshot().unit_ids_in_order().into_iter().find(|id| {
        state
            .snapshot()
            .unit(*id)
            .is_some_and(|unit| unit.unit_type == unit_type)
    })
}

#[test]
fn activation_of_a_completed_builder_moves_the_builder_not_the_building() {
    let mut state = state_with_gold(100);
    let engineer = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, Point::new(10, 10), 0)
        .expect("engineer");
    state.unit_mut(engineer).expect("engineer").storage = 40;

    let mut manager = state.production_manager(TeamId::RED);
    manager
        .enqueue(engineer, UnitType::AntiAir)
        .expect("engineer builds anti-air");
    let report = manager.commit(engineer).expect("site");
    drop(manager);

    // The builder stands on its site (the state `PositionInTape` leaves).
    let mut builder = state.snapshot().unit(engineer).expect("engineer").clone();
    builder.grid = report.site;
    builder.target_grid = report.site;
    state.write_unit(engineer, builder);

    // Complete the anti-air: the building waits for the builder's exit.
    for _ in 0..12 {
        state.manage_economy(TeamId::RED);
        state.progress_build_state(TeamId::RED);
    }

    let building = find_building(&state, UnitType::AntiAir).expect("anti-air");
    let building_grid = state.snapshot().unit(building).expect("building").grid;
    let builder_before = state.snapshot().unit(engineer).expect("engineer").clone();
    assert_eq!(
        (builder_before.orders, builder_before.state),
        (UnitOrder::Build, UnitOrderState::UnitReady),
        "the builder waits on the completed site"
    );
    assert_eq!(
        state
            .snapshot()
            .unit(building)
            .expect("building")
            .parent_unit,
        Some(engineer),
        "the finished building points at its builder"
    );

    // A free, passable cell around the site — the "exit" click target.
    let destination = (1..=4)
        .flat_map(|radius| {
            (-radius..=radius).flat_map(move |dy| {
                (-radius..=radius).map(move |dx| Point::new(report.site.x + dx, report.site.y + dy))
            })
        })
        .find(|cell| {
            state.snapshot().units_at(*cell).is_empty()
                && state.snapshot().is_accessible(
                    UnitType::AntiAir,
                    TeamId::RED,
                    *cell,
                    max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
                ) > 0
        })
        .expect("free exit cell");

    // The erroneous launch: an `Activate`/`ExecutingOrder` addressed to the
    // builder with the completed building as its parent.
    let command = Command::Order(Packet08Order {
        unit: engineer,
        payload: OrderPayload::P3(PayloadP3 {
            p2: PayloadP2 {
                p1: PayloadP1 {
                    order: UnitOrder::Activate,
                    state: UnitOrderState::ExecutingOrder,
                    prior_order: builder_before.orders,
                    prior_state: builder_before.state,
                    disabled_reaction_fire: false,
                },
                parent_unit: Some(building),
                experience: builder_before.experience,
            },
            move_to: destination,
            fire_on: Point::ZERO,
            enemy_unit: None,
            transfer_cargo: 0,
            stealth_dice_roll: 0,
        }),
    });
    state.apply_now(command);

    for _ in 0..120 {
        state.tick();
    }

    let building_after = state.snapshot().unit(building).expect("building");
    assert_eq!(
        building_after.grid, building_grid,
        "the exit must shift the builder, never the completed building"
    );

    let builder_after = state.snapshot().unit(engineer).expect("builder");
    assert_ne!(
        (builder_after.orders, builder_after.state),
        (UnitOrder::Activate, UnitOrderState::ExecutingOrder),
        "the builder must take its exit order instead of activating the building"
    );
    assert!(
        !max_core::production::unit_bounds_contains(building_after, builder_after.grid)
            || builder_after.orders == UnitOrder::Move
            || builder_after.orders == UnitOrder::Await,
        "the builder leaves the completed site: {:?}/{:?} at {:?}",
        builder_after.orders,
        builder_after.state,
        builder_after.grid
    );
}
