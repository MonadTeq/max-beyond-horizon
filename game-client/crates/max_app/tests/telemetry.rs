//! Category: telemetry
//! Property rows: PR-T-001–PR-T-010 (docs/qa/property-registry.md §7).
//!
//! Ar9 telemetry gates (`docs/qa/test-infrastructure-design.md` §11.7) and the
//! metric verification rows of `docs/qa/telemetry-catalog.md` §6:
//!
//! * a normal (`INFO`) subscriber builds **no** spans — a regular run is
//!   unchanged (§11.4.1);
//! * a `DEBUG` subscriber builds exactly the cataloged public-facade spans
//!   (`game.tick`, `game.process_orders`) and the tick span has a duration;
//! * `max_app::telemetry::init(None)` starts nothing (optionality, §11.1);
//! * the same seeded scenario with and without the `DEBUG` telemetry layers
//!   produces byte-identical `snapshot_bytes`/`state_digest` (§11.4.3);
//! * `commands_processed_total` grows by exactly the submitted command count
//!   and carries the catalog attributes (§6); the immediate channel
//!   (`apply_now`/`apply_state_sync`) feeds the same counter;
//! * `game_tick_duration_seconds` uses the catalog's explicit sub-second
//!   buckets, so the p95 separates ticks instead of collapsing them into the
//!   SDK default wide bucket;
//! * the exported resource carries `service.name = maxgame` — the Prometheus
//!   job label and the Tempo `rootServiceName` of the client (§11.7.4).
//!
//! The metric rows need the exporter stack: `cargo nextest run --features
//! telemetry` (the `telemetry` CI lane). The span/CRC/optionality gates run in
//! every build.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[cfg(feature = "telemetry")]
use max_core::enums::AiStrategy;
use max_core::enums::{GameStateType, PlayMode, Surface, TeamClan, UnitType};
use max_core::geo::Point;
#[cfg(feature = "telemetry")]
use max_core::input::{Command, Packet13Seed};
use max_core::map::Map;
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::universe::GameUniverse;
use tracing::span::{Attributes, Id};
use tracing::Subscriber;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::registry;

/// Serializes the tests that install a process-global subscriber or meter
/// provider. nextest runs every test in its own process, so this only matters
/// under a plain `cargo test` run; it costs nothing and removes the race.
static GLOBAL_LOCK: Mutex<()> = Mutex::new(());

fn global_lock() -> std::sync::MutexGuard<'static, ()> {
    GLOBAL_LOCK
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
}

// ---------------------------------------------------------------------------
// A scoped capture layer (tests only: no exporter, no background task)
// ---------------------------------------------------------------------------

/// One closed span: its catalog name and the wall time between open and close.
#[derive(Clone, Debug)]
struct ClosedSpan {
    name: String,
    duration: Duration,
}

#[derive(Default)]
struct CaptureState {
    starts: HashMap<Id, (String, Instant)>,
    closed: Vec<ClosedSpan>,
}

/// Records every span the scoped subscriber creates and closes.
#[derive(Clone, Default)]
struct CaptureLayer(Arc<Mutex<CaptureState>>);

impl<S: Subscriber> Layer<S> for CaptureLayer {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, _ctx: Context<'_, S>) {
        let name = attrs.metadata().name().to_owned();

        if let Ok(mut state) = self.0.lock() {
            state.starts.insert(id.clone(), (name, Instant::now()));
        }
    }

    fn on_close(&self, id: Id, _ctx: Context<'_, S>) {
        if let Ok(mut state) = self.0.lock() {
            if let Some((name, started)) = state.starts.remove(&id) {
                let duration = started.elapsed();
                state.closed.push(ClosedSpan { name, duration });
            }
        }
    }
}

impl CaptureLayer {
    /// The closed spans, in close order.
    fn closed(&self) -> Vec<ClosedSpan> {
        self.0
            .lock()
            .map(|state| state.closed.clone())
            .unwrap_or_default()
    }

    /// Whether every close observed a strictly positive duration.
    fn all_durations_positive(&self) -> bool {
        self.closed()
            .iter()
            .all(|span| span.duration > Duration::ZERO)
    }
}

/// Runs `body` under a scoped subscriber at `level` and returns the capture.
fn capture_at<R>(level: LevelFilter, body: impl FnOnce() -> R) -> (R, CaptureLayer) {
    let capture = CaptureLayer::default();
    let subscriber = registry().with(capture.clone()).with(level);

    let result = tracing::subscriber::with_default(subscriber, body);

    (result, capture)
}

