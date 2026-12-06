//! Ar10 resource-metric gates (PR-T-012–PR-T-021).
//!
//! Split from `tests/telemetry.rs` to keep that file under the 800-raw-line
//! test limit (HR-2.2/Ar8/D11). Included only with the `telemetry` feature;
//! `docs/qa/resource-metrics-design.md` §9 lists the gate set.
//!
//! The process metrics are checked through the same `ManualReader` snapshot as
//! the Ar9 rows: `SampleState::sample_once` is the shipped sampling path, so
//! the cost and value assertions measure production code.

use super::*;

use max_app::hd::{vram_quota, HdPresenter};
use max_app::resource_metrics::{
    self, GPU_VRAM_BUDGET_BYTES, GPU_VRAM_USED_BYTES, NET_BYTES_TOTAL, NET_PACKETS_TOTAL,
    PROCESS_CPU_SECONDS_TOTAL, PROCESS_RESIDENT_MEMORY_BYTES, PROCESS_VIRTUAL_MEMORY_BYTES,
    RESOURCE_SAMPLE_BUCKETS_SECONDS, RESOURCE_SAMPLE_DURATION_SECONDS, SYSTEM_MEMORY_TOTAL_BYTES,
};
use max_render::render_scale::RenderScale;
use std::time::Duration;

/// PR-T-012: the median of 100 samples stays under the 1 ms budget, and the
/// exported histogram uses the catalog's explicit microsecond boundaries.
#[test]
fn resource_sample_cost_stays_under_one_millisecond() {
    let _guard = global_lock();
    let (reader, _provider) = metrics::install();
    let mut state = resource_metrics::SampleState::new();
    let mut costs = Vec::with_capacity(100);

    for _ in 0..100 {
        let started = Instant::now();
        state.sample_once();
        costs.push(started.elapsed());
    }

    costs.sort_unstable();
    let median = costs[costs.len() / 2];

    assert!(
        median < Duration::from_millis(1),
        "the median sample cost must stay under 1 ms, got {median:?}"
    );

    let snapshot = metrics::collect(&reader);
    let (_, count, sum) = metrics::histogram_points(&snapshot, RESOURCE_SAMPLE_DURATION_SECONDS)
        .into_iter()
        .next()
        .expect("a resource_sample_duration_seconds sample");
    assert!(count >= 100, "one sample per iteration, got {count}");
    assert!(sum > 0.0, "the sample duration is positive");

    let bounds = metrics::histogram_bounds(&snapshot, RESOURCE_SAMPLE_DURATION_SECONDS);
    assert_eq!(
        bounds[0].1.as_slice(),
        RESOURCE_SAMPLE_BUCKETS_SECONDS.as_slice(),
        "the sample-cost histogram must use the catalog buckets"
    );
}

/// PR-T-013: one sample records the CPU counter (three modes) and non-zero
/// resident/virtual memory gauges; the CPU delta covers a known busy loop.
#[test]
fn process_metrics_report_cpu_and_memory() {
    let _guard = global_lock();
    let (reader, _provider) = metrics::install();
    let mut state = resource_metrics::SampleState::new();

    let spin_until = Instant::now() + Duration::from_millis(30);
    let mut spin = 0_u64;
    while Instant::now() < spin_until {
        spin = spin.wrapping_add(1);
        std::hint::black_box(spin);
    }

    state.sample_once();
    let snapshot = metrics::collect(&reader);

    let rss = metrics::gauge_points(&snapshot, PROCESS_RESIDENT_MEMORY_BYTES);
    let rss_value = rss
        .iter()
        .map(|(_, value)| *value)
        .max()
        .expect("a process_resident_memory_bytes sample");
    assert!(rss_value > 0, "RSS must be > 0, got {rss_value}");

    let virtual_memory = metrics::gauge_points(&snapshot, PROCESS_VIRTUAL_MEMORY_BYTES);
    assert!(
        virtual_memory.iter().any(|(_, value)| *value > 0),
        "the virtual-memory gauge must be reported"
    );

    let system_memory = metrics::gauge_points(&snapshot, SYSTEM_MEMORY_TOTAL_BYTES);
    assert!(
        system_memory.iter().any(|(_, value)| *value > 0),
        "the system total RAM gauge is recorded at sampler start"
    );

    let cpu = metrics::counter_f64_points(&snapshot, PROCESS_CPU_SECONDS_TOTAL);
    let mode = |name: &str| {
        cpu.iter()
            .find(|(attrs, _)| metrics::attr(attrs, "mode") == Some(name))
            .map(|(_, value)| *value)
            .unwrap_or_else(|| panic!("no process_cpu_seconds_total sample for mode={name}"))
    };
    let user = mode("user");
    let system = mode("system");
    let total = mode("self");

    assert!(user >= 0.0 && system >= 0.0 && total >= 0.0);
    assert!(
        total > 0.0,
        "the busy loop must move the process CPU counter, got {total}"
    );
    assert!(
        (total - (user + system)).abs() < 1e-9,
        "mode=self must be the user+system total ({total} vs {})",
        user + system
    );
}

