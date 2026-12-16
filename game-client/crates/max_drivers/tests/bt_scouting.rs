//! Focused reconnaissance tests of the training tree under `FogOfWar`
//! (`docs/analysis/ai-scouting-oracle.md` E2):
//!
//! * the surveyor explores the unscouted ring outward when no deposit is known
//!   (`TaskSurvey` → `FindDestination`, `tasksurvey.cpp:106-113`);
//! * the scout explores the same frontier when the resource list is empty
//!   (`TaskExplore` → `TaskSearchDestination`, `taskexplore.cpp:85-122`);
//! * a known deposit with an unsurveyed neighbour edge pulls the surveyor onto
//!   the deposit (`TaskSurvey::Execute`, `tasksurvey.cpp:78-99`);
//! * a fully surveyed neighbourhood does not hold the surveyor — it explores.
//!
//! The driver only sees its own `PlayerView` and its scan/survey memory.

use max_core::enums::{AiStrategy, GameStateType, PlayMode, Surface, UnitOrder, UnitType};
use max_core::geo::{Point, MAP_TILES, MAP_WIDTH};
use max_core::input::{Command, OrderPayload, Packet08Order};
use max_core::map::{
    team_visibility_bit, Map, ResourceKind, ResourceMap, ResourceMapEntry, SurfaceMap,
};
use max_core::observer::{PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;

use max_drivers::bt::{AiBlackboard, BtDriver, StrategyProfile};
use max_drivers::event::DriverEngine;
use max_drivers::DriverRng;

fn land_world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        Map::from_parts(
            SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]),
            ResourceMap::new(),
        ),
        [
            TeamKind::Computer,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_network_game(false);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::GREEN);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(1);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_rng_seed(0x5EED_0A11);

    universe
}

fn spawn(universe: &mut GameUniverse, unit_type: UnitType, cell: Point) -> UnitId {
    spawn_team(universe, unit_type, TeamId::RED, cell)
}

fn spawn_team(
    universe: &mut GameUniverse,
    unit_type: UnitType,
    team: TeamId,
    cell: Point,
) -> UnitId {
    universe
        .spawn_unit(unit_type, team, cell, 0)
        .unwrap_or_else(|| panic!("spawn {unit_type:?} at {cell:?}"))
}

/// Places a deposit the RED team can see under `FogOfWar` (`ResourceMapEntry`
/// visibility is the team's survey knowledge).
fn put_red_resource(universe: &mut GameUniverse, cell: Point, amount: u8, kind: ResourceKind) {
    let visible = team_visibility_bit(TeamId::RED.0);

    universe.map_mut().resources.set(
        cell.x,
        cell.y,
        ResourceMapEntry::new(amount, Some(kind), visible),
    );
}

fn tick(profile: StrategyProfile, universe: &GameUniverse) -> (Vec<Command>, AiBlackboard) {
    let view = PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::FogOfWar)
        .expect("the fog observation is available");
    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);
    blackboard.observe(view, false, 0, 1);

    let mut driver = BtDriver::training_with(profile);
    let output = driver.tick(&mut blackboard);

    (output.orders, blackboard)
}

/// The `(unit, order, target)` tuples of a batch.
fn orders(commands: &[Command]) -> Vec<(u16, UnitOrder, Point)> {
    let mut decoded = Vec::new();

    for command in commands {
        let Command::Order(Packet08Order { unit, payload }) = command else {
            continue;
        };

        let (order, target) = match payload {
            OrderPayload::P1(p1) => (p1.order, Point::ZERO),
            OrderPayload::P2(p2) => (p2.p1.order, Point::ZERO),
            OrderPayload::P3(p3) => (p3.p2.p1.order, p3.move_to),
            OrderPayload::P4(p4) => (p4.p3.p2.p1.order, p4.p3.move_to),
            OrderPayload::P5(p5) => (p5.p3.p2.p1.order, p5.p3.move_to),
            OrderPayload::Empty => continue,
        };

        decoded.push((unit.0, order, target));
    }

    decoded
}

