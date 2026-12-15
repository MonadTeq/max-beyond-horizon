use super::*;

/// `dt` for one 42 ms step.
const STEP: f32 = 0.042;

#[test]
fn a_new_clock_is_settled() {
    let clock = RingExpansion::new();

    assert!(!clock.is_running());
    assert_eq!(clock.step(), None);
}

#[test]
fn the_rings_start_at_one_cell_and_grow_one_step_per_42_ms() {
    let mut clock = RingExpansion::new();
    clock.start();

    assert!(clock.is_running());
    assert_eq!(
        clock.step(),
        None,
        "before any real frame the picture is settled"
    );

    assert_eq!(
        clock.advance(STEP / 2.0),
        Some(1),
        "the first step is one cell"
    );
    assert_eq!(
        clock.advance(STEP / 2.0),
        Some(2),
        "the boundary shows the next step"
    );
    assert_eq!(clock.advance(STEP * 2.0), Some(4));
    assert_eq!(clock.advance(STEP * 8.0), Some(12));
}

#[test]
fn the_expansion_ends_after_fourteen_held_steps() {
    let mut clock = RingExpansion::new();
    clock.start();

    assert_eq!(clock.advance(STEP * 13.0), Some(14));
    assert!(clock.is_running(), "the last step is still held");

    assert_eq!(clock.advance(STEP), None, "14 × 42 ms ends the series");
    assert!(!clock.is_running());
    assert_eq!(clock.step(), None);
}

#[test]
fn dt_zero_does_not_move_the_clock() {
    let mut clock = RingExpansion::new();
    clock.start();

    assert_eq!(clock.advance(0.0), None);
    assert_eq!(clock.advance(f32::NAN), None);
    assert!(clock.is_running());

    assert_eq!(clock.advance(STEP / 2.0), Some(1));
}
