//! Category: ai
//!
//! The strategic layer of the driver AI (`docs/ai/`).
//!
//! The tests pin the canon of `docs/ai/strategic-layer-design.md` (D1–D14) and
//! `docs/ai/strategy-triggers.md` against the real projection path:
//!
//! * `PR-A-007` — the utility scores of the ten oracle strategies from a visible map;
//! * `PR-A-008` — the starting strategy follows the match difficulty until the first
//!   due(N);
//! * `PR-A-009` — the `N = 10` cadence and the 10…40 window;
//! * `PR-A-010` — the hysteresis (`X` = +2, `Y` = 3, cooldown 10, the initial pick
//!   exempt) and `strategy_age_ticks`;
//! * `PR-A-011` — the event queue is drained at the nearest `TurnStart`, coalesced;
//! * `PR-A-012` — the narrow R3 override (S1 divergence, never `Defensive`);
//! * `PR-A-016` — the canonical HUD log lines.

use max_core::enums::{GameStateType, Opponent};
use max_core::observer::{AiVisibleEvent, AiVisibleEventKind};
use max_core::team::TeamId;
use max_core::unit::UnitId;
use max_core::{Point, UnitType};

use max_drivers::strategy::{
    apply_directive, choose, due, evaluation_request, score_strategies, starting_strategy, tick,
    Strategy, StrategyScores, StrategySettings, StrategyTrigger, OVERRIDE_LINE,
};

use crate::support::{
    at_turn, auto_settings, blackboard, islands_universe, land_universe, mid_turn, observe, spawn,
    view,
};

/// A significant event the journal can carry without a producer (the layer reads the
/// journal facts, not their source).
fn spotted_event(seq: u64, unit: u16, unit_type: UnitType) -> AiVisibleEvent {
    AiVisibleEvent::EnemySpotted {
        seq,
        unit: UnitId(unit),
        unit_type,
        team: TeamId::GREEN,
        grid: Point::new(30, 30),
        hits: None,
        order: None,
    }
}

/// `PR-A-007`: the ten utility scores follow the oracle's geography and the
/// difficulty gates (`aiplayer.cpp:3765-3880`).
#[test]
fn pr_a_007_the_ten_strategies_are_scored_from_the_visible_map() {
    // One large continent: count = 1, close = 0, isolated = 0; the default difficulty
    // is Average, so the single-continent force sets TankHorde to 1.
    let mut universe = land_universe();
    let mut board = blackboard(7);

    at_turn(&mut universe, 5);
    observe(&mut board, &view(&universe));

    let scores = score_strategies(&board);

    assert_eq!(scores.score(Strategy::Missiles), 1);
    assert_eq!(scores.score(Strategy::Defensive), 1);
    assert_eq!(
        scores.score(Strategy::FastAttack),
        2,
        "count − close (1) + the rule 8 huge-land bonus"
    );
    assert_eq!(
        scores.score(Strategy::CombinedArms),
        3,
        "2 × (count − close) (2) + the rule 8 huge-land bonus"
    );
    assert_eq!(scores.score(Strategy::Air), 0);
    assert_eq!(scores.score(Strategy::Sea), 0);
    assert_eq!(
        scores.score(Strategy::ScoutHorde),
        0,
        "the TankHorde force suppresses ScoutHorde"
    );
    assert_eq!(
        scores.score(Strategy::TankHorde),
        1,
        "the Average force sets exactly 1 on a single viable continent"
    );
    assert_eq!(scores.score(Strategy::Espionage), 0);
    assert_eq!(scores.positive().count(), 5);

    // The own units no longer feed TankHorde: the score is the difficulty force, not
    // the CG-4 own-composition proxy.
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(20, 20),
    );
    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(21, 20),
    );
    observe(&mut board, &view(&universe));

    let scores = score_strategies(&board);

    assert_eq!(scores.score(Strategy::TankHorde), 1);

    // The CG-2 census nudge: a visible enemy fighter pushes Air/CombinedArms up and
    // Missiles down (A3 §3).
    let fighter = spawn(
        &mut universe,
        UnitType::Fighter,
        TeamId::GREEN,
        Point::new(30, 30),
    );
    crate::support::show_to_red(&mut universe, fighter, false);
    observe(&mut board, &view(&universe));

    let scores = score_strategies(&board);

    assert_eq!(
        scores.score(Strategy::Air),
        1,
        "the census feeds the air score"
    );
    assert!(
        scores.score(Strategy::CombinedArms) > 2,
        "enemy air keeps the combined-arms screen"
    );
    assert_eq!(
        scores.score(Strategy::Missiles),
        0,
        "air outranges crawlers"
    );

    // The census is time-decayed, not forgotten: the fighter leaves the fog inside the
    // freshness window, so the air pressure stays (CG-2, one evaluation window).
    crate::support::hide_from_red(&mut universe, fighter);
    at_turn(&mut universe, 9);
    observe(&mut board, &view(&universe));

    let scores = score_strategies(&board);

    assert_eq!(scores.score(Strategy::Air), 1, "the raw score holds");

    // Beyond the window the stale sighting stops counting.
    at_turn(&mut universe, 25);
    observe(&mut board, &view(&universe));

    let scores = score_strategies(&board);

    assert_eq!(scores.score(Strategy::Air), 0, "the census decays");
}

