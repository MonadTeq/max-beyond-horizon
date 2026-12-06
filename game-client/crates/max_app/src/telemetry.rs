//! Telemetry initialization (Ar9, D12/D13).
//!
//! Implements `docs/qa/test-infrastructure-design.md` §11:
//!
//! * the `fmt` layer always writes to a log file (stderr when the file cannot
//!   be opened); it is the only sink of a normal run;
//! * the exporter stack (OTLP over HTTP/protobuf → Prometheus OTLP receiver)
//!   is compiled **only** behind the `telemetry` feature (default OFF) and is
//!   initialized **only** by `--debug-trace` / `MAXBRH_DEBUG_TRACE=1`;
//! * every exported signal carries the [`SERVICE_NAME`] / [`SERVICE_NAMESPACE`]
//!   resource attributes — the Prometheus job label and the Tempo
//!   `rootServiceName` of the game client;
//! * [`init`] returns `None` when no exporter is requested (or when the build
//!   lacks the feature) and starts no background task, no exporter and no
//!   socket — a headless run never needs a collector;
//! * a successful [`init`] also starts the resource sampler
//!   ([`crate::resource_metrics::Sampler`], Ar10/R6): one thread, 1 s, process
//!   CPU/RAM and the `max_net` wire totals. The guard stops and joins it before
//!   the meter provider shuts down.
//!
//! The instrumented surface itself lives in `max_core` (the DEBUG `tracing`
//! spans on the public facade methods and the four catalog metrics recorded
//! through the process-global meter that [`init`] installs); the resource
//! metrics live in [`crate::resource_metrics`].

use std::fs::{self, File, OpenOptions};
use std::io;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;

use tracing_subscriber::filter::LevelFilter;
#[cfg(feature = "telemetry")]
use tracing_subscriber::prelude::*;

/// Default OTLP HTTP port of `--metrics-endpoint`.
pub const DEFAULT_METRICS_PORT: u16 = 7070;

/// The `service.name` resource attribute of every exported signal.
///
/// Both backends derive their service identity from it: the Prometheus OTLP
/// receiver turns it into the `job`/`service_name` labels of the pushed series,
/// and Tempo uses it as the trace `rootServiceName`. Without it the SDK reports
/// the placeholder `unknown_service`, which merges the game with every other
/// client of the stack.
pub const SERVICE_NAME: &str = "maxgame";

/// The `service.namespace` resource attribute of every exported signal.
///
/// It scopes [`SERVICE_NAME`] to the project, so the game can share a
/// Prometheus/Tempo instance with other M.A.X. services.
pub const SERVICE_NAMESPACE: &str = "max-brh";

/// `true` while an exporter pipeline is installed (`init` succeeded).
static ACTIVE: AtomicBool = AtomicBool::new(false);

/// The telemetry request of the CLI (`--debug-trace`).
#[derive(Debug, Clone)]
pub struct TelemetryConfig {
    /// OTLP **base** endpoint (scheme, host and port only, no signal path).
    ///
    /// The `opentelemetry-otlp` HTTP exporter treats `with_endpoint` as the
    /// complete request URL, so the signal path is appended explicitly by
    /// [`TelemetryConfig::traces_endpoint`] and
    /// [`TelemetryConfig::metrics_endpoint`].
    pub endpoint: String,
    /// The `fmt` layer filter.
    pub level: LevelFilter,
}

impl TelemetryConfig {
    /// The OTLP request of a run: `MAXBRH_OTLP_ENDPOINT` overrides the
    /// `--metrics-endpoint` port.
    pub fn otlp(port: u16, level: LevelFilter) -> Self {
        let endpoint = std::env::var("MAXBRH_OTLP_ENDPOINT")
            .ok()
            .map(|value| value.trim().to_owned())
            .filter(|value| !value.is_empty())
            .unwrap_or_else(|| format!("http://localhost:{port}"));

        Self { endpoint, level }
    }

    /// The OTLP/HTTP traces URL (`<base>/v1/traces`).
    pub fn traces_endpoint(&self) -> String {
        signal_endpoint(&self.endpoint, "traces")
    }

    /// The OTLP/HTTP metrics URL (`<base>/v1/metrics`).
    pub fn metrics_endpoint(&self) -> String {
        signal_endpoint(&self.endpoint, "metrics")
    }
}

/// Joins the OTLP base endpoint with one signal path.
///
/// A trailing slash on the base is accepted (`http://host:7070/` and
/// `http://host:7070` are equivalent); the result always carries exactly one
/// `/v1/<signal>` suffix, which is the path a Prometheus OTLP receiver serves
/// (`--web.enable-otlp-receiver`).
fn signal_endpoint(base: &str, signal: &str) -> String {
    format!("{}/v1/{signal}", base.trim_end_matches('/'))
}

