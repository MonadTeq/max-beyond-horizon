//! Build script: track the precompiled shaders and the licensed original data.
//!
//! `src/gpu_present.rs` embeds the SPIR-V with `include_bytes!`, and Cargo does
//! **not** rebuild a crate when a file reached only through `include_bytes!`
//! changes — a recompiled `shaders/*.spv` would silently be ignored (the binary
//! keeps the old pass). These directives make the shaders a rebuild dependency.
//!
//! The shaders themselves are precompiled and committed: no GLSL compiler is
//! needed to build the client (`shaders/README.md` documents the regeneration).
//!
//! The real-data tests need `origins/max-original/MAX.RES` and the `CRATER_3.WRL` fixture,
//! none of which is in git. `cfg(has_max_res)`/`cfg(has_crater3)` let them be
//! marked `#[ignore = "original game data is not present..."]` on a clean
//! checkout (a visible skip) and run when the data is there. Adding the data
//! later requires a build-script rerun (touch this file or `cargo clean -p
//! max_render`).

use std::path::PathBuf;

fn main() {
    println!("cargo:rerun-if-changed=shaders/fxaa.vert");
    println!("cargo:rerun-if-changed=shaders/fxaa.frag");
    println!("cargo:rerun-if-changed=shaders/fxaa.vert.spv");
    println!("cargo:rerun-if-changed=shaders/fxaa.frag.spv");
    // SMAA (phase 2, `gpu-aa-design.md`): the shared vertex shader, the three
    // pass shaders, the included reference implementation and the two LUT blobs.
    println!("cargo:rerun-if-changed=shaders/smaa.vert");
    println!("cargo:rerun-if-changed=shaders/smaa.vert.spv");
    println!("cargo:rerun-if-changed=shaders/smaa.hlsl");
    for pass in ["smaa_edge", "smaa_blend", "smaa_neighbor"] {
        println!("cargo:rerun-if-changed=shaders/{pass}.frag");
        println!("cargo:rerun-if-changed=shaders/{pass}.frag.spv");
    }
    println!("cargo:rerun-if-changed=shaders/luts/area_tex.bin");
    println!("cargo:rerun-if-changed=shaders/luts/search_tex.bin");
    // Factory-light glow (`bloom-design.md`): the shared vertex shader and the
    // four passes (bright mask, separable blur, composite).
    println!("cargo:rerun-if-changed=shaders/bloom.vert");
    println!("cargo:rerun-if-changed=shaders/bloom.vert.spv");
    for pass in ["bloom_bright", "bloom_blur", "bloom_composite"] {
        println!("cargo:rerun-if-changed=shaders/{pass}.frag");
        println!("cargo:rerun-if-changed=shaders/{pass}.frag.spv");
    }
    // Raw-GPU sprite pass (`docs/graphics/gpu-sprite-pass-design.md`): the
    // instanced vertex shader, the SDF/quad fragment shaders, the exact shadow
    // compute shader and the map overlay composite.
    for shader in [
        "sdf_sprite.vert",
        "sdf_sprite.frag",
        "sprite_shadow.comp",
        "sprite_quad.frag",
        "sprite_over.frag",
    ] {
        println!("cargo:rerun-if-changed=shaders/{shader}");
        println!("cargo:rerun-if-changed=shaders/{shader}.spv");
    }

    let crate_dir = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set"),
    );
    let repo = crate_dir.join("../../..");

    let max_res = repo.join("origins/max-original/MAX.RES").is_file();
    let crater3 = repo
        .join("game-client/crates/max_assets/tests/data/CRATER_3.WRL")
        .is_file()
        || repo.join("origins/max-original/CRATER_3.WRL").is_file();

    println!("cargo:rustc-check-cfg=cfg(has_max_res)");
    println!("cargo:rustc-check-cfg=cfg(has_crater3)");

    for path in [
        repo.join("origins/max-original/MAX.RES"),
        repo.join("origins/max-original/CRATER_3.WRL"),
        repo.join("game-client/crates/max_assets/tests/data/CRATER_3.WRL"),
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
}
