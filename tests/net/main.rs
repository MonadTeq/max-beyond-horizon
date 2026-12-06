//! Category: net
//!
//! Network scenarios (Ar1, `docs/qa/test-infrastructure-design.md` §3.4): the
//! `max_net` session/transport seams and the `max_app` network dispatcher.
//!
//! `PR-N-002` (`docs/qa/property-registry.md` §5.2): the barrier FSM repeats a
//! pending barrier every 3 s, gives up at 30 s and starts every counter at 1 —
//! the tracker is exercised directly, without sockets, so the gate is
//! deterministic (`barrier-flow.md` §barrier trackers).
//!
//! `PR-N-006`: the host world does not depend on the local slot — the network
//! world is generated from the common `human_teams` configuration of the lobby,
//! so two peers with different `player_team` values build the same packet-45
//! `state_checksum` (QA-CRC45-HOST-1).

use std::time::{Duration, Instant};

use max_app::net::NetworkDispatcher;
use max_app::{App, AppConfig, NewGameConfig};
use max_core::enums::PlayMode;
use max_core::{Surface, SurfaceMap, MAP_TILES};
use max_net::{BarrierAction, BarrierTiming, BarrierTracker, Packet};
use max_types::input::{Command, Packet52EndTurnBarrier};
use max_types::team::TeamId;

/// One `52` end-turn barrier packet of RED.
fn barrier(counter: u8) -> Packet {
    Packet::Command(Command::EndTurnBarrier(Packet52EndTurnBarrier {
        team: TeamId::RED,
        counter,
    }))
}

/// `PR-N-002`: retransmit at the repeat period, time out at the timeout.
#[test]
fn barrier_retransmits_every_three_seconds_and_times_out_at_thirty() {
    let start = Instant::now();
    let mut tracker = BarrierTracker::new(BarrierTiming {
        repeat: Duration::from_secs(3),
        timeout: Duration::from_secs(30),
    });
    tracker.track(barrier(1), start.into());
    assert_eq!(tracker.len(), 1, "PR-N-002: one tracked barrier");

    assert!(
        tracker
            .poll((start + Duration::from_secs(1)).into())
            .is_empty(),
        "before the repeat period the tracker stays quiet"
    );
    assert!(matches!(
        tracker
            .poll((start + Duration::from_secs(3)).into())
            .as_slice(),
        [BarrierAction::Retransmit { attempt: 1, .. }]
    ));
    assert!(matches!(
        tracker
            .poll((start + Duration::from_secs(6)).into())
            .as_slice(),
        [BarrierAction::Retransmit { attempt: 2, .. }]
    ));

    assert!(matches!(
        tracker
            .poll((start + Duration::from_secs(30)).into())
            .as_slice(),
        [BarrierAction::TimedOut { .. }]
    ));
    assert!(tracker.is_empty(), "a timed-out barrier leaves the tracker");
}

/// The tracker forgets a barrier on `clear` and never reports a stale timeout.
#[test]
fn clear_drops_the_pending_barrier() {
    let start = Instant::now();
    let mut tracker = BarrierTracker::new(BarrierTiming::default());
    tracker.track(barrier(2), start.into());
    tracker.clear();

    assert!(tracker.is_empty());
    assert!(tracker
        .poll((start + Duration::from_secs(60)).into())
        .is_empty());
}

/// `PR-N-006`: the same lobby settings built for two different local slots give
/// the same packet-45 `state_checksum` — the host world does not depend on the
/// local slot.
///
/// `NewGameConfig::human_teams` is the **common** match configuration: the own
/// slot and the peer slots are all human (`TEAM_TYPE_PLAYER`/`TEAM_TYPE_REMOTE`),
/// and only the complement is a computer slot. The world generator types the
/// human slots from that set — never from `player_team`, which is the only field
/// that differs between the peers (`remote.cpp:544-591`,
/// `game_manager.cpp:3067-3104`; QA-CRC45-HOST-1).
#[test]
fn host_world_does_not_depend_on_the_local_slot() {
    // A synthetic all-land surface: the gate drives the generator, not the assets.
    let surface = SurfaceMap::from_tiles([Surface::LAND; MAP_TILES]);

    let build = |player_team: TeamId| {
        let config = NewGameConfig {
            player_team,
            // The common lobby set: RED is human on every peer; BLUE is the
            // match's computer slot. The local slot must not re-type BLUE.
            human_teams: vec![TeamId::RED],
            ..NewGameConfig::p2_reference()
        };
        let mut app = App::<NetworkDispatcher>::new_network(
            AppConfig::default(),
            player_team,
            PlayMode::TurnBased,
        );
        app.install_world(
            &config,
            &surface,
            NetworkDispatcher::new(player_team, PlayMode::TurnBased),
        );
        let checksum = app.state_ref().state_checksum();
        let units = app.state_ref().unit_count();
        (checksum, units)
    };

    let host = build(TeamId::RED);
    let guest = build(TeamId::BLUE);

    assert_eq!(
        host.0, guest.0,
        "PR-N-006: the world must not depend on the local slot \
         (host crc45=0x{:04X}, guest crc45=0x{:04X})",
        host.0, guest.0
    );
    assert_eq!(
        host.1, guest.1,
        "PR-N-006: every peer lands the same starting units"
    );
    assert!(host.1 > 0, "the generated world has starting units");
}