/// Whether a telemetry pipeline is currently installed.
pub fn is_active() -> bool {
    ACTIVE.load(Ordering::SeqCst)
}

/// Flushes and shuts the exporter stack down when the run ends.
pub struct TelemetryGuard {
    /// The resource sampler (Ar10/R6); stopped first, before the meter provider.
    #[cfg(feature = "telemetry")]
    sampler: Option<crate::resource_metrics::Sampler>,
    #[cfg(feature = "telemetry")]
    tracer: Option<opentelemetry_sdk::trace::SdkTracerProvider>,
    #[cfg(feature = "telemetry")]
    meter: Option<opentelemetry_sdk::metrics::SdkMeterProvider>,
}

impl Drop for TelemetryGuard {
    fn drop(&mut self) {
        #[cfg(feature = "telemetry")]
        {
            // Stop and join the sampler **before** the provider shuts down, so a
            // sample can never race the shutdown (Ar10 §7.1).
            drop(self.sampler.take());

            if let Some(meter) = self.meter.take() {
                let _ = meter.force_flush();
                let _ = meter.shutdown();
            }

            if let Some(tracer) = self.tracer.take() {
                let _ = tracer.force_flush();
                let _ = tracer.shutdown();
            }
        }

        ACTIVE.store(false, Ordering::SeqCst);
    }
}

/// Installs the `fmt` subscriber writing to the log file (stderr fallback).
///
/// This is the normal-run path: no exporter, no background task. A second call
/// (the global subscriber is already installed) keeps the existing subscriber.
pub fn init_logging(level: LevelFilter) {
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(level)
        .with_ansi(false)
        .with_writer(log_writer());

    if subscriber.try_init().is_err() {
        eprintln!("TELEMETRY: the global log subscriber is already installed");
    }
}

/// The default log file (`logs/maxgame.log`, `MAXBRH_LOG_FILE` to override).
fn log_path() -> PathBuf {
    std::env::var("MAXBRH_LOG_FILE")
        .ok()
        .map(|value| value.trim().to_owned())
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("logs").join("maxgame.log"))
}

/// Opens the log file in append mode, creating its directory.
fn open_log_file() -> io::Result<File> {
    let path = log_path();

    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            fs::create_dir_all(parent)?;
        }
    }

    OpenOptions::new().create(true).append(true).open(path)
}

/// The `fmt` writer: the log file, or stderr when the file cannot be opened.
fn log_writer() -> tracing_subscriber::fmt::writer::BoxMakeWriter {
    match open_log_file() {
        Ok(file) => tracing_subscriber::fmt::writer::BoxMakeWriter::new(Mutex::new(file)),
        Err(error) => {
            eprintln!("TELEMETRY: cannot open the log file ({error}); logging to stderr");
            tracing_subscriber::fmt::writer::BoxMakeWriter::new(std::io::stderr)
        }
    }
}

/// The `fmt` event formatter of a telemetry run: the catalog's `trace_id` and
/// `span_id` prefix on every record emitted inside an instrumented span
/// (`docs/qa/telemetry-catalog.md` §5).
///
/// The ids come from the OpenTelemetry context that `tracing-opentelemetry`
/// attaches to the current `tracing` span — never from the game RNG. Records
/// outside any span keep the plain `fmt` layout.
#[cfg(feature = "telemetry")]
struct TelemetryFormat;

#[cfg(feature = "telemetry")]
impl<S, N> tracing_subscriber::fmt::FormatEvent<S, N> for TelemetryFormat
where
    S: tracing::Subscriber + for<'a> tracing_subscriber::registry::LookupSpan<'a>,
    N: for<'a> tracing_subscriber::fmt::format::FormatFields<'a> + 'static,
{
    fn format_event(
        &self,
        ctx: &tracing_subscriber::fmt::FmtContext<'_, S, N>,
        mut writer: tracing_subscriber::fmt::format::Writer<'_>,
        event: &tracing::Event<'_>,
    ) -> std::fmt::Result {
        use opentelemetry::trace::TraceContextExt as _;
        use tracing_opentelemetry::OpenTelemetrySpanExt as _;

        let context = tracing::Span::current().context();
        let span_context = context.span().span_context().clone();

        if span_context.is_valid() {
            write!(
                writer,
                "trace_id={} span_id={} ",
                span_context.trace_id(),
                span_context.span_id()
            )?;
        }

        tracing_subscriber::fmt::format::Format::default().format_event(ctx, writer, event)
    }
}

