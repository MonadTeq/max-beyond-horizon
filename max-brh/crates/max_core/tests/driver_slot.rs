//! The engine seam of the modular AI: `SlotDriver` + `TurnEvent::Driver`.
//!
//! `max-brh-docs/architecture/ai-plugin-design.md` В§3.3. The gates:
//!
//! * **G1** вЂ” the default is `Builtin` for every slot: a match that never touches
//!   the map is the match of the previous port bit for bit, and the map itself is
//!   **not** part of the snapshot/CRC;
//! * an `External` slot starts **without** `Ai_BeginTurn` (no built-in tasks are
//!   created and `Ai_CheckEndTurn` never closes its turn), and reports
//!   `TurnEvent::Driver`.

use max_core::enums::{GameStateType, PlayMode, UnitType};
use max_core::game::{SlotDriver, TurnEvent};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_core::universe::GameUniverse;

fn world() -> GameUniverse {
    let mut universe = GameUniverse::with_setup(
        max_core::map::Map::new(),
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

    // One unit per team: a team without units would be "lost" and the match would
    // close on the first round instead of running the turn machine.
    universe
        .spawn_unit(UnitType::Constructor, TeamId::RED, Point::new(8, 8), 0)
        .expect("red constructor");
    universe
        .spawn_unit(UnitType::Constructor, TeamId::GREEN, Point::new(30, 30), 0)
        .expect("green constructor");

    universe
}

/// Three digests used by the gates: snapshot bytes, packet-45 checksum, replay CRC.
fn digests(universe: &GameUniverse) -> (Vec<u8>, u16, u16) {
    let state = universe.snapshot();

    (
        state.snapshot_bytes(),
        state.state_checksum(),
        state.replay_digest_crc(),
    )
}

#[test]
fn every_slot_defaults_to_the_builtin_driver() {
    let universe = world();

    for slot in 0..max_core::PLAYER_TEAM_COUNT {
        assert_eq!(
            universe.snapshot().slot_driver(TeamId(slot as u8)),
            SlotDriver::Builtin,
            "slot {slot} must default to the built-in AI (gate G1)"
        );
    }
}

#[test]
fn the_slot_map_is_not_part_of_the_snapshot() {
    // Gate G1 in its strongest form: assigning a driver changes nothing the
    // simulation digests see. The map is match configuration (like the seed), not
    // state (`ai-plugin-design.md` В§3.3 item 1).
    let mut universe = world();
    let before = digests(&universe);

    universe.set_slot_driver(TeamId::RED, SlotDriver::External);
    assert_eq!(
        universe.snapshot().slot_driver(TeamId::RED),
        SlotDriver::External
    );

    assert_eq!(
        digests(&universe),
        before,
        "the slot-driver map must not enter snapshot_bytes/CRC"
    );
}

#[test]
fn an_external_slot_reports_driver_instead_of_computer() {
    let mut universe = world();
    universe.set_slot_driver(TeamId::RED, SlotDriver::External);
    universe.begin_round();

    assert_eq!(
        universe.next_team(),
        TurnEvent::Driver(TeamId::RED),
        "an external slot must report TurnEvent::Driver"
    );
    assert_eq!(universe.snapshot().active_turn_team(), TeamId::RED);
}

#[test]
fn a_builtin_slot_still_reports_computer() {
    // The control of the test above: the very same world without the assignment
    // takes the unchanged branch of `start_team`.
    let mut universe = world();
    universe.begin_round();

    assert_eq!(universe.next_team(), TurnEvent::Computer(TeamId::RED));
}

#[test]
fn an_external_slot_creates_no_builtin_ai_tasks_and_keeps_its_turn_open() {
    // `AiPlayer::CheckEndTurn` would otherwise run `Ai_BeginTurn` for a slot that
    // never began one (`need_init`), i.e. the port's own AI would take the driver's
    // turn over on the first tick. The engine must skip the slot entirely.
    let mut universe = world();
    universe.set_slot_driver(TeamId::RED, SlotDriver::External);
    universe.begin_round();
    assert_eq!(universe.next_team(), TurnEvent::Driver(TeamId::RED));

    for _ in 0..40 {
        universe.tick();
    }

    let state = universe.snapshot();
    let player = &state.ai().players[TeamId::RED.0 as usize];

    assert!(
        state.ai().task_manager.tasks().is_empty(),
        "no built-in AI task may be created for a driver's slot"
    );
    assert_eq!(
        player.end_turn_retry_counter, 0,
        "Ai_CheckEndTurn must not tick the counter of a driver's slot"
    );
    assert!(
        !state.teams()[TeamId::RED.0 as usize].finished_turn,
        "the driver closes its turn through the host, not through Ai_CheckEndTurn"
    );
}

#[test]
fn a_match_that_assigns_builtin_explicitly_is_bit_identical_to_the_default() {
    let plain = world();

    let mut explicit = world();
    for slot in 0..max_core::PLAYER_TEAM_COUNT {
        explicit.set_slot_driver(TeamId(slot as u8), SlotDriver::Builtin);
    }

    assert_eq!(
        digests(&explicit),
        digests(&plain),
        "an explicit Builtin assignment must be the default behaviour (gate G1)"
    );
}

#[test]
fn a_driver_turn_advances_the_same_way_through_the_facade() {
    // The turn close of a driver-led slot goes through the ordinary local-machine
    // entry (`end_local_turn`), so the machine reaches the next team exactly as it
    // does after a computer turn.
    let mut universe = world();
    universe.set_slot_driver(TeamId::RED, SlotDriver::External);
    universe.begin_round();
    assert_eq!(universe.next_team(), TurnEvent::Driver(TeamId::RED));

    let mut stream = universe.subscribe();
    let _ = universe.end_local_turn(TeamId::RED);

    let over = stream.drain(&mut universe).into_iter().any(|event| {
        matches!(
            event,
            max_core::universe::GameEvent::Turn(notice)
                if notice.event == TurnEvent::Human(TeamId::GREEN)
        )
    });

    assert!(over, "the machine must reach the next playing team");
    assert_eq!(universe.snapshot().active_turn_team(), TeamId::GREEN);
}

/// The `BuiltinForTurn` fallback (`ai-plugin-design.md` §4.5): the turn of an
/// external slot is handed to the port's own AI, which must be able to run **and**
/// close it — and only for that turn.
#[test]
fn a_builtin_fallback_lets_the_ai_play_and_close_the_turn() {
    let mut universe = world();
    universe.set_slot_driver(TeamId::RED, SlotDriver::External);
    universe.begin_round();
    assert_eq!(universe.next_team(), TurnEvent::Driver(TeamId::RED));

    assert!(
        universe.begin_builtin_fallback(TeamId::RED),
        "an external slot accepts the fallback"
    );
    assert!(universe.snapshot().builtin_drives_turn(TeamId::RED));

    for _ in 0..12 {
        universe.tick();
    }

    assert!(
        universe.snapshot().ai().players[TeamId::RED.0 as usize].end_turn_retry_counter > 0,
        "Ai_CheckEndTurn must now run for the slot of the fallback turn"
    );

    // The turn close ends the fallback: the next turn belongs to the driver again.
    let _ = universe.end_local_turn(TeamId::RED);
    assert!(
        !universe.snapshot().builtin_drives_turn(TeamId::RED),
        "the BuiltinForTurn fallback covers exactly one turn"
    );
    assert_eq!(
        universe.snapshot().slot_driver(TeamId::RED),
        SlotDriver::External,
        "the slot stays the driver's for the following turns"
    );
}

#[test]
fn a_builtin_slot_has_nothing_to_hand_over() {
    let mut universe = world();
    universe.begin_round();

    assert!(!universe.begin_builtin_fallback(TeamId::RED));
    assert!(universe.snapshot().builtin_drives_turn(TeamId::RED));
}
