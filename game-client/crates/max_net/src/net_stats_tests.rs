// Property row: PR-T-014 (docs/qa/property-registry.md §7).
use super::*;

/// PR-T-014: the transport counters add one packet per recorded payload and
/// exactly its byte length; [`NetTotals::since`] returns the delta. Without the
/// `telemetry` feature the recording functions are the documented no-ops.
#[test]
fn records_payload_bytes_and_packets_and_reports_deltas() {
    let before = totals();

    record_sent(64);
    record_sent(64);
    record_sent(64);
    record_received(10);

    let delta = totals().since(before);

    #[cfg(feature = "telemetry")]
    {
        assert_eq!(delta.bytes_sent, 3 * 64);
        assert_eq!(delta.packets_sent, 3);
        assert_eq!(delta.bytes_received, 10);
        assert_eq!(delta.packets_received, 1);
    }
    #[cfg(not(feature = "telemetry"))]
    assert_eq!(
        delta,
        NetTotals::default(),
        "a default build keeps the inline no-ops"
    );

    assert_eq!(delta.since(delta), NetTotals::default());
}

/// PR-T-014: a read that is behind an earlier snapshot cannot underflow.
#[test]
fn delta_saturates() {
    let later = NetTotals {
        bytes_sent: 10,
        packets_sent: 1,
        bytes_received: 0,
        packets_received: 0,
    };
    let earlier = NetTotals {
        bytes_sent: 20,
        packets_sent: 2,
        bytes_received: 5,
        packets_received: 1,
    };

    let delta = later.since(earlier);

    assert_eq!(delta.bytes_sent, 0);
    assert_eq!(delta.packets_sent, 0);
    assert_eq!(delta.bytes_received, 0);
    assert_eq!(delta.packets_received, 0);
}
