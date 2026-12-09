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
