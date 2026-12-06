// Property rows: PR-T-012, PR-T-016 (docs/qa/property-registry.md §7).
use super::*;

/// PR-T-016: a sampler starts only on request and its own thread stops on drop.
#[test]
fn a_started_sampler_runs_and_stops_on_drop() {
    assert!(!is_running(), "no sampler runs before it is started");

    #[cfg(feature = "telemetry")]
    {
        let sampler = Sampler::start(std::time::Duration::from_millis(1)).expect("sampler thread");
        assert!(is_running(), "the sampler is running after start");

        let before = samples_recorded();
        let deadline = std::time::Instant::now() + std::time::Duration::from_secs(2);

        while samples_recorded() == before && std::time::Instant::now() < deadline {
            std::thread::sleep(std::time::Duration::from_millis(1));
        }

        assert!(
            samples_recorded() > before,
            "the sampler thread must have recorded a sample"
        );

        drop(sampler);
        assert!(!is_running(), "the sampler is stopped after drop");
    }
}

/// PR-T-012: the catalog's bucket boundaries are the shipped explicit set.
#[test]
fn sample_buckets_are_microsecond_scale() {
    assert_eq!(RESOURCE_SAMPLE_BUCKETS_SECONDS[0], 0.000_05);
    assert_eq!(
        *RESOURCE_SAMPLE_BUCKETS_SECONDS
            .last()
            .expect("at least one bucket"),
        0.01
    );
    assert!(
        RESOURCE_SAMPLE_BUCKETS_SECONDS
            .windows(2)
            .all(|pair| pair[0] < pair[1]),
        "the buckets are strictly increasing"
    );
}
