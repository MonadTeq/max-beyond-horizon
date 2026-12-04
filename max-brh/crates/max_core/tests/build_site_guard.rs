//! A mobile builder raises a construction site only on its own cell (or inside the
//! 2×2 anchor that covers it) — the oracle invariant behind the owner's live defect
//! on The Cooler.
//!
//! Oracle:
//!
//! * `UnitInfo::StartBuilding` (`unitinfo.cpp:2751-2794`) deploys the site utilities at
//!   `move_to` (`DeployConstructionSiteUtilities`, `:3802-3827`) and the constructor
//!   then only slides **inside** the tape (`PositionInTape`,
//!   `units_manager.cpp:3187`); it never walks to a site placed elsewhere;
//! * the player's `GameManager_PathBuild` (`game_manager.cpp:4566-4598`) picks the
//!   anchor around the builder and resets the engineer's `move_to` to its own cell
//!   (`UnitsManager_StartBuild`, `units_manager.cpp:1515-1524`);
//! * the AI walks the builder onto the site first: `TaskCreateBuilding::Execute`
//!   appends a `TaskMove` to `site` and `BeginBuilding` issues `BuildOrder()` only
//!   when `grid == site` (`taskcreatebuilding.cpp:735-860`, `:227-236`).
//!
//! Regression (owner's repro, `plugin.bt-tree` green slot): the driver sent `08/P4`
//! with a site several cells away, the port raised the tape there and the constructor
//! stayed put — the site was never built and the builder was wedged in
//! `ORDER_AWAIT_TAPE_POSITIONING`. The order boundary now refuses an anchor that does
//! not cover the builder.

use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::input::{
    Command, OrderPayload, Packet08Order, PayloadP1, PayloadP2, PayloadP3, PayloadP4,
};
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use max_core::{TeamClan, UnitId};

fn match_state() -> GameUniverse {
    let mut state = GameUniverse::default();

    for team in [TeamId::RED, TeamId::GREEN] {
        let index = team.0 as usize;
        state.teams_mut()[index].team_type = TeamKind::Player;
        state.team_units_table_mut()[index] = TeamUnits::with_clan(TeamClan::Random);
        state.team_units_table_mut()[index].set_gold(150);
    }

    state
}

fn constructor_at(state: &mut GameUniverse, team: TeamId, grid: Point) -> UnitId {
    let id = state
        .spawn_unit(UnitType::Constructor, team, grid, 0)
        .expect("constructor spawned");

    // Landing gives the builder raw material (`DEFAULT_MISSION_LOADOUT`, 40).
    state.unit_mut(id).expect("constructor").storage = 40;

    id
}

/// Packet `08/P4` with `ORDER_BUILD`/`ORDER_STATE_INIT` at `site` — the same packet
/// `BuildMenu::Build`/`GameManager_PathBuild` and a driver's order channel send.
fn build_packet(
    state: &GameUniverse,
    builder: UnitId,
    site: Point,
    unit_type: UnitType,
) -> Command {
    let unit = state.snapshot().unit(builder).expect("builder alive");
    let turns = state
        .snapshot()
        .turns_to_build(unit.team, unit_type)
        .clamp(1, i32::from(u8::MAX)) as u8;

    Command::Order(Packet08Order {
        unit: builder,
        payload: OrderPayload::P4(PayloadP4 {
            p3: PayloadP3 {
                p2: PayloadP2 {
                    p1: PayloadP1 {
                        order: UnitOrder::Build,
                        state: UnitOrderState::Init,
                        prior_order: unit.orders,
                        prior_state: unit.state,
                        disabled_reaction_fire: unit.disabled_reaction_fire,
                    },
                    parent_unit: unit.parent_unit,
                    experience: unit.experience,
                },
                move_to: site,
                fire_on: Point::ZERO,
                enemy_unit: unit.enemy_unit,
                transfer_cargo: unit.transfer_cargo,
                stealth_dice_roll: unit.stealth_dice_roll,
            },
            repeat_build: false,
            build_time: turns,
            build_rate: 1,
            build_list: vec![unit_type],
        }),
    })
}

fn tape_cells(state: &GameUniverse) -> Vec<Point> {
    state
        .snapshot()
        .unit_ids_in_order()
        .into_iter()
        .filter_map(|id| state.snapshot().unit(id))
        .filter(|unit| {
            matches!(
                unit.unit_type,
                UnitType::LargeTape | UnitType::SmallTape
            )
        })
        .map(|unit| unit.grid)
        .collect()
}

