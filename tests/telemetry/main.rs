//! Category: telemetry
//!
//! Telemetry scenarios (Ar1, `docs/qa/test-infrastructure-design.md` §3.4).
//!
//! The Ar9 gates of §11.7 landed in wave 2a and live in the `max_app` suite —
//! `game-client/crates/max_app/tests/telemetry.rs` — because they drive the
//! `max_app::telemetry` init and the `max_core` span surface together. This
//! category is the navigational pointer required by Ar1: it fails if the 2a
//! gates disappear or are renamed, so the canon trio and the suite cannot drift
//! apart (`PR-T-001`–`PR-T-006`, `docs/qa/property-registry.md` §7).
//!
//! The `telemetry` nextest profile (`--features telemetry`) runs both binaries:
//! `binary(telemetry)` matches the `max_app` gate suite and this pointer.

/// The 2a gate suite the category points at, relative to the repository root.
const GATE_SUITE: &str = "game-client/crates/max_app/tests/telemetry.rs";

/// The gate functions of §11.7 that must stay in the 2a suite.
const GATES: [&str; 5] = [
    "default_run_emits_no_spans",
    "debug_run_emits_exactly_the_cataloged_spans",
    "tracing_is_neutral_to_the_crc",
    "init_never_runs_without_the_flag",
    "commands_counter_grows_by_n",
];

/// `PR-T-001`–`PR-T-006`: the 2a telemetry gates still exist at their place.
#[test]
fn the_telemetry_gates_live_in_the_max_app_suite() {
    let path = max_tests::repo_root().join(GATE_SUITE);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("read {}: {error}", path.display()));

    assert!(
        text.contains("//! Category: telemetry"),
        "the 2a suite carries the category declaration the lock requires"
    );

    for gate in GATES {
        assert!(
            text.contains(&format!("fn {gate}(")),
            "the Ar9 gate `{gate}` must stay in {GATE_SUITE}"
        );
    }
}
