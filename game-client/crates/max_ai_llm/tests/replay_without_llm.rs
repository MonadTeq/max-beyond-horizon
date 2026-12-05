//! Gate (e) of phase F2: a match played with an LLM replays **without the LLM** (N2).
//!
//! The LLM's output is input: once the accepted commands are recorded, feeding them into
//! the same simulation reproduces the same `snapshot_bytes`, with no driver installed and
//! no HTTP request made. The replay header also carries the model of the slot (N10/N11).

mod support;

use std::sync::Arc;

use max_ai_llm::http::TcpHttpTransport;
use max_ai_llm::{CommandLog, LlmDriver};
use max_core::team::TeamId;
use max_drivers::DriverHost;

use support::{completion, ids, install, settings, world, MockServer, Reply};

fn script(world: &max_core::universe::GameUniverse) -> Vec<Reply> {
    let ids = ids(world);

    vec![
        Reply::json(completion(&[
            ("move", &format!(r#"{{"unit":{},"to":[25,20]}}"#, ids.tank)),
            ("end_turn", "{}"),
        ])),
        Reply::json(completion(&[
            ("move", &format!(r#"{{"unit":{},"to":[21,20]}}"#, ids.tank)),
            ("end_turn", "{}"),
        ])),
        Reply::json(completion(&[("end_turn", "{}")])),
    ]
}

fn run_scripted_match() -> (support::MatchRun, CommandLog, Vec<Reply>) {
    let mut world = world();
    let replies = script(&world);
    let server = MockServer::start(replies.clone());
    let mut host = DriverHost::new();
    let driver = LlmDriver::with_transport(
        settings(&server.base_url()),
        Arc::new(TcpHttpTransport::new()),
        "llm.gate.replay",
    );

    install(&mut host, &mut world, TeamId::RED, Box::new(driver));

    let run = support::run_turns(&mut world, &mut host, TeamId::RED, 3, 200);
    let mut log = CommandLog::new();
    log.set_model(TeamId::RED, "mock-model");

    for (tick, commands) in &run.commands {
        log.record(*tick, TeamId::RED, commands.clone());
    }

    host.shutdown_all();

    (run, log, replies)
}

#[test]
fn the_recorded_commands_replay_the_same_snapshots_without_any_llm() {
    let (run, log, _) = run_scripted_match();

    assert!(
        !run.commands.is_empty(),
        "the script ordered at least one unit"
    );
    assert!(run.ticks > 0);
    assert_eq!(log.command_count(), run.commands.len());
    assert_eq!(log.model(TeamId::RED), Some("mock-model"));

    // A fresh world, no driver at all: only the recorded commands and the recorded
    // application decisions.
    let mut replay_world = world();
    let snapshots = support::replay_ticks(
        &mut replay_world,
        &[TeamId::RED],
        &run.commands,
        &run.closes,
        run.ticks,
    );

    assert_eq!(snapshots.len(), run.snapshots.len());
    assert_eq!(
        support::first_difference(&snapshots, &run.snapshots),
        None,
        "the replayed match must be byte-identical to the LLM match \
         (digest {} vs {})",
        support::snapshots_digest(&snapshots),
        support::snapshots_digest(&run.snapshots)
    );
    assert_eq!(
        replay_world.snapshot().snapshot_bytes(),
        *run.snapshots.last().expect("the run ticked"),
        "the final state is the recorded state"
    );
}

#[test]
fn the_scripted_llm_is_reproducible_run_to_run() {
    let (first, first_log, _) = run_scripted_match();
    let (second, second_log, _) = run_scripted_match();

    assert_eq!(first.ticks, second.ticks);
    assert_eq!(
        support::snapshots_digest(&first.snapshots),
        support::snapshots_digest(&second.snapshots)
    );
    assert_eq!(first_log.digest(), second_log.digest());
}

#[test]
fn a_different_command_log_does_not_replay_to_the_same_state() {
    let (run, _, _) = run_scripted_match();
    let mut altered = run.commands.clone();

    // Drop the last batch: the replay must diverge, otherwise the gate proves nothing.
    altered.pop();

    let mut replay_world = world();
    let snapshots = support::replay_ticks(
        &mut replay_world,
        &[TeamId::RED],
        &altered,
        &run.closes,
        run.ticks,
    );

    assert_ne!(
        support::snapshots_digest(&snapshots),
        support::snapshots_digest(&run.snapshots)
    );
}
