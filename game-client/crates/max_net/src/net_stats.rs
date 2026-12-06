//! Wire-level network counters (Ar10, R5).
//!
//! Four `AtomicU64` totals at the two ENet choke points every payload of the
//! host and session paths passes through: [`crate::enet::Host::send`] and the
//! receive arm of [`crate::enet::Host::service`]. Counting there covers APPL
//! frames, the `TP 00`/`TP 03` handshake, retransmits and heartbeats with a
//! single pair of call sites.
//!
//! * Without the `telemetry` feature [`record_sent`]/[`record_received`] are
//!   `#[inline]` no-ops: a default build compiles to the pre-Ar10 code.
//! * `max_net` gains no exporter dependency: [`totals`] is a plain snapshot of
//!   the atomics, and `max_app::resource_metrics` flushes the deltas into the
//!   `net_bytes_total`/`net_packets_total` counters (the "atomics in the
//!   transport, flush in the telemetry layer" split of
//!   `docs/qa/resource-metrics-design.md` §4).
//! * The counted length is the **application payload** every call site hands
//!   to ENet (the ENet/UDP headers stay inside the C library), so the totals
//!   are the same bytes the session and host wrappers enqueue and dequeue.

#[cfg(feature = "telemetry")]
use std::sync::atomic::{AtomicU64, Ordering};

/// A snapshot of the transport totals since the process start.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct NetTotals {
    /// Payload bytes enqueued through [`crate::enet::Host::send`].
    pub bytes_sent: u64,
    /// Packets enqueued through [`crate::enet::Host::send`].
    pub packets_sent: u64,
    /// Payload bytes received through the receive arm of
    /// [`crate::enet::Host::service`].
    pub bytes_received: u64,
    /// Events with a receive payload.
    pub packets_received: u64,
}

impl NetTotals {
    /// The growth of `self` over `earlier`, saturating at zero.
    ///
    /// The sampler flushes this delta every interval; saturation keeps a
    /// wrapped or late read from underflowing the exported counters.
    pub fn since(self, earlier: Self) -> Self {
        Self {
            bytes_sent: self.bytes_sent.saturating_sub(earlier.bytes_sent),
            packets_sent: self.packets_sent.saturating_sub(earlier.packets_sent),
            bytes_received: self.bytes_received.saturating_sub(earlier.bytes_received),
            packets_received: self
                .packets_received
                .saturating_sub(earlier.packets_received),
        }
    }
}

#[cfg(feature = "telemetry")]
static BYTES_SENT: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "telemetry")]
static PACKETS_SENT: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "telemetry")]
static BYTES_RECEIVED: AtomicU64 = AtomicU64::new(0);
#[cfg(feature = "telemetry")]
static PACKETS_RECEIVED: AtomicU64 = AtomicU64::new(0);

/// Records one payload enqueued by [`crate::enet::Host::send`].
#[inline]
pub fn record_sent(bytes: usize) {
    #[cfg(feature = "telemetry")]
    {
        BYTES_SENT.fetch_add(bytes as u64, Ordering::Relaxed);
        PACKETS_SENT.fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(feature = "telemetry"))]
    let _ = bytes;
}

/// Records one payload received by [`crate::enet::Host::service`].
#[inline]
pub fn record_received(bytes: usize) {
    #[cfg(feature = "telemetry")]
    {
        BYTES_RECEIVED.fetch_add(bytes as u64, Ordering::Relaxed);
        PACKETS_RECEIVED.fetch_add(1, Ordering::Relaxed);
    }
    #[cfg(not(feature = "telemetry"))]
    let _ = bytes;
}

/// The current totals; all zero without the `telemetry` feature.
pub fn totals() -> NetTotals {
    #[cfg(feature = "telemetry")]
    {
        NetTotals {
            bytes_sent: BYTES_SENT.load(Ordering::Relaxed),
            packets_sent: PACKETS_SENT.load(Ordering::Relaxed),
            bytes_received: BYTES_RECEIVED.load(Ordering::Relaxed),
            packets_received: PACKETS_RECEIVED.load(Ordering::Relaxed),
        }
    }
    #[cfg(not(feature = "telemetry"))]
    {
        NetTotals::default()
    }
}

#[cfg(test)]
#[path = "net_stats_tests.rs"]
mod tests;
