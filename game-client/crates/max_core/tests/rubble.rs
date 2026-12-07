//! Rubble: the death of a ground unit leaves `SMLRUBLE`/`LRGRUBLE` — 1:1 C++.
//!
//! Oracle `UnitsManager_BuildClearing` (`units_manager.cpp:3646-3805`):
//! * rubble is created only with `mode = true` (the unit was destroyed), not for
//!   `COMMANDO`/`INFANTRY`, not for `CONNECTOR_UNIT`/`HOVERING`, and only on
//!   a **fully dry** cell (`Access_IsFullyLandCovered`, `access.cpp:1049`);
//! * type: `LRGRUBLE` for `BUILDING`, otherwise `SMLRUBLE`;
//! * rubble cargo — `GetNormalRateBuildCost() / 2` (+ `storage` for raw material);
//! * frame — `Randomizer_Generate(image_count)`;
//! * mines leave no rubble (`units_manager.cpp:3720`);
//! * called from `UnitsManager_ProgressExplosion` (`units_manager.cpp:4021`) at
//!   the middle of the explosion animation.

use max_core::enums::{unit_flags, Surface, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::{Point, MAP_WIDTH};
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use max_core::TeamClan;
use std::collections::BTreeMap;

fn state() -> GameUniverse {
    let mut state = GameUniverse::default();
    state.set_play_mode(max_core::enums::PlayMode::TurnBased);
    state.set_game_state(max_core::enums::GameStateType::InGame);
    state.teams_mut()[0].team_type = TeamKind::Player;
    state.teams_mut()[1].team_type = TeamKind::Computer;
    state.team_units_table_mut()[0] = TeamUnits::with_clan(TeamClan::Random);
    state.team_units_table_mut()[1] = TeamUnits::with_clan(TeamClan::Random);
    state.ai_mut().all_visible = true;

    // The whole map is land: `Access_IsFullyLandCovered` requires `SURFACE_TYPE_LAND`.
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

/// Kill the unit: `hits = 0` + `ORDER_EXPLODE`/`STATE_EXPLODE` (as
/// `UnitsManager_ProcessOrderExplode`, `units_manager.cpp:2972`).
fn kill(state: &mut GameUniverse, id: max_core::UnitId) {
    let mut unit = state.snapshot().unit(id).expect("unit").clone();
    unit.hits = 0;
    state.write_unit(id, unit);
    state.set_order(id, UnitOrder::Explode, UnitOrderState::Explode);
}

fn tick_until<F>(state: &mut GameUniverse, done: F) -> bool
where
    F: Fn(&GameUniverse) -> bool,
{
    for _ in 0..120 {
        state.tick();

        if done(state) {
            return true;
        }
    }

    false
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

#[test]
fn destroyed_ground_unit_leaves_small_rubble() {
    let mut state = state();
    let tank = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(10, 10));
    state.update_visibility_status(false);

    kill(&mut state, tank);

    assert!(
        tick_until(&mut state, |state| !units_of(state, UnitType::SmallRubble)
            .is_empty()),
        "обломок должен появиться после половины анимации взрыва"
    );

    let rubble = state
        .snapshot()
        .unit(units_of(&state, UnitType::SmallRubble)[0])
        .expect("rubble");

    assert_eq!(rubble.grid, Point::new(10, 10), "обломок на месте гибели");
    assert_eq!(rubble.team, TeamId::RED, "владелец — команда погибшего");
    assert_eq!(
        i32::from(rubble.storage),
        max_core::victory::get_normal_rate_build_cost(
            &state.snapshot().unit(tank).cloned().unwrap_or_else(|| {
                let mut unit = max_core::UnitInfo::new(UnitType::Tank, TeamId::RED, tank);
                unit.flags = unit_flags::MOBILE_LAND_UNIT;
                unit
            })
        ) / 2,
        "груз обломка — половина стоимости постройки (GetNormalRateBuildCost / 2)"
    );
    assert!(
        (0..5).contains(&rubble.angle),
        "кадр обломка из Randomizer_Generate(SMLRUBLE.image_count = 5), получено {}",
        rubble.angle
    );
}

#[test]
fn infantry_leaves_no_rubble() {
    let mut state = state();
    let infantry = spawn(
        &mut state,
        UnitType::Infantry,
        TeamId::RED,
        Point::new(12, 12),
    );
    state.update_visibility_status(false);
    kill(&mut state, infantry);

    assert!(
        tick_until(&mut state, |state| state
            .snapshot()
            .unit(infantry)
            .is_none()),
        "пехота исчезает после своей анимации"
    );
    assert!(
        units_of(&state, UnitType::SmallRubble).is_empty(),
        "C++ `BuildClearing`: INFANTRY обломков не оставляет"
    );
}

#[test]
fn destroyed_building_leaves_large_rubble() {
    let mut state = state();
    let building = spawn(
        &mut state,
        UnitType::TrainingHall,
        TeamId::RED,
        Point::new(20, 20),
    );
    state.update_visibility_status(false);
    kill(&mut state, building);

    assert!(
        tick_until(&mut state, |state| !units_of(state, UnitType::LargeRubble)
            .is_empty()),
        "здание оставляет большой обломок"
    );
    assert!(
        units_of(&state, UnitType::SmallRubble).is_empty(),
        "маленького обломка быть не должно"
    );
    assert!(
        state.snapshot().unit(building).is_none(),
        "само здание уничтожено"
    );
}

#[test]
fn sea_unit_on_water_leaves_no_rubble() {
    let mut state = state();
    let boat = spawn(
        &mut state,
        UnitType::Gunboat,
        TeamId::RED,
        Point::new(30, 30),
    );

    for y in 29..=31 {
        for x in 29..=31 {
            let index = y * MAP_WIDTH + x;
            state.map_mut().surface.tiles_mut()[index as usize] = Surface::WATER;
        }
    }

    state.update_visibility_status(false);
    kill(&mut state, boat);

    assert!(
        tick_until(&mut state, |state| state.snapshot().unit(boat).is_none()),
        "корабль исчезает"
    );
    assert!(
        units_of(&state, UnitType::SmallRubble).is_empty(),
        "`Access_IsFullyLandCovered` ложно: на воде обломков нет"
    );
}

#[test]
fn quick_build_removal_does_not_leave_rubble() {
    // `UnitsManager_BuildClearing(unit, false)` — the unit was removed, not destroyed.
    let mut state = state();
    let tank = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(14, 14));

    let rubble = state.build_clearing(tank, false);

    assert!(rubble.is_none(), "mode = false — обломка нет");
    assert!(
        state.snapshot().unit(tank).is_none(),
        "юнит всё равно убран"
    );
    assert!(units_of(&state, UnitType::SmallRubble).is_empty());
}

#[test]
fn rubble_is_deterministic_between_runs() {
    fn run() -> (BTreeMap<String, u8>, Vec<u8>) {
        let mut state = state();
        let tank = spawn(&mut state, UnitType::Tank, TeamId::RED, Point::new(10, 10));
        let infantry = spawn(
            &mut state,
            UnitType::Infantry,
            TeamId::RED,
            Point::new(11, 10),
        );
        state.update_visibility_status(false);
        kill(&mut state, tank);
        kill(&mut state, infantry);
        assert!(tick_until(&mut state, |state| !units_of(
            state,
            UnitType::SmallRubble
        )
        .is_empty()));

        let mut rubble = BTreeMap::new();

        for id in units_of(&state, UnitType::SmallRubble) {
            let unit = state.snapshot().unit(id).expect("rubble");
            rubble.insert(
                format!("{id:?}@{},{}", unit.grid.x, unit.grid.y),
                unit.angle,
            );
        }

        let digest = state.snapshot().replay_digest_bytes();

        (rubble, digest)
    }

    let (first, first_digest) = run();
    let (second, second_digest) = run();

    assert_eq!(first, second, "кадры обломков не меняются между партиями");
    assert_eq!(
        first_digest, second_digest,
        "дайджест состояния детерминирован"
    );
}

#[test]
fn bulldozer_clears_rubble_and_takes_its_cargo() {
    let mut state = state();
    let rubble = spawn(
        &mut state,
        UnitType::SmallRubble,
        TeamId::RED,
        Point::new(16, 16),
    );
    let bulldozer = spawn(
        &mut state,
        UnitType::Bulldozer,
        TeamId::RED,
        Point::new(16, 16),
    );

    // `UnitsManager_Popup_OnClick_StopRemove` (`units_manager.cpp:1092-1113`):
    // `bulldozer->SetParent(rubble)`, `build_time = 1` (4 for a building),
    // `ORDER_CLEAR`/`INIT`.
    {
        let mut unit = state.snapshot().unit(bulldozer).expect("bulldozer").clone();
        unit.parent_unit = Some(rubble);
        unit.build_time = 1;
        unit.storage = 3;
        unit.orders = UnitOrder::Clear;
        unit.state = UnitOrderState::Init;
        state.write_unit(bulldozer, unit);
    }
    {
        let mut unit = state.snapshot().unit(rubble).expect("rubble").clone();
        unit.storage = 7;
        state.write_unit(rubble, unit);
    }

    // `GameManager_SpawnNewUnits` → `UnitInfo::SpawnNewUnit` (BULLDOZR branch).
    state.progress_build_state(TeamId::RED);

    assert!(state.snapshot().unit(rubble).is_none(), "обломок снесён");
    let unit = state.snapshot().unit(bulldozer).expect("bulldozer");
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Await, UnitOrderState::ExecutingOrder),
        "бульдозер вернулся в AWAIT/EXECUTING_ORDER"
    );
    assert_eq!(unit.build_time, 0);
    assert_eq!(
        unit.storage, 10,
        "груз обломка (7) перешёл бульдозеру (3 + 7)"
    );
    assert!(unit.parent_unit.is_none(), "родитель сброшен");
}

