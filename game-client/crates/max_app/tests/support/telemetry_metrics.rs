//! `ManualReader`-backed metric snapshot helpers for the telemetry gates.
//!
//! Split from `tests/telemetry.rs` to keep that file under the 800-raw-line
//! test limit (HR-2.2/D11). Included only with the `telemetry` feature.

use std::sync::{Arc, Weak};

use opentelemetry_sdk::error::OTelSdkResult;
use opentelemetry_sdk::metrics::data::{Gauge, Histogram, ResourceMetrics, Sum};
use opentelemetry_sdk::metrics::reader::MetricReader;
use opentelemetry_sdk::metrics::{
    InstrumentKind, ManualReader, MetricResult, Pipeline, SdkMeterProvider, Temporality,
};

/// One attribute set and its recorded value.
pub type Point = (Vec<(String, String)>, u64);

/// A `MetricReader` over a shared [`ManualReader`] so the test keeps a handle
/// after the provider has been built.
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

/// Installs a fresh manual provider as the process-global meter provider.
pub fn install() -> (Arc<ManualReader>, SdkMeterProvider) {
    let reader = Arc::new(ManualReader::builder().build());
    let provider = SdkMeterProvider::builder()
        .with_reader(SharedReader(reader.clone()))
        .build();
    opentelemetry::global::set_meter_provider(provider.clone());

    (reader, provider)
}

/// Collects the current metric snapshot.
pub fn collect(reader: &ManualReader) -> ResourceMetrics {
    let mut metrics = ResourceMetrics {
        resource: opentelemetry_sdk::Resource::builder().build(),
        scope_metrics: Vec::new(),
    };
    MetricReader::collect(reader, &mut metrics).expect("collect metrics");

    metrics
}

/// The attribute set of one data point as `(key, value)` pairs.
fn attributes(point: &[opentelemetry::KeyValue]) -> Vec<(String, String)> {
    point
        .iter()
        .map(|kv| (kv.key.as_str().to_owned(), kv.value.to_string()))
        .collect()
}

/// The value of `key` in one attribute set.
pub fn attr<'a>(attributes: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attributes
        .iter()
        .find(|(name, _)| name == key)
        .map(|(_, value)| value.as_str())
}

/// The `Sum<u64>` data points of one counter.
pub fn counter_points(metrics: &ResourceMetrics, name: &str) -> Vec<Point> {
    let mut points = Vec::new();

    for scope in &metrics.scope_metrics {
        for metric in &scope.metrics {
            if metric.name != name {
                continue;
            }

            if let Some(sum) = metric.data.as_any().downcast_ref::<Sum<u64>>() {
                for point in &sum.data_points {
                    points.push((attributes(&point.attributes), point.value));
                }
            }
        }
    }

    points
}

/// The `Sum<f64>` data points of one counter (CPU seconds are fractional).
pub fn counter_f64_points(
    metrics: &ResourceMetrics,
    name: &str,
) -> Vec<(Vec<(String, String)>, f64)> {
    let mut points = Vec::new();

    for scope in &metrics.scope_metrics {
        for metric in &scope.metrics {
            if metric.name != name {
                continue;
            }

            if let Some(sum) = metric.data.as_any().downcast_ref::<Sum<f64>>() {
                for point in &sum.data_points {
                    points.push((attributes(&point.attributes), point.value));
                }
            }
        }
    }

    points
}

/// The `Gauge<u64>` data points of one gauge.
pub fn gauge_points(metrics: &ResourceMetrics, name: &str) -> Vec<Point> {
    let mut points = Vec::new();

    for scope in &metrics.scope_metrics {
        for metric in &scope.metrics {
            if metric.name != name {
                continue;
            }

            if let Some(gauge) = metric.data.as_any().downcast_ref::<Gauge<u64>>() {
                for point in &gauge.data_points {
                    points.push((attributes(&point.attributes), point.value));
                }
            }
        }
    }

    points
}

/// `(attributes, count, sum)` of one histogram.
pub fn histogram_points(
    metrics: &ResourceMetrics,
    name: &str,
) -> Vec<(Vec<(String, String)>, u64, f64)> {
    let mut points = Vec::new();

    for scope in &metrics.scope_metrics {
        for metric in &scope.metrics {
            if metric.name != name {
                continue;
            }

            if let Some(histogram) = metric.data.as_any().downcast_ref::<Histogram<f64>>() {
                for point in &histogram.data_points {
                    points.push((attributes(&point.attributes), point.count, point.sum));
                }
            }
        }
    }

    points
}

/// `(attributes, upper bounds)` of one histogram (the implied `+Inf` excluded).
pub fn histogram_bounds(
    metrics: &ResourceMetrics,
    name: &str,
) -> Vec<(Vec<(String, String)>, Vec<f64>)> {
    let mut points = Vec::new();

    for scope in &metrics.scope_metrics {
        for metric in &scope.metrics {
            if metric.name != name {
                continue;
            }

            if let Some(histogram) = metric.data.as_any().downcast_ref::<Histogram<f64>>() {
                for point in &histogram.data_points {
                    points.push((attributes(&point.attributes), point.bounds.clone()));
                }
            }
        }
    }

    points
}
