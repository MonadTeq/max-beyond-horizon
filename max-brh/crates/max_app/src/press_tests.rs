use super::*;

fn rect() -> PixelRect {
    PixelRect::new(10, 20, 100, 20)
}

fn other() -> PixelRect {
    PixelRect::new(200, 20, 100, 20)
}

#[test]
fn a_held_press_stays_visible_and_matches_only_its_button() {
    arm(15, 25);

    assert_eq!(point(), Some((15, 25)));
    assert!(pressed(rect()));
    assert!(!pressed(other()));

    // Held: drawing frames does not end the press.
    for _ in 0..100 {
        advance();
    }
    assert!(pressed(rect()));

    release(15, 25);
    // `button.c:670-760`: the release restores the `*U` picture immediately; only
    // the one-event activation window remains.
    assert!(!pressed(rect()), "the release must show the up picture");
    assert!(
        released_in(rect()),
        "the release is over the pressed button"
    );

    for _ in 0..RELEASE_FRAMES {
        advance();
    }
    assert!(!pressed(rect()));
    assert!(!released_in(rect()), "the activation window is over");
}

/// `button.c:478-503`: dragging the pointer off a held button restores the `*U`
/// picture, and the release over the same button activates only after coming back.
#[test]
fn dragging_off_a_held_button_releases_its_picture() {
    arm(15, 25);
    assert!(pressed(rect()));

    track(250, 25);
    assert!(
        !pressed(rect()),
        "the picture must go up outside the button"
    );
    assert!(
        !pressed(other()),
        "a button the press started outside stays up"
    );

    // Back over the pressed control: `button.c:508-531` draws `*D` again.
    track(20, 25);
    assert!(pressed(rect()));

    // A release outside the pressed button is not an activation.
    track(250, 25);
    release(250, 25);
    assert!(!released_in(rect()));
    assert!(!released_in(other()), "the press began outside this button");
}

/// The activation predicate: release over the pressed control only.
#[test]
fn only_a_release_over_the_pressed_button_activates_it() {
    arm(50, 30);
    assert!(started_in(rect()));
    assert!(!started_in(other()));

    release(60, 30);
    assert!(
        released_in(rect()),
        "release inside the pressed button activates"
    );
    assert!(!released_in(other()));

    // A release without a preceding press is not an activation.
    for _ in 0..RELEASE_FRAMES {
        advance();
    }
    release(50, 30);
    assert!(!released_in(rect()));
}

#[test]
fn a_second_press_moves_the_feedback() {
    arm(15, 25);
    arm(250, 25);

    assert!(!pressed(rect()));
    assert!(pressed(other()));

    release(250, 25);
    for _ in 0..RELEASE_FRAMES {
        advance();
    }
    assert_eq!(point(), None);
}

/// [`held`] is the physical button state: a drag needs it while the release window
/// (`released_in`) is still open for the event that ended the press.
#[test]
fn held_ends_with_the_release_not_with_the_activation_window() {
    assert!(!held(), "no press yet");

    arm(15, 25);
    assert!(held());

    // Moving the pointer keeps the button held.
    track(15, 25);
    for _ in 0..100 {
        advance();
    }
    assert!(held(), "a held button is not released by drawing frames");

    // The release ends the hold at once, while the activation window still reports
    // the press: a drag stops, the button action of the same event still runs.
    release(15, 25);
    assert!(!held(), "the release ends the hold at once");
    assert!(released_in(rect()), "the activation window is intact");
    assert!(started_in(rect()));

    advance();
    assert!(!held());

    // A release without a press must not fabricate a hold.
    release(15, 25);
    assert!(!held(), "a release without a press does not start a hold");
}
