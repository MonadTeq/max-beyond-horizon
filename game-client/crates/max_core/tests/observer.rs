//! `max_core::observer::PlayerView` — the player-visible projection of the state.
//!
//! Acceptance gates of `ai-plugin-design.md` §7 (phase F1):
//!
//! * **G3** — in the `FogOfWar` projection there are no units hidden from the
//!   observing team: the hidden unit is absent from both unit lists and from the
//!   serialized view;
//! * **G5** — the unfair `Full` mode exists only under the `dev-unfair-observer`
//!   build flag: in the default build `observe(.., Full)` is rejected, with the
//!   flag it returns the whole map.
//!
//! The projection is also pinned as *read-only*: building a view does not change
//! the canonical state bytes (N2 — observation costs no CRC).

use max_core::enums::{GameStateType, PlayMode, UnitType};
use max_core::geo::Point;
use max_core::observer::{full_visibility_available, ObserveError, PlayerView, Visibility};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

/// RED (human, the observer) and GREEN (computer) with one unit each; GREEN's unit
/// sits far away and is hidden from RED.
fn world_with_hidden_enemy() -> (GameUniverse, u16) {
    let mut universe = GameUniverse::with_setup(
        max_core::map::Map::new(),
        [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_network_game(false);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_player_team(TeamId::RED);
    universe.set_game_state(GameStateType::InGame);
    universe.set_turn_counter(3);
    universe.set_rng_seed(0x5EED_0001);

    universe
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(10, 10), 0)
        .expect("red constructor");

    let hidden = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(80, 80), 0)
        .expect("green tank");

    {
        let unit = universe.unit_mut(hidden).expect("green tank");
        unit.visible_to_team = [false; 5];
        unit.spotted_by_team = [false; 5];
    }

    (universe, hidden.0)
}

/// Gate G3: the fog-of-war view of RED contains no hidden unit.
#[test]
fn the_fog_of_war_projection_has_no_hidden_units() {
    let (universe, hidden) = world_with_hidden_enemy();
    let view = PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("view");

    assert!(
        view.visible_units.iter().all(|unit| unit.id != hidden),
        "a unit hidden from RED must not appear in visible_units (gate G3)"
    );
    assert!(
        view.own_units.iter().all(|unit| unit.id != hidden),
        "a foreign unit must never be projected as the observer's own"
    );
    assert!(
        view.own_units.iter().all(|unit| unit.team == TeamId::RED),
        "own_units must contain only the observer's team"
    );

    let json = serde_json::to_string(&view).expect("the view is serializable");
    assert!(
        !json.contains(&format!("\"id\":{}", hidden)),
        "the hidden unit must not leak into the serialized view either"
    );
}

/// The same world with the frame of the hidden unit: RED's view then shows it
/// (the projection is not a blanket filter — it follows `visible_to_team`).
#[test]
fn a_unit_that_becomes_visible_appears_in_the_projection() {
    let (mut universe, hidden) = world_with_hidden_enemy();
    universe
        .unit_mut(max_core::UnitId(hidden))
        .expect("green tank")
        .visible_to_team[TeamId::RED.0 as usize] = true;

    let view = PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("view");

    assert!(view.visible_units.iter().any(|unit| unit.id == hidden));
}

/// Observation is a read: the canonical bytes before and after are equal, and the
/// view does not need a facade tick.
#[test]
fn the_projection_does_not_change_the_state() {
    let (universe, _) = world_with_hidden_enemy();
    let before = universe.snapshot().snapshot_bytes();

    let first = PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("view");
    let second = PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("view");

    assert_eq!(first, second, "the projection must be deterministic");
    assert_eq!(universe.snapshot().snapshot_bytes(), before);
}

/// A team index outside the playable four (the derelict `ALIEN` slot) is rejected.
#[test]
fn an_unknown_observer_is_rejected() {
    let (universe, _) = world_with_hidden_enemy();

    assert_eq!(
        PlayerView::observe(universe.snapshot(), TeamId::ALIEN, Visibility::FogOfWar),
        Err(ObserveError::UnknownTeam)
    );
}

/// The projection carries the phase and the economy of the observer.
#[test]
fn the_projection_carries_the_phase_and_the_own_economy() {
    let (universe, _) = world_with_hidden_enemy();
    let view = PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("view");

    assert_eq!(view.observer, TeamId::RED);
    assert_eq!(view.visibility, Visibility::FogOfWar);
    assert_eq!(view.phase.turn_counter, 3);
    assert_eq!(
        view.phase.active_turn_team,
        universe.snapshot().active_turn_team()
    );
    assert_eq!(view.map.width, max_core::geo::MAP_WIDTH);
    assert_eq!(
        view.map.surface.len(),
        max_core::geo::MAP_TILES,
        "the terrain is known everywhere, as the original draws it"
    );
    assert_eq!(view.economy.gold, universe.snapshot().team_units()[0].gold);
}

/// Gate G5, release side: without the dev flag the unfair mode does not exist.
#[cfg(not(feature = "dev-unfair-observer"))]
#[test]
fn the_full_mode_is_unavailable_without_the_dev_flag() {
    assert!(
        !full_visibility_available(),
        "the release build must not carry the unfair observation mode"
    );

    let (universe, _) = world_with_hidden_enemy();

    assert_eq!(
        PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::Full),
        Err(ObserveError::UnfairModeUnavailable),
        "Visibility::Full must be rejected in a release build (gate G5)"
    );
}

/// Gate G5, dev side (`cargo nextest -p max_core --features dev-unfair-observer`):
/// with the flag the same call returns the whole map.
#[cfg(feature = "dev-unfair-observer")]
#[test]
fn the_full_mode_sees_the_hidden_units_under_the_dev_flag() {
    assert!(full_visibility_available());

    let (universe, hidden) = world_with_hidden_enemy();
    let view = PlayerView::observe(universe.snapshot(), TeamId::RED, Visibility::Full)
        .expect("the dev flag unlocks the unfair mode");

    assert_eq!(view.visibility, Visibility::Full);
    assert!(
        view.visible_units.iter().any(|unit| unit.id == hidden),
        "the unfair mode sees every unit"
    );
}
