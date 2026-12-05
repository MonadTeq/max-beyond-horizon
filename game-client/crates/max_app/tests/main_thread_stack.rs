//! The Windows client must reserve a main-thread stack large enough to create a match.
//!
//! Oracle of the failure: a release build made from the repository root
//! (`cargo build --release --manifest-path game-client/Cargo.toml`) linked the PE default
//! of 1 MiB, because the workspace `.cargo/config.toml` with `/STACK:8388608` is read
//! from the invocation directory only. Confirming the landing site runs the match
//! creation (`GameManager_InitGame`: map generation, resources, deployment of the
//! starting armies) and the client died with `STATUS_STACK_OVERFLOW` (0xC00000FD) in
//! `__chkstk` — WER `AppCrash_max-brh.exe`, fault offset `0x6b0dd7`.
//!
//! `max_app/build.rs` now emits the link argument itself, so every linkable target of
//! the package carries the reserve whatever the caller's working directory is. This
//! test parses the PE headers of the test executable (and of the client binary when it
//! was built) and fails if the reserve regresses.
#![cfg(windows)]

use std::path::{Path, PathBuf};

/// Size of the main-thread stack the client needs (8 MiB, the workspace convention).
const REQUIRED_STACK: u64 = 8 * 1024 * 1024;

/// `SizeOfStackReserve` of a PE32+ image (`IMAGE_OPTIONAL_HEADER64`).
fn pe_stack_reserve(path: &Path) -> Option<u64> {
    let bytes = std::fs::read(path).ok()?;

    if bytes.get(0..2)? != b"MZ" {
        return None;
    }

    let pe_offset =
        usize::try_from(i32::from_le_bytes(bytes.get(0x3C..0x40)?.try_into().ok()?)).ok()?;

    if bytes.get(pe_offset..pe_offset + 4)? != b"PE\0\0" {
        return None;
    }

    let optional = pe_offset + 24;
    let magic = u16::from_le_bytes(bytes.get(optional..optional + 2)?.try_into().ok()?);

    if magic != 0x20B {
        // PE32 (not PE32+) — the 64-bit client is always PE32+.
        return None;
    }

    // `SizeOfStackReserve` is the 8-byte field at optional-header offset 0x48.
    let offset = optional + 0x48;

    Some(u64::from_le_bytes(
        bytes.get(offset..offset + 8)?.try_into().ok()?,
    ))
}

/// The client binary next to the test executable (`target/<profile>/max-brh.exe`).
fn client_binary() -> Option<PathBuf> {
    let test_exe = std::env::current_exe().ok()?;
    let profile_dir = test_exe.parent()?.parent()?;

    ["max-brh.exe", "max_brh.exe"]
        .into_iter()
        .map(|name| profile_dir.join(name))
        .find(|path| path.is_file())
}

/// The regression property: the linked image reserves at least 8 MiB for the main
/// thread, so `start_local_game` cannot overflow the default 1 MiB stack at the moment
/// the landing site is confirmed.
#[test]
fn the_client_reserves_eight_megabytes_of_main_thread_stack() {
    let test_exe = std::env::current_exe().expect("test executable path");
    let reserve = pe_stack_reserve(&test_exe).expect("the test executable must be a PE32+ image");

    assert!(
        reserve >= REQUIRED_STACK,
        "the linked stack reserve is {reserve} bytes instead of {REQUIRED_STACK}: \
         `max_app/build.rs` must pass /STACK:8388608 (msvc) — with the default 1 MiB \
         the client dies with STATUS_STACK_OVERFLOW when the landing site is confirmed"
    );

    if let Some(client) = client_binary() {
        let reserve = pe_stack_reserve(&client)
            .unwrap_or_else(|| panic!("{}: not a PE32+ image", client.display()));

        assert!(
            reserve >= REQUIRED_STACK,
            "{}: the linked stack reserve is {reserve} bytes instead of {REQUIRED_STACK}",
            client.display()
        );
    }
}
