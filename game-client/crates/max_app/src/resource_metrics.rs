//! Resource metrics — the process/network sampler (Ar10, R2/R5/R6).
//!
//! Implements `docs/qa/resource-metrics-design.md` §3, §4 and §7: one
//! `std::thread` started only under `--debug-trace` reads the manual OS
//! counters ([`crate::mem`]) and the `max_net` atomics every second, then
//! records:
//!
//! * `process_cpu_seconds_total` — the delta of the cumulative CPU time, three
//!   series (`mode=user|system|self`; `self` is the process total);
//! * `process_resident_memory_bytes` / `process_virtual_memory_bytes`;
//! * `system_memory_total_bytes` — once, at sampler start;
//! * `net_bytes_total` / `net_packets_total` — `direction=tx|rx`, flushed from
//!   [`max_net::net_stats`];
//! * `resource_sample_duration_seconds` — the sampler's own cost (the < 1 ms
//!   budget of §7.2 is measured, not claimed).
//!
//! The render and window layers record the remaining two families through the
//! same meter: [`VramMetrics`] (VRAM, window presentation) and
//! [`frame_stats_hook`] (`gpu_frame_duration_seconds`, the `max_render` hook).
//!
//! # Observation only
//!
//! The sampler touches OS counters, its own state and `Relaxed`/`Acquire`
//! atomics — no mutex or channel shared with the app loop, and never
//! `GameState`. Nothing enters `snapshot_bytes`/`state_digest` (the
//! `PR-T-015` gate), and without the `telemetry` feature every item here is
//! compiled out.

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// Interval of one resource sample (`RESOURCE_SAMPLE_INTERVAL_MS`, fork F2).
pub const RESOURCE_SAMPLE_INTERVAL_MS: u64 = 1_000;

/// `process_cpu_seconds_total` — counter of process CPU time, seconds.
pub const PROCESS_CPU_SECONDS_TOTAL: &str = "process_cpu_seconds_total";
/// `process_resident_memory_bytes` — gauge of the current RSS, bytes.
pub const PROCESS_RESIDENT_MEMORY_BYTES: &str = "process_resident_memory_bytes";
/// `process_virtual_memory_bytes` — gauge of the virtual address space, bytes.
pub const PROCESS_VIRTUAL_MEMORY_BYTES: &str = "process_virtual_memory_bytes";
/// `system_memory_total_bytes` — gauge of the total physical RAM, bytes.
pub const SYSTEM_MEMORY_TOTAL_BYTES: &str = "system_memory_total_bytes";
/// `resource_sample_duration_seconds` — histogram of the sampler's own cost.
pub const RESOURCE_SAMPLE_DURATION_SECONDS: &str = "resource_sample_duration_seconds";
/// `net_bytes_total` — counter of wire payload bytes, attribute `direction`.
pub const NET_BYTES_TOTAL: &str = "net_bytes_total";
/// `net_packets_total` — counter of wire payload packets, attribute `direction`.
pub const NET_PACKETS_TOTAL: &str = "net_packets_total";
/// `gpu_vram_used_bytes` — gauge of the resident HD bytes.
pub const GPU_VRAM_USED_BYTES: &str = "gpu_vram_used_bytes";
/// `gpu_vram_budget_bytes` — gauge of the quota of the running render scale.
pub const GPU_VRAM_BUDGET_BYTES: &str = "gpu_vram_budget_bytes";
/// `gpu_frame_duration_seconds` — histogram of the GPU presentation stages.
pub const GPU_FRAME_DURATION_SECONDS: &str = "gpu_frame_duration_seconds";

/// Explicit upper bounds (seconds) of the `resource_sample_duration_seconds`
/// buckets: 0.05 ms … 10 ms, so the < 1 ms budget is visible in the dashboard.
pub const RESOURCE_SAMPLE_BUCKETS_SECONDS: [f64; 10] = [
    0.000_05, 0.000_1, 0.000_25, 0.000_5, 0.000_75, 0.001, 0.002_5, 0.005, 0.007_5, 0.01,
];

/// The meter scope every resource instrument is created on.
#[cfg(feature = "telemetry")]
const METER_NAME: &str = "max_brh";

/// `true` while the sampler thread runs.
static RUNNING: AtomicBool = AtomicBool::new(false);
/// Samples recorded since the process start (diagnostics and the tests).
static SAMPLES: AtomicU64 = AtomicU64::new(0);

/// Whether a sampler thread is running right now.
///
/// `false` in every build without the `telemetry` feature and in every run
/// without `--debug-trace` (`PR-T-016`).
pub fn is_running() -> bool {
    RUNNING.load(Ordering::SeqCst)
}

/// Number of completed samples since the process start.
pub fn samples_recorded() -> u64 {
    SAMPLES.load(Ordering::Relaxed)
}

