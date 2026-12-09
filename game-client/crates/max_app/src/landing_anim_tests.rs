use super::*;

#[test]
fn the_series_walks_four_to_sixty_four_at_forty_eight_milliseconds() {
    let mut anim = LandingAnimation::new();

    assert_eq!(anim.advance(1.0 / 60.0), None, "not started: no zoom step");

    anim.start();
    assert!(anim.is_running());

    // 48 ms per level: the frame at the boundary already shows the next one.
    assert_eq!(anim.advance(0.016), Some(4));
    assert_eq!(anim.advance(0.032), Some(8));
    assert_eq!(anim.advance(0.048), Some(16));
    assert_eq!(anim.advance(0.048), Some(32));
    assert_eq!(anim.advance(0.048), Some(64));
    assert!(!anim.is_running(), "the last level ends the series");
    assert_eq!(anim.advance(0.048), None, "the series does not restart");
}

#[test]
fn a_zero_frame_time_never_moves_the_camera() {
    let mut anim = LandingAnimation::new();
    anim.start();

    assert_eq!(anim.advance(0.0), None, "QA/golden frames stay static");
    assert!(anim.is_running(), "the clock did not advance");

    anim.reset();
    assert!(!anim.is_running());
    assert_eq!(anim.advance(0.048), None, "a reset series does not resume");
}
