//! The driver's **own** deterministic RNG (`ai-plugin-design.md` §4.6.6).
//!
//! A driver may not touch the simulation's generator: `GameState::rng` is not part of
//! the observation (N2, §3.5.2), and reading it would shift the consumption of the
//! generator that produces the snapshot/CRC — the determinism risk the design closes.
//! The driver therefore carries its own `xoshiro256**` stream, seeded by the **host**
//! from the match configuration:
//!
//! ```text
//! driver_seed = hash(match_seed, driver_id, slot, DRIVER_API_VERSION)
//! ```
//!
//! `match_seed` is the same seed the replay header carries (`LocalSetup.seed` /
//! `LobbyGameSettings.rng_seed`), so a replayed match reproduces the driver's dice
//! exactly, and two runs of one seed produce identical commands (the P2 gate
//! "determinism of the driver RNG").
//!
//! The hash is FNV-1a 64 over a fixed byte layout with a domain separator, finished by
//! the SplitMix64 finalizer. No `std::collections::hash_map::DefaultHasher`: its
//! algorithm is not part of the language contract, and a toolchain bump must not change
//! a replay.
//!
//! The generator itself is `xoshiro256**` (public-domain algorithm, integer-only,
//! identical on every target) — the same family the design names, but a **separate**
//! instance: reusing [`max_core::rng::Randomizer`] would be harmless in principle, but
//! the driver must not depend on the simulation's internal layout, and the driver RNG
//! is documented as its own stream.

/// Domain separator of the driver-seed hash (a change is a replay-breaking change).
pub const DRIVER_SEED_DOMAIN: &str = "max-drivers/driver-seed/v1";

/// FNV-1a 64 offset basis.
const FNV_OFFSET: u64 = 0xCBF2_9CE4_8422_2325;
/// FNV-1a 64 prime.
const FNV_PRIME: u64 = 0x0000_0100_0000_01B3;

/// The seed of one driver, computed by the host (`driver_seed` of §4.6.6).
///
/// * `match_seed` — the seed of the match (`LocalSetup.seed`, replay header);
/// * `driver_id` — the stable driver id of the manifest (`"plugin.bt-tree"`, …);
/// * `slot` — the slot the driver leads;
/// * `api_version` — [`crate::DRIVER_API_VERSION`], so an ABI bump reseeds instead of
///   silently changing a replay of an older driver.
pub fn driver_seed(
    match_seed: u32,
    driver_id: &str,
    slot: max_core::team::TeamId,
    api_version: u16,
) -> u64 {
    let mut hash = fnv1a(FNV_OFFSET, DRIVER_SEED_DOMAIN.as_bytes());

    hash = fnv1a(hash, &match_seed.to_le_bytes());
    // Length-prefixed so that two ids cannot collide by concatenation ("ab"+"c" vs "a"+"bc").
    hash = fnv1a(hash, &(driver_id.len() as u64).to_le_bytes());
    hash = fnv1a(hash, driver_id.as_bytes());
    hash = fnv1a(hash, &[slot.0]);
    hash = fnv1a(hash, &api_version.to_le_bytes());

    splitmix64_finish(hash)
}

/// One step of FNV-1a 64.
fn fnv1a(mut hash: u64, bytes: &[u8]) -> u64 {
    for byte in bytes {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }

    hash
}

/// The SplitMix64 finalizer (avalanches the seed so that nearby match seeds do not
/// produce correlated driver streams).
fn splitmix64_finish(mut value: u64) -> u64 {
    value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
    value = (value ^ (value >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
    value = (value ^ (value >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);

    value ^ (value >> 31)
}

/// The driver's own `xoshiro256**` generator.
///
/// Deterministic, integer-only and independent of the simulation (`GameState::rng` is
/// never read, N2). All methods are `const`-free and allocation-free.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DriverRng {
    state: [u64; 4],
    /// Numbers produced since the seeding (diagnostics/tests).
    draws: u64,
}

impl DriverRng {
    /// The generator of one driver seed (SplitMix64 expansion of `seed`).
    pub fn from_seed(seed: u64) -> Self {
        let mut state = [0u64; 4];
        let mut value = seed;

        for word in &mut state {
            value = value.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut mixed = value;
            mixed = (mixed ^ (mixed >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            mixed = (mixed ^ (mixed >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            *word = mixed ^ (mixed >> 31);
        }

        // An all-zero state is the single fixed point of xoshiro: it cannot happen here
        // (the mixing above is a bijection), but the guard keeps the invariant local.
        if state == [0; 4] {
            state[0] = 0x9E37_79B9_7F4A_7C15;
        }

        Self { state, draws: 0 }
    }

    /// The generator of a driver slot (§4.6.6): `hash(match_seed, driver_id, slot, api)`.
    pub fn for_driver(
        match_seed: u32,
        driver_id: &str,
        slot: max_core::team::TeamId,
        api_version: u16,
    ) -> Self {
        Self::from_seed(driver_seed(match_seed, driver_id, slot, api_version))
    }

    /// Numbers produced since the seeding.
    pub const fn draws(&self) -> u64 {
        self.draws
    }

    /// The next 64-bit value.
    pub fn next_u64(&mut self) -> u64 {
        let result = self.state[1].wrapping_mul(5).rotate_left(7).wrapping_mul(9);
        let t = self.state[1] << 17;

        self.state[2] ^= self.state[0];
        self.state[3] ^= self.state[1];
        self.state[1] ^= self.state[2];
        self.state[0] ^= self.state[3];
        self.state[2] ^= t;
        self.state[3] = self.state[3].rotate_left(45);
        self.draws += 1;

        result
    }

    /// The next 32-bit value.
    pub fn next_u32(&mut self) -> u32 {
        (self.next_u64() >> 32) as u32
    }

    /// A value in `0..bound`; `0` when `bound == 0` (no draw is consumed then).
    pub fn below(&mut self, bound: u32) -> u32 {
        if bound == 0 {
            return 0;
        }

        // Modulo is biased for a non-power-of-two bound, but the bias is irrelevant for
        // tie-breaking and keeps the stream replayable without a rejection loop (a
        // rejection loop would make the number of draws data-dependent).
        self.next_u32() % bound
    }

    /// One of `0..len`, or `None` for an empty choice.
    pub fn choose_index(&mut self, len: usize) -> Option<usize> {
        if len == 0 {
            return None;
        }

        let bound = u32::try_from(len).unwrap_or(u32::MAX);

        Some(self.below(bound) as usize)
    }

    /// `true` with `percent` percent probability.
    pub fn percent(&mut self, percent: u32) -> bool {
        self.below(100) < percent.min(100)
    }
}

#[cfg(test)]
#[path = "rng_tests.rs"]
mod tests;
