//! Category: ai
//!
//! The `evaluate_strategy` contract with a `PlayerView`-shaped mock.
//!
//! The strategic layer (`docs/ai/strategic-layer-design.md` §4/D7) does not
//! exist yet, so the real `#[tracing::instrument(name = "ai.evaluate_strategy",
//! ...)]` function cannot be called. The contract that the future function must
//! keep is pinned here: it reads only the projection, never the canonical
//! `GameState` (`PR-A-006`, `docs/qa/property-registry.md` §5.1), and it is
//! deterministic for one view.
//!
//! The mock is a test seam, not a simulation double: `max_core` stays free of
//! `mockall` (`docs/qa/test-infrastructure-design.md` §6.2 — "forbidden in
//! `max_core`"), and the real view path is exercised side by side with the mock
//! so the two cannot drift apart.

use max_core::enums::{GameStateType, PlayMode, Surface, TeamClan, UnitType};
use max_core::geo::{Point, MAP_HEIGHT, MAP_WIDTH};
use max_core::map::Map;
use max_core::observer::PlayerView;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use mockall::automock;

/// The projected surface the strategic layer is allowed to read.
///
/// The future `evaluate_strategy(view: &PlayerView)` will read these values
/// directly; the trait is the mock seam that lets the contract be asserted
/// before that function lands.
#[automock]
pub trait StrategyView {
    /// Turn counter of the slot's view.
    fn turn_counter(&self) -> i32;
    /// Number of own units in the projection.
    fn own_units(&self) -> usize;
    /// Number of visible enemy units in the projection.
    fn visible_enemies(&self) -> usize;
}

/// The planned decision (the skeleton of the future strategy pick).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlannedChoice {
    /// Visible enemies and units to fight them.
    Attack,
    /// No contact: keep building the economy.
    Expand,
}

/// The planned pure decision: a read of the view, nothing else.
pub fn planned_evaluate_strategy(view: &dyn StrategyView) -> PlannedChoice {
    if view.turn_counter() <= 0 {
        return PlannedChoice::Expand;
    }

    if view.visible_enemies() > 0 && view.own_units() > 0 {
        PlannedChoice::Attack
    } else {
        PlannedChoice::Expand
    }
}

/// The real projection adapter: zero logic, so a difference from the mock is a
/// contract difference and not an implementation detail.
struct RealView<'a>(&'a PlayerView);

impl StrategyView for RealView<'_> {
    fn turn_counter(&self) -> i32 {
        self.0.phase.turn_counter
    }

    fn own_units(&self) -> usize {
        self.0.own_units.len()
    }

    fn visible_enemies(&self) -> usize {
        self.0.visible_units.len()
    }
}

/// RED with one own tank, GREEN with one tank made visible to RED.
fn scenario() -> GameUniverse {
    let mut map = Map::new();

    for y in 0..MAP_HEIGHT {
        for x in 0..MAP_WIDTH {
            map.surface.set(x, y, Surface::LAND);
        }
    }

    let mut universe = GameUniverse::with_setup(
        map,
        [
            TeamKind::Player,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
    );
    universe.set_network_game(false);
    universe.set_game_state(GameStateType::InGame);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_active_turn_team(TeamId::RED);
    universe.set_turn_counter(3);

    for team in [TeamId::RED, TeamId::GREEN] {
        universe
            .team_mut(team)
            .unwrap_or_else(|| panic!("{team:?} slot"))
            .team_type = TeamKind::Player;
        *universe
            .team_units_mut(team)
            .unwrap_or_else(|| panic!("{team:?} economy")) = TeamUnits::with_clan(TeamClan::Random);
    }

    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("red tank");
    let enemy = universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(12, 10), 0)
        .expect("green tank");
    universe
        .unit_mut(enemy)
        .expect("green tank")
        .visible_to_team[TeamId::RED.0 as usize] = true;

    universe
}

/// The projection the future `evaluate_strategy` receives.
fn red_view(universe: &GameUniverse) -> PlayerView {
    PlayerView::fog_of_war(universe.snapshot(), TeamId::RED).expect("RED view")
}

/// `PR-A-006`: the mock contract and the real view agree on the decision.
#[test]
fn the_strategy_contract_reads_only_the_projected_view() {
    let universe = scenario();
    let view = red_view(&universe);
    let real = RealView(&view);

    let mut mock = MockStrategyView::new();
    mock.expect_turn_counter()
        .return_const(view.phase.turn_counter);
    mock.expect_own_units().return_const(view.own_units.len());
    mock.expect_visible_enemies()
        .return_const(view.visible_units.len());

    assert_eq!(
        planned_evaluate_strategy(&mock),
        planned_evaluate_strategy(&real),
        "the mock contract must reproduce the real projection's decision"
    );
    assert_eq!(
        planned_evaluate_strategy(&mock),
        PlannedChoice::Attack,
        "one visible enemy and one own unit is the attack branch"
    );
}

/// The same contract pins the no-contact branch without any game state.
#[test]
fn the_mock_contract_can_pin_the_expand_branch() {
    let mut mock = MockStrategyView::new();
    mock.expect_turn_counter().return_const(0);
    mock.expect_own_units().return_const(1usize);
    mock.expect_visible_enemies().return_const(0usize);

    assert_eq!(
        planned_evaluate_strategy(&mock),
        PlannedChoice::Expand,
        "an empty contact list is the expand branch"
    );
}