/// `PR-A-007` (continued): two isolated islands flip the geography half — Air and Sea
/// lead, the land-only postures fall to zero.
#[test]
fn pr_a_007_two_isolated_islands_favour_air_and_sea() {
    let mut universe = islands_universe();
    let mut board = blackboard(9);

    at_turn(&mut universe, 5);
    observe(&mut board, &view(&universe));

    let scores = score_strategies(&board);

    assert_eq!(scores.score(Strategy::Missiles), 2);
    assert_eq!(scores.score(Strategy::Defensive), 2);
    assert_eq!(
        scores.score(Strategy::Air),
        5,
        "2 × close (4) + the rule 4 small-continent bonus (1)"
    );
    assert_eq!(
        scores.score(Strategy::Sea),
        8,
        "2 × isolated (4) + the rule 2 water bonus (4)"
    );
    assert_eq!(scores.score(Strategy::FastAttack), 0);
    assert_eq!(scores.score(Strategy::CombinedArms), 0);
    assert_eq!(scores.score(Strategy::ScoutHorde), 1, "isolated > 0");
}

/// `PR-A-008`: at `MatchStart` the layer writes the **difficulty-gated analysis** as
/// its starting strategy, never a settings token or the clan mapping, and that start
/// has priority until the first due(N).
#[test]
fn pr_a_008_the_starting_strategy_follows_the_difficulty() {
    let mut universe = land_universe();
    let mut settings = auto_settings();
    // One viable continent + Expert forces TankHorde to 6 (`aiplayer.cpp:3786-3804`).
    settings.opponent = Opponent::Expert;
    let mut board = blackboard(11);

    // The Chosen clan would resolve to Air under the old clan rule; the difficulty
    // must win.
    universe.set_game_state(GameStateType::GameSetup);
    universe.set_turn_counter(0);
    universe.team_mut(TeamId::RED).expect("RED slot").team_clan =
        max_core::enums::TeamClan::TheChosen;

    observe(&mut board, &view(&universe));

    assert!(due(&board, &settings), "MatchStart always evaluates");

    let decision = tick(&mut board, &settings).expect("the MatchStart pass runs");

    assert_eq!(decision.trigger, StrategyTrigger::MatchStart);
    assert_eq!(decision.strategy, Strategy::TankHorde);
    assert_eq!(
        decision.scores,
        StrategyScores::ZERO,
        "MatchStart writes the baseline, not a score"
    );
    assert_eq!(
        starting_strategy(&board, &settings),
        Strategy::TankHorde,
        "the difficulty analysis is the baseline, not the clan"
    );

    // Before the window the regular cadence does not run.
    at_turn(&mut universe, 5);
    observe(&mut board, &view(&universe));

    assert!(!due(&board, &settings), "turn 5 is outside the window");

    // The first due(N) re-evaluates with scores; the baseline still holds the field
    // through the hysteresis until a challenger clears Y.
    at_turn(&mut universe, 10);
    observe(&mut board, &view(&universe));

    assert!(due(&board, &settings), "turn 10 is the first cadence pass");

    let decision = tick(&mut board, &settings).expect("the turn-10 pass runs");

    assert_eq!(decision.trigger, StrategyTrigger::TurnStart { n: 10 });
    assert_eq!(decision.turn, 10);
    assert!(decision.scores.total() > 0, "re-evaluation is score-driven");
}

