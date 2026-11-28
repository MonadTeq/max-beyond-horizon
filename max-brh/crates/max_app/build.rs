//! Build script: stage the real V70 save fixtures for the integration tests.
//!
//! `max_app` reads the campaign saves from `tests/data` (its own copy or the
//! `max_core` fixture) or straight from the licensed `max-original/`; none of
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
                "../../../max-original/SAVE1.CAM",
            ],
        },
        TestFixture {
            name: "save2_v70.cam",
            sources: &[
                "tests/data/save2_v70.cam",
                "../max_core/tests/data/save2_v70.cam",
                "../../../max-original/SAVE2.CAM",
            ],
        },
    ]);

    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR must be set"))
        .join("test-data");
    let complete = ["save1_v70.cam", "save2_v70.cam"].iter().all(|name| {
        fs::metadata(out_dir.join(name))
            .map(|metadata| metadata.len() > 0)
            .unwrap_or(false)
    });

    println!("cargo:rustc-check-cfg=cfg(has_original_data)");

    if complete {
        println!("cargo:rustc-cfg=has_original_data");
    }
}
