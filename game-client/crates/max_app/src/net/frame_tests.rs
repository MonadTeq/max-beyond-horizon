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

/// A slow frame restarts the cadence from now: no catch-up burst follows it.
#[tokio::test(start_paused = true)]
async fn a_late_frame_restarts_the_cadence() {
    let period = Duration::from_millis(16);
    let mut clock = FrameClock::new(period);

    clock.advance();
    tokio::time::sleep(Duration::from_millis(100)).await;

    let now = tokio::time::Instant::now();
    clock.advance();

    assert_eq!(
        clock.deadline(),
        now + period,
        "the next frame is one period after the overrun, not an immediate burst"
    );
}