/// Start a construction order and put the builder onto the site anchor, where the
/// C++ `ORDER_BUILD`/`BUILD_IN_PROGRESS` builder stands (`PositionInTape`). The
/// returned site is the tape's cell; the caller kills the builder from there.
fn builder_on_site(
    state: &mut GameUniverse,
    builder_type: UnitType,
    built: UnitType,
    origin: Point,
) -> (max_core::UnitId, Point) {
    let builder = spawn(state, builder_type, TeamId::RED, origin);
    state.unit_mut(builder).expect("builder").storage = 40;

    let mut manager = state.production_manager(TeamId::RED);
    manager.enqueue(builder, built).expect("queue");
    let site = manager.commit(builder).expect("build order").site;
    drop(manager);

    // In game the builder walks into the tape; the test starts at the anchor so
    // the 2×2-corner branch of `BuildClearing` is exercised.
    {
        let mut unit = state.snapshot().unit(builder).expect("builder").clone();
        unit.grid = site;
        unit.state = UnitOrderState::BuildInProgress;
        state.write_unit(builder, unit);
    }

    (builder, site)
}

/// `UnitsManager_BuildClearing` (`units_manager.cpp:3759-3778`): a builder that
/// dies while the construction is unfinished takes the site with it — tapes and
/// cones always, the slab with `remove_slabs` — and leaves rubble. For a
/// `CONSTRCT` on a fully land-covered cell the cell is moved to the tape anchor
/// (`Access_GetConstructionUtility`, `:3761-3774`) and the small rubble is
/// promoted to `LRGRUBLE`.
#[test]
fn dying_constructor_clears_the_construction_site_and_leaves_large_rubble() {
    let mut state = state();
    let (builder, site) = builder_on_site(
        &mut state,
        UnitType::Constructor,
        UnitType::TrainingHall,
        Point::new(10, 10),
    );

    for unit_type in [
        UnitType::LargeTape,
        UnitType::LargeCones,
        UnitType::LargeSlab,
    ] {
        assert_eq!(
            units_of(&state, unit_type).len(),
            1,
            "{unit_type:?} must stand on the site"
        );
    }

    state.update_visibility_status(false);
    kill(&mut state, builder);

    assert!(
        tick_until(&mut state, |state| state.snapshot().unit(builder).is_none()),
        "the dead builder is removed by BuildClearing"
    );

    for unit_type in [
        UnitType::LargeTape,
        UnitType::LargeCones,
        UnitType::LargeSlab,
    ] {
        assert!(
            units_of(&state, unit_type).is_empty(),
            "{unit_type:?} must be removed with the dead builder"
        );
    }

    assert!(
        units_of(&state, UnitType::SmallRubble).is_empty(),
        "the constructor's small rubble is promoted to LRGRUBLE at the tape anchor"
    );
    let rubble = units_of(&state, UnitType::LargeRubble);
    assert_eq!(rubble.len(), 1, "large rubble at the site anchor");
    let rubble = state.snapshot().unit(rubble[0]).expect("rubble");
    assert_eq!(rubble.grid, site, "rubble stands on the tape anchor");
}

