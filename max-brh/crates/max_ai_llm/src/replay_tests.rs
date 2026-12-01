//! Unit tests of the command log (replay determinism, N2, and the N10 header facts).

use max_core::enums::GameStateType;
use max_core::input::{Command, Packet06FinishedTurn};
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

use crate::replay::CommandLog;

fn world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        max_core::map::Map::new(),
        [
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
            TeamKind::None,
        ],
    );

    universe.set_game_state(GameStateType::InGame);
    universe.set_player_team(TeamId::RED);
    universe.set_active_turn_team(TeamId::RED);

    universe
}

fn finished_turn(team: TeamId) -> Command {
    Command::FinishedTurn(Packet06FinishedTurn { team })
}

#[test]
fn a_log_records_only_non_empty_batches() {
    let mut log = CommandLog::new();

    log.record(0, TeamId::RED, Vec::new());
    assert!(log.is_empty());

    log.record(0, TeamId::RED, vec![finished_turn(TeamId::RED)]);
    log.record(3, TeamId::RED, vec![finished_turn(TeamId::RED)]);

    assert_eq!(log.steps().len(), 2);
    assert_eq!(log.command_count(), 2);
    assert_eq!(log.steps()[1].tick, 3);
    assert_eq!(log.driver_version(), crate::driver::LLM_DRIVER_VERSION);
}

#[test]
fn the_header_records_the_model_of_every_slot_n11() {
    let mut log = CommandLog::new();

    log.set_model(TeamId::RED, "deepseek-chat");
    log.set_model(TeamId::GREEN, "deepseek-reasoner");

    assert_eq!(log.model(TeamId::RED), Some("deepseek-chat"));
    assert_eq!(log.model(TeamId::GREEN), Some("deepseek-reasoner"));
    assert_eq!(log.model(TeamId::BLUE), None);
    assert_eq!(log.models().len(), 2);
}

#[test]
fn the_digest_changes_with_every_field_of_the_log() {
    let base = {
        let mut log = CommandLog::new();
        log.record(0, TeamId::RED, vec![finished_turn(TeamId::RED)]);

        log
    };
    let other_tick = {
        let mut log = CommandLog::new();
        log.record(1, TeamId::RED, vec![finished_turn(TeamId::RED)]);

        log
    };
    let other_slot = {
        let mut log = CommandLog::new();
        log.record(0, TeamId::GREEN, vec![finished_turn(TeamId::GREEN)]);

        log
    };
    let mut other_model = base.clone();
    other_model.set_model(TeamId::RED, "deepseek-chat");

    assert_eq!(base.digest(), base.clone().digest(), "deterministic");
    assert_ne!(base.digest(), other_tick.digest());
    assert_ne!(base.digest(), other_slot.digest());
    assert_ne!(
        base.digest(),
        other_model.digest(),
        "the model is part of the replay header (N10)"
    );
}

#[test]
fn a_replayed_log_submits_its_commands_in_order() {
    let mut log = CommandLog::new();

    log.record(0, TeamId::RED, vec![finished_turn(TeamId::RED)]);
    log.record(1, TeamId::RED, vec![finished_turn(TeamId::RED)]);

    let mut universe = world();
    let submitted = log.replay(&mut universe);

    assert_eq!(submitted, 2);

    // The commands are applied by the ordinary tick, exactly as in the real match.
    universe.tick();

    assert!(
        universe
            .snapshot()
            .team(TeamId::RED)
            .expect("RED")
            .finished_turn
            || universe.snapshot().turn_counter() >= 1,
        "the replayed packet must reach the engine"
    );
}
