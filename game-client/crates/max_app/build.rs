//! Build script: stage the real V70 save fixtures for the integration tests and
//! embed the project icon into `maxgame.exe` on Windows.
//!
//! `max_app` reads the campaign saves from `tests/data` (its own copy or the
//! `max_core` fixture) or straight from the licensed `origins/max-original/`; none of
//! them is in git. An empty placeholder keeps a clean checkout compiling, and
//! the tests skip with an explicit message. See `build-support/test_data.rs`.
//!
//! `cfg(has_original_data)` tells the tests whether the real saves were staged:
//! a clean checkout marks the real-data tests `#[ignore]` (a visible skip in the
//! JUnit report), a machine with the data runs them.

include!("../../build-support/test_data.rs");

fn main() {
    stage(&[
        TestFixture {
            name: "save1_v70.cam",
            sources: &[
                "tests/data/save1_v70.cam",
                "../max_core/tests/data/save1_v70.cam",
                "../../../origins/max-original/SAVE1.CAM",
            ],
        },
        TestFixture {
            name: "save2_v70.cam",
            sources: &[
                "tests/data/save2_v70.cam",
                "../max_core/tests/data/save2_v70.cam",
                "../../../origins/max-original/SAVE2.CAM",
            ],
        },
    ]);

    let out_dir =
        PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR must be set")).join("test-data");
    let complete = ["save1_v70.cam", "save2_v70.cam"].iter().all(|name| {
        fs::metadata(out_dir.join(name))
            .map(|metadata| metadata.len() > 0)
            .unwrap_or(false)
    });

    println!("cargo:rustc-check-cfg=cfg(has_original_data)");

    if complete {
        println!("cargo:rustc-cfg=has_original_data");
    }

    link_windows_stack();
    embed_windows_icon();
}

/// Embeds `game-assets/game-icon.ico` as the `maxgame.exe` application icon.
///
/// The icon stays in the shared asset bank: no copy is committed with the
/// client. `winres` turns the icon into a PE resource with `rc.exe` on MSVC and
/// `windres` on GNU, so the same code covers both Windows toolchains. Every
/// other target returns before the resource compiler runs, leaving its binaries
/// untouched.
fn embed_windows_icon() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    // The icon lives at the repository root, three levels above the crate.
    let icon = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../../game-assets/game-icon.ico");

    if !icon.is_file() {
        panic!("the Windows client icon is missing: {}", icon.display());
    }

    println!("cargo:rerun-if-changed={}", icon.display());

    let mut resource = winres::WindowsResource::new();
    resource
        .set_icon(icon.to_str().expect("the icon path is not valid UTF-8"))
        .set_language(0x0409)
        .set("ProductName", "M.A.X.: Beyond Rust Horizon")
        .set("FileDescription", "M.A.X.: Beyond Rust Horizon")
        .set("OriginalFilename", "maxgame.exe");
    resource
        .compile()
        .expect("cannot compile the Windows resource with the game icon");
}

/// Links the Windows client with an 8 MiB main-thread stack.
///
/// The PE default is 1 MiB. Creating a match — `GameManager_InitGame`: map
/// generation, resource population and the deployment of the starting armies —
/// needs more than that in a release build. The workspace `.cargo/config.toml`
/// already carries `/STACK:8388608`, but Cargo reads that file from the
/// **invocation directory**: a build started at the repository root
/// (`cargo build --release --manifest-path game-client/Cargo.toml …`) silently linked
/// the 1 MiB default, and the client died with `STATUS_STACK_OVERFLOW`
/// (0xC00000FD, `__chkstk`) exactly when the player confirmed the landing site,
/// i.e. when `start_local_game` generated the match.
///
/// The link argument belongs to the crate, so it can no longer be lost by the
/// caller's working directory. Linux/macOS keep their platform default (8 MiB).
fn link_windows_stack() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    if std::env::var("CARGO_CFG_TARGET_ENV").as_deref() == Ok("msvc") {
        println!("cargo:rustc-link-arg=/STACK:8388608");
    } else {
        println!("cargo:rustc-link-arg=-Wl,--stack,8388608");
    }
}