/// The tape **enter** window. `UnitInfo::StartBuilding` (`unitinfo.cpp:2784-2785`)
/// puts a `CONSTRCT` into `ORDER_AWAIT_TAPE_POSITIONING`/`TAPE_POSITIONING_INIT`
/// before `PositionInTape` restores `ORDER_BUILD`; a lethal hit there records
/// `prior_orders == AwaitTapePositioning`, so `RestoreOrders`
/// (`unitinfo.cpp:3783-3794`) returns the dead builder to that order and the
/// oracle's `ORDER_BUILD` test misses the site. The port treats a non-empty queue
/// with a non-zero `build_time` as unfinished construction — the order itself is
/// reset to `AWAIT` by the dead builder's own `PositionInTape` before the clearing
/// runs, so it cannot carry the evidence. This is a deliberate, owner-approved
/// improvement over the oracle.
#[test]
fn dying_constructor_in_the_tape_enter_window_clears_the_site() {
    let mut state = state();
    let (builder, site) = builder_on_site(
        &mut state,
        UnitType::Constructor,
        UnitType::TrainingHall,
        Point::new(10, 10),
    );

    // `BuildOrder` already fixed the remainder and the queue head; the builder now
    // enters the tape (the site stands at the anchor).
    state.set_order(
        builder,
        UnitOrder::AwaitTapePositioning,
        UnitOrderState::TapePositioningInit,
    );
    {
        let unit = state.snapshot().unit(builder).expect("builder").clone();
        assert_eq!(unit.orders, UnitOrder::AwaitTapePositioning);
        assert_eq!(unit.state, UnitOrderState::TapePositioningInit);
        assert!(unit.build_time > 0, "the order fixed a non-zero build_time");
        assert_eq!(unit.build_list, vec![UnitType::TrainingHall]);
        assert_eq!(unit.grid, site, "the builder stands on the site anchor");
    }

    for unit_type in [
        UnitType::LargeTape,
        UnitType::LargeCones,
        UnitType::LargeSlab,
    ] {
        assert_eq!(units_of(&state, unit_type).len(), 1);
    }

    state.update_visibility_status(false);
    kill(&mut state, builder);

    assert!(
        tick_until(&mut state, |state| state.snapshot().unit(builder).is_none()),
        "the dead builder is removed by BuildClearing"
    );

    for unit_type in [
        UnitType::LargeTape,
        UnitType::LargeCones,
        UnitType::LargeSlab,
    ] {
        assert!(
            units_of(&state, unit_type).is_empty(),
            "{unit_type:?} must be removed with the dead builder"
        );
    }

    assert!(
        units_of(&state, UnitType::SmallRubble).is_empty(),
        "the constructor's small rubble is promoted to LRGRUBLE at the tape anchor"
    );
    let rubble = units_of(&state, UnitType::LargeRubble);
    assert_eq!(rubble.len(), 1, "large rubble at the site anchor");
    let rubble = state.snapshot().unit(rubble[0]).expect("rubble");
    assert_eq!(rubble.grid, site, "rubble stands on the tape anchor");
}