/// The instruments and the previous-sample state of the sampler (Ar10/R6).
///
/// One instance per sampler thread; [`SampleState::sample_once`] is the exact
/// work a sample does, so the budget gate (`PR-T-012`) measures the shipped
/// path, not a copy of it.
#[cfg(feature = "telemetry")]
pub struct SampleState {
    cpu: opentelemetry::metrics::Counter<f64>,
    rss: opentelemetry::metrics::Gauge<u64>,
    virtual_memory: opentelemetry::metrics::Gauge<u64>,
    sample_duration: opentelemetry::metrics::Histogram<f64>,
    net_bytes: opentelemetry::metrics::Counter<u64>,
    net_packets: opentelemetry::metrics::Counter<u64>,
    /// CPU time of the previous sample; the counter gets the delta.
    previous_cpu: Option<crate::mem::ProcessCpuTime>,
    /// Transport totals of the previous sample; the counters get the delta.
    previous_net: max_net::net_stats::NetTotals,
}

#[cfg(feature = "telemetry")]
impl SampleState {
    /// Creates the instruments on the process-global meter and records the
    /// constant-per-run `system_memory_total_bytes` immediately.
    pub fn new() -> Self {
        let meter = opentelemetry::global::meter(METER_NAME);
        let cpu = meter
            .f64_counter(PROCESS_CPU_SECONDS_TOTAL)
            .with_description("Process CPU time by mode (user/system/self), seconds")
            .with_unit("s")
            .build();
        let rss = meter
            .u64_gauge(PROCESS_RESIDENT_MEMORY_BYTES)
            .with_description("Resident set size of the process")
            .with_unit("By")
            .build();
        let virtual_memory = meter
            .u64_gauge(PROCESS_VIRTUAL_MEMORY_BYTES)
            .with_description("Virtual address space of the process")
            .with_unit("By")
            .build();
        let sample_duration = meter
            .f64_histogram(RESOURCE_SAMPLE_DURATION_SECONDS)
            .with_description("Wall time of one resource sample")
            .with_unit("s")
            .with_boundaries(RESOURCE_SAMPLE_BUCKETS_SECONDS.to_vec())
            .build();
        let net_bytes = meter
            .u64_counter(NET_BYTES_TOTAL)
            .with_description("Wire payload bytes of the ENet transport")
            .with_unit("By")
            .build();
        let net_packets = meter
            .u64_counter(NET_PACKETS_TOTAL)
            .with_description("Wire payload packets of the ENet transport")
            .build();

        if let Some(bytes) = crate::mem::system_total_memory_bytes() {
            let total = meter
                .u64_gauge(SYSTEM_MEMORY_TOTAL_BYTES)
                .with_description("Total physical memory of the system")
                .with_unit("By")
                .build();
            total.record(bytes, &[]);
        }

        Self {
            cpu,
            rss,
            virtual_memory,
            sample_duration,
            net_bytes,
            net_packets,
            previous_cpu: crate::mem::process_cpu_time(),
            previous_net: max_net::net_stats::totals(),
        }
    }

    /// Records one sample: CPU/RSS/virtual memory, the network deltas and the
    /// sample's own duration. Cheap OS reads and instrument calls only.
    pub fn sample_once(&mut self) {
        use opentelemetry::KeyValue;

        let started = std::time::Instant::now();

        if let Some(now) = crate::mem::process_cpu_time() {
            let previous = self.previous_cpu.unwrap_or_default();
            let user = (now.user_seconds - previous.user_seconds).max(0.0);
            let system = (now.system_seconds - previous.system_seconds).max(0.0);

            self.cpu.add(user, &[KeyValue::new("mode", "user")]);
            self.cpu.add(system, &[KeyValue::new("mode", "system")]);
            self.cpu
                .add(user + system, &[KeyValue::new("mode", "self")]);
            self.previous_cpu = Some(now);
        }

        if let Some(memory) = crate::mem::process_memory() {
            self.rss.record(memory.rss_kb.saturating_mul(1024), &[]);

            if memory.virtual_kb > 0 {
                self.virtual_memory
                    .record(memory.virtual_kb.saturating_mul(1024), &[]);
            }
        }

        let totals = max_net::net_stats::totals();
        let delta = totals.since(self.previous_net);
        self.previous_net = totals;

        self.net_bytes
            .add(delta.bytes_sent, &[KeyValue::new("direction", "tx")]);
        self.net_bytes
            .add(delta.bytes_received, &[KeyValue::new("direction", "rx")]);
        self.net_packets
            .add(delta.packets_sent, &[KeyValue::new("direction", "tx")]);
        self.net_packets
            .add(delta.packets_received, &[KeyValue::new("direction", "rx")]);

        self.sample_duration
            .record(started.elapsed().as_secs_f64(), &[]);
        SAMPLES.fetch_add(1, Ordering::Relaxed);
    }
}

