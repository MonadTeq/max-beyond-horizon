//! Category: net
//!
//! Network scenarios (Ar1, `docs/qa/test-infrastructure-design.md` §3.4): the
//! `max_net` session/transport seams and the `max_app` network dispatcher.
//!
//! `PR-N-002` (`docs/qa/property-registry.md` §5.2): the barrier FSM repeats a
//! pending barrier every 3 s, gives up at 30 s and starts every counter at 1 —
//! the tracker is exercised directly, without sockets, so the gate is
//! deterministic (`barrier-flow.md` §barrier trackers).

use std::time::{Duration, Instant};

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