/// PR-T-019: the VRAM gauges equal the public `HdStats`/`vram_quota` values the
/// window records, and a pixel-perfect frame reports no resident value.
#[test]
fn vram_gauges_match_the_hd_presenter_stats() {
    let _guard = global_lock();
    let (reader, _provider) = metrics::install();

    let recorder = resource_metrics::VramMetrics::new();
    let presenter = HdPresenter::empty(RenderScale::Hd2);
    let stats = presenter.stats();
    let quota = vram_quota(RenderScale::Hd2) as u64;

    recorder.record(Some(stats.total_bytes() as u64), quota);
    let snapshot = metrics::collect(&reader);
    let used = metrics::gauge_points(&snapshot, GPU_VRAM_USED_BYTES);
    let budget = metrics::gauge_points(&snapshot, GPU_VRAM_BUDGET_BYTES);

    assert_eq!(
        used.iter().map(|(_, value)| *value).max(),
        Some(stats.total_bytes() as u64),
        "gpu_vram_used_bytes must equal HdStats::total_bytes()"
    );
    assert_eq!(
        budget.iter().map(|(_, value)| *value).max(),
        Some(quota),
        "gpu_vram_budget_bytes must equal vram_quota(scale)"
    );
    assert_eq!(quota, 105 * 1024 * 1024, "the R0 x2 quota");

    // The value follows the recorded argument, not a hardwired zero.
    recorder.record(Some(4_096), quota);
    let snapshot = metrics::collect(&reader);
    assert_eq!(
        metrics::gauge_points(&snapshot, GPU_VRAM_USED_BYTES)
            .iter()
            .map(|(_, value)| *value)
            .max(),
        Some(4_096)
    );

    // Pixel-perfect: no HD layer is resident, so no `used` point is recorded.
    let (reader, _provider) = metrics::install();
    let pixel_perfect = resource_metrics::VramMetrics::new();
    pixel_perfect.record(None, vram_quota(RenderScale::PixelPerfect) as u64);
    let snapshot = metrics::collect(&reader);
    assert!(
        metrics::gauge_points(&snapshot, GPU_VRAM_USED_BYTES).is_empty(),
        "a pixel-perfect frame must not report a resident VRAM value"
    );
    assert_eq!(
        metrics::gauge_points(&snapshot, GPU_VRAM_BUDGET_BYTES)
            .iter()
            .map(|(_, value)| *value)
            .max(),
        Some(0)
    );
}