// ---------------------------------------------------------------------------
// The seeded scenario
// ---------------------------------------------------------------------------

/// A deterministic two-player world with one unit per side.
///
/// The same construction is used by the telemetry gates and by the CRC
/// neutrality gate: a fixed map, fixed teams, fixed units, no RNG input before
/// the ticks under test.
fn scenario() -> GameUniverse {
    let mut map = Map::new();

    for y in 0..max_core::geo::MAP_HEIGHT {
        for x in 0..max_core::geo::MAP_WIDTH {
            map.surface.set(x, y, Surface::LAND);
        }
    }

    let mut universe = GameUniverse::with_setup(
        map,
        [
            TeamKind::Player,
            TeamKind::Player,
            TeamKind::None,
            TeamKind::None,
        ],
    );
    universe.set_network_game(false);
    universe.set_game_state(GameStateType::InGame);
    universe.set_play_mode(PlayMode::TurnBased);
    universe.set_active_turn_team(TeamId::RED);

    for team in [TeamId::RED, TeamId::GREEN] {
        universe
            .team_mut(team)
            .unwrap_or_else(|| panic!("{team:?} slot"))
            .team_type = TeamKind::Player;
        *universe
            .team_units_mut(team)
            .unwrap_or_else(|| panic!("{team:?} economy")) = TeamUnits::with_clan(TeamClan::Random);
    }

    universe.ai_mut().all_visible = true;
    universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(10, 10), 0)
        .expect("red tank");
    universe
        .spawn_unit(UnitType::Tank, TeamId::GREEN, Point::new(20, 20), 0)
        .expect("green tank");

    universe
}

// ---------------------------------------------------------------------------
// Export endpoints (§4.1/§11.7.4)
// ---------------------------------------------------------------------------

/// PR-T-004: the exporter needs a full per-signal URL. A bare base makes every
/// POST land on `/`, which a Prometheus OTLP receiver rejects.
#[test]
fn signal_endpoints_append_the_otlp_paths() {
    let config = max_app::telemetry::TelemetryConfig {
        endpoint: "http://localhost:7070".to_owned(),
        level: LevelFilter::DEBUG,
    };

    assert_eq!(config.traces_endpoint(), "http://localhost:7070/v1/traces");
    assert_eq!(
        config.metrics_endpoint(),
        "http://localhost:7070/v1/metrics"
    );
}

/// PR-T-004: a trailing slash on the override is not doubled.
#[test]
fn signal_endpoints_tolerate_a_trailing_slash() {
    let config = max_app::telemetry::TelemetryConfig {
        endpoint: "http://127.0.0.1:4318/".to_owned(),
        level: LevelFilter::INFO,
    };

    assert_eq!(config.traces_endpoint(), "http://127.0.0.1:4318/v1/traces");
    assert_eq!(
        config.metrics_endpoint(),
        "http://127.0.0.1:4318/v1/metrics"
    );
}

// ---------------------------------------------------------------------------
// Span gates (§11.7.1/§11.7.2)
// ---------------------------------------------------------------------------

/// PR-T-001: the default `INFO` run builds no spans at all.
#[test]
fn default_run_emits_no_spans() {
    let ((), capture) = capture_at(LevelFilter::INFO, || {
        let mut universe = scenario();
        universe.tick();
        universe.process_orders();
    });

    assert!(
        capture.closed().is_empty(),
        "an INFO subscriber must not build DEBUG spans, got {:?}",
        capture.closed()
    );
}

/// PR-T-002: a `DEBUG` run builds exactly the cataloged public-facade spans.
#[test]
fn debug_run_emits_exactly_the_cataloged_spans() {
    let ((), capture) = capture_at(LevelFilter::DEBUG, || {
        let mut universe = scenario();
        universe.tick();
        universe.process_orders();
    });

    let mut names: Vec<String> = capture.closed().into_iter().map(|span| span.name).collect();
    names.sort();
    names.dedup();

    assert_eq!(
        names,
        vec!["game.process_orders".to_owned(), "game.tick".to_owned()],
        "the DEBUG span set must be exactly the catalog §4 public-facade entries"
    );
    assert!(
        capture.all_durations_positive(),
        "every span must have a positive duration"
    );

    let tick = capture
        .closed()
        .into_iter()
        .find(|span| span.name == "game.tick")
        .expect("game.tick span");
    assert!(
        tick.duration > Duration::ZERO,
        "game.tick span duration must be > 0, got {:?}",
        tick.duration
    );
}

