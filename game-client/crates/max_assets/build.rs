//! Build script: publish whether the licensed original data is available.
//!
//! None of it is in git (`origins/max-original/`, the `CRATER_3.WRL`/`PATCHES.RES`
//! fixtures). The integration and unit tests that compare against it are marked
//! `#[ignore = "original game data is not present..."]` on a clean checkout, so
//! they show up as a visible skip in the JUnit report instead of silently
//! passing without an assertion. On a machine with the data the tests run.
//!
//! Adding the data later requires a build-script rerun (touch this file or
//! `cargo clean -p max_assets`); the presence is a compile-time fact.

use std::path::PathBuf;

fn main() {
    let crate_dir = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set"),
    );
    let repo = crate_dir.join("../../..");

    let max_res = repo.join("origins/max-original/MAX.RES").is_file();
    let crater3 = crate_dir.join("tests/data/CRATER_3.WRL").is_file()
        || repo.join("origins/max-original/CRATER_3.WRL").is_file();
    let patches_fixture = crate_dir.join("tests/data/PATCHES.RES").is_file();
    let shared = repo.join("origins/max-cpp-port/assets");
    let inventory =
        max_res && shared.join("PATCHES.RES").is_file() && shared.join("maxint.json").is_file();

    for flag in [
        "has_max_res",
        "has_crater3",
        "has_patches_fixture",
        "has_inventory_data",
    ] {
        println!("cargo:rustc-check-cfg=cfg({flag})");
    }

    // Watch the data a present checkout has; a missing directory cannot be
    // watched, and a later addition needs the documented build-script rerun.
    for path in [
        repo.join("origins/max-original/MAX.RES"),
        repo.join("origins/max-original/CRATER_3.WRL"),
        crate_dir.join("tests/data/CRATER_3.WRL"),
        crate_dir.join("tests/data/PATCHES.RES"),
        shared.join("PATCHES.RES"),
        shared.join("maxint.json"),
    ] {
        if path.is_file() {
            println!("cargo:rerun-if-changed={}", path.display());
        }
    }

    if max_res {
        println!("cargo:rustc-cfg=has_max_res");
    }
    if crater3 {
        println!("cargo:rustc-cfg=has_crater3");
    }
    if patches_fixture {
        println!("cargo:rustc-cfg=has_patches_fixture");
    }
    if inventory {
        println!("cargo:rustc-cfg=has_inventory_data");
    }
}