fn move_target(decoded: &[(u16, UnitOrder, Point)], unit: UnitId) -> Point {
    decoded
        .iter()
        .find(|(ordered, order, _)| *ordered == unit.0 && *order == UnitOrder::Move)
        .unwrap_or_else(|| panic!("unit {} must receive an ORDER_MOVE: {decoded:?}", unit.0))
        .2
}

/// E2: a surveyor with no known deposit leaves the base toward the unscouted
/// frontier instead of marching to the map centre.
#[test]
fn a_surveyor_explores_the_unscouted_frontier_under_fog() {
    let mut universe = land_world();
    let surveyor = spawn(&mut universe, UnitType::Surveyor, Point::new(20, 20));

    let (commands, blackboard) = tick(StrategyProfile::default(), &universe);
    let destination = move_target(&orders(&commands), surveyor);

    assert_ne!(
        destination,
        Point::new(20, 20),
        "the surveyor must leave its cell"
    );
    assert!(
        !blackboard.is_scouted(destination),
        "the exploration target must be outside the scan memory: {destination:?}"
    );
    assert!(
        destination.x >= 0
            && destination.y >= 0
            && destination.x < MAP_WIDTH
            && destination.y < max_core::MAP_HEIGHT,
        "the target must be on the map: {destination:?}"
    );
    assert_ne!(
        destination,
        Point::new(max_core::MAP_WIDTH / 2, max_core::MAP_HEIGHT / 2),
        "the frontier is a ring around the hub, not a fixed map-centre march"
    );
}

/// E2: the scout does the same when the resource list is empty (the old
/// `scout_resources` returned `Failure` and the scout never moved).
#[test]
fn a_scout_explores_the_unscouted_frontier_under_fog() {
    let mut universe = land_world();
    let scout = spawn(&mut universe, UnitType::Scout, Point::new(20, 20));

    let profile = StrategyProfile::for_strategy(AiStrategy::ScoutHorde);
    let (commands, blackboard) = tick(profile, &universe);
    let destination = move_target(&orders(&commands), scout);

    assert_ne!(destination, Point::new(20, 20));
    assert!(
        !blackboard.is_scouted(destination),
        "the scout's target must be outside the scan memory: {destination:?}"
    );
}

/// `TaskSurvey::Execute`: a known deposit whose 3×3 window still has an
/// unsurveyed cell pulls the surveyor onto the deposit.
#[test]
fn a_known_deposit_with_an_unsurveyed_edge_pulls_the_surveyor() {
    let mut universe = land_world();
    let surveyor = spawn(&mut universe, UnitType::Surveyor, Point::new(20, 20));
    put_red_resource(&mut universe, Point::new(20, 26), 20, ResourceKind::Raw);

    let (commands, _) = tick(StrategyProfile::default(), &universe);
    let destination = move_target(&orders(&commands), surveyor);

    assert_eq!(
        destination,
        Point::new(20, 26),
        "the surveyor finishes the unsurveyed edge of the known deposit"
    );
}

/// A scan memory already covering the whole 3×3 window of the deposit leaves
/// the surveyor free to continue outward: the resource exists but needs no
/// more survey work (`TaskSurvey::Execute` falls through to `FindDestination`).
#[test]
fn a_fully_surveyed_deposit_does_not_hold_the_surveyor() {
    let mut universe = land_world();
    let surveyor = spawn(&mut universe, UnitType::Surveyor, Point::new(20, 22));
    put_red_resource(&mut universe, Point::new(20, 22), 20, ResourceKind::Raw);

    // The first observation marks the 3×3 window of the deposit (the surveyor
    // stands on it); the surveyor then moves away so the exploration frontier
    // is elsewhere.
    let profile = StrategyProfile::default();
    let mut driver = BtDriver::training_with(profile);
    let view = PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::FogOfWar)
        .expect("fog observation");
    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);
    blackboard.observe(view, false, 0, 1);

    universe.unit_mut(surveyor).expect("surveyor").grid = Point::new(20, 30);

    let view = PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::FogOfWar)
        .expect("fog observation");
    blackboard.observe(view, false, 0, 2);

    let output = driver.tick(&mut blackboard);
    let destination = move_target(&orders(&output.orders), surveyor);

    assert_ne!(
        destination,
        Point::new(20, 22),
        "the fully surveyed deposit no longer pulls the surveyor"
    );
    assert!(
        !blackboard.is_scouted(destination),
        "the surveyor explores the unscouted frontier instead: {destination:?}"
    );
}