#[cfg(feature = "telemetry")]
impl Default for SampleState {
    fn default() -> Self {
        Self::new()
    }
}

/// The sampler thread (Ar10/R6); [`Drop`] stops and joins it.
///
/// It is owned by [`crate::telemetry::TelemetryGuard`], whose field order drops
/// the sampler **before** the meter provider shuts down, so a sample can never
/// race the shutdown.
#[cfg(feature = "telemetry")]
pub struct Sampler {
    stop: std::sync::Arc<AtomicBool>,
    thread: Option<std::thread::JoinHandle<()>>,
}

#[cfg(feature = "telemetry")]
impl Sampler {
    /// Starts the sampler: one sample immediately, then one per `interval`.
    ///
    /// `None` — the thread could not be spawned; the run continues without the
    /// sampler (resource metrics are observation only, never a launch blocker).
    pub fn start(interval: std::time::Duration) -> Option<Self> {
        let mut state = SampleState::new();
        // The first sample runs before the thread parks, so a short run (and the
        // OTLP export gate) sees the process metrics without waiting an interval.
        state.sample_once();

        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let thread_stop = std::sync::Arc::clone(&stop);
        let thread = std::thread::Builder::new()
            .name("max-resource-sampler".to_owned())
            .spawn(move || loop {
                std::thread::park_timeout(interval);

                if thread_stop.load(Ordering::Acquire) {
                    break;
                }

                state.sample_once();
            })
            .ok()?;

        RUNNING.store(true, Ordering::SeqCst);

        Some(Self {
            stop,
            thread: Some(thread),
        })
    }
}

#[cfg(feature = "telemetry")]
impl Drop for Sampler {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Release);

        if let Some(thread) = self.thread.take() {
            thread.thread().unpark();
            let _ = thread.join();
        }

        RUNNING.store(false, Ordering::SeqCst);
    }
}

/// The two VRAM gauges of the window presentation (Ar10/R7).
///
/// The window records them once per presented frame from the public
/// `HdStats::total_bytes()`/`vram_quota()` API; a pixel-perfect run records no
/// `used` value (no HD layer is resident — the series is honestly absent) and a
/// zero budget.
#[cfg(feature = "telemetry")]
pub struct VramMetrics {
    used: opentelemetry::metrics::Gauge<u64>,
    budget: opentelemetry::metrics::Gauge<u64>,
}

#[cfg(feature = "telemetry")]
impl VramMetrics {
    /// Creates the gauges on the process-global meter.
    pub fn new() -> Self {
        let meter = opentelemetry::global::meter(METER_NAME);

        Self {
            used: meter
                .u64_gauge(GPU_VRAM_USED_BYTES)
                .with_description("Resident bytes of the decoded HD layers")
                .with_unit("By")
                .build(),
            budget: meter
                .u64_gauge(GPU_VRAM_BUDGET_BYTES)
                .with_description("VRAM quota of the running render scale")
                .with_unit("By")
                .build(),
        }
    }

    /// Records one presented frame: `used_bytes == None` — no HD layer resident.
    pub fn record(&self, used_bytes: Option<u64>, budget_bytes: u64) {
        if let Some(used) = used_bytes {
            self.used.record(used, &[]);
        }

        self.budget.record(budget_bytes, &[]);
    }
}

#[cfg(feature = "telemetry")]
impl Default for VramMetrics {
    fn default() -> Self {
        Self::new()
    }
}

/// The `gpu_frame_duration_seconds` hook of the `max_render` presentation
/// (Ar10/R8).
///
/// The renderer reports the CPU-side durations of the stages that ran that
/// frame; the hook maps them to `stage` and `timing=cpu` (a bench build reports
/// `timing=fence` from its flag). `None` — this build has no SDL presentation,
/// so no GPU frame series exists.
#[cfg(all(feature = "telemetry", feature = "sdl"))]
pub fn frame_stats_hook() -> Option<max_render::FrameStatsHook> {
    use opentelemetry::KeyValue;

    let meter = opentelemetry::global::meter(METER_NAME);
    let histogram = meter
        .f64_histogram(GPU_FRAME_DURATION_SECONDS)
        .with_description("CPU-side duration of a GPU presentation stage")
        .with_unit("s")
        .with_boundaries(max_core::telemetry::TICK_DURATION_BUCKETS_SECONDS.to_vec())
        .build();

    Some(std::sync::Arc::new(
        move |stats: max_render::GpuFrameStats| {
            let timing = if stats.fence_waited { "fence" } else { "cpu" };

            for (stage, seconds) in stats.stages() {
                histogram.record(
                    *seconds,
                    &[
                        KeyValue::new("stage", *stage),
                        KeyValue::new("timing", timing),
                    ],
                );
            }
        },
    ))
}

#[cfg(test)]
#[path = "resource_metrics_tests.rs"]
mod tests;