/// `PR-A-009`: the regular trigger is every `N = 10` turns inside the 10…40 window.
#[test]
fn pr_a_009_the_cadence_is_every_ten_turns_inside_the_window() {
    let mut universe = land_universe();
    let settings = auto_settings();
    let mut board = blackboard(13);

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));
    tick(&mut board, &settings).expect("MatchStart");

    for turn in 2..=9 {
        at_turn(&mut universe, turn);
        observe(&mut board, &view(&universe));

        assert!(!due(&board, &settings), "turn {turn} is before the window");
    }

    for turn in [10, 20, 30, 40] {
        at_turn(&mut universe, turn);
        observe(&mut board, &view(&universe));

        assert!(due(&board, &settings), "turn {turn} is a cadence boundary");
        tick(&mut board, &settings).expect("cadence pass");
    }

    // Between the boundaries nothing is due without an event.
    for turn in [11, 15, 19, 21, 39] {
        at_turn(&mut universe, turn);
        observe(&mut board, &view(&universe));

        assert!(!due(&board, &settings), "turn {turn} is off-cadence");
    }

    // After the window the layer stops evaluating.
    at_turn(&mut universe, 50);
    observe(&mut board, &view(&universe));

    assert!(!due(&board, &settings), "turn 50 is past the window");
}

/// `PR-A-010`: the hysteresis — X = +2, the switch needs Y = 3, the cooldown is 10
/// turns and the initial pick is exempt.
#[test]
fn pr_a_010_the_hysteresis_requires_three_points_and_the_cooldown() {
    let mut universe = land_universe();
    let settings = auto_settings();
    let mut board = blackboard(17);

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));
    apply_directive(&mut board, Strategy::CombinedArms);

    assert_eq!(board.strategy_age_ticks(), 0);

    let mut scores = StrategyScores::ZERO;

    scores.set(Strategy::CombinedArms, 5);
    scores.set(Strategy::TankHorde, 7);

    // A lead of 2 < X + 1: the incumbent keeps the field.
    assert_eq!(
        choose(&board, &scores, Strategy::TankHorde, &settings, false),
        Strategy::CombinedArms
    );

    // A lead of 3 = X + 1: a switch, and the initial pick is exempt from the cooldown.
    scores.set(Strategy::TankHorde, 8);

    assert_eq!(
        choose(&board, &scores, Strategy::TankHorde, &settings, false),
        Strategy::TankHorde
    );

    apply_directive(&mut board, Strategy::TankHorde);

    // The cooldown: a challenger inside 10 turns of the switch does not replace it.
    at_turn(&mut universe, 5);
    observe(&mut board, &view(&universe));

    assert_eq!(board.strategy_age_ticks(), 4);

    let mut scores = StrategyScores::ZERO;

    scores.set(Strategy::TankHorde, 5);
    scores.set(Strategy::Air, 9);

    assert_eq!(
        choose(&board, &scores, Strategy::Air, &settings, false),
        Strategy::TankHorde,
        "the cooldown blocks the switch at age 4"
    );

    // One full window after the switch the challenger may take over.
    at_turn(&mut universe, 11);
    observe(&mut board, &view(&universe));

    assert_eq!(board.strategy_age_ticks(), 10);
    assert_eq!(
        choose(&board, &scores, Strategy::Air, &settings, false),
        Strategy::Air
    );
}

/// `PR-A-011`: an event never runs the evaluator itself — it queues one pass at the
/// nearest `TurnStart`, and several events coalesce into that pass.
#[test]
fn pr_a_011_events_queue_one_coalesced_pass_at_the_next_turn_start() {
    let mut universe = land_universe();
    let settings = auto_settings();
    let mut board = blackboard(19);

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));
    tick(&mut board, &settings).expect("MatchStart");

    // Mid-turn an event arrives: no evaluation runs outside `TurnStart`.
    mid_turn(&mut universe, 12);
    observe(&mut board, &view(&universe));
    board.push_event(spotted_event(board.seq(), 40, UnitType::Tank));

    assert!(!due(&board, &settings), "the pass waits for TurnStart");

    // The slot's TurnStart of the same turn drains the queue.
    at_turn(&mut universe, 12);
    observe(&mut board, &view(&universe));

    let request = evaluation_request(&board, &settings).expect("the queue makes it due");

    assert_eq!(
        request.trigger,
        StrategyTrigger::Event {
            kind: AiVisibleEventKind::EnemySpotted
        }
    );

    let decision = tick(&mut board, &settings).expect("the queued pass runs");

    assert_eq!(
        decision.trigger,
        StrategyTrigger::Event {
            kind: AiVisibleEventKind::EnemySpotted
        }
    );
    assert!(!due(&board, &settings), "at most one pass per turn");

    // Two events between two turns coalesce; the latest kind is recorded.
    at_turn(&mut universe, 13);
    observe(&mut board, &view(&universe));
    board.push_event(AiVisibleEvent::Production {
        seq: board.seq(),
        spawned: UnitId(70),
        unit_type: UnitType::Tank,
        builder: None,
        kind: max_core::production::ProductionEventKind::Spawned,
    });
    board.push_event(AiVisibleEvent::Research {
        seq: board.seq(),
        topic: max_core::enums::ResearchTopic::Attack,
        level: 1,
    });

    let decision = tick(&mut board, &settings).expect("one coalesced pass");

    assert_eq!(
        decision.trigger,
        StrategyTrigger::Event {
            kind: AiVisibleEventKind::Research
        },
        "the pass records the latest significant kind"
    );
}

