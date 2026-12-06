//! The scoped span-capture layer of the telemetry gates (PR-T-001–PR-T-003,
//! PR-T-022).
//!
//! Split from `tests/telemetry.rs` to keep that file under the 800-raw-line test limit
//! (HR-2.2/Ar8/D11). Tests only: no exporter, no background task — a counting layer on a
//! scoped `tracing_subscriber::registry`.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use tracing::span::{Attributes, Id};
use tracing::Subscriber;
use tracing_subscriber::filter::LevelFilter;
use tracing_subscriber::layer::{Context, Layer, SubscriberExt};
use tracing_subscriber::registry;

/// One closed span: its catalog name and the wall time between open and close.
#[derive(Clone, Debug)]
pub struct ClosedSpan {
    /// The span name (the catalog name, e.g. `game.tick`).
    pub name: String,
    /// The wall time between open and close.
    pub duration: Duration,
    /// The span fields, name → rendered value (`chosen_strategy = "Air"`, …).
    fields: HashMap<String, String>,
}

impl ClosedSpan {
    /// One recorded field, if the span carries it.
    pub fn field(&self, name: &str) -> Option<&str> {
        self.fields.get(name).map(String::as_str)
    }
}

/// Collects span fields as rendered strings (test-only, no exporter).
#[derive(Default)]
struct FieldStrings(Vec<(String, String)>);

impl tracing::field::Visit for FieldStrings {
    fn record_str(&mut self, field: &tracing::field::Field, value: &str) {
        self.0.push((field.name().to_string(), value.to_string()));
    }

    fn record_debug(&mut self, field: &tracing::field::Field, value: &dyn std::fmt::Debug) {
        self.0
            .push((field.name().to_string(), format!("{value:?}")));
    }
}

#[derive(Default)]
pub struct CaptureState {
    starts: HashMap<Id, (String, Instant, HashMap<String, String>)>,
    closed: Vec<ClosedSpan>,
}

/// Records every span the scoped subscriber creates and closes.
#[derive(Clone, Default)]
pub struct CaptureLayer(Arc<Mutex<CaptureState>>);

impl<S: Subscriber> Layer<S> for CaptureLayer {
    fn on_new_span(&self, attrs: &Attributes<'_>, id: &Id, _ctx: Context<'_, S>) {
        let name = attrs.metadata().name().to_owned();
        let mut visitor = FieldStrings::default();

        attrs.record(&mut visitor);

        if let Ok(mut state) = self.0.lock() {
            state.starts.insert(
                id.clone(),
                (name, Instant::now(), visitor.0.into_iter().collect()),
            );
        }
    }

    fn on_record(&self, id: &Id, values: &tracing::span::Record<'_>, _ctx: Context<'_, S>) {
        let mut visitor = FieldStrings::default();

        values.record(&mut visitor);

        if let Ok(mut state) = self.0.lock() {
            if let Some((_, _, fields)) = state.starts.get_mut(id) {
                fields.extend(visitor.0);
            }
        }
    }

    fn on_close(&self, id: Id, _ctx: Context<'_, S>) {
        if let Ok(mut state) = self.0.lock() {
            if let Some((name, started, fields)) = state.starts.remove(&id) {
                let duration = started.elapsed();
                state.closed.push(ClosedSpan {
                    name,
                    duration,
                    fields,
                });
            }
        }
    }
}

impl CaptureLayer {
    /// The closed spans, in close order.
    pub fn closed(&self) -> Vec<ClosedSpan> {
        self.0
            .lock()
            .map(|state| state.closed.clone())
            .unwrap_or_default()
    }

    /// Whether every close observed a strictly positive duration.
    pub fn all_durations_positive(&self) -> bool {
        self.closed()
            .iter()
            .all(|span| span.duration > Duration::ZERO)
    }
}

/// Runs `body` under a scoped subscriber at `level` and returns the capture.
pub fn capture_at<R>(level: LevelFilter, body: impl FnOnce() -> R) -> (R, CaptureLayer) {
    let capture = CaptureLayer::default();
    let subscriber = registry().with(capture.clone()).with(level);

    let result = tracing::subscriber::with_default(subscriber, body);

    (result, capture)
}
