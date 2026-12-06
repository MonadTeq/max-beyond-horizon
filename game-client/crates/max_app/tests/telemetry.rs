//! Category: telemetry
//! Property rows: PR-T-001, PR-T-002, PR-T-003, PR-T-005, PR-T-006 (docs/qa/property-registry.md §7).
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
//!   and carries the catalog attributes (§6).
//!
//! The metric rows need the exporter stack: `cargo nextest run --features
//! telemetry` (the `telemetry` CI lane). The span/CRC/optionality gates run in
//! every build.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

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
// Span gates (§11.7.1/§11.7.2)
// ---------------------------------------------------------------------------

/// Gate 1: the default `INFO` run builds no spans at all.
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

/// Gate 2: a `DEBUG` run builds exactly the cataloged public-facade spans.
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

/// Gate 5: without `--debug-trace` `init(None)` returns `None` and starts nothing.
#[test]
fn init_never_runs_without_the_flag() {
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

/// Gate 3: the telemetry layers do not change the simulation bytes.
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
// Metric row (§6): commands_processed_total
// ---------------------------------------------------------------------------

/// The `commands_processed_total` counter grows by exactly the submitted count.
///
/// `opentelemetry`/`opentelemetry_sdk` are available only with the `telemetry`
/// feature; the `telemetry` CI lane runs this row.
#[cfg(feature = "telemetry")]
#[test]
fn commands_counter_grows_by_n() {
    use std::sync::Weak;

    use opentelemetry_sdk::error::OTelSdkResult;
    use opentelemetry_sdk::metrics::data::{ResourceMetrics, Sum};
    use opentelemetry_sdk::metrics::reader::MetricReader;
    use opentelemetry_sdk::metrics::{
        InstrumentKind, ManualReader, MetricResult, Pipeline, SdkMeterProvider, Temporality,
    };

    /// A `MetricReader` over a shared [`ManualReader`] so the test keeps a
    /// handle after the provider has been built.
    #[derive(Debug)]
    struct SharedReader(Arc<ManualReader>);

    impl MetricReader for SharedReader {
        fn register_pipeline(&self, pipeline: Weak<Pipeline>) {
            self.0.register_pipeline(pipeline);
        }

        fn collect(&self, rm: &mut ResourceMetrics) -> MetricResult<()> {
            self.0.collect(rm)
        }

        fn force_flush(&self) -> OTelSdkResult {
            self.0.force_flush()
        }

        fn shutdown(&self) -> OTelSdkResult {
            self.0.shutdown()
        }

        fn temporality(&self, kind: InstrumentKind) -> Temporality {
            self.0.temporality(kind)
        }
    }

    fn counter_total(rm: &ResourceMetrics, name: &str) -> u64 {
        let mut total = 0u64;

        for scope in &rm.scope_metrics {
            for metric in &scope.metrics {
                if metric.name != name {
                    continue;
                }

                if let Some(sum) = metric.data.as_any().downcast_ref::<Sum<u64>>() {
                    total += sum.data_points.iter().map(|point| point.value).sum::<u64>();
                }
            }
        }

        total
    }

    fn has_command_attributes(rm: &ResourceMetrics, name: &str) -> bool {
        for scope in &rm.scope_metrics {
            for metric in &scope.metrics {
                if metric.name != name {
                    continue;
                }

                if let Some(sum) = metric.data.as_any().downcast_ref::<Sum<u64>>() {
                    for point in &sum.data_points {
                        let has_kind = point
                            .attributes
                            .iter()
                            .any(|kv| kv.key.as_str() == "command_kind");
                        let has_accepted = point
                            .attributes
                            .iter()
                            .any(|kv| kv.key.as_str() == "accepted");

                        if has_kind && has_accepted {
                            return true;
                        }
                    }
                }
            }
        }

        false
    }

    const SUBMITTED: usize = 7;

    fn empty_metrics() -> ResourceMetrics {
        ResourceMetrics {
            resource: opentelemetry_sdk::Resource::builder().build(),
            scope_metrics: Vec::new(),
        }
    }

    let reader = Arc::new(ManualReader::builder().build());
    let provider = SdkMeterProvider::builder()
        .with_reader(SharedReader(reader.clone()))
        .build();
    opentelemetry::global::set_meter_provider(provider);

    let mut universe = scenario();
    let mut before = empty_metrics();
    MetricReader::collect(&*reader, &mut before).expect("collect before");

    for seed in 0..SUBMITTED {
        universe.submit(Command::Seed(Packet13Seed { seed: seed as u32 }));
    }
    universe.tick();

    let mut after = empty_metrics();
    MetricReader::collect(&*reader, &mut after).expect("collect after");

    let name = max_core::telemetry::COMMANDS_PROCESSED_TOTAL;
    let recorded = counter_total(&after, name) - counter_total(&before, name);

    assert_eq!(
        recorded, SUBMITTED as u64,
        "commands_processed_total must grow by exactly the submitted count"
    );
    assert!(
        has_command_attributes(&after, name),
        "commands_processed_total must carry command_kind/accepted attributes"
    );
}