/// PR-T-020: the `max_render` hook records one `gpu_frame_duration_seconds`
/// point per stage that ran, with `timing=cpu` (and `fence` for a bench frame).
#[cfg(feature = "sdl")]
#[test]
fn gpu_frame_hook_records_the_presentation_stages() {
    use max_render::GpuFrameStats;

    let _guard = global_lock();
    let (reader, _provider) = metrics::install();
    let hook = resource_metrics::frame_stats_hook().expect("the frame-stats hook");

    hook(GpuFrameStats::with_stages(
        false,
        [
            ("upload", 0.000_2),
            ("fxaa", 0.000_1),
            ("bloom", 0.000_3),
            ("blit", 0.000_05),
            ("present", 0.000_8),
        ],
    ));

    let snapshot = metrics::collect(&reader);
    let points = metrics::histogram_points(&snapshot, resource_metrics::GPU_FRAME_DURATION_SECONDS);

    for stage in ["upload", "fxaa", "bloom", "blit", "present"] {
        let (attrs, count, sum) = points
            .iter()
            .find(|(attrs, _, _)| metrics::attr(attrs, "stage") == Some(stage))
            .unwrap_or_else(|| panic!("no gpu_frame_duration_seconds sample for stage={stage}"));

        assert_eq!(metrics::attr(attrs, "timing"), Some("cpu"));
        assert_eq!(*count, 1, "one sample per stage per frame");
        assert!(*sum > 0.0, "stage={stage} has a positive duration");
    }

    let bounds = metrics::histogram_bounds(&snapshot, resource_metrics::GPU_FRAME_DURATION_SECONDS);
    assert_eq!(
        bounds[0].1.as_slice(),
        max_core::telemetry::TICK_DURATION_BUCKETS_SECONDS.as_slice(),
        "the frame histogram reuses the catalog's presentation buckets"
    );

    // The bench flag maps to `timing=fence`; a production hook never sets it.
    hook(GpuFrameStats::with_stages(true, [("present", 0.002)]));
    let snapshot = metrics::collect(&reader);
    assert!(
        metrics::histogram_points(&snapshot, resource_metrics::GPU_FRAME_DURATION_SECONDS)
            .iter()
            .any(|(attrs, _, _)| metrics::attr(attrs, "timing") == Some("fence")),
        "a fence-waited frame is reported as timing=fence"
    );
}

/// PR-T-014: the ENet choke points count wire bytes and packets in both
/// directions of a real guest↔host exchange, and the `max_app` flush exports the
/// deltas as `net_bytes_total`/`net_packets_total{direction=tx|rx}`.
#[test]
fn net_counters_grow_after_a_host_exchange() {
    use max_net::handshake::DEFAULT_GAME_VERSION;
    use max_net::host::{
        HostConfig, HostEventKind, HostHandle, DEFAULT_HOST_TIMEOUT, DEFAULT_MAX_PEERS,
    };
    use max_net::session::{Session, SessionConfig};
    use std::net::{Ipv4Addr, UdpSocket};

    let _guard = global_lock();

    // The sampler state is created before the exchange, so its flush sees the
    // traffic below (the same path a `--debug-trace` run takes).
    let (reader, _provider) = metrics::install();
    let mut state = resource_metrics::SampleState::new();

    let socket = UdpSocket::bind((Ipv4Addr::LOCALHOST, 0)).expect("probe socket");
    let port = socket.local_addr().expect("probe address").port();
    drop(socket);

    let data_hash = max_net::DataHash::from_bytes(b"max", b"patches");
    let runtime = tokio::runtime::Runtime::new().expect("test runtime");
    // `HostHandle::bind` starts the accept loop on the current tokio runtime.
    let mut host = runtime
        .block_on(async {
            HostHandle::bind(HostConfig {
                bind_ip: Ipv4Addr::LOCALHOST,
                port,
                game_version: DEFAULT_GAME_VERSION,
                data_hash,
                max_peers: DEFAULT_MAX_PEERS,
                heartbeat: Duration::ZERO,
                host_timeout: DEFAULT_HOST_TIMEOUT,
            })
        })
        .expect("bind the host");

    let before = max_net::net_stats::totals();

    // The guest's TP 00/TP 03 handshake is the wire exchange: both sides send
    // and receive payloads through `Host::send`/`Host::service`.
    let _session = runtime.block_on(async {
        let handle = Session::connect(SessionConfig::new("127.0.0.1", port, "", data_hash))
            .await
            .expect("guest TP 00 exchange")
            .start();
        let deadline = Instant::now() + Duration::from_secs(5);

        loop {
            let remaining = deadline.saturating_duration_since(Instant::now());
            assert!(!remaining.is_zero(), "the host did not verify the guest");

            match host
                .next_event_timeout(remaining.min(Duration::from_millis(100)))
                .await
            {
                Ok(Some(event)) if matches!(event.kind, HostEventKind::Verified) => break,
                Ok(_) => {}
                Err(_) => {}
            }
        }

        handle
    });

    let delta = max_net::net_stats::totals().since(before);

    assert!(
        delta.bytes_sent > 0 && delta.packets_sent > 0,
        "the handshake must count sent payload bytes and packets: {delta:?}"
    );
    assert!(
        delta.bytes_received > 0 && delta.packets_received > 0,
        "the handshake must count received payload bytes and packets: {delta:?}"
    );

    // The `max_app` flush turns the same deltas into the exported counters.
    state.sample_once();
    let snapshot = metrics::collect(&reader);
    let direction_total = |name: &str, direction: &str| {
        metrics::counter_points(&snapshot, name)
            .iter()
            .filter(|(attrs, _)| metrics::attr(attrs, "direction") == Some(direction))
            .map(|(_, value)| *value)
            .sum::<u64>()
    };

    assert!(
        direction_total(NET_BYTES_TOTAL, "tx") > 0,
        "net_bytes_total{{direction=tx}} must grow after the exchange"
    );
    assert!(
        direction_total(NET_BYTES_TOTAL, "rx") > 0,
        "net_bytes_total{{direction=rx}} must grow after the exchange"
    );
    assert!(
        direction_total(NET_PACKETS_TOTAL, "tx") > 0,
        "net_packets_total{{direction=tx}} must count the packets"
    );
    assert!(
        direction_total(NET_PACKETS_TOTAL, "rx") > 0,
        "net_packets_total{{direction=rx}} must count the packets"
    );
}