// ---------------------------------------------------------------------------
// Optionality (§11.7.5)
// ---------------------------------------------------------------------------

/// PR-T-005: without `--debug-trace` `init(None)` returns `None` and starts nothing.
#[test]
fn init_never_runs_without_the_flag() {
    let _guard = global_lock();

    assert!(
        !max_app::telemetry::is_active(),
        "no telemetry pipeline is active before init"
    );

    let runtime = tokio::runtime::Runtime::new().expect("test runtime");
    let guard = runtime.block_on(max_app::telemetry::init(None));

    assert!(
        guard.is_none(),
        "init(None) must return None (no exporter requested)"
    );
    assert!(
        !max_app::telemetry::is_active(),
        "init(None) must not activate the pipeline"
    );
}

// ---------------------------------------------------------------------------
// CRC neutrality (§11.4.3/§11.7.3)
// ---------------------------------------------------------------------------

/// One run of the seeded scenario: every intermediate snapshot and the digest.
struct ScenarioRun {
    snapshots: Vec<Vec<u8>>,
    digest: u16,
}

/// Runs the seeded scenario for `ticks` ticks.
fn run_scenario(ticks: usize) -> ScenarioRun {
    let mut universe = scenario();
    let mut snapshots = Vec::with_capacity(ticks);

    for _ in 0..ticks {
        universe.tick();
        snapshots.push(universe.snapshot().snapshot_bytes());
    }

    ScenarioRun {
        snapshots,
        digest: universe.snapshot().state_digest(),
    }
}

/// PR-T-003: the telemetry layers do not change the simulation bytes.
///
/// Both runs use the same seeded scenario and the same tick count; one runs
/// under a `DEBUG` capture subscriber (the spans are built and the metric
/// recording path executes), the other is plain. Every intermediate
/// `snapshot_bytes` and the final digest must be identical.
#[test]
fn tracing_is_neutral_to_the_crc() {
    const TICKS: usize = 5;

    let plain = run_scenario(TICKS);
    let (instrumented, capture) = capture_at(LevelFilter::DEBUG, || run_scenario(TICKS));

    assert!(
        !capture.closed().is_empty(),
        "the instrumented run must have built the DEBUG spans"
    );
    assert_eq!(
        plain.snapshots, instrumented.snapshots,
        "DEBUG telemetry changed snapshot_bytes"
    );
    assert_eq!(
        plain.digest, instrumented.digest,
        "DEBUG telemetry changed state_digest"
    );
}

// ---------------------------------------------------------------------------
// Metric rows (§6): the four catalog metrics
// ---------------------------------------------------------------------------

#[cfg(feature = "telemetry")]
#[path = "support/telemetry_metrics.rs"]
mod metrics;

/// PR-T-011 lives in its own support module so this file stays under the
/// 800-raw-line test limit (Ar8/D11); it runs in the same `telemetry` binary.
#[cfg(feature = "telemetry")]
#[path = "support/telemetry_immediate.rs"]
mod immediate_tests;

/// Ar10 resource gates (PR-T-012–PR-T-021,
/// `docs/qa/resource-metrics-design.md` §9): split out for the same test-file
/// limit; they run in the same `telemetry` binary.
#[cfg(feature = "telemetry")]
#[path = "support/telemetry_resources.rs"]
mod resources;

/// PR-T-006: the `commands_processed_total` counter grows by exactly the
/// submitted count and carries the catalog's `type`/`accepted` attributes.
#[cfg(feature = "telemetry")]
#[test]
fn commands_counter_grows_by_n() {
    const SUBMITTED: usize = 7;

    let _guard = global_lock();
    let (reader, _provider) = metrics::install();

    let mut universe = scenario();
    let before = metrics::collect(&reader);

    for seed in 0..SUBMITTED {
        universe.submit(Command::Seed(Packet13Seed { seed: seed as u32 }));
    }
    universe.tick();

    let after = metrics::collect(&reader);
    let name = max_core::telemetry::COMMANDS_PROCESSED_TOTAL;
    let total = |snapshot: &_| {
        metrics::counter_points(snapshot, name)
            .iter()
            .map(|(_, value)| *value)
            .sum::<u64>()
    };
    let recorded = total(&after) - total(&before);

    assert_eq!(
        recorded, SUBMITTED as u64,
        "commands_processed_total must grow by exactly the submitted count"
    );
    assert!(
        metrics::counter_points(&after, name)
            .iter()
            .any(|(attrs, _)| {
                metrics::attr(attrs, "type").is_some() && metrics::attr(attrs, "accepted").is_some()
            }),
        "commands_processed_total must carry type/accepted attributes"
    );
}

