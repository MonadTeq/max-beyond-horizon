use super::*;
use crate::ai::tasks::build::tests::computer_state;
use crate::enums::UnitOrderState;

/// Owner repro 2026-12-19 (the empty frame): the tape's parent link can be lost
/// (the builder was destroyed or its parent was cleared), and the old cleanup
/// skipped every tape without a live builder. A parentless site is an orphan and
/// must be removed.
#[test]
fn orphaned_tape_without_a_live_parent_is_removed() {
    let mut state = computer_state();
    let parentless_site = Point::new(10, 10);
    state
        .spawn_unit(UnitType::SmallTape, TeamId::RED, parentless_site, 0)
        .expect("parentless tape");
    state
        .spawn_unit(UnitType::SmallCones, TeamId::RED, parentless_site, 0)
        .expect("parentless cones");
    state
        .spawn_unit(UnitType::SmallSlab, TeamId::RED, parentless_site, 0)
        .expect("parentless slab");

    let dead_site = Point::new(14, 10);
    let dead_builder = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, Point::new(20, 20), 0)
        .expect("engineer");
    let dead_tape = state
        .spawn_unit(UnitType::SmallTape, TeamId::RED, dead_site, 0)
        .expect("dead builder's tape");
    state
        .unit_mut(dead_tape)
        .expect("dead builder's tape")
        .parent_unit = Some(dead_builder);
    state
        .spawn_unit(UnitType::SmallCones, TeamId::RED, dead_site, 0)
        .expect("dead builder's cones");
    state.destroy_unit(dead_builder);

    crate::production::clear_orphaned_construction_sites(&mut state, TeamId::RED);

    assert!(
        state.units_at(parentless_site).is_empty(),
        "a tape without a parent builder is removed"
    );
    assert!(
        state.units_at(dead_site).is_empty(),
        "a tape whose builder was destroyed is removed"
    );
}

/// Owner repro 2026-12-19: a builder re-tasked from construction to another order
/// keeps the stale `build_list` (the new order does not clear it). The old cleanup
/// treated any non-empty queue as an active construction and kept the empty tape
/// forever. Only the builder's construction order makes the site live.
#[test]
fn idle_builder_with_a_stale_build_list_does_not_keep_its_site() {
    let mut state = computer_state();
    let site = Point::new(12, 16);
    let engineer = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, site, 0)
        .expect("engineer");
    {
        let mut info = state.unit(engineer).expect("engineer").clone();
        info.orders = UnitOrder::Await;
        info.state = UnitOrderState::ExecutingOrder;
        info.build_list = vec![UnitType::Radar];
        state.write_unit(engineer, info);
    }
    let tape = state
        .spawn_unit(UnitType::SmallTape, TeamId::RED, site, 0)
        .expect("stale tape");
    state.unit_mut(tape).expect("stale tape").parent_unit = Some(engineer);
    state
        .spawn_unit(UnitType::SmallCones, TeamId::RED, site, 0)
        .expect("stale cones");

    crate::production::clear_orphaned_construction_sites(&mut state, TeamId::RED);

    assert!(
        state
            .units_at(site)
            .iter()
            .all(|id| state.unit(*id).is_some_and(|unit| {
                !matches!(
                    unit.unit_type,
                    UnitType::SmallTape | UnitType::SmallCones | UnitType::SmallSlab
                )
            })),
        "an idle builder with a stale build queue does not own a live site"
    );
}

/// The constructor sits in `AWAIT_TAPE_POSITIONING` between `StartBuilding` and
/// `ORDER_BUILD`; the site is live and must not be mistaken for an orphan.
#[test]
fn tape_positioning_constructor_keeps_its_site() {
    let mut state = computer_state();
    let site = Point::new(18, 18);
    let constructor = state
        .spawn_unit(UnitType::Constructor, TeamId::RED, site, 0)
        .expect("constructor");
    {
        let mut info = state.unit(constructor).expect("constructor").clone();
        info.orders = UnitOrder::AwaitTapePositioning;
        info.state = UnitOrderState::TapePositioningInit;
        info.build_list = vec![UnitType::MiningStation];
        info.target_grid = site;
        state.write_unit(constructor, info);
    }
    let tape = state
        .spawn_unit(UnitType::LargeTape, TeamId::RED, site, 0)
        .expect("tape");
    state.unit_mut(tape).expect("tape").parent_unit = Some(constructor);
    state
        .spawn_unit(UnitType::LargeCones, TeamId::RED, site, 0)
        .expect("cones");

    crate::production::clear_orphaned_construction_sites(&mut state, TeamId::RED);

    assert!(
        state.units_at(site).iter().any(|id| state
            .unit(*id)
            .is_some_and(|unit| unit.unit_type == UnitType::LargeTape)),
        "a constructor positioning on its tape keeps the live site"
    );
}

/// The empty frame is repaired at every team's turn close, not only after a load:
/// the reference driver re-tasks builders within a turn and leaves no load pass to
/// clean the ribbon.
#[test]
fn turn_close_removes_an_empty_construction_frame() {
    let mut state = computer_state();
    let site = Point::new(22, 20);
    let builder = state
        .spawn_unit(UnitType::Engineer, TeamId::RED, Point::new(24, 20), 0)
        .expect("engineer");
    let tape = state
        .spawn_unit(UnitType::SmallTape, TeamId::RED, site, 0)
        .expect("tape");
    state.unit_mut(tape).expect("tape").parent_unit = Some(builder);
    state
        .spawn_unit(UnitType::SmallCones, TeamId::RED, site, 0)
        .expect("cones");
    state
        .spawn_unit(UnitType::SmallSlab, TeamId::RED, site, 0)
        .expect("slab");

    assert!(state.refresh_orders(TeamId::RED, true));

    assert!(
        state.units_at(site).is_empty(),
        "the turn close removes the empty frame for the team"
    );
}
