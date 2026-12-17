//! Unit tests of the goal layer's task arbiter (phase 4).
//!
//! They pin the integer `argmax(weight + urgency)` with the declaration-order tie,
//! the three base-strategy urgencies (the 30 % material reserve, the land-only
//! scouting frontier, the every-turn integrity audit), the optional weighted roll and
//! the determinism of the pure entry points.

use max_core::enums::{
    GameStateType, PlayMode, Surface, UnitOrder, UnitOrderState, UnitType, VictoryType,
};
use max_core::geo::{Point, MAP_TILES, MAP_WIDTH};
use max_core::map::{Map, ResourceMap, SurfaceMap};
use max_core::observer::{AiVisibleEvent, PlayerView, ViewEnemyUnit, ViewUnit, Visibility};
use max_core::team::{Complex, TeamId, TeamKind};
use max_core::unit::UnitId;
use max_core::universe::GameUniverse;
use max_core::{base_unit_values, ATTRIB_SCAN, ATTRIB_STORAGE};

use crate::bt::tree::conditions;
use crate::bt::{heuristics, AiBlackboard};
use crate::rng::DriverRng;

use super::*;

/// A fully land map.
fn all_land() -> SurfaceMap {
    SurfaceMap::from_tiles([Surface::LAND; MAP_TILES])
}

/// A fully water map (the scouting frontier has no land candidate).
fn all_water() -> SurfaceMap {
    SurfaceMap::from_tiles([Surface::WATER; MAP_TILES])
}

