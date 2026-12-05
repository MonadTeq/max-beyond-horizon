//! Integration gate of the `profile-tracy` feature: profiling does not change the
//! simulation (`max-brh-docs/development/profiling.md`).
//!
//! Property (test-organization.md, D8): the zones are **observation only**. The
//! same deterministic scenario produces the identical `state_digest` and
//! `snapshot_bytes` whether the Tracy client was started between the two runs or
//! not. This needs the public facade and a process-global client, so it cannot
//! live in a unit test: it is the integration form of "the profile does not
//! change behavior".
//!
//! In a build without the feature (`--no-default-features`, the CI gate)
//! `max_core::tracy::start()` is a no-op returning `false`; the test then pins
//! the same property for the default build — the wrapper calls change nothing.

mod support;

use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::{PathStep, Point};
use max_core::team::TeamId;
use max_core::unit::{GroundPath, UnitPath};

/// A deterministic local match: one tank walks four cells east for 200 ticks
/// (`process_orders`, movement and the AI reaction pass all run).
fn scenario() -> (u16, Vec<u8>) {
    let mut universe = support::game();
    let tank = support::spawn(
        &mut universe,
        UnitType::Tank,
        TeamId::RED,
        Point::new(10, 10),
    );

    {
        let unit = universe.unit_mut(tank).expect("tank");

        unit.angle = 2;
        unit.orders = UnitOrder::Move;
        unit.state = UnitOrderState::InProgress;
        unit.speed = 8;
        unit.path = Some(UnitPath::Ground(GroundPath {
            end_x: 14,
            end_y: 10,
            step_index: 0,
            steps: vec![PathStep::new(1, 0); 4],
        }));
    }

    support::ticks(&mut universe, 200);

    let view = universe.snapshot();

    (view.state_digest(), view.snapshot_bytes())
}

/// Starting the profiler between two identical runs leaves both digests equal.
///
/// A regression here means a zone (or the client start) reached the simulation:
/// a clock read that changed an order, a counter that leaked into the state, or
/// a different call order. The error message names the violated property.
#[test]
fn starting_the_profiler_does_not_change_the_simulation() {
    let before = scenario();

    let started = max_core::tracy::start();
    assert_eq!(
        started,
        max_core::tracy::is_compiled(),
        "start() must report whether the instrumentation is compiled in: a default build \
         (no feature) returns false and must not create a client"
    );

    let after = scenario();

    assert_eq!(
        before.0, after.0,
        "state_digest of the same scenario changed after the Tracy client was started: \
         profiling must be observation only (development/profiling.md)"
    );
    assert_eq!(
        before.1, after.1,
        "snapshot_bytes of the same scenario changed after the Tracy client was started: \
         the zones may not touch simulation state"
    );
}
