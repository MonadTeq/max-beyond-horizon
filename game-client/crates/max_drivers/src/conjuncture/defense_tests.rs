//! Unit tests of the per-type defense weights (`defense-conjuncture-strategy.md`
//! §5, §8.1, §8.2): the integer sum, the counter-absence gain, the saturating
//! clamp, the anchor and ring projections, the own countermeasure check and the
//! declaration-order tie-break.
//!
//! The projection is pure and integer-only; these tests pin the view fallback
//! of the future `ThreatMemory` anchors, the "none of the countermeasure units"
//! rule and the deterministic dominant type.

use max_core::enums::{GameStateType, PlayMode, Surface, UnitType as U};
use max_core::geo::{Point, MAP_TILES};
use max_core::map::{Map, ResourceMap, SurfaceMap};
use max_core::observer::{PlayerView, ViewEnemyUnit, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

use crate::bt::blackboard::{chebyshev, THREAT_WEIGHT_SPOTTED, THREAT_WEIGHT_VISIBLE};
use crate::bt::heuristics;

use super::*;

fn state() -> ThreatConjuncture {
    ThreatConjuncture::default()
}

fn enemy(unit_type: U, cell: Point, spotted: bool) -> ViewEnemyUnit {
    ViewEnemyUnit {
        id: 1,
        unit_type,
        team: TeamId::GREEN,
        grid: cell,
        spotted,
        hits: Some(10),
        orders: None,
    }
}

/// The visible-anchor weight of a unit type, independent of the implementation.
fn anchor(unit_type: U, spotted: bool) -> i32 {
    let base = if spotted {
        THREAT_WEIGHT_SPOTTED
    } else {
        THREAT_WEIGHT_VISIBLE
    };
    let damage = u32::try_from(heuristics::damage(unit_type).max(1)).expect("damage");

    i32::try_from(u32::from(base).saturating_mul(damage)).expect("anchor weight")
}

/// The documented ring share `weight · (reach − distance) / reach`.
fn ring(unit_type: U, cell: Point, hub: Point, spotted: bool) -> i32 {
    let reach = i32::from(heuristics::reach(unit_type));

    if reach <= 0 {
        return 0;
    }

    let distance = i32::from(chebyshev(cell, hub));

    if distance > reach {
        return 0;
    }

    anchor(unit_type, spotted).saturating_mul(reach - distance) / reach
}

fn all_land() -> SurfaceMap {
    SurfaceMap::from_tiles([Surface::LAND; MAP_TILES])
}

fn world_with(surfaces: SurfaceMap, units: &[(U, Point)]) -> GameUniverse {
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

// ---------------------------------------------------------------------------
// The integer weight sum
// ---------------------------------------------------------------------------

/// The tunables are the §5 values: the cap matches the goal `WEIGHT_CAP`.
#[test]
fn the_defense_tunables_are_the_documented_values() {
    assert_eq!(COUNTER_ABSENT_GAIN, 2);
    assert_eq!(DEFENSE_CAP, 32);
}

/// The weight is the sum of the threat, the pressure and the counter-absence
/// gain; the gain fires only when the type is suspected and its countermeasure
/// is absent.
#[test]
fn the_weight_sums_the_three_terms() {
    assert_eq!(defense_weight_of(0, 0, 0, false), 0);
    assert_eq!(defense_weight_of(5, 3, 0, false), 8);
    assert_eq!(
        defense_weight_of(0, 0, 1, true),
        COUNTER_ABSENT_GAIN,
        "suspicion plus an absent countermeasure raises the weight before the threat arrives"
    );
    assert_eq!(
        defense_weight_of(5, 3, 1, false),
        8,
        "an owned countermeasure removes the gain"
    );
    assert_eq!(defense_weight_of(5, 3, 1, true), 10);
    assert_eq!(
        defense_weight_of(0, 0, 0, true),
        0,
        "no suspicion means no counter-absence gain"
    );
}

/// Every type reads only its own threat, pressure, suspicion and absence slot.
#[test]
fn the_weights_read_each_type_slot() {
    let mut state = state();
    state.threat = [1, 2, 3, 4];
    state.suspicion = [1, 0, 1, 0];

    let pressure = [10; ThreatType::COUNT];
    let absent = [true; ThreatType::COUNT];
    let weights = defense_weights(&state, &pressure, &absent);

    assert_eq!(weights, [13, 12, 15, 14]);
    assert_eq!(
        defense_weight(&state, &pressure, &absent, ThreatType::Naval),
        13
    );
    assert_eq!(
        defense_weight(&state, &pressure, &absent, ThreatType::Ground),
        15
    );
    assert_eq!(
        defense_weight_of(1, 10, 1, true),
        defense_weight(&state, &pressure, &absent, ThreatType::Naval)
    );
}

/// The terms saturate and the result is clamped to `[0, DEFENSE_CAP]`.
#[test]
fn the_weight_saturates_and_caps() {
    assert_eq!(
        defense_weight_of(i32::MAX, i32::MAX, i32::MAX, true),
        DEFENSE_CAP
    );
    assert_eq!(defense_weight_of(i32::MAX, 0, 0, false), DEFENSE_CAP);
    assert_eq!(defense_weight_of(i32::MIN, i32::MIN, 0, false), 0);
    assert_eq!(defense_weight_of(-5, -5, 1, true), 0);

    let state = ThreatConjuncture {
        threat: [i32::MAX; ThreatType::COUNT],
        suspicion: [i32::MAX; ThreatType::COUNT],
        ..ThreatConjuncture::default()
    };
    let weights = defense_weights(&state, &[i32::MAX; ThreatType::COUNT], &[true; 4]);

    assert_eq!(weights, [DEFENSE_CAP; ThreatType::COUNT]);
}

// ---------------------------------------------------------------------------
// The per-type view projections
// ---------------------------------------------------------------------------

/// The visible anchors are grouped by threat type; non-threats and mines are
/// not anchors, and a spotted anchor weighs more than a merely visible one.
#[test]
fn the_anchor_weights_are_grouped_by_threat_type() {
    let units = [
        enemy(U::Tank, Point::new(10, 10), true),
        enemy(U::Tank, Point::new(12, 10), false),
        enemy(U::Bomber, Point::new(10, 12), true),
        enemy(U::Radar, Point::new(11, 11), true),
        enemy(U::LandMine, Point::new(13, 13), true),
    ];
    let weights = per_type_threat_from_units(&units);

    assert_eq!(
        weights[ThreatType::Ground.index()],
        anchor(U::Tank, true).saturating_add(anchor(U::Tank, false))
    );
    assert_eq!(weights[ThreatType::Air.index()], anchor(U::Bomber, true));
    assert_eq!(weights[ThreatType::Naval.index()], 0);
    assert_eq!(weights[ThreatType::Infiltration.index()], 0);
}

/// The ring pressure is the visible anchor's share at the hub; the hub itself
/// receives the full weight, the edge of the reach receives nothing.
#[test]
fn the_pressure_is_the_ring_share_at_the_hub() {
    assert!(
        heuristics::reach(U::Tank) > 1,
        "the tank reach must span the test ring"
    );

    let hub = Point::new(10, 10);
    let at_hub = [enemy(U::Tank, hub, true)];
    let pressure = per_type_pressure_from_units(&at_hub, hub);

    assert_eq!(
        pressure[ThreatType::Ground.index()],
        anchor(U::Tank, true),
        "distance zero receives the full weight"
    );

    let edge = heuristics::reach(U::Tank);
    let on_edge = [enemy(U::Tank, Point::new(10 + edge, 10), true)];
    assert_eq!(
        per_type_pressure_from_units(&on_edge, hub)[ThreatType::Ground.index()],
        0,
        "the reach edge is the ring boundary"
    );

    let outside = [enemy(U::Tank, Point::new(10 + edge + 1, 10), true)];
    assert_eq!(
        per_type_pressure_from_units(&outside, hub)[ThreatType::Ground.index()],
        0,
        "outside the reach there is no pressure"
    );

    let near = [enemy(U::Tank, Point::new(11, 10), true)];
    assert_eq!(
        per_type_pressure_from_units(&near, hub)[ThreatType::Ground.index()],
        ring(U::Tank, Point::new(11, 10), hub, true)
    );
}

/// The pressure is grouped by threat type like the anchor weights.
#[test]
fn the_pressure_is_per_type() {
    let hub = Point::new(10, 10);
    let units = [
        enemy(U::Tank, Point::new(11, 10), true),
        enemy(U::Bomber, Point::new(10, 11), false),
    ];
    let pressure = per_type_pressure_from_units(&units, hub);

    assert_eq!(
        pressure[ThreatType::Ground.index()],
        ring(U::Tank, Point::new(11, 10), hub, true)
    );
    assert_eq!(
        pressure[ThreatType::Air.index()],
        ring(U::Bomber, Point::new(10, 11), hub, false)
    );
    assert_eq!(pressure[ThreatType::Naval.index()], 0);
    assert_eq!(pressure[ThreatType::Infiltration.index()], 0);
}

// ---------------------------------------------------------------------------
// The countermeasure check
// ---------------------------------------------------------------------------

/// Absence follows the §5 profile roster: no countermeasure at all counts every
/// type absent; one owning unit clears exactly the types whose roster lists it.
#[test]
fn the_countermeasure_absence_follows_the_profile_roster() {
    assert_eq!(
        countermeasure_absent_of(std::iter::empty::<U>()),
        [true; ThreatType::COUNT]
    );
    assert_eq!(
        countermeasure_absent_of([U::AntiAir]),
        [false, false, true, true],
        "an anti-air turret counters Naval and Air, not Ground or Infiltration"
    );
    assert_eq!(
        countermeasure_absent_of([U::GunTurret]),
        [false, true, false, true],
        "a gun turret counters Naval and Ground"
    );
    assert_eq!(
        countermeasure_absent_of([U::Tank, U::Infantry]),
        [true, true, false, false],
        "a tank clears Ground, an infantryman clears Infiltration"
    );
    assert_eq!(
        countermeasure_absent_of([U::Fighter]),
        [true, false, true, true],
        "a fighter clears Air"
    );
    assert_eq!(
        countermeasure_absent_of([U::Escort]),
        [false, true, true, true],
        "an escort clears Naval"
    );
    assert_eq!(
        countermeasure_absent_of([U::Infiltrator, U::Infantry]),
        [true, true, true, false],
        "own infiltrators or infantry clear Infiltration"
    );
}

/// Radar, scanners and AWACs are not ground or infiltration countermeasures.
#[test]
fn radar_is_not_a_countermeasure() {
    let absent = countermeasure_absent_of([U::Radar, U::Scanner, U::Awac]);

    assert_eq!(
        absent,
        [true; ThreatType::COUNT],
        "radar never sees infiltrators and is not a defense roster unit"
    );
}

// ---------------------------------------------------------------------------
// The dominant type
// ---------------------------------------------------------------------------

/// The dominant type is the maximum weight; ties keep the declaration order and
/// the all-zero weights resolve to the first type.
#[test]
fn the_dominant_type_breaks_ties_by_declaration_order() {
    assert_eq!(dominant(&[0, 0, 0, 0]), ThreatType::Naval);
    assert_eq!(dominant(&[9, 0, 0, 0]), ThreatType::Naval);
    assert_eq!(dominant(&[1, 2, 2, 0]), ThreatType::Air);
    assert_eq!(dominant(&[0, 1, 1, 1]), ThreatType::Air);
    assert_eq!(dominant(&[0, 0, 5, 5]), ThreatType::Ground);
    assert_eq!(dominant(&[0, 0, 0, 7]), ThreatType::Infiltration);
}

// ---------------------------------------------------------------------------
// The view fallback and the pure entry points
// ---------------------------------------------------------------------------

/// The view fallback projects the anchor threat, the ring pressure and the own
/// countermeasure check; the weights follow the §5 formula over them.
#[test]
fn the_view_projection_feeds_the_defense_weights() {
    let universe = world_with(all_land(), &[(U::Tank, Point::new(50, 50))]);
    let mut view = view_of(&universe);

    view.visible_units
        .push(enemy(U::Tank, Point::new(52, 50), true));

    let hub = heuristics::hub(&view);
    let enemy_cell = Point::new(52, 50);
    let expected_threat = anchor(U::Tank, true);
    let expected_pressure = ring(U::Tank, enemy_cell, hub, true);

    assert_eq!(hub, Point::new(50, 50));

    let threat = per_type_threat(&view);
    let pressure = per_type_pressure(&view, hub);
    let absent = countermeasure_absent(&view);

    assert_eq!(threat[ThreatType::Ground.index()], expected_threat);
    assert_eq!(pressure[ThreatType::Ground.index()], expected_pressure);
    assert_eq!(threat[ThreatType::Air.index()], 0);
    assert_eq!(pressure[ThreatType::Air.index()], 0);
    assert_eq!(
        absent,
        [true, true, false, true],
        "the own tank is a Ground countermeasure only"
    );

    let mut state = state();
    state.suspicion[ThreatType::Ground.index()] = 1;

    let weights = defense_weights_from_view(&view, &state, hub);

    assert_eq!(
        weights[ThreatType::Ground.index()],
        expected_threat
            .saturating_add(expected_pressure)
            .min(DEFENSE_CAP),
        "the ground countermeasure is owned, so no counter-absence gain"
    );
    assert_eq!(weights[ThreatType::Naval.index()], 0);
    assert_eq!(weights[ThreatType::Air.index()], 0);
    assert_eq!(weights[ThreatType::Infiltration.index()], 0);
    assert_eq!(
        dominant(&weights),
        ThreatType::Ground,
        "the one threatened type is the dominant type"
    );
}

/// The view fallback is pure: repeated calls return equal weights and leave the
/// conjuncture state untouched.
#[test]
fn the_view_projection_is_repeatable() {
    let universe = world_with(all_land(), &[(U::Tank, Point::new(50, 50))]);
    let mut view = view_of(&universe);

    view.visible_units
        .push(enemy(U::Bomber, Point::new(51, 50), false));

    let hub = heuristics::hub(&view);
    let mut state = state();
    state.suspicion[ThreatType::Air.index()] = 2;

    let before = state;
    let first = defense_weights_from_view(&view, &state, hub);
    let second = defense_weights_from_view(&view, &state, hub);

    assert_eq!(first, second);
    assert_eq!(state, before);
    assert_eq!(
        first[ThreatType::Air.index()],
        anchor(U::Bomber, false)
            .saturating_add(ring(U::Bomber, Point::new(51, 50), hub, false))
            .saturating_add(COUNTER_ABSENT_GAIN)
            .min(DEFENSE_CAP),
        "the own tank does not counter air, so the suspicion adds the absence gain"
    );
}
