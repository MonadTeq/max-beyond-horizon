//! Integration test: the ×4 bank is **reproducible** from the frozen originals.
//!
//! `meta/sources.sha256` is the freeze contract of the art bank: once a source is
//! committed, the exact bytes are pinned. The ×4 bank is not committed (owner
//! decision 2026-11-29) — it is regenerated on demand with
//! `art-bank extract --scales 4`. This test is the gate of that promise: a fresh
//! nearest extract has to reproduce every frozen SHA-256 byte for byte.
//!
//! It needs `origins/max-original/` (the licensed Interplay data, which CI does not have)
//! and the frozen bank, so it skips itself when either is absent. Because the
//! extract is a deterministic nearest upscale — no model, no upscaler — the replay
//! is meaningful wherever the original data is present, including a developer
//! machine and a job that mounts the data. The coder-version drift it guards
//! against is pinned by `Cargo.lock`; a changed `image`/PNG encoder therefore
//! trips this test, by design.

use std::path::PathBuf;

use art_bank::bank::ArtBank;
use art_bank::extract;

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("the crate lives in <repo>/qa/tools/art-bank")
}

#[test]
fn the_x4_bank_reproduces_from_the_frozen_originals() {
    let root = repo_root();

    if !root.join("origins/max-original/MAX.RES").is_file() {
        eprintln!("skipped: origins/max-original/MAX.RES отсутствует (CI не может гонять гейт)");

        return;
    }

    let bank = ArtBank::new(&root);

    if !bank.meta().join("sources.sha256").is_file() || !bank.sources(4).is_dir() {
        eprintln!("skipped: art-bank frozen sources отсутствуют (выполните `extract`)");

        return;
    }

    let summary = extract::reproduce(&bank, 4).expect("the x4 replay runs");

    assert!(
        summary.files > 0,
        "the replay produced no files: {}",
        summary.directory.display()
    );
    assert!(
        summary.passed(),
        "x4 replay differs from meta/sources.sha256: {} matched, {} mismatched, \
         {} missing, {} extra (replay at {})",
        summary.matched,
        summary.mismatched.len(),
        summary.missing.len(),
        summary.extra.len(),
        summary.directory.display()
    );

    eprintln!(
        "x4 replay: {}/{} files match the freeze list ({})",
        summary.matched,
        summary.files,
        summary.directory.display()
    );
}