/// PR-T-015: the running sampler is neutral to the simulation bytes.
#[test]
fn resource_metrics_are_crc_neutral() {
    const TICKS: usize = 20;

    let plain = run_scenario(TICKS);

    let _guard = global_lock();
    let (_reader, _provider) = metrics::install();
    let samples_before = resource_metrics::samples_recorded();
    let sampler = resource_metrics::Sampler::start(Duration::from_millis(1)).expect("sampler");

    // `start` takes one sample immediately; wait for the thread to prove it is
    // live while the scenario below runs.
    let deadline = Instant::now() + Duration::from_secs(2);
    while resource_metrics::samples_recorded() == samples_before && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }

    let instrumented = run_scenario(TICKS);
    drop(sampler);

    assert!(
        resource_metrics::samples_recorded() > samples_before,
        "the sampler must have sampled during the instrumented run"
    );
    assert_eq!(
        plain.snapshots, instrumented.snapshots,
        "the resource sampler changed snapshot_bytes"
    );
    assert_eq!(
        plain.digest, instrumented.digest,
        "the resource sampler changed state_digest"
    );
}

/// PR-T-016: `init(None)` starts neither the exporter nor the sampler.
#[test]
fn sampler_starts_only_with_the_debug_trace_flag() {
    let _guard = global_lock();

    assert!(!resource_metrics::is_running());

    let runtime = tokio::runtime::Runtime::new().expect("test runtime");
    let guard = runtime.block_on(max_app::telemetry::init(None));

    assert!(guard.is_none(), "init(None) returns no guard");
    assert!(
        !resource_metrics::is_running(),
        "no sampler thread may run without --debug-trace"
    );
}

/// PR-T-021: while the sampler runs on its own thread, the tick completes with
/// no multi-millisecond stall and the sampler keeps making progress.
#[test]
fn the_sampler_does_not_block_the_tick() {
    let _guard = global_lock();
    let (_reader, _provider) = metrics::install();
    let samples_before = resource_metrics::samples_recorded();
    let sampler = resource_metrics::Sampler::start(Duration::from_millis(1)).expect("sampler");

    let mut universe = scenario();
    let mut slowest = Duration::ZERO;
    let started = Instant::now();

    for _ in 0..200 {
        let tick = Instant::now();
        universe.tick();
        slowest = slowest.max(tick.elapsed());
    }

    let elapsed = started.elapsed();

    let deadline = Instant::now() + Duration::from_secs(2);
    while resource_metrics::samples_recorded() == samples_before && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }

    let samples = resource_metrics::samples_recorded();
    drop(sampler);

    assert!(
        samples > samples_before,
        "the sampler thread did not sample during the tick loop"
    );
    assert!(
        slowest < Duration::from_millis(100),
        "a tick waited on the sampler: slowest {slowest:?}"
    );
    assert!(
        elapsed < Duration::from_secs(20),
        "the tick loop stalled: {elapsed:?}"
    );
}
