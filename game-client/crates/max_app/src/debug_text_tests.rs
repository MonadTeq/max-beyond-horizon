//! `debug_text`: the flag gates the port's diagnostic lines.

use super::*;

/// `status` hides the text by default and returns it verbatim with the flag on.
#[test]
fn status_is_hidden_by_default_and_shown_with_the_flag() {
    set_enabled(false);
    assert!(!enabled());
    assert_eq!(status("LOCAL · turn 1"), "");

    set_enabled(true);
    assert!(enabled());
    assert_eq!(status("LOCAL · turn 1"), "LOCAL · turn 1");

    // Leave the process state as it was found (nextest runs one process per
    // test; `cargo test` shares the process between the tests of this module).
    set_enabled(false);
    assert_eq!(status("LOCAL · turn 1"), "");
}

/// The environment form follows `MAXBRH_TRACY`: only an explicit "on" word.
#[test]
fn env_form_reads_the_on_words() {
    for value in ["1", "true", "YES", " on ", "On"] {
        assert!(is_on(value), "{value:?} is on");
    }

    for value in ["0", "", "no", "off", "2"] {
        assert!(!is_on(value), "{value:?} is off");
    }
}