/// PR-T-007: the `units_active` gauge tracks a spawn and returns to the
/// baseline after destruction, one point per team.
#[cfg(feature = "telemetry")]
#[test]
fn units_active_gauge_tracks_spawn_and_destruction() {
    fn gauge_for(
        snapshot: &opentelemetry_sdk::metrics::data::ResourceMetrics,
        team: &str,
    ) -> Option<u64> {
        metrics::gauge_points(snapshot, max_core::telemetry::UNITS_ACTIVE)
            .into_iter()
            .find(|(attrs, _)| metrics::attr(attrs, "team") == Some(team))
            .map(|(_, value)| value)
    }

    let _guard = global_lock();
    let (reader, _provider) = metrics::install();

    let mut universe = scenario();
    let red = universe
        .spawn_unit(UnitType::Tank, TeamId::RED, Point::new(11, 11), 0)
        .expect("extra red tank");

    universe.tick();
    let after_spawn = metrics::collect(&reader);
    assert_eq!(gauge_for(&after_spawn, "red"), Some(2));
    assert_eq!(gauge_for(&after_spawn, "green"), Some(1));

    universe.destroy_unit(red);
    universe.tick();
    let after_destroy = metrics::collect(&reader);
    assert_eq!(gauge_for(&after_destroy, "red"), Some(1));
    assert_eq!(gauge_for(&after_destroy, "green"), Some(1));
}

/// PR-T-008: the `game_tick_duration_seconds` histogram records the `begin`
/// and `orders` phases, one positive sample each, with no other attribute.
#[cfg(feature = "telemetry")]
#[test]
fn tick_duration_histogram_records_the_begin_and_orders_phases() {
    let _guard = global_lock();
    let (reader, _provider) = metrics::install();

    let mut universe = scenario();
    universe.tick();
    universe.process_orders();

    let snapshot = metrics::collect(&reader);
    let points =
        metrics::histogram_points(&snapshot, max_core::telemetry::GAME_TICK_DURATION_SECONDS);
    let bounds =
        metrics::histogram_bounds(&snapshot, max_core::telemetry::GAME_TICK_DURATION_SECONDS);

    for phase in ["begin", "orders"] {
        let (attrs, count, sum) = points
            .iter()
            .find(|(attrs, _, _)| metrics::attr(attrs, "phase") == Some(phase))
            .unwrap_or_else(|| panic!("no game_tick_duration_seconds sample for phase {phase}"));

        assert!(*count >= 1, "phase {phase} must carry a sample");
        assert!(*sum > 0.0, "phase {phase} must have a positive duration");
        assert_eq!(
            attrs.len(),
            1,
            "the catalog's only histogram attribute is phase, got {attrs:?}"
        );

        // PR-T-008: the explicit sub-second buckets are the catalog's, so
        // `histogram_quantile` can tell a cheap tick from an expensive one.
        let (_, bucket_bounds) = bounds
            .iter()
            .find(|(attrs, _)| metrics::attr(attrs, "phase") == Some(phase))
            .unwrap_or_else(|| panic!("no bucket bounds for phase {phase}"));
        assert_eq!(
            bucket_bounds.as_slice(),
            max_core::telemetry::TICK_DURATION_BUCKETS_SECONDS.as_slice(),
            "phase {phase} must use the catalog's explicit bucket boundaries"
        );
    }
}