/// The **leave** window after a completed construction must not clear the site:
/// `TapePositioningDeinit` runs with `build_time == 0` and an empty queue
/// (`UnitInfo::SpawnNewUnit` clears both), so the broadened "unfinished" term stays
/// false and the finished building's tape/cones/slab survive the builder.
#[test]
fn dying_constructor_leaving_a_finished_site_keeps_the_site() {
    let mut state = state();
    let (builder, site) = builder_on_site(
        &mut state,
        UnitType::Constructor,
        UnitType::TrainingHall,
        Point::new(10, 10),
    );

    {
        let mut unit = state.snapshot().unit(builder).expect("builder").clone();
        unit.grid = site;
        unit.build_time = 0;
        unit.build_list.clear();
        state.write_unit(builder, unit);
    }
    state.set_order(
        builder,
        UnitOrder::AwaitTapePositioning,
        UnitOrderState::TapePositioningDeinit,
    );

    state.update_visibility_status(false);
    kill(&mut state, builder);

    assert!(
        tick_until(&mut state, |state| state.snapshot().unit(builder).is_none()),
        "the dead builder is removed by BuildClearing"
    );

    for unit_type in [
        UnitType::LargeTape,
        UnitType::LargeCones,
        UnitType::LargeSlab,
    ] {
        assert_eq!(
            units_of(&state, unit_type).len(),
            1,
            "{unit_type:?} belongs to the finished site and must stay"
        );
    }
}

