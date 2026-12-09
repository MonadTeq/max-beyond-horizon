//! Unit tests of the windowed-session frame clock ([`FrameClock`]).
//!
//! The clock is driven with the paused tokio clock (`start_paused`): the test
//! controls the instants, so the cadence arithmetic is checked without sleeping.

use std::time::Duration;

use super::{FrameClock, FRAME_INTERVAL};

/// The session frame is the 60 Hz simulation frame of the oracle.
#[test]
fn the_frame_interval_is_the_sixty_hertz_frame() {
    let fps = 1e9 / FRAME_INTERVAL.as_nanos() as f64;

    assert!(
        (fps - 60.0).abs() < 0.01,
        "the windowed session draws at 60 Hz, got {fps} fps"
    );
}

/// A frame that is drawn on time keeps the cadence; the first frame is due at once.
#[tokio::test(start_paused = true)]
async fn the_deadline_keeps_the_cadence() {
    let period = Duration::from_millis(16);
    let mut clock = FrameClock::new(period);
    let start = tokio::time::Instant::now();

    assert_eq!(
        clock.deadline(),
        start,
        "the first frame is due immediately"
    );

    clock.advance();
    assert_eq!(clock.deadline(), start + period);

    clock.advance();
    assert_eq!(
        clock.deadline(),
        start + 2 * period,
        "an on-time frame keeps the exact cadence"
    );
}

/// A late frame starts the next one immediately: the overrun is not padded with
/// a whole extra period, and no catch-up burst follows either.
#[tokio::test(start_paused = true)]
async fn a_late_frame_starts_the_next_one_at_once() {
    let period = Duration::from_millis(16);
    let mut clock = FrameClock::new(period);

    clock.advance();
    tokio::time::sleep(Duration::from_millis(100)).await;

    let now = tokio::time::Instant::now();
    clock.advance();

    assert_eq!(
        clock.deadline(),
        now,
        "a late frame is followed by an immediate frame, not by `now + period`"
    );
}

/// A slow path that overruns its period every frame runs at its own work rate:
/// the period equals the work instead of `work + period`.
#[tokio::test(start_paused = true)]
async fn a_persistent_overrun_paces_the_frames_by_their_work() {
    let period = Duration::from_millis(16);
    let mut clock = FrameClock::new(period);
    let start = tokio::time::Instant::now();

    for _ in 0..4 {
        clock.advance();
        // The frame itself takes longer than the period.
        tokio::time::sleep(Duration::from_millis(28)).await;
    }

    let now = tokio::time::Instant::now();

    assert_eq!(
        now,
        start + Duration::from_millis(112),
        "four 28 ms frames take 112 ms, not 112 ms plus four periods"
    );
    assert!(
        clock.deadline() <= now,
        "with work > period the next frame is always due immediately"
    );

    // As soon as the frames fit into the period again the cadence returns.
    tokio::time::sleep(Duration::from_millis(2)).await;
    clock.advance();
    tokio::time::sleep(Duration::from_millis(2)).await;
    clock.advance();
    assert!(
        clock.deadline() > tokio::time::Instant::now(),
        "a frame below the period restores the deadline cadence"
    );
}