/// A one-cell-high land strip: land, but no viable (4x4) continent.
fn land_strip() -> SurfaceMap {
    let width = usize::try_from(MAP_WIDTH).expect("width");
    let mut tiles = [Surface::WATER; MAP_TILES];

    for x in 20..=90 {
        tiles[50 * width + x] = Surface::LAND;
    }

    SurfaceMap::from_tiles(tiles)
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

fn reobserve(board: &mut AiBlackboard, view: PlayerView) {
    let seq = board.seq().saturating_add(1);

    board.observe(view, false, 0, seq);
}

fn own_unit_mut(view: &mut PlayerView, unit_type: UnitType) -> &mut ViewUnit {
    view.own_units
        .iter_mut()
        .find(|unit| unit.unit_type == unit_type)
        .expect("own unit")
}

fn need(kind: NeedKind, score: i32, reason: TaskReason) -> NeedTask {
    NeedTask {
        kind,
        weight: 0,
        score,
        reason,
    }
}

fn weight_state(current: NeedWeights) -> WeightState {
    WeightState {
        current,
        ..WeightState::default()
    }
}

/// The scan radius `observe` uses for `unit_type` (current values first, then base).
fn scan_of(view: &PlayerView, unit_type: UnitType) -> i32 {
    view.economy
        .current_values
        .get(unit_type as usize)
        .or_else(|| view.economy.base_values.get(unit_type as usize))
        .map_or_else(
            || base_unit_values(unit_type).get_attribute(ATTRIB_SCAN),
            |values| values.get_attribute(ATTRIB_SCAN),
        )
}

// ---------------------------------------------------------------------------
// The deterministic arbiter
// ---------------------------------------------------------------------------

/// An all-zero table selects the first need: the arbiter always names a task.
#[test]
fn an_all_zero_table_selects_the_first_need() {
    let decision = select_task(&weight_state(NeedWeights::default()), &[]);

    assert_eq!(decision.task, NeedKind::Economy);
    assert_eq!(decision.scores, NeedScores::default());
    assert_eq!(decision.reason, TaskReason::Goal);
}

/// `argmax(weight + urgency)`; a tie keeps the declaration order.
#[test]
fn select_task_breaks_ties_by_declaration_order() {
    let current = NeedWeights {
        defense: 5,
        scouting: 5,
        ..NeedWeights::default()
    };
    let tasks = [
        need(NeedKind::Scouting, 0, TaskReason::Goal),
        need(NeedKind::Defense, 0, TaskReason::Goal),
    ];
    let decision = select_task(&weight_state(current), &tasks);

    assert_eq!(decision.scores.score(NeedKind::Defense), 5);
    assert_eq!(decision.scores.score(NeedKind::Scouting), 5);
    assert_eq!(
        decision.task,
        NeedKind::Defense,
        "Defense is declared first"
    );
}

/// The weight state and the urgency both contribute; the weight is re-read from the
/// authoritative `WeightState.current`.
#[test]
fn select_task_sums_the_weight_and_the_urgency() {
    let current = NeedWeights {
        economy: 2,
        attack: 4,
        ..NeedWeights::default()
    };
    let tasks = [
        NeedTask {
            weight: 999,
            ..need(NeedKind::Economy, 1, TaskReason::Goal)
        },
        need(NeedKind::Attack, 3, TaskReason::Audit),
    ];
    let decision = select_task(&weight_state(current), &tasks);

    assert_eq!(decision.scores.score(NeedKind::Economy), 3);
    assert_eq!(decision.scores.score(NeedKind::Attack), 7);
    assert_eq!(decision.task, NeedKind::Attack);
    assert_eq!(decision.reason, TaskReason::Audit);
    assert_eq!(decision.turn, 0);
    assert_eq!(decision.seq, 0);
    assert_eq!(decision.journal_seq, 0);
}

/// A kind without a task has urgency zero and cannot beat a weighted kind.
#[test]
fn a_missing_task_has_zero_urgency() {
    let current = NeedWeights {
        defense: 6,
        ..NeedWeights::default()
    };
    let tasks = [need(NeedKind::Defense, 2, TaskReason::Goal)];
    let scores = need_scores(&weight_state(current), &tasks);

    assert_eq!(scores.score(NeedKind::Defense), 8);
    assert_eq!(scores.score(NeedKind::Economy), 0);
    assert_eq!(select_kind(&scores), NeedKind::Defense);
}

/// The pure decision fills the anchors from the blackboard only in `decide_task`.
#[test]
fn decide_task_fills_the_decision_anchors() {
    let mut universe = world_with(all_land(), &[]);
    universe.set_turn_counter(7);
    let board = observe_board(view_of(&universe));
    let first = decide_task(&board, AuditPhase::Begin);
    let second = decide_task(&board, AuditPhase::Begin);

    assert_eq!(first, second, "the arbitration is deterministic");
    assert_eq!(first.turn, 7);
    assert_eq!(first.seq, 1);
    assert_eq!(first.journal_seq, 0);
    assert_eq!(first.task, NeedKind::Economy, "no feature raises any need");
    assert_eq!(score_tasks(&board), NeedScores::default());
}

/// The weighted roll never picks a non-positive score and consumes no draw when every
/// score is non-positive.
#[test]
fn roll_task_never_picks_a_non_positive_score() {
    let mut scores = NeedScores::default();
    scores.set(NeedKind::Defense, 5);
    scores.set(NeedKind::Economy, -3);

    let mut rng = DriverRng::from_seed(11);

    for _ in 0..16 {
        assert_eq!(roll_task(&mut rng, &scores), NeedKind::Defense);
    }

    let mut idle = DriverRng::from_seed(11);
    let before = idle.clone();

    assert_eq!(
        roll_task(&mut idle, &NeedScores::default()),
        NeedKind::Economy
    );
    assert_eq!(idle, before, "a non-positive table consumes no draw");

    let negative = NeedScores {
        scores: [-2; NeedKind::COUNT],
    };

    assert_eq!(roll_task(&mut rng, &negative), NeedKind::Economy);
}

/// Two generators of the same seed roll the same sequence; the deterministic
/// selection never touches the generator.
#[test]
fn the_roll_is_reproducible_from_the_seed() {
    let mut scores = NeedScores::default();
    scores.set(NeedKind::Attack, 3);
    scores.set(NeedKind::Scouting, 2);
    let mut left = DriverRng::from_seed(0x5EED);
    let mut right = DriverRng::from_seed(0x5EED);

    for _ in 0..32 {
        assert_eq!(
            roll_task(&mut left, &scores),
            roll_task(&mut right, &scores)
        );
    }
}

// ---------------------------------------------------------------------------
// (a) Material utilization
// ---------------------------------------------------------------------------

/// The reserve is 30 % of the stationary raw-cargo capacity; above it the pressure is
/// `stock - reserve` and at/below it zero.
#[test]
fn the_material_reserve_is_thirty_percent_of_the_capacity() {
    assert_eq!(MATERIAL_RESERVE_PERCENT, 30);

    let universe = world_with(
        all_land(),
        &[(UnitType::MaterialStorage, Point::new(50, 50))],
    );
    let mut view = view_of(&universe);

    // Force the static attribute table, so the expected capacity is the shipped value.
    view.economy.current_values.clear();
    view.economy.base_values.clear();

    let capacity = base_unit_values(UnitType::MaterialStorage).get_attribute(ATTRIB_STORAGE);
    assert!(capacity > 0, "a material storage carries a capacity");
    let reserve = capacity * 30 / 100;

    view.own_units[0].storage = 0;
    view.economy.complexes = vec![Complex {
        raw: reserve as i16,
        power: 10,
        ..Complex::default()
    }];

    let audit = material_audit(&view);

    assert_eq!(audit.capacity, capacity);
    assert_eq!(audit.reserve, reserve);
    assert_eq!(audit.pressure, 0);

    view.economy.complexes[0].raw = (reserve + 1) as i16;
    assert_eq!(material_audit(&view).pressure, 1);

    // The own-unit raw storage is part of the stock, not only the complex cargo.
    view.economy.complexes[0].raw = 0;
    view.own_units[0].storage = (reserve + 5) as i16;
    assert_eq!(material_audit(&view).pressure, 5);
}

/// Without a storage building the capacity is unknown and the need degrades to zero.
#[test]
fn no_raw_storage_capacity_degrades_the_pressure_to_zero() {
    let universe = world_with(all_land(), &[(UnitType::Tank, Point::new(50, 50))]);
    let mut view = view_of(&universe);

    view.economy.current_values.clear();
    view.economy.base_values.clear();
    view.economy.complexes = vec![Complex {
        raw: 100,
        power: 10,
        ..Complex::default()
    }];

    let audit = material_audit(&view);

    assert_eq!(audit.capacity, 0);
    assert_eq!(audit.stock, 100);
    assert_eq!(audit.pressure, 0);
    assert_eq!(material_pressure(&view), 0);
}

/// The utilization task wins once the stock exceeds the reserve: the above-reserve
/// pressure raises its score and forces spending.
#[test]
fn material_pressure_raises_the_utilization_task() {
    let universe = world_with(
        all_land(),
        &[(UnitType::MaterialStorage, Point::new(50, 50))],
    );
    let mut view = view_of(&universe);

    view.economy.current_values.clear();
    view.economy.base_values.clear();

    let capacity = base_unit_values(UnitType::MaterialStorage).get_attribute(ATTRIB_STORAGE);
    let reserve = capacity * 30 / 100;

    view.economy.complexes = vec![Complex {
        raw: reserve as i16,
        power: 10,
        ..Complex::default()
    }];
    let board = observe_board(view.clone());
    let below = decide_task(&board, AuditPhase::Begin);

    assert_eq!(
        need_urgencies(&board, AuditPhase::Begin)[NeedKind::Utilization.index()],
        0
    );
    assert_ne!(below.task, NeedKind::Utilization);

    view.economy.complexes[0].raw = (reserve + 100) as i16;
    let board = observe_board(view);
    let above = decide_task(&board, AuditPhase::Begin);
    let pressure = need_urgencies(&board, AuditPhase::Begin)[NeedKind::Utilization.index()];

    assert_eq!(pressure, 100);
    assert_eq!(above.task, NeedKind::Utilization);
    assert_eq!(above.reason, TaskReason::Audit);
    assert!(above.scores.score(NeedKind::Utilization) >= pressure);
}

// ---------------------------------------------------------------------------
// (b) Geography-aware scouting
// ---------------------------------------------------------------------------

/// Only unscouted land frontier cells count: the ring around the scan square.
#[test]
fn the_scouting_urgency_counts_the_land_frontier() {
    let unit_type = UnitType::Scout;
    let universe = world_with(all_land(), &[(unit_type, Point::new(56, 56))]);
    let board = observe_board(view_of(&universe));
    let view = board.view().expect("view");
    let radius = scan_of(view, unit_type);
    let frontier = land_frontier_count(view, |cell| board.is_scouted(cell));

    assert_eq!(frontier, 8 * (radius + 1), "the first unscouted land ring");
    assert_eq!(scouting_urgency(&board), frontier);
}

/// Water and coast cells are excluded from the candidate set, not down-weighted.
#[test]
fn sea_and_coast_cells_never_count_as_land_frontier() {
    let unit_type = UnitType::Scout;
    let center = Point::new(56, 56);
    let universe = world_with(all_land(), &[(unit_type, center)]);
    let mut board = observe_board(view_of(&universe));
    let radius = scan_of(board.view().expect("view"), unit_type);
    let ring = radius + 1;
    let expected = 8 * ring;
    let width = usize::try_from(MAP_WIDTH).expect("width");

    let mut view = board.view().expect("view").clone();
    let east = Point::new(center.x + ring as i16, center.y);
    let west = Point::new(center.x - ring as i16, center.y);
    view.map.surface[east.y as usize * width + east.x as usize] = Surface::WATER.bits();
    view.map.surface[west.y as usize * width + west.x as usize] =
        (Surface::LAND | Surface::COAST).bits();

    reobserve(&mut board, view);

    assert_eq!(scouting_urgency(&board), expected - 2);
}

/// A map without land has no scouting frontier, and a missing view has no need.
#[test]
fn a_water_map_and_a_missing_view_have_no_scouting_urgency() {
    let universe = world_with(all_water(), &[(UnitType::Scout, Point::new(56, 56))]);
    let board = observe_board(view_of(&universe));

    assert_eq!(scouting_urgency(&board), 0);

    let empty = AiBlackboard::new(TeamId::RED, DriverRng::from_seed(7), 32);

    assert_eq!(scouting_urgency(&empty), 0);
    assert!(collect_threat_tasks(&empty).is_empty());
}

/// The `Geography` projection gates the need: land without a viable continent does
/// not raise the scouting urgency even if it has a frontier.
#[test]
fn a_non_viable_land_strip_has_no_scouting_urgency() {
    let universe = world_with(land_strip(), &[(UnitType::Scout, Point::new(50, 50))]);
    let board = observe_board(view_of(&universe));
    let view = board.view().expect("view");

    assert!(land_frontier_count(view, |cell| board.is_scouted(cell)) > 0);
    assert_eq!(scouting_urgency(&board), 0);
}

// ---------------------------------------------------------------------------
// (c) Complex integrity
// ---------------------------------------------------------------------------

/// A damaged own unit is the highest-urgency repair finding, at both turn boundaries.
#[test]
fn a_damaged_own_unit_raises_the_repair_finding() {
    assert_eq!(INTEGRITY_AUDIT_CADENCE, 1, "the audit runs every turn");
    assert_eq!(INTEGRITY_AUDIT_PHASES, [AuditPhase::Begin, AuditPhase::End]);

    let universe = world_with(all_land(), &[(UnitType::Tank, Point::new(56, 56))]);
    let mut board = observe_board(view_of(&universe));
    let mut view = board.view().expect("view").clone();
    view.own_units[0].damaged_this_turn = true;
    view.economy.complexes.clear();

    reobserve(&mut board, view);

    for phase in INTEGRITY_AUDIT_PHASES {
        let findings = audit_integrity(&board, phase);

        assert!(findings.repair);
        assert!(!findings.connect);
        assert!(!findings.accelerate);
        assert!(!findings.clear_exit);
        assert!(
            !findings.clear_rubble,
            "rubble is not exposed by ViewMap yet"
        );
        assert_eq!(findings.urgency(), 4, "the repair has the highest urgency");
        assert!(!findings.is_empty());
        assert_eq!(
            need_urgencies(&board, phase)[NeedKind::Integrity.index()],
            4
        );
    }
}

/// A detached station (and a builder that can place the connector) raises the
/// connection finding; the connector condition does not double-count it.
#[test]
fn a_detached_station_raises_the_connect_finding() {
    let universe = world_with(
        all_land(),
        &[
            (UnitType::MaterialStorage, Point::new(50, 50)),
            (UnitType::FuelStorage, Point::new(54, 50)),
        ],
    );
    let mut board = observe_board(view_of(&universe));
    let mut view = board.view().expect("view").clone();

    view.own_units[0].complex = Some(0);
    view.own_units[1].complex = Some(1);
    view.economy.complexes.clear();

    reobserve(&mut board, view.clone());

    let findings = audit_integrity(&board, AuditPhase::Begin);

    assert!(findings.connect);
    assert_eq!(findings.urgency(), 3);
    assert!(!conditions::connector_needed(&board), "no builder yet");

    // A builder that can build a connector enables `connector_needed`, but the
    // connection finding is still one finding.
    let universe = world_with(
        all_land(),
        &[
            (UnitType::MaterialStorage, Point::new(50, 50)),
            (UnitType::FuelStorage, Point::new(54, 50)),
            (UnitType::Engineer, Point::new(48, 50)),
        ],
    );
    let mut board = observe_board(view_of(&universe));
    let mut view = board.view().expect("view").clone();

    view.own_units[0].complex = Some(0);
    view.own_units[1].complex = Some(1);
    view.economy.complexes.clear();

    let engineer = own_unit_mut(&mut view, UnitType::Engineer);
    engineer.orders = UnitOrder::Await;
    engineer.state = UnitOrderState::ExecutingOrder;
    engineer.parent_unit = None;
    engineer.path_end = None;
    engineer.in_transit = false;
    engineer.build_list.clear();
    engineer.build_time = 0;

    reobserve(&mut board, view);

    assert!(conditions::connector_needed(&board));
    assert_eq!(audit_integrity(&board, AuditPhase::Begin).urgency(), 3);
}

/// A power shortage raises the acceleration finding.
#[test]
fn a_power_shortage_raises_the_accelerate_finding() {
    let universe = world_with(
        all_land(),
        &[(UnitType::LightVehiclePlant, Point::new(50, 50))],
    );
    let mut board = observe_board(view_of(&universe));
    let mut view = board.view().expect("view").clone();
    view.economy.complexes = vec![Complex {
        power: 0,
        ..Complex::default()
    }];

    reobserve(&mut board, view);

    let findings = audit_integrity(&board, AuditPhase::Begin);

    assert!(findings.accelerate);
    assert!(!findings.repair);
    assert!(!findings.connect);
    assert!(!findings.clear_exit);
    assert_eq!(findings.urgency(), 2);
}

/// A parked own unit on a factory exit ring raises the exit-clear finding.
#[test]
fn a_blocked_factory_exit_raises_the_clear_finding() {
    let universe = world_with(
        all_land(),
        &[
            (UnitType::LightVehiclePlant, Point::new(50, 50)),
            (UnitType::Tank, Point::new(60, 50)),
        ],
    );
    let mut board = observe_board(view_of(&universe));
    let mut view = board.view().expect("view").clone();
    let factory = view
        .own_units
        .iter()
        .find(|unit| unit.unit_type == UnitType::LightVehiclePlant)
        .cloned()
        .expect("factory");
    let ring = heuristics::unit_exit_ring(&factory);
    let blocker = own_unit_mut(&mut view, UnitType::Tank);

    blocker.grid = ring[0];
    blocker.orders = UnitOrder::Await;
    blocker.state = UnitOrderState::ExecutingOrder;
    blocker.parent_unit = None;
    blocker.path_end = None;
    blocker.in_transit = false;
    blocker.build_list.clear();
    blocker.build_time = 0;
    blocker.hits = blocker.hits.max(1);
    view.economy.complexes.clear();

    reobserve(&mut board, view);

    let findings = audit_integrity(&board, AuditPhase::Begin);

    assert!(findings.clear_exit);
    assert_eq!(findings.urgency(), 1);
    assert!(!findings.clear_rubble);
}

/// The integrity audit raises the Integrity task and wins once its weight allows.
#[test]
fn the_integrity_audit_raises_the_integrity_task() {
    let universe = world_with(all_water(), &[(UnitType::Tank, Point::new(56, 56))]);
    let mut board = observe_board(view_of(&universe));
    let mut view = board.view().expect("view").clone();
    view.own_units[0].damaged_this_turn = true;
    view.economy.complexes.clear();

    reobserve(&mut board, view);

    let current = NeedWeights {
        integrity: WEIGHT_CAP,
        ..NeedWeights::default()
    };
    let state = weight_state(current);
    let tasks = collect_need_tasks(&state, &board, AuditPhase::Begin);
    let decision = select_task(&state, &tasks);
    let integrity = tasks[NeedKind::Integrity.index()];

    assert_eq!(integrity.weight, WEIGHT_CAP);
    assert_eq!(integrity.score, 4);
    assert_eq!(integrity.reason, TaskReason::Audit);
    assert_eq!(decision.task, NeedKind::Integrity);
    assert_eq!(decision.scores.score(NeedKind::Integrity), WEIGHT_CAP + 4);
}

// ---------------------------------------------------------------------------
// Threats, event reasons and the threat tasks
// ---------------------------------------------------------------------------

/// A visible enemy becomes a threat task: ring weight, hub pressure and its cell.
#[test]
fn a_visible_enemy_becomes_a_threat_task() {
    let universe = world_with(all_land(), &[(UnitType::Tank, Point::new(50, 50))]);
    let mut board = observe_board(view_of(&universe));
    let mut view = board.view().expect("view").clone();
    let enemy_cell = Point::new(52, 50);

    view.visible_units.push(ViewEnemyUnit {
        id: 900,
        unit_type: UnitType::Tank,
        team: TeamId::GREEN,
        grid: enemy_cell,
        spotted: true,
        hits: Some(10),
        orders: None,
    });

    reobserve(&mut board, view);

    let tasks = collect_threat_tasks(&board);
    let threat = board.threat_map();
    let hub = board.hub();

    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].kind, ThreatKind::EnemySpotted);
    assert_eq!(tasks[0].cell, enemy_cell);
    assert_eq!(
        tasks[0].weight,
        i32::try_from(threat.entries()[0].weight).expect("weight")
    );
    assert_eq!(tasks[0].score, threat.damage_at(hub));

    let urgencies = need_urgencies(&board, AuditPhase::Begin);
    let view = board.view().expect("view");
    let best = board
        .action_value(&view.own_units[0], &view.visible_units[0])
        .score
        .max(0);

    assert_eq!(urgencies[NeedKind::Defense.index()], threat.damage_at(hub));
    assert_eq!(urgencies[NeedKind::Attack.index()], best);
}

