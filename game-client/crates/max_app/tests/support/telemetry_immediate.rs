//! PR-T-011: the immediate command channel feeds `commands_processed_total`.
//!
//! Split from `tests/telemetry.rs` to keep that file under the 800-raw-line test
//! limit (Ar8/D11). Included as a module of the same `telemetry` test binary, so
//! the `telemetry` nextest profile keeps covering it.

use max_core::events::{ApplyOutcome, StateSyncPacket, TeamStateSyncTail};

use super::*;

/// PR-T-011: the immediate channel (`apply_now`/`apply_state_sync`) and the
/// local turn close (`end_local_turn`) feed the same `commands_processed_total`
/// counter with the catalog's `type`/`accepted` attributes, so a local QA match
/// is counted like a lockstep one.
#[cfg(feature = "telemetry")]
#[test]
fn immediate_channel_commands_are_counted() {
    const IMMEDIATE: usize = 3;

    let _guard = global_lock();
    let (reader, _provider) = metrics::install();

    let mut universe = scenario();
    let before = metrics::collect(&reader);

    for seed in 0..IMMEDIATE {
        assert_eq!(
            universe.apply_now(Command::Seed(Packet13Seed { seed: seed as u32 })),
            ApplyOutcome::Applied,
            "the immediate seed command applies"
        );
    }

    // Packet 54 has no `Command`/`PacketKind`: the immediate entry records it
    // under the catalog's `state_sync`. `scenario()` keeps the team a Player,
    // so the packet is rejected — a rejection must be counted too.
    let packet = StateSyncPacket {
        team: TeamId::GREEN,
        sync_index: 1,
        is_last: true,
        units: Vec::new(),
        tail: Some(TeamStateSyncTail::default()),
    };
    assert_eq!(
        universe.apply_state_sync(&packet),
        ApplyOutcome::Ignored,
        "a Player team cannot receive an authoritative sync"
    );

    // The local turn close applies packet `06` synchronously inside the facade,
    // outside both the immediate channel and the command queue: it must feed the
    // same counter under the catalog's `finished_turn` discriminator.
    assert!(
        !universe.end_local_turn(TeamId::RED),
        "the scenario's match is not over after one local turn close"
    );

    let after = metrics::collect(&reader);
    let name = max_core::telemetry::COMMANDS_PROCESSED_TOTAL;
    let total = |snapshot: &opentelemetry_sdk::metrics::data::ResourceMetrics,
                 kind: &str,
                 accepted: &str| {
        metrics::counter_points(snapshot, name)
            .iter()
            .filter(|(attrs, _)| {
                metrics::attr(attrs, "type") == Some(kind)
                    && metrics::attr(attrs, "accepted") == Some(accepted)
            })
            .map(|(_, value)| *value)
            .sum::<u64>()
    };

    assert_eq!(
        total(&after, "seed", "true") - total(&before, "seed", "true"),
        IMMEDIATE as u64,
        "apply_now must increment commands_processed_total once per command"
    );
    assert_eq!(
        total(&after, "state_sync", "false") - total(&before, "state_sync", "false"),
        1,
        "apply_state_sync must increment the counter with type=state_sync"
    );
    assert_eq!(
        total(&after, "finished_turn", "true") - total(&before, "finished_turn", "true"),
        1,
        "end_local_turn must increment the counter with type=finished_turn"
    );
    assert!(
        total(&after, "seed", "false") - total(&before, "seed", "false") == 0,
        "an applied seed must not be counted as rejected"
    );
}
