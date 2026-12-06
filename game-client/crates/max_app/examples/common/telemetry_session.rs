//! Telemetry session shared by the QA examples (`qa_run`, `soak_headless`).
//!
//! The OTLP guard must outlive the run, and the runtime the pipeline was
//! initialized on must outlive the guard. [`TelemetrySession`] fixes both drop
//! orders: its fields drop in declaration order, so the guard flushes before
//! the runtime shuts down.

/// The telemetry pipeline of one example run.
pub struct TelemetrySession {
    // The fields exist for their `Drop` order, never read.
    _guard: Option<max_app::telemetry::TelemetryGuard>,
    _runtime: Option<tokio::runtime::Runtime>,
}

impl TelemetrySession {
    /// A run without telemetry: no exporter, no runtime, no background task.
    pub fn idle() -> Self {
        Self {
            _guard: None,
            _runtime: None,
        }
    }

    /// Installs the OTLP pipeline when `enabled` (`--debug-trace`).
    ///
    /// A build without the `telemetry` feature reports the flags and continues
    /// without OTLP. `tool` names the example in the warning (`qa_run`,
    /// `soak_headless`), so the suggested rebuild command is copy-pasteable.
    pub fn start(tool: &str, enabled: bool, metrics_port: u16) -> Self {
        if !enabled {
            return Self::idle();
        }

        #[cfg(not(feature = "telemetry"))]
        {
            eprintln!(
                "{tool}: сборка без feature telemetry — --debug-trace/--metrics-endpoint \
                 проигнорированы (порт {metrics_port}); соберите: cargo run -p max_app \
                 --example {tool} --features telemetry"
            );

            Self::idle()
        }

        #[cfg(feature = "telemetry")]
        {
            let runtime = match tokio::runtime::Builder::new_multi_thread()
                .enable_all()
                .build()
            {
                Ok(runtime) => runtime,
                Err(error) => {
                    eprintln!("{tool}: не удалось запустить runtime телеметрии: {error}");
                    return Self::idle();
                }
            };

            let config = max_app::telemetry::TelemetryConfig::otlp(
                metrics_port,
                tracing_subscriber::filter::LevelFilter::INFO,
            );
            let guard = runtime.block_on(max_app::telemetry::init(Some(config)));

            Self {
                _guard: guard,
                _runtime: Some(runtime),
            }
        }
    }
}
