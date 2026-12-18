//! Unit tests of the conjuncture-to-goal integration (phase 5, §8.1).
//!
//! They pin the decomposed `Defense` urgency: the sum of the four per-type
//! defense weights plus the damaged own units, and the dominant threat type in
//! the task reason. The 7-`NeedKind` table stays unchanged.

use max_core::enums::{GameStateType, PlayMode, Surface, UnitType};
use max_core::geo::{Point, MAP_TILES};
use max_core::map::{Map, ResourceMap, SurfaceMap};
use max_core::observer::{AiVisibleEvent, PlayerView, ViewEnemyUnit, ViewUnit, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;

use crate::bt::AiBlackboard;
use crate::conjuncture::{ThreatType, DEFENSE_CAP, VISIBLE_WEIGHT};
use crate::goal::{
    collect_need_tasks, decide_task, need_urgencies, AuditPhase, NeedKind, TaskReason,
};
use crate::rng::DriverRng;

/// A fully land map.
fn all_land() -> SurfaceMap {
    SurfaceMap::from_tiles([Surface::LAND; MAP_TILES])
}

fn world_with(surfaces: SurfaceMap, units: &[(UnitType, Point)]) -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        Map::from_parts(surfaces, ResourceMap::new()),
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
    universe.set_rng_seed(0x5EED);

    for (unit_type, site) in units {
        universe
            .spawn_unit(*unit_type, TeamId::RED, *site, 0)
            .expect("own unit");
    }

    universe
}

fn view_of(universe: &GameUniverse) -> PlayerView {
    PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::FogOfWar).expect("view")
}

fn observe_board(view: PlayerView) -> AiBlackboard {
    let mut board = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);

    board.observe(view, false, 0, 1);

    board
}

fn own_unit_mut(view: &mut PlayerView, unit_type: UnitType) -> &mut ViewUnit {
    view.own_units
        .iter_mut()
        .find(|unit| unit.unit_type == unit_type)
        .expect("own unit")
}

/// The Defense urgency sums the four per-type defense weights and the damaged own
/// units, and its reason names the dominant threat type (§8.1).
#[test]
fn the_defense_urgency_sums_the_per_type_weights_and_names_the_dominant_type() {
    let universe = world_with(all_land(), &[(UnitType::Tank, Point::new(50, 50))]);
    let mut view = view_of(&universe);
    let enemy_cell = Point::new(52, 50);

    view.visible_units.push(ViewEnemyUnit {
        id: 901,
        unit_type: UnitType::Tank,
        team: TeamId::GREEN,
        grid: enemy_cell,
        spotted: true,
        hits: Some(10),
        orders: None,
    });
    own_unit_mut(&mut view, UnitType::Tank).damaged_this_turn = true;
    let mut board = observe_board(view);

    board.push_event(AiVisibleEvent::EnemySpotted {
        seq: 1,
        unit: UnitId(901),
        unit_type: UnitType::Tank,
        team: TeamId::GREEN,
        grid: enemy_cell,
        hits: Some(10),
        order: None,
    });
    board.fold_conjuncture_events();

    let pressure = board.per_type_pressure();
    let weights = crate::conjuncture::defense_weights(
        board.threat_conjuncture(),
        &pressure,
        &board.countermeasure_absent(),
    );
    let ground = ThreatType::Ground.index();

    assert_eq!(
        weights,
        [
            0,
            0,
            (VISIBLE_WEIGHT + pressure[ground]).clamp(0, DEFENSE_CAP),
            0
        ],
        "the folded threat and the ring pressure of the Ground type"
    );

    let urgencies = need_urgencies(&board, AuditPhase::Begin);
    let sum = weights
        .iter()
        .fold(0i32, |sum, weight| sum.saturating_add(*weight));

    assert_eq!(
        urgencies[NeedKind::Defense.index()],
        sum + 1,
        "the defense weights plus the one damaged own unit"
    );

    let tasks = collect_need_tasks(board.weight_state(), &board, AuditPhase::Begin);

    assert_eq!(
        tasks[NeedKind::Defense.index()].reason,
        TaskReason::Threat {
            cell: enemy_cell,
            threat_type: ThreatType::Ground,
        }
    );
    assert_eq!(
        decide_task(&board, AuditPhase::Begin),
        decide_task(&board, AuditPhase::Begin),
        "the integration is deterministic"
    );
    assert_eq!(
        NeedKind::COUNT,
        7,
        "the conjuncture changes urgencies, not the seven need kinds"
    );
}

/// A per-type suspicion with no own countermeasure raises that weight; equal
/// weights keep the declaration order (Naval before Air) in the dominant type.
#[test]
fn the_dominant_type_breaks_ties_in_declaration_order() {
    let universe = world_with(all_land(), &[(UnitType::Tank, Point::new(50, 50))]);
    let mut board = observe_board(view_of(&universe));

    board.push_event(AiVisibleEvent::EnemyCompositionAggregate {
        seq: 1,
        unit_type: UnitType::Escort,
        team: TeamId::GREEN,
        seen: 1,
        last_seen_seq: 1,
    });
    board.push_event(AiVisibleEvent::EnemyCompositionAggregate {
        seq: 2,
        unit_type: UnitType::Awac,
        team: TeamId::GREEN,
        seen: 1,
        last_seen_seq: 2,
    });
    board.fold_conjuncture_events();

    let weights = crate::conjuncture::defense_weights(
        board.threat_conjuncture(),
        &board.per_type_pressure(),
        &board.countermeasure_absent(),
    );

    assert_eq!(
        weights,
        [2, 2, 0, 0],
        "both suspected types lack an own countermeasure"
    );

    let tasks = collect_need_tasks(board.weight_state(), &board, AuditPhase::Begin);

    assert_eq!(tasks[NeedKind::Defense.index()].score, 4);
    assert_eq!(
        tasks[NeedKind::Defense.index()].reason,
        TaskReason::Threat {
            cell: board.hub(),
            threat_type: ThreatType::Naval,
        },
        "Naval is declared before Air, and no enemy is visible for a nearer cell"
    );
}
