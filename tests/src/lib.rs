//! Shared support of the `max_tests` integrator crate (Ar1).
//!
//! `docs/qa/test-infrastructure-design.md` §3.1: the integrator keeps shared
//! fixtures and helpers in `src/lib.rs` (non-test code), while each category is
//! one `[[test]]` target under `tests/<category>/main.rs`. The helper module is
//! deliberately dependency-free: `cargo check` builds it without any workspace
//! crate, and the category binaries opt in to the crates they drive.
//!
//! The category header convention (`//! Category: <category>`) is enforced by
//! `cicd/scripts/check_test_placement.py` (Ar7, §9.1).

#![forbid(unsafe_code)]

use std::path::PathBuf;

/// The seven integration categories of the integrator (Ar1, §3.4).
///
/// The order is the canonical one of `docs/qa/test-infrastructure-design.md`
/// §3.1 and of the `[[test]]` targets in `Cargo.toml`.
pub const CATEGORIES: [&str; 7] = ["core", "economy", "ai", "net", "units", "ui", "telemetry"];

/// Absolute path of the repository root (the parent of `tests/`).
///
/// Category gates that inspect a canonical file (the telemetry pointer of 2a,
/// the nextest profiles) resolve it from here, so they do not depend on the
/// working directory of the run.
pub fn repo_root() -> PathBuf {
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    manifest
        .parent()
        .map_or_else(|| manifest.clone(), PathBuf::from)
}

/// Absolute path of the `game-client` workspace root.
pub fn game_client_root() -> PathBuf {
    repo_root().join("game-client")
}