/// Builds a fog view for RED with the scout scan forced to `scan`, gold for an
/// upgrade, and an optional spotted GREEN artillery (global range 8).
fn scan_upgrade_setup(scan: i32, with_enemy: bool) -> (Vec<Command>, GameUniverse) {
    let mut universe = land_world();
    spawn(&mut universe, UnitType::Scout, Point::new(20, 20));

    if with_enemy {
        let enemy = spawn_team(
            &mut universe,
            UnitType::Artillery,
            TeamId::GREEN,
            Point::new(90, 90),
        );
        let unit = universe.unit_mut(enemy).expect("enemy artillery");
        unit.set_visible_to_team(TeamId::RED, true);
        unit.spot_by_team(TeamId::RED);
    }

    universe
        .team_units_mut(TeamId::RED)
        .expect("RED economy")
        .set_gold(10_000);

    let mut view = PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::FogOfWar)
        .expect("the fog observation is available");
    let scout = UnitType::Scout as usize;

    for values in [
        &mut view.economy.base_values[scout],
        &mut view.economy.current_values[scout],
    ] {
        values.set_attribute(max_core::ATTRIB_SCAN, scan);
    }

    let mut blackboard = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);
    blackboard.observe(view, false, 0, 1);

    let mut profile = StrategyProfile::for_strategy(AiStrategy::CombinedArms);
    profile.upgrades = &[];
    // Keep the combat approach off so the upgrade branch is reached first.
    profile.aggression.advance = false;
    profile.aggression.finish_off = false;
    let mut driver = BtDriver::training_with(profile);

    (driver.tick(&mut blackboard).orders, universe)
}

/// E3: `CheckReconnaissanceNeeds` (`aiplayer.cpp:1656`) — a spotted enemy that
/// out-ranges the recon type's scan adds an `ATTRIB_SCAN` order for that type.
#[test]
fn a_spotted_outranging_enemy_orders_the_scout_scan_upgrade() {
    // Artillery global range 8: the needed scan is 9, the scout's current scan 8.
    let (commands, _) = scan_upgrade_setup(8, true);
    let scan_index = max_core::UPGRADE_PACKET_ATTRIBUTES
        .iter()
        .position(|attribute| *attribute == max_core::ATTRIB_SCAN)
        .expect("the scan attribute has a packet slot");

    let upgrade = commands.iter().find_map(|command| match command {
        Command::UpgradeUnitType(packet) if packet.unit_type == UnitType::Scout => {
            Some(packet.values)
        }
        _ => None,
    });

    let values = upgrade.unwrap_or_else(|| {
        panic!("the spotted enemy must order a SCOUT scan upgrade: {commands:?}")
    });

    assert!(
        i32::from(values[scan_index]) > 8,
        "the upgrade advances the scout scan, got {}",
        values[scan_index]
    );
}

/// The control: with no spotted enemy there is no recon scan demand, so the
/// empty profile order list buys nothing.
#[test]
fn no_scan_upgrade_without_a_spotted_outranging_enemy() {
    let (commands, _) = scan_upgrade_setup(8, false);

    assert!(
        !commands
            .iter()
            .any(|command| matches!(command, Command::UpgradeUnitType(_))),
        "nothing demands a scan upgrade: {commands:?}"
    );
}
