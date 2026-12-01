//! Unit tests of the driver's own generator (`ai-plugin-design.md` §4.6.6).
//!
//! The property under test is the Ф2 gate the design names: the seed is a deterministic
//! function of `(match_seed, driver_id, slot, DRIVER_API_VERSION)` — no wall-clock, no
//! `DefaultHasher`, no `GameState` — and the stream is reproducible.

use max_core::team::TeamId;

use crate::rng::{driver_seed, DriverRng, DRIVER_SEED_DOMAIN};

/// The same inputs always give the same seed.
#[test]
fn the_driver_seed_is_deterministic() {
    let first = driver_seed(0x5EED_0A11, "plugin.bt-tree", TeamId::GREEN, 1);
    let second = driver_seed(0x5EED_0A11, "plugin.bt-tree", TeamId::GREEN, 1);

    assert_eq!(first, second, "the seed must not depend on the run");
    assert_ne!(first, 0, "a zero seed would weaken the generator");

    // The pinned value: a change of the hash layout (a replay-breaking change) shows up
    // here, exactly like a CRC pin.
    assert_eq!(
        first, 17_548_409_868_672_639_459,
        "the driver seed layout is pinned (ai-plugin-design.md §4.6.6)"
    );
}

/// Every input of the hash changes the seed.
#[test]
fn every_seed_input_matters() {
    let base = driver_seed(7, "plugin.bt-tree", TeamId::GREEN, 1);

    assert_ne!(base, driver_seed(8, "plugin.bt-tree", TeamId::GREEN, 1));
    assert_ne!(base, driver_seed(7, "plugin.bt-tree", TeamId::RED, 1));
    assert_ne!(
        base,
        driver_seed(7, "plugin.scripted-demo", TeamId::GREEN, 1)
    );
    assert_ne!(base, driver_seed(7, "plugin.bt-tree", TeamId::GREEN, 2));
    assert_ne!(base, driver_seed(7, "plugin.bt-tre", TeamId::GREEN, 1));
}

/// The domain separator is part of the hash (a rename-bump changes every seed).
#[test]
fn the_domain_separator_is_versioned() {
    assert!(DRIVER_SEED_DOMAIN.ends_with("/v1"));
}

/// The generator is reproducible and does not degenerate.
#[test]
fn the_generator_stream_is_reproducible() {
    let mut first = DriverRng::from_seed(0x0123_4567_89AB_CDEF);
    let mut second = DriverRng::from_seed(0x0123_4567_89AB_CDEF);

    let left: Vec<u64> = (0..16).map(|_| first.next_u64()).collect();
    let right: Vec<u64> = (0..16).map(|_| second.next_u64()).collect();

    assert_eq!(left, right, "the same seed must give the same stream");
    assert_eq!(first.draws(), 16);
    assert_eq!(
        left.len(),
        left.iter().collect::<std::collections::HashSet<_>>().len(),
        "the stream must not repeat inside a small window"
    );
}

/// Different seeds give different streams (a seed that is ignored would pass the
/// reproducibility test above but fail here).
#[test]
fn different_seeds_differ() {
    let mut left = DriverRng::from_seed(1);
    let mut right = DriverRng::from_seed(2);

    let left: Vec<u64> = (0..8).map(|_| left.next_u64()).collect();
    let right: Vec<u64> = (0..8).map(|_| right.next_u64()).collect();

    assert_ne!(left, right);
}

/// `below`/`choose_index` stay in range and consume one draw each.
#[test]
fn the_bounded_helpers_stay_in_range() {
    let mut rng = DriverRng::from_seed(42);

    for _ in 0..64 {
        assert!(rng.below(7) < 7);
        assert!(rng.below(1) == 0);
        assert_eq!(rng.below(0), 0, "a zero bound draws nothing");
        assert!(rng.choose_index(3).is_some_and(|index| index < 3));
        assert_eq!(rng.choose_index(0), None);
        assert!(rng.percent(100));
        assert!(!rng.percent(0));
    }
}

/// The driver seed of one slot is not the simulation seed (N2: the driver never touches
/// `GameState::rng`; its stream is its own).
#[test]
fn the_driver_seed_differs_from_the_match_seed() {
    let match_seed = 0x5EED_0A11;
    let seed = driver_seed(match_seed, "plugin.bt-tree", TeamId::RED, 1);

    assert_ne!(seed, u64::from(match_seed));
}
