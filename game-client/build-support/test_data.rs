// Shared build-script support for the licensed original game data.
//
// The Interplay data (`origins/max-original/`, `origins/max-cpp-port/assets/`) and the five
// real-data fixtures derived from it are **not** in git (owner decision: only a
// licensed copy may be used). A clean checkout therefore has neither the
// originals nor the fixture copies, while a developer machine usually has both.
//
// Tests that compare against real data must run when the data is present and be
// skipped - with an explicit message - when it is not. `include_bytes!` would
// fail to compile on a clean checkout, so the fixtures are staged into
// `$OUT_DIR/test-data/` here: the first existing source is copied, otherwise an
// empty placeholder is written. The tests guard with `is_empty()` and skip.
//
// Staging is compile-time only: adding the data later requires the build script
// to run again (any source touch or `cargo clean -p <crate>` does that).

use std::fs;
use std::path::PathBuf;

/// One fixture embedded by the crate's tests.
pub struct TestFixture<'a> {
    /// File name under `$OUT_DIR/test-data/` that the tests `include_bytes!`.
    pub name: &'a str,
    /// Crate-relative sources in priority order: the checkout fixture first, the
    /// licensed original second.
    pub sources: &'a [&'a str],
}

/// Stages `fixtures` and watches their sources for rebuilds.
pub fn stage(fixtures: &[TestFixture<'_>]) {
    let crate_dir = PathBuf::from(
        std::env::var_os("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR must be set"),
    );
    let out_dir = PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR must be set"))
        .join("test-data");

    fs::create_dir_all(&out_dir).expect("create the test-data staging directory");

    for fixture in fixtures {
        let mut staged = false;

        for source in fixture.sources {
            let path = crate_dir.join(source);

            if path.is_file() {
                println!("cargo:rerun-if-changed={}", path.display());
                fs::copy(&path, out_dir.join(fixture.name)).unwrap_or_else(|error| {
                    panic!("cannot stage {} from {}: {error}", fixture.name, path.display())
                });
                staged = true;
                break;
            }
        }

        if !staged {
            // Empty placeholder: a clean checkout still compiles, and every test
            // that needs this fixture skips before touching the bytes.
            fs::write(out_dir.join(fixture.name), b"")
                .unwrap_or_else(|error| panic!("cannot write the {} placeholder: {error}", fixture.name));
        }
    }
}
