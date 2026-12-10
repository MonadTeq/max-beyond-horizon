//! Unit tests of the network turn timer (`GameManager_SyncTurnTimer`).

use super::NetworkTurnTimer;

/// A quarter of a second per frame: four frames are one whole second, so the
/// integer countdown is exact in the tests.
const FRAME: f32 = 0.25;

#[test]
fn the_clock_starts_a_new_round_at_the_lobby_timer() {
    let mut timer = NetworkTurnTimer::new(180);

    // The first frame of a round only arms the clock.
    assert!(!timer.advance(FRAME, 0));
    assert_eq!(timer.remaining(), 180);

    for _ in 0..4 {
        assert!(!timer.advance(FRAME, 0));
    }
    assert_eq!(timer.remaining(), 179, "one second of frames");

    // The next round restarts the full turn length.
    assert!(!timer.advance(FRAME, 1));
    assert_eq!(timer.remaining(), 180);
}

#[test]
fn the_clock_expires_once_and_the_turn_closes() {
    let mut timer = NetworkTurnTimer::new(2);

    assert!(!timer.advance(FRAME, 0));
    assert_eq!(timer.remaining(), 2);

    let mut expired = 0;

    for _ in 0..16 {
        if timer.advance(FRAME, 0) {
            expired += 1;
        }
    }
    assert_eq!(expired, 1, "the end-turn request is raised once");
    assert_eq!(timer.remaining(), 0);
}

#[test]
fn a_zero_timer_never_expires() {
    let mut timer = NetworkTurnTimer::new(0);

    for _ in 0..40 {
        assert!(!timer.advance(FRAME, 0));
    }
    assert_eq!(timer.remaining(), 0, "no limit — 00:00, as in C++");
}

#[test]
fn a_human_team_turn_restarts_from_the_party_turn_time() {
    let mut timer = NetworkTurnTimer::new(90);

    // The party block is the only source of the human budget (no default 180).
    assert_eq!(timer.party_limit(), 90);

    // The first frame only arms the clock; fifteen more are 3.75 s.
    for _ in 0..16 {
        timer.advance(FRAME, 0);
    }
    assert_eq!(timer.remaining(), 87, "the clock has been running");

    timer.restart(false);
    assert_eq!(
        timer.remaining(),
        90,
        "a new human team turn gets the full time"
    );
}

#[test]
fn a_computer_team_turn_always_gets_twenty_seconds() {
    // Even `Turn Time: No Limit` does not extend the AI turn.
    let mut timer = NetworkTurnTimer::new(0);
    timer.restart(true);
    assert_eq!(timer.remaining(), 20);

    // A party with a long human timer keeps the AI at its own fixed budget.
    let mut timer = NetworkTurnTimer::new(360);
    timer.restart(true);
    assert_eq!(timer.remaining(), 20);

    // Twenty seconds of quarter-second frames expire exactly once.
    assert!(!timer.advance(FRAME, 0));
    let mut expired = 0;
    for _ in 0..80 {
        if timer.advance(FRAME, 0) {
            expired += 1;
        }
    }
    assert_eq!(expired, 1, "the AI turn close is raised once");
    assert_eq!(timer.remaining(), 0);
}
