//! Phase 7 gates: the presentation/business-logic boundary is enforced, not
//! documented.
//!
//! Two locks:
//!
//! 1. **Compile-time shape of the frame producers.** `App::render_frame` and
//!    `App::render_frame_hd` are coerced to shared-reference function pointers.
//!    A frame producer that gained `&mut self` (the simulation mutation channel)
//!    would stop compiling this file — a render path cannot take the application
//!    mutably.
//! 2. **`max_core` names no presentation type.** The crate manifest carries no
//!    dependency on the render/application crates, and no source line outside a
//!    comment names one (`max_render`, `RgbaBuffer`, `ScreenView`,
//!    `SessionFrame`, `WindowPresentation`, `HdPresenter`, …). The simulation
//!    crate cannot link the presentation layer, so this is the CI lock of the
//!    layer the audit (`docs/analysis/sp-mp-render-audit.md` §3) verified.
//!
//! The QA layer lock scripts (`cicd/scripts/check_render_boundary.py`) run the
//! same manifest/source checks in CI; this file is the always-run copy that
//! `cargo nextest` executes.

use std::path::{Path, PathBuf};

use max_app::{App, HdPresenter, RenderStats};
use max_render::buffer::RgbaBuffer;

/// Presentation identifiers that must not appear in `max_core` code.
const PRESENTATION_NAMES: [&str; 13] = [
    "max_render",
    "max_app",
    "max_assets",
    "max_net",
    "max_drivers",
    "max_ai_llm",
    "RgbaBuffer",
    "SdlWindow",
    "WindowPresentation",
    "SessionFrame",
    "ScreenView",
    "HdPresenter",
    "FrameSink",
];

/// The crate directory of `max_app` (`game-client/crates/max_app`).
fn max_app_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).to_path_buf()
}

/// `game-client/crates` — the sibling crates of the workspace.
fn crates_dir() -> PathBuf {
    max_app_dir()
        .parent()
        .expect("crates/ directory of max_app")
        .to_path_buf()
}

/// The frame producers are `&self`: rendering never owns the application
/// mutably. This test is its own compile-time gate.
#[test]
fn frame_producers_take_a_shared_reference() {
    let _render: fn(&App) -> RgbaBuffer = App::render_frame;
    let _render_stats: fn(&App) -> (RgbaBuffer, RenderStats) = App::render_frame_with_stats;
    let _render_hd: fn(&App, &mut HdPresenter) -> RgbaBuffer = App::render_frame_hd;
    let _render_hd_stats: fn(&App, &mut HdPresenter) -> (RgbaBuffer, RenderStats) =
        App::render_frame_hd_with_stats;
}

/// `max_core/Cargo.toml` does not depend on a presentation crate — the layer is
/// missing from the dependency graph, not merely unused by convention.
#[test]
fn the_simulation_manifest_has_no_presentation_dependency() {
    let manifest = std::fs::read_to_string(crates_dir().join("max_core/Cargo.toml"))
        .expect("max_core/Cargo.toml");
    let code = strip_hash_comments(&manifest);

    for name in [
        "max_render",
        "max_app",
        "max_assets",
        "max_net",
        "max_drivers",
        "max_ai_llm",
    ] {
        assert!(
            !code.contains(name),
            "max_core/Cargo.toml depends on the presentation/application crate `{name}`"
        );
    }
}

/// No `max_core` source line outside a comment names a presentation identifier.
#[test]
fn the_simulation_sources_name_no_presentation_type() {
    let src = crates_dir().join("max_core/src");
    let mut offenders = Vec::new();

    visit(&src, &mut |path| {
        let text = std::fs::read_to_string(path).expect("max_core source file");
        let code = strip_comments(&text);

        for (index, line) in code.lines().enumerate() {
            for name in PRESENTATION_NAMES {
                if line.contains(name) {
                    offenders.push(format!(
                        "{}:{}: {name} in `{line}`",
                        path.display(),
                        index + 1
                    ));
                }
            }
        }
    });

    assert!(
        offenders.is_empty(),
        "max_core must not name the presentation layer:\n{}",
        offenders.join("\n")
    );
}

/// Removes `#` line comments of a TOML manifest (the crate names appear in the
/// comments that explain the layer rule, not in the dependency table).
fn strip_hash_comments(source: &str) -> String {
    source
        .lines()
        .map(|line| line.split('#').next().unwrap_or_default())
        .collect::<Vec<_>>()
        .join("\n")
}

/// Recursive visit of every `.rs` file under `dir`.
fn visit(dir: &Path, f: &mut impl FnMut(&Path)) {
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };

    let mut paths: Vec<PathBuf> = entries
        .filter_map(|entry| entry.ok())
        .map(|e| e.path())
        .collect();
    paths.sort();

    for path in paths {
        if path.is_dir() {
            visit(&path, f);
        } else if path.extension().is_some_and(|extension| extension == "rs") {
            f(&path);
        }
    }
}

/// Removes `//` line comments and `/* … */` block comments (nested), keeping the
/// line structure so an offender can be reported by line number.
///
/// Rust string literals that happen to contain `//` are rare in the manifests and
/// sources guarded here; a false positive surfaces as a readable failure.
fn strip_comments(source: &str) -> String {
    let mut out = String::with_capacity(source.len());
    let bytes = source.as_bytes();
    let mut index = 0;
    let mut depth = 0u32;

    while index < bytes.len() {
        if depth > 0 {
            if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
                depth += 1;
                index += 2;
            } else if bytes[index] == b'*' && bytes.get(index + 1) == Some(&b'/') {
                depth -= 1;
                index += 2;
            } else {
                if bytes[index] == b'\n' {
                    out.push('\n');
                }
                index += 1;
            }
        } else if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'/') {
            while index < bytes.len() && bytes[index] != b'\n' {
                index += 1;
            }
        } else if bytes[index] == b'/' && bytes.get(index + 1) == Some(&b'*') {
            depth = 1;
            index += 2;
        } else {
            out.push(bytes[index] as char);
            index += 1;
        }
    }

    out
}