/// An event that raised a kind's weight is named as the task reason.
#[test]
fn an_event_raised_weight_names_the_event_reason() {
    let universe = world_with(all_land(), &[]);
    let mut board = observe_board(view_of(&universe));

    board.push_event(AiVisibleEvent::EnemySpotted {
        seq: 1,
        unit: UnitId(1),
        unit_type: UnitType::Tank,
        team: TeamId::GREEN,
        grid: Point::new(10, 10),
        hits: Some(10),
        order: None,
    });

    let current = NeedWeights {
        attack: 1,
        ..NeedWeights::default()
    };
    let tasks = collect_need_tasks(&weight_state(current), &board, AuditPhase::Begin);

    assert_eq!(
        tasks[NeedKind::Attack.index()].reason,
        TaskReason::Event {
            kind: max_core::observer::AiVisibleEventKind::EnemySpotted
        }
    );
}

/// The `Score` goal's urgency is the shortfall toward the point limit; a `Duration`
/// goal keeps the points as a non-urgent tie-breaker.
#[test]
fn the_score_urgency_is_the_shortfall_of_the_score_goal() {
    let mut universe = world_with(all_land(), &[]);
    universe.set_victory_type(VictoryType::Score);
    universe.set_victory_limit(100);
    let board = observe_board(view_of(&universe));

    assert_eq!(
        need_urgencies(&board, AuditPhase::Begin)[NeedKind::Score.index()],
        100
    );

    let mut duration = world_with(all_land(), &[]);
    duration.set_victory_type(VictoryType::Duration);
    duration.set_victory_limit(100);
    let board = observe_board(view_of(&duration));

    assert_eq!(
        need_urgencies(&board, AuditPhase::Begin)[NeedKind::Score.index()],
        0
    );
}
