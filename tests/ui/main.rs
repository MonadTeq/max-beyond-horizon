//! Category: ui
//!
//! UI scenarios of the headless-capable presentation layer (Ar1,
//! `docs/qa/test-infrastructure-design.md` §3.4).
//!
//! Windowed UI checks stay in `max_app` (§3.2: the integrator builds `max_app`
//! without default features); this category carries the headless logic that
//! crosses crates, plus the local-loop marker `PR-I-004`
//! (`docs/qa/property-registry.md` §5.4). The local UI loop is the `ui` nextest
//! profile (`game-client/.config/nextest.toml`, D5) — it is not a CI step
//! (§5.3.4).

/// `PR-I-004`: the local UI loop is a dedicated nextest profile, not CI.
///
/// Ignored in every shared lane: the profile is a workstation loop over the
/// `max_app` UI modules and needs the local asset data (the `#[ignore]` policy
/// of `docs/qa/property-registry.md` §5.4).
#[test]
#[ignore = "local UI loop: run `cargo nextest run --profile ui` on a workstation with SDL3/asset data"]
fn local_ui_loop_is_the_ui_nextest_profile() {
    let profiles = max_tests::game_client_root().join(".config/nextest.toml");
    let text = std::fs::read_to_string(&profiles)
        .unwrap_or_else(|error| panic!("read {}: {error}", profiles.display()));

    assert!(
        text.contains("[profile.ui]"),
        "D5: the local UI loop is the `ui` nextest profile"
    );
    assert!(
        text.contains("binary(ui)"),
        "the ui profile selects the integrator category binary"
    );
}
