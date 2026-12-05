//! Unit tests of the pure adapter selection (`gpu_adapter.rs`).
//!
//! The device itself needs a GPU, so what is tested here is the decision layer:
//! which class a requested adapter name resolves to, when the fallback fires and
//! how a one-adapter machine collapses the list. The device-creation probe is
//! covered by the `gpu_aa` example (manual gate).

use super::*;

fn two_adapters() -> GpuAdapters {
    GpuAdapters::new(
        Some("NVIDIA GeForce RTX 3080 Ti".to_string()),
        Some("Intel(R) UHD Graphics 630".to_string()),
    )
}

#[test]
fn one_adapter_collapses_the_list() {
    let single = GpuAdapters::new(
        Some("AMD Radeon RX 7900".to_string()),
        Some("AMD Radeon RX 7900".to_string()),
    );

    assert_eq!(single.names(), vec!["AMD Radeon RX 7900".to_string()]);
    assert_eq!(single.low(), None);
    assert_eq!(
        single.class_of("AMD Radeon RX 7900"),
        Some(GpuAdapterClass::HighPerformance)
    );

    let empty = GpuAdapters::new(Some("  ".to_string()), None);
    assert!(empty.is_empty());
    assert!(empty.names().is_empty());
}

#[test]
fn two_adapters_are_listed_by_name_in_dialog_order() {
    let adapters = two_adapters();

    assert_eq!(
        adapters.names(),
        vec![
            "NVIDIA GeForce RTX 3080 Ti".to_string(),
            "Intel(R) UHD Graphics 630".to_string()
        ]
    );
    assert_eq!(
        adapters.class_of("Intel(R) UHD Graphics 630"),
        Some(GpuAdapterClass::LowPower)
    );
    assert_eq!(
        adapters.class_of("nvidia geforce rtx 3080 ti"),
        Some(GpuAdapterClass::HighPerformance),
        "a driver-reported name is matched case-insensitively"
    );
}

#[test]
fn the_adapter_class_controls_sdls_prefer_low_power_property() {
    assert!(!GpuAdapterClass::HighPerformance.prefer_low_power());
    assert!(GpuAdapterClass::LowPower.prefer_low_power());
    assert_eq!(
        GpuAdapterClass::parse("LOW-POWER"),
        Some(GpuAdapterClass::LowPower)
    );
    assert_eq!(
        GpuAdapterClass::parse("discrete"),
        Some(GpuAdapterClass::HighPerformance)
    );
    assert_eq!(
        GpuAdapterClass::parse("integrated"),
        Some(GpuAdapterClass::LowPower)
    );
    assert_eq!(GpuAdapterClass::parse("nonsense"), None);
}

#[test]
fn auto_and_an_absent_setting_keep_sdls_default() {
    for value in [None, Some(""), Some("   "), Some("auto"), Some("AUTO")] {
        let resolution = two_adapters().resolve(value);

        assert_eq!(resolution.class, GpuAdapterClass::HighPerformance);
        assert_eq!(resolution.requested, None);
        assert!(!resolution.fell_back, "{value:?} is not a fallback");
    }
}

#[test]
fn a_chosen_adapter_name_selects_its_class() {
    let adapters = two_adapters();

    let low = adapters.resolve(Some("Intel(R) UHD Graphics 630"));
    assert_eq!(low.class, GpuAdapterClass::LowPower);
    assert!(!low.fell_back);
    assert_eq!(low.name(&adapters), Some("Intel(R) UHD Graphics 630"));

    let high = adapters.resolve(Some(" NVIDIA GeForce RTX 3080 Ti "));
    assert_eq!(high.class, GpuAdapterClass::HighPerformance);
    assert!(!high.fell_back);
}

#[test]
fn a_class_token_still_selects_the_class_of_a_probed_adapter() {
    let adapters = two_adapters();

    let low = adapters.resolve(Some("low-power"));
    assert_eq!(low.class, GpuAdapterClass::LowPower);
    assert!(!low.fell_back);
    assert_eq!(low.name(&adapters), Some("Intel(R) UHD Graphics 630"));
}

#[test]
fn an_unknown_adapter_falls_back_to_high_performance_visibly() {
    // The adapter of the file is gone (a driver update renamed it, or the
    // machine has no such GPU): the run continues on the default adapter, but
    // the resolution reports the fallback so the caller can log it.
    let adapters = two_adapters();

    let gone = adapters.resolve(Some("Voodoo3 3000"));
    assert_eq!(gone.class, GpuAdapterClass::HighPerformance);
    assert!(gone.fell_back);
    assert_eq!(gone.requested.as_deref(), Some("Voodoo3 3000"));

    // No probe at all (Vulkan unavailable): the request cannot be honoured
    // either, and `Auto` itself is not a fallback.
    let none = GpuAdapters::default();
    assert_eq!(
        none.resolve(Some("low-power")).class,
        GpuAdapterClass::HighPerformance
    );
    assert!(none.resolve(Some("low-power")).fell_back);
    assert!(!none.resolve(None).fell_back);
}
