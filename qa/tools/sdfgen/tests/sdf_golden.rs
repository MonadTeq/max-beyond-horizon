//! Golden gate of the SDF coverage contract (G4 of
//! `docs/graphics/sdf-pipeline-design.md`).
//!
//! * integer zoom ×1/×2/×3/×4: the SDF hard threshold is pixel-identical to the
//!   ordinary binary-coverage draw;
//! * fractional zoom ×2.5: the smooth band has partial coverage and differs
//!   from the nearest draw, yet the interior stays byte-identical;
//! * every committed frame in `qa/golden/sdf/` matches a fresh render.

use sdfgen::golden;
use sdfgen::Layout;

fn layout() -> Layout {
    Layout::new(sdfgen::find_root(&[]).expect("repository root"))
}

#[test]
fn the_committed_sdf_goldens_match_a_fresh_render() {
    let layout = layout();
    let rendered = golden::render_all(&layout).expect("the SDF golden set must render");

    assert_eq!(
        rendered.hard_pairs, rendered.hard_equal,
        "at integer zoom the SDF hard threshold must equal the ordinary coverage draw"
    );
    assert_eq!(rendered.hard_pairs, 20, "five tags at x1, x2, x3 and x4");
    assert_eq!(rendered.smooth_pairs, 5, "five fractional x2.5 pairs");
    assert!(
        rendered.smooth_partial_pixels > 0,
        "the smooth band must produce partial-coverage pixels"
    );

    let summary = golden::check(&layout).expect("the golden gate must run");

    assert!(
        summary.ok(),
        "committed golden drift: {}",
        summary.issues.join("; ")
    );
    assert_eq!(summary.matched, summary.frames);
    assert_eq!(summary.frames, 50, "five tags, five zooms, two paths");
}

#[test]
fn the_png_round_trip_is_lossless_for_the_golden_frames() {
    let layout = layout();
    let rendered = golden::render_all(&layout).expect("the SDF golden set must render");
    let frame = rendered
        .frames
        .iter()
        .find(|frame| frame.name == "TANK_000_sdf_x2.png")
        .expect("the TANK x2 SDF frame");

    let decoded = image::open(layout.golden().join(&frame.name))
        .expect("the committed PNG")
        .to_rgb8();

    assert_eq!(decoded.dimensions(), (frame.width, frame.height));
    assert_eq!(decoded.into_raw(), frame.rgb);
}