/// `PR-A-012`: the R3 override is narrow — S1 divergence only, never for `Defensive`,
/// and it fires inside the cooldown.
#[test]
fn pr_a_012_the_override_fires_only_on_s1_divergence_and_never_for_defensive() {
    let mut universe = land_universe();
    let settings = StrategySettings::from_settings(
        "{\"strategic\":{\"enabled\":true,\"n\":10,\"min_stable_turns\":20}}",
    );

    // A non-defensive incumbent without its signature production diverges.
    let mut board = blackboard(23);

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));
    tick(&mut board, &settings).expect("MatchStart writes the goal-biased baseline");
    assert_eq!(
        board.current_strategy().map(|directive| directive.strategy),
        Some(Strategy::TankHorde),
        "the Duration goal bias lifts TankHorde over the goal-less CombinedArms start"
    );

    at_turn(&mut universe, 11);
    observe(&mut board, &view(&universe));

    let request = evaluation_request(&board, &settings).expect("S1 forces the pass");

    assert!(request.overridden, "the S1 divergence is the override");
    assert!(
        board.strategy_age_ticks() < settings.min_stable_turns,
        "the override fires inside the cooldown"
    );

    let decision = tick(&mut board, &settings).expect("the override pass runs");

    assert!(decision.overridden);
    assert!(
        board
            .strategy_log()
            .iter()
            .any(|line| line == OVERRIDE_LINE),
        "the canonical override line is logged: {:?}",
        board.strategy_log()
    );

    // The turtle is exempt: `Defensive` does not promise fast production.
    let mut board = blackboard(29);

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));
    apply_directive(&mut board, Strategy::Defensive);

    at_turn(&mut universe, 11);
    observe(&mut board, &view(&universe));

    assert!(!max_drivers::strategy::s1_divergence(&board, &settings));

    // With the signature type on the field there is no divergence either.
    let mut universe = land_universe();
    let mut board = blackboard(31);

    spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(20, 20),
    );
    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));
    apply_directive(&mut board, Strategy::CombinedArms);

    at_turn(&mut universe, 11);
    observe(&mut board, &view(&universe));

    assert!(!max_drivers::strategy::s1_divergence(&board, &settings));
}

/// `PR-A-016`: every switch is a canonical HUD line (`Strategy changed: …`).
#[test]
fn pr_a_016_a_switch_writes_the_canonical_hud_line() {
    let mut universe = islands_universe();
    let settings = auto_settings();
    let mut board = blackboard(37);

    at_turn(&mut universe, 1);
    observe(&mut board, &view(&universe));
    tick(&mut board, &settings).expect("MatchStart writes the difficulty baseline");

    assert!(
        board.strategy_log().is_empty(),
        "the baseline pick is not a switch"
    );
    assert_eq!(
        board.current_strategy().map(|directive| directive.strategy),
        Some(Strategy::Sea),
        "the wet two-island map makes Sea the strongest difficulty baseline"
    );

    // A forced losing incumbent, so the scored cadence pass exercises the switch line:
    // the baseline itself cannot differ from the turn-20 best on this static map.
    apply_directive(&mut board, Strategy::CombinedArms);

    at_turn(&mut universe, 20);
    observe(&mut board, &view(&universe));

    let decision = tick(&mut board, &settings).expect("the turn-20 pass");

    assert_eq!(
        decision.strategy,
        Strategy::Sea,
        "the water map lifts Sea above Air (8 vs 5)"
    );

    let line = board
        .strategy_log()
        .back()
        .expect("the switch is logged")
        .clone();
    let expected =
        max_drivers::strategy::switch_line(Strategy::CombinedArms, Strategy::Sea, 8, 0, 19);

    assert_eq!(line, expected);
    assert!(line.starts_with("Strategy changed: "));
    assert!(line.contains("(score 8.0 vs 0.0, age 19)"));

    // The trees read the directive: the profile is the one of the chosen strategy.
    let directive = board.current_strategy().expect("the directive is written");

    assert_eq!(directive.profile.strategy, max_core::enums::AiStrategy::Sea);
    assert_eq!(
        board.last_evaluation().map(|decision| decision.turn),
        Some(20)
    );
}