/// PR-T-009: `select_strategy` records one `ai_strategy_switches_total`
/// transition with the catalog's `team`/`from`/`to` attributes.
#[cfg(feature = "telemetry")]
#[test]
fn strategy_switch_counter_records_the_transition() {
    let _guard = global_lock();
    let (reader, _provider) = metrics::install();

    let mut universe = scenario();
    universe.ai_mut().settings.team_strategy[TeamId::RED.0 as usize] = Some(AiStrategy::Missiles);

    assert!(
        universe.ai_setup_strategy(TeamId::RED),
        "the forced strategy needs a viable continent"
    );

    let snapshot = metrics::collect(&reader);
    let points =
        metrics::counter_points(&snapshot, max_core::telemetry::AI_STRATEGY_SWITCHES_TOTAL);

    let (attrs, value) = points
        .iter()
        .find(|(attrs, _)| {
            metrics::attr(attrs, "from") == Some("random")
                && metrics::attr(attrs, "to") == Some("missiles")
        })
        .expect("one random -> missiles transition");

    assert_eq!(*value, 1, "the transition is one increment");
    assert_eq!(metrics::attr(attrs, "team"), Some("red"));
}

// ---------------------------------------------------------------------------
// Resource row (§11.7.4): the service identity of both signals
// ---------------------------------------------------------------------------

/// PR-T-010: the resource names the service for both signals. Prometheus
/// derives the OTLP `job`/`service_name` label from `service.name` and Tempo
/// the `rootServiceName`, so it must be the game client and not the SDK
/// placeholder `unknown_service`.
#[cfg(feature = "telemetry")]
#[test]
fn resource_attributes_name_the_service() {
    use opentelemetry::Key;

    let resource = max_app::telemetry::resource();

    let service_name = resource
        .get(&Key::new("service.name"))
        .expect("the resource must carry service.name");
    assert_eq!(&*service_name.as_str(), max_app::telemetry::SERVICE_NAME);
    assert_eq!(&*service_name.as_str(), "maxgame");

    let namespace = resource
        .get(&Key::new("service.namespace"))
        .expect("the resource must carry service.namespace");
    assert_eq!(&*namespace.as_str(), max_app::telemetry::SERVICE_NAMESPACE);
    assert_eq!(&*namespace.as_str(), "max-brh");
}

// ---------------------------------------------------------------------------
// Export row (§6, §11.7.4): OTLP/HTTP reaches a local receiver
// ---------------------------------------------------------------------------

