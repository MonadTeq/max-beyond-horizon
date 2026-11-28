//! Unit tests of the Tracy wrappers: the no-op contract of `profile-tracy`.
//!
//! The property under test (`max-brh-docs/development/test-organization.md`,
//! D1/D8): a profiling wrapper is observation only. Without the feature it must
//! compile to nothing (no clock, no socket, no state), and with the feature the
//! client must stay idle until the run asks for it — a unit test never starts
//! the profiler.

use super::*;

/// The feature flag and the compiled-in instrumentation agree.
///
/// This is the compile-time gate: a default build must report `false`, so
/// `--tracy` can print "not built with profile-tracy" instead of failing, and a
/// `profile-tracy` build must report `true`, otherwise the flag would silently
/// produce an empty trace.
#[test]
fn is_compiled_follows_the_feature() {
    assert_eq!(
        is_compiled(),
        cfg!(feature = "profile-tracy"),
        "is_compiled() must mirror the compiled feature: otherwise --tracy is either \
         silently ignored (feature on) or rejected (feature off)"
    );
}

/// The client does not run unless [`start`] was called.
///
/// A default run (no `--tracy`) must not open the Tracy listen socket, and a
/// unit test must never do it either: `is_connected` stays `false` because
/// nothing in this process started the client.
#[test]
fn the_client_is_idle_until_started() {
    assert!(
        !is_connected(),
        "no client was started in this test binary: is_connected() must be false"
    );
}

/// A zone and a frame mark are observation only: the measured code keeps its
/// value, including across an early return.
///
/// This is the "the profile does not change behavior" rule at the smallest
/// scale (the full gate is `snapshot_bytes`/CRC equality in the integration
/// tests): opening a zone must not touch the data of the region it wraps.
#[test]
fn a_zone_does_not_change_the_wrapped_code() {
    fn tick(counter: &mut i32) -> i32 {
        tracy_zone!("tracy_tests::tick");

        *counter += 1;

        if *counter > 1 {
            // The guard closes on the early return, exactly as on normal exit.
            return *counter;
        }

        *counter += 1;
        tracy_frame!();

        *counter
    }

    let mut counter = 0;

    // Normal exit: the zone guard is dropped at the end of the function.
    assert_eq!(tick(&mut counter), 2, "the zone must not change the result");
    assert_eq!(counter, 2, "the zone must not touch the measured state");

    // Early return: the guard is dropped on the way out, the value is unchanged.
    assert_eq!(
        tick(&mut counter),
        3,
        "the zone must not change the early return"
    );
    assert_eq!(counter, 3, "the zone must not touch the measured state");
}