/// The CONSTRCT anchor search is **parent-first** (`8e0450ba`'s cancel cleanup,
/// `unit_order/tape.rs`): a cell-only lookup misses the tape when the builder's
/// cell has drifted off the site footprint, and the site would survive the dead
/// builder even in the `ORDER_BUILD` case.
#[test]
fn dying_constructor_off_the_site_cell_clears_the_parented_site() {
    let mut state = state();
    let (builder, site) = builder_on_site(
        &mut state,
        UnitType::Constructor,
        UnitType::TrainingHall,
        Point::new(10, 10),
    );

    // Drift two cells away from the anchor: outside the 2×2 tape, so only the
    // `parent_unit` link can find the site.
    let drifted = Point::new(site.x - 2, site.y);
    {
        let mut unit = state.snapshot().unit(builder).expect("builder").clone();
        unit.grid = drifted;
        state.write_unit(builder, unit);
    }

    state.update_visibility_status(false);
    kill(&mut state, builder);

    assert!(
        tick_until(&mut state, |state| state.snapshot().unit(builder).is_none()),
        "the dead builder is removed by BuildClearing"
    );

    for unit_type in [
        UnitType::LargeTape,
        UnitType::LargeCones,
        UnitType::LargeSlab,
    ] {
        assert!(
            units_of(&state, unit_type).is_empty(),
            "{unit_type:?} must be found through the builder parent, not the cell"
        );
    }

    let rubble = units_of(&state, UnitType::LargeRubble);
    assert_eq!(rubble.len(), 1, "large rubble at the site anchor");
    let rubble = state.snapshot().unit(rubble[0]).expect("rubble");
    assert_eq!(
        rubble.grid, site,
        "the rubble is placed on the tape anchor, not where the builder drifted"
    );
}

/// The `ENGINEER` variant: a 1×1 site (`SMLTAPE`/`SMLCONES`/`SMLSLAB`) of a
/// smaller structure is removed the same way; an engineer leaves `SMLRUBLE`
/// (the `CONSTRCT` anchor promotion does not apply to it).
#[test]
fn dying_engineer_clears_the_small_construction_site() {
    let mut state = state();
    let (builder, site) = builder_on_site(
        &mut state,
        UnitType::Engineer,
        UnitType::PowerGenerator,
        Point::new(20, 20),
    );

    let (tape_type, cones_type) =
        max_core::production::construction_utility_types(UnitType::PowerGenerator);
    let slab_type = max_core::production::construction_slab_type(UnitType::PowerGenerator);
    let needs_slab = max_core::access::unit_type_flags(UnitType::PowerGenerator)
        & unit_flags::REQUIRES_SLAB
        != 0;

    assert_eq!(units_of(&state, tape_type).len(), 1);
    assert_eq!(units_of(&state, cones_type).len(), 1);
    assert_eq!(
        units_of(&state, slab_type).len(),
        usize::from(needs_slab),
        "SMLSLAB stands only when the type requires a slab"
    );

    state.update_visibility_status(false);
    kill(&mut state, builder);

    assert!(
        tick_until(&mut state, |state| state.snapshot().unit(builder).is_none()),
        "the dead engineer is removed by BuildClearing"
    );

    for unit_type in [tape_type, cones_type, slab_type] {
        assert!(
            units_of(&state, unit_type).is_empty(),
            "{unit_type:?} must be removed with the dead engineer"
        );
    }

    let rubble = units_of(&state, UnitType::SmallRubble);
    assert_eq!(rubble.len(), 1, "the engineer leaves small rubble");
    let rubble = state.snapshot().unit(rubble[0]).expect("rubble");
    assert_eq!(rubble.grid, site, "rubble stands where the engineer died");
}