/// The owner's defect: a `08/P4` build whose site is away from the builder must not
/// take the order and must not raise a tape away from the builder.
#[test]
fn a_build_order_away_from_the_builder_is_refused() {
    let mut state = match_state();
    let builder = constructor_at(&mut state, TeamId::RED, Point::new(40, 40));
    let far = Point::new(48, 48);

    state.apply_now(build_packet(
        &state,
        builder,
        far,
        UnitType::TrainingHall,
    ));

    let unit = state.snapshot().unit(builder).expect("builder alive");
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Await, UnitOrderState::ExecutingOrder),
        "a far site must not take the builder's order (the builder keeps its order)"
    );
    assert!(
        unit.build_list.is_empty(),
        "a far site must not fill the build queue"
    );
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, far)
            .is_none(),
        "no tape/cones may stand at the refused cell"
    );
    assert!(
        tape_cells(&state).is_empty(),
        "no construction tape was raised away from the builder"
    );
}

/// The player's confirmation covers the builder (the anchor cell is the builder's
/// cell or the 2×2 corner that contains it) — such an order starts the site.
#[test]
fn a_site_that_covers_the_builder_is_started() {
    let mut state = match_state();
    let builder = constructor_at(&mut state, TeamId::RED, Point::new(40, 40));
    let anchor = Point::new(40, 40);

    state.apply_now(build_packet(
        &state,
        builder,
        anchor,
        UnitType::TrainingHall,
    ));

    let unit = state.snapshot().unit(builder).expect("builder alive");
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Build, UnitOrderState::Init),
        "the covering anchor takes the build order"
    );
    assert_eq!(unit.target_grid, anchor);
    assert!(
        state
            .snapshot()
            .construction_utility(TeamId::RED, anchor)
            .is_some(),
        "the tape stands on the anchor that covers the builder"
    );

    // `ProcessOrderBuild`/INIT → `StartBuilding`: the constructor starts positioning
    // inside the tape (`ORDER_AWAIT_TAPE_POSITIONING`), it does not stay in `INIT`.
    state.tick();
    let unit = state.snapshot().unit(builder).expect("builder alive");
    assert!(
        unit.orders == UnitOrder::AwaitTapePositioning
            || unit.state == UnitOrderState::BuildInProgress,
        "the builder entered the site (order {:?}, state {:?})",
        unit.orders,
        unit.state
    );
}

/// The same anchor rule for the 1×1 engineer site: only its own cell is valid
/// (`UnitsManager_StartBuild` resets an engineer's `move_to` to its cell,
/// `units_manager.cpp:1516-1519`).
#[test]
fn an_engineer_raises_its_small_site_only_on_its_own_cell() {
    let mut state = match_state();
    let engineer = {
        let id = state
            .spawn_unit(UnitType::Engineer, TeamId::RED, Point::new(30, 30), 0)
            .expect("engineer spawned");
        state.unit_mut(id).expect("engineer").storage = 40;
        id
    };

    // One cell to the side — refused.
    state.apply_now(build_packet(
        &state,
        engineer,
        Point::new(31, 30),
        UnitType::Connector,
    ));
    let unit = state.snapshot().unit(engineer).expect("engineer alive");
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Await, UnitOrderState::ExecutingOrder),
        "a 1×1 site away from the engineer is refused"
    );
    assert!(tape_cells(&state).is_empty());

    // Its own cell — accepted (the small tape).
    state.apply_now(build_packet(
        &state,
        engineer,
        Point::new(30, 30),
        UnitType::Connector,
    ));
    let unit = state.snapshot().unit(engineer).expect("engineer alive");
    assert_eq!(
        (unit.orders, unit.state),
        (UnitOrder::Build, UnitOrderState::Init),
        "the engineer builds on its own cell"
    );
    assert_eq!(tape_cells(&state), vec![Point::new(30, 30)]);
}

/// The refusal is deterministic: the same far order applied to two identical worlds
/// leaves identical states (no RNG, no hidden state), so every lockstep peer agrees.
#[test]
fn the_refusal_is_deterministic() {
    let mut first = match_state();
    let mut second = match_state();
    let a = constructor_at(&mut first, TeamId::RED, Point::new(40, 40));
    let b = constructor_at(&mut second, TeamId::RED, Point::new(40, 40));

    let far = Point::new(44, 44);
    first.apply_now(build_packet(&first, a, far, UnitType::TrainingHall));
    second.apply_now(build_packet(&second, b, far, UnitType::TrainingHall));

    assert_eq!(
        first.snapshot().snapshot_bytes(),
        second.snapshot().snapshot_bytes(),
        "a refused build must not depend on anything but the packet"
    );
}