/// The OpenTelemetry resource shared by the metric and span providers.
///
/// [`opentelemetry_sdk::Resource::builder`] starts from the SDK detectors (the
/// `telemetry.sdk.*` attributes and the `OTEL_SERVICE_NAME` /
/// `OTEL_RESOURCE_ATTRIBUTES` environment); [`SERVICE_NAME`] and
/// [`SERVICE_NAMESPACE`] are merged last and therefore win over a detected
/// `unknown_service`.
#[cfg(feature = "telemetry")]
pub fn resource() -> opentelemetry_sdk::Resource {
    opentelemetry_sdk::Resource::builder()
        .with_service_name(SERVICE_NAME)
        .with_attributes([opentelemetry::KeyValue::new(
            "service.namespace",
            SERVICE_NAMESPACE,
        )])
        .build()
}

/// Initializes the telemetry pipeline, or returns `None`.
///
/// `config == None` is the "no `--debug-trace`" case: nothing is installed and
/// nothing is started (the caller keeps [`init_logging`] for the normal run).
#[cfg(not(feature = "telemetry"))]
pub async fn init(config: Option<TelemetryConfig>) -> Option<TelemetryGuard> {
    let config = config?;

    init_logging(config.level);
    eprintln!(
        "TELEMETRY: build without the `telemetry` feature — spans/metrics are not exported \
         (build: cargo build -p max_app --features telemetry)"
    );

    None
}

/// Initializes the telemetry pipeline, or returns `None`.
///
/// `config == None` is the "no `--debug-trace`" case: nothing is installed and
/// nothing is started (the caller keeps [`init_logging`] for the normal run).
#[cfg(feature = "telemetry")]
pub async fn init(config: Option<TelemetryConfig>) -> Option<TelemetryGuard> {
    use opentelemetry::trace::TracerProvider;
    use opentelemetry_otlp::WithExportConfig;

    let config = config?;

    let span_exporter = match opentelemetry_otlp::SpanExporter::builder()
        .with_http()
        .with_endpoint(config.traces_endpoint())
        .build()
    {
        Ok(exporter) => exporter,
        Err(error) => {
            eprintln!("TELEMETRY: OTLP span exporter is unavailable ({error})");
            init_logging(config.level);
            return None;
        }
    };

    let metric_exporter = match opentelemetry_otlp::MetricExporter::builder()
        .with_http()
        .with_endpoint(config.metrics_endpoint())
        .build()
    {
        Ok(exporter) => exporter,
        Err(error) => {
            eprintln!("TELEMETRY: OTLP metric exporter is unavailable ({error})");
            init_logging(config.level);
            return None;
        }
    };

    // One resource for both signals: Prometheus and Tempo must see the same
    // `service.name` (the Prometheus job label and the Tempo `rootServiceName`).
    let resource = resource();
    let tracer_provider = opentelemetry_sdk::trace::SdkTracerProvider::builder()
        .with_batch_exporter(span_exporter)
        .with_resource(resource.clone())
        .build();
    let meter_provider = opentelemetry_sdk::metrics::SdkMeterProvider::builder()
        .with_reader(opentelemetry_sdk::metrics::PeriodicReader::builder(metric_exporter).build())
        .with_resource(resource)
        .build();

    let tracer = tracer_provider.tracer("max_brh");
    let otel_layer = tracing_opentelemetry::layer().with_tracer(tracer);
    let subscriber = tracing_subscriber::registry()
        .with(
            tracing_subscriber::fmt::layer()
                .event_format(TelemetryFormat)
                .with_ansi(false)
                .with_writer(log_writer())
                .with_filter(config.level),
        )
        // `--debug-trace` means DEBUG spans even when the fmt sink is at INFO.
        .with(otel_layer.with_filter(LevelFilter::DEBUG));

    if subscriber.try_init().is_err() {
        eprintln!("TELEMETRY: the global log subscriber is already installed");
        return None;
    }

    opentelemetry::global::set_meter_provider(meter_provider.clone());
    let _ = opentelemetry::global::set_tracer_provider(tracer_provider.clone());
    ACTIVE.store(true, Ordering::SeqCst);

    // The resource sampler (Ar10/R6): starts only here, after the meter provider
    // exists and only in a `--debug-trace` run. A failed thread spawn leaves the
    // run without resource metrics — they are observation only.
    let interval =
        std::time::Duration::from_millis(crate::resource_metrics::RESOURCE_SAMPLE_INTERVAL_MS);
    let sampler = crate::resource_metrics::Sampler::start(interval);
    if sampler.is_none() {
        eprintln!("TELEMETRY: the resource sampler thread could not be started");
    }

    Some(TelemetryGuard {
        sampler,
        tracer: Some(tracer_provider),
        meter: Some(meter_provider),
    })
}