/// PR-T-004: the OTLP/HTTP exporter posts to `/v1/metrics` and `/v1/traces`
/// (never to `/`), so a Prometheus OTLP receiver accepts the signals.
///
/// PR-T-017: the first resource sample is exported with the same batch, so the
/// `/v1/metrics` body carries the process and network series.
#[cfg(feature = "telemetry")]
#[test]
fn otlp_export_reaches_a_local_receiver() {
    use std::io::{Read, Write};
    use std::net::{TcpListener, TcpStream};
    use std::sync::atomic::{AtomicBool, Ordering};

    /// The end of the HTTP header block.
    fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
        haystack
            .windows(needle.len())
            .position(|window| window == needle)
    }

    /// Reads one HTTP request and returns `(path, body)`.
    fn read_request(stream: &mut TcpStream) -> Option<(String, Vec<u8>)> {
        stream.set_read_timeout(Some(Duration::from_secs(5))).ok()?;

        let mut data = Vec::new();
        let mut buffer = [0u8; 8192];
        let mut header_end = None;
        let mut content_length = 0usize;

        loop {
            if let Some(end) = header_end {
                if data.len() >= end + content_length {
                    let head = String::from_utf8_lossy(&data[..end]).to_string();
                    let path = head.lines().next()?.split_whitespace().nth(1)?.to_owned();

                    return Some((path, data[end..end + content_length].to_vec()));
                }
            }

            let read = stream.read(&mut buffer).ok()?;

            if read == 0 {
                return None;
            }

            data.extend_from_slice(&buffer[..read]);

            if header_end.is_none() {
                if let Some(index) = find_bytes(&data, b"\r\n\r\n") {
                    header_end = Some(index + 4);
                    let head = String::from_utf8_lossy(&data[..index]).to_string();
                    content_length = head
                        .lines()
                        .find_map(|line| {
                            let lower = line.to_ascii_lowercase();

                            lower
                                .strip_prefix("content-length:")
                                .and_then(|value| value.trim().parse::<usize>().ok())
                        })
                        .unwrap_or(0);
                }
            }

            if data.len() > 16 * 1024 * 1024 {
                return None;
            }
        }
    }

    let listener = TcpListener::bind("127.0.0.1:0").expect("bind the local OTLP receiver");
    let address = listener.local_addr().expect("receiver address");
    listener
        .set_nonblocking(true)
        .expect("non-blocking receiver");

    let received = Arc::new(Mutex::new(Vec::<(String, Vec<u8>)>::new()));
    let stop = Arc::new(AtomicBool::new(false));
    let server = {
        let received = Arc::clone(&received);
        let stop = Arc::clone(&stop);

        std::thread::spawn(move || {
            let deadline = Instant::now() + Duration::from_secs(20);
            let mut stopped_at = None;

            loop {
                match listener.accept() {
                    Ok((mut stream, _)) => {
                        if let Some(request) = read_request(&mut stream) {
                            received
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner())
                                .push(request);
                        }

                        let _ = stream.write_all(
                            b"HTTP/1.1 200 OK\r\ncontent-type: application/x-protobuf\r\n\
                              content-length: 0\r\nconnection: close\r\n\r\n",
                        );
                        let _ = stream.flush();
                    }
                    Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {
                        let both = {
                            let requests = received
                                .lock()
                                .unwrap_or_else(|poisoned| poisoned.into_inner());

                            requests.iter().any(|(path, _)| path == "/v1/metrics")
                                && requests.iter().any(|(path, _)| path == "/v1/traces")
                        };

                        if both {
                            break;
                        }

                        if stop.load(Ordering::SeqCst) {
                            let at = *stopped_at.get_or_insert_with(Instant::now);

                            if at.elapsed() > Duration::from_secs(2) {
                                break;
                            }
                        }

                        if Instant::now() >= deadline {
                            break;
                        }

                        std::thread::sleep(Duration::from_millis(5));
                    }
                    Err(_) => break,
                }
            }
        })
    };

    let _guard = global_lock();
    // Keep the `fmt` sink out of the source tree: the default log path is
    // `logs/maxgame.log` relative to the crate root.
    let log_path =
        std::env::temp_dir().join(format!("maxbrh-telemetry-{}.log", std::process::id()));
    std::env::set_var("MAXBRH_LOG_FILE", &log_path);

    let runtime = tokio::runtime::Runtime::new().expect("test runtime");
    let pipeline = runtime
        .block_on(max_app::telemetry::init(Some(
            max_app::telemetry::TelemetryConfig {
                endpoint: format!("http://{address}"),
                level: LevelFilter::DEBUG,
            },
        )))
        .expect("the telemetry pipeline");

    let mut universe = scenario();
    universe.tick();
    universe.process_orders();

    drop(pipeline);
    stop.store(true, Ordering::SeqCst);
    server.join().expect("the receiver thread");
    let _ = std::fs::remove_file(&log_path);
    std::env::remove_var("MAXBRH_LOG_FILE");

    let requests = received
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner())
        .clone();
    let paths: Vec<&str> = requests.iter().map(|(path, _)| path.as_str()).collect();

    assert!(
        paths.contains(&"/v1/metrics"),
        "the metric exporter must POST to /v1/metrics, got {paths:?}"
    );
    assert!(
        paths.contains(&"/v1/traces"),
        "the span exporter must POST to /v1/traces, got {paths:?}"
    );
    assert!(
        !paths.contains(&"/"),
        "no OTLP request may land on the bare root, got {paths:?}"
    );

    let metric_body = requests
        .iter()
        .find(|(path, _)| path == "/v1/metrics")
        .map(|(_, body)| body)
        .expect("a /v1/metrics request");
    let needle = max_core::telemetry::GAME_TICK_DURATION_SECONDS.as_bytes();
    assert!(
        metric_body
            .windows(needle.len())
            .any(|window| window == needle),
        "the /v1/metrics body must carry game_tick_duration_seconds"
    );

    // PR-T-017: `init` starts the sampler, whose immediate sample is part of the
    // same flush — the receiver must see the process and network series.
    for name in [
        max_app::resource_metrics::PROCESS_RESIDENT_MEMORY_BYTES,
        max_app::resource_metrics::NET_BYTES_TOTAL,
    ] {
        assert!(
            metric_body
                .windows(name.len())
                .any(|window| window == name.as_bytes()),
            "the /v1/metrics body must carry {name}"
        );
    }

    // PR-T-010: the resource travels with both signals, so Prometheus and Tempo
    // attribute the batch to `service.name = maxgame`.
    for (path, body) in &requests {
        for service in ["service.name", max_app::telemetry::SERVICE_NAME] {
            assert!(
                body.windows(service.len())
                    .any(|window| window == service.as_bytes()),
                "the {path} body must carry `{service}` in its resource"
            );
        }
    }
}
