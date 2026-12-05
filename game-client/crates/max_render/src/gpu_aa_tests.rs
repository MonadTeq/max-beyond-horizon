//! Unit tests of the pure GPU-AA geometry (`gpu-aa-design.md`).
//!
//! The SDL3 GPU calls themselves cannot run in `nextest` (no device, no window),
//! so the layer is split: everything that decides *where* the frame is blitted
//! and *with which* FXAA parameters is a pure function and is checked here. The
//! shader pass itself is covered by the `gpu_aa` example (visual gate).

use super::*;
use crate::presentation::ScreenGeometry;
use crate::render_scale::RenderScale;

/// Content rectangle of a 640×480 frame rendered at `S` in an `output × …`
/// drawable — the same chain the window uses.
fn fitted_content(output: (u32, u32), scale: RenderScale) -> PixelRect {
    ScreenGeometry::fit_with_render_scale(output, output, 640, 480, scale).content_rect()
}

/// The render-frame texture the FXAA pass writes and the blit reads.
fn source(scale: RenderScale) -> (u32, u32) {
    scale.render_size()
}

#[test]
fn blit_covers_the_whole_swapchain_without_bars() {
    let content = fitted_content((1280, 960), RenderScale::Hd2);
    assert_eq!(content, PixelRect::new(0, 0, 1280, 960));

    let regions =
        blit_regions(content, source(RenderScale::Hd2), (1280, 960)).expect("the frame is visible");

    assert_eq!(regions.source, (0, 0, 1280, 960));
    assert_eq!(regions.destination, (0, 0, 1280, 960));
}

#[test]
fn blit_letterboxes_a_centred_frame() {
    // 1920×1080 drawable: the 1280×960 render frame is fitted at k = 9/8,
    // 1440×1080 content with 240 px bars.
    let content = fitted_content((1920, 1080), RenderScale::Hd2);
    assert_eq!(content, PixelRect::new(240, 0, 1440, 1080));

    let regions = blit_regions(content, source(RenderScale::Hd2), (1920, 1080))
        .expect("the frame is visible");

    assert_eq!(
        regions.source,
        (0, 0, 1280, 960),
        "the whole render frame is read"
    );
    assert_eq!(
        regions.destination,
        (240, 0, 1440, 1080),
        "the frame is written centred and scaled, the bars are left to the clear"
    );
    assert_ne!(
        (regions.source.2, regions.source.3),
        (regions.destination.2, regions.destination.3),
        "a fractional target scales the source into the destination"
    );
}

#[test]
fn blit_scales_the_fractional_window_targets() {
    // 800×600 from a 640×480 frame: the whole source, the whole drawable.
    let content = fitted_content((800, 600), RenderScale::PixelPerfect);
    assert_eq!(content, PixelRect::new(0, 0, 800, 600));

    let regions = blit_regions(content, (640, 480), (800, 600)).expect("the frame is visible");

    assert_eq!(regions.source, (0, 0, 640, 480));
    assert_eq!(regions.destination, (0, 0, 800, 600));

    // 1280×720 from a 640×480 frame: 960×720 content, 160 px bars.
    let content = fitted_content((1280, 720), RenderScale::PixelPerfect);
    assert_eq!(content, PixelRect::new(160, 0, 960, 720));

    let regions = blit_regions(content, (640, 480), (1280, 720)).expect("the frame is visible");

    assert_eq!(regions.source, (0, 0, 640, 480));
    assert_eq!(regions.destination, (160, 0, 960, 720));
}

#[test]
fn blit_clips_a_frame_larger_than_the_swapchain() {
    // The frame is cropped at the centre when the window is smaller than it:
    // a negative content offset must move the *source*, not the destination.
    let regions = blit_regions(PixelRect::new(-160, 0, 1280, 960), (1280, 960), (1280, 960))
        .expect("part of the frame is visible");

    assert_eq!(regions.source, (160, 0, 1120, 960));
    assert_eq!(regions.destination, (0, 0, 1120, 960));
}

#[test]
fn blit_clips_a_fractional_frame_larger_than_the_swapchain() {
    // 1440 px content of a 1280 px source, cropped 240 px on the left: the
    // source strip starts at 240·1280/1440 = 213.
    let regions = blit_regions(
        PixelRect::new(-240, 0, 1440, 1080),
        (1280, 960),
        (1200, 1080),
    )
    .expect("part of the frame is visible");

    assert_eq!(regions.source, (213, 0, 1067, 960));
    assert_eq!(regions.destination, (0, 0, 1200, 1080));
}

#[test]
fn blit_clips_a_frame_that_overflows_the_bottom_right() {
    let regions = blit_regions(PixelRect::new(0, 0, 1280, 960), (1280, 960), (640, 480))
        .expect("part of the frame is visible");

    assert_eq!(regions.source, (0, 0, 640, 480));
    assert_eq!(regions.destination, (0, 0, 640, 480));
}

#[test]
fn blit_with_nothing_visible_is_none() {
    assert_eq!(
        blit_regions(PixelRect::new(2000, 0, 100, 100), (640, 480), (1280, 960)),
        None,
        "a frame entirely right of the drawable"
    );
    assert_eq!(
        blit_regions(PixelRect::new(0, 1200, 100, 100), (640, 480), (1280, 960)),
        None,
        "a frame entirely below the drawable"
    );
    assert_eq!(
        blit_regions(PixelRect::new(0, 0, 100, 100), (640, 480), (0, 0)),
        None,
        "a zero-sized drawable"
    );
    assert_eq!(
        blit_regions(PixelRect::new(0, 0, 0, 0), (640, 480), (1280, 960)),
        None,
        "an empty frame"
    );
    assert_eq!(
        blit_regions(PixelRect::new(0, 0, 100, 100), (0, 0), (1280, 960)),
        None,
        "an empty render-frame texture"
    );
}

#[test]
fn blit_keeps_the_regions_inside_both_textures() {
    for (output, scale) in [
        ((640, 480), RenderScale::PixelPerfect),
        ((800, 600), RenderScale::PixelPerfect),
        ((1024, 768), RenderScale::PixelPerfect),
        ((1280, 960), RenderScale::Hd2),
        ((1280, 720), RenderScale::PixelPerfect),
        ((1366, 768), RenderScale::PixelPerfect),
        ((1600, 900), RenderScale::PixelPerfect),
        ((1920, 1080), RenderScale::Hd2),
        ((1920, 1440), RenderScale::Hd2),
        ((2560, 1920), RenderScale::Hd4),
        ((1000, 700), RenderScale::Hd2),
        ((400, 300), RenderScale::Hd4),
    ] {
        let content = fitted_content(output, scale);
        let source_size = source(scale);
        let Some(regions) = blit_regions(content, source_size, output) else {
            continue;
        };

        let (sx, sy, sw, sh) = regions.source;
        let (dx, dy, dw, dh) = regions.destination;

        assert!(
            sw > 0 && sh > 0,
            "{output:?} {scale:?}: empty source region"
        );
        assert!(sx + sw <= source_size.0, "{output:?} {scale:?}: source x");
        assert!(sy + sh <= source_size.1, "{output:?} {scale:?}: source y");
        assert!(dx + dw <= output.0, "{output:?} {scale:?}: dest x");
        assert!(dy + dh <= output.1, "{output:?} {scale:?}: dest y");

        // When nothing is cropped the whole render frame is read; a fractional
        // target then scales it into the content rectangle.
        if content.ulx >= 0
            && content.uly >= 0
            && content.ulx + content.width <= output.0 as i32
            && content.uly + content.height <= output.1 as i32
        {
            assert_eq!(
                (sx, sy, sw, sh),
                (0, 0, source_size.0, source_size.1),
                "{output:?} {scale:?}: the whole render frame"
            );
        }
    }
}

#[test]
fn fxaa_params_carry_the_flat_threshold() {
    let params = FxaaParams::new();

    assert_eq!(params.threshold, FXAA_LUMA_THRESHOLD);
    assert_eq!(params.padding, [0.0; 3]);
    assert_eq!(FxaaParams::default(), params);
}

#[test]
fn fxaa_params_threshold_separates_flat_from_edges() {
    // A flat 8-bit area has no luma step at all; a black/white edge has 1.0.
    const {
        assert!(FXAA_LUMA_THRESHOLD > 0.0);
        assert!(FXAA_LUMA_THRESHOLD < 1.0);
        assert!(
            FXAA_LUMA_THRESHOLD < 0.5,
            "a mid-grey edge must still be smoothed"
        );
    }
}

#[test]
fn uniform_block_matches_the_std140_layout() {
    // `{ vec2 texel; float threshold; float padding; }` is 16 bytes.
    assert_eq!(std::mem::size_of::<FxaaParams>(), 16);
    assert_eq!(std::mem::align_of::<FxaaParams>(), 4);
}

#[test]
fn smaa_params_carry_the_render_target_metrics() {
    for scale in [RenderScale::Hd2, RenderScale::Hd4] {
        let (width, height) = scale.render_size();
        let params = SmaaParams::for_size(width, height);

        assert_eq!(
            params.metrics,
            [
                1.0 / width as f32,
                1.0 / height as f32,
                width as f32,
                height as f32
            ]
        );
        assert!((params.metrics[0] * params.metrics[2] - 1.0).abs() < 1e-6);
        assert!((params.metrics[1] * params.metrics[3] - 1.0).abs() < 1e-6);
    }

    // A degenerate size is clamped: a zero width would make the texel step
    // infinite and turn every tap into `NaN`.
    let degenerate = SmaaParams::for_size(0, 0);
    assert_eq!(degenerate.metrics, [1.0, 1.0, 1.0, 1.0]);
}

#[test]
fn smaa_uniform_block_is_one_std140_vec4() {
    assert_eq!(std::mem::size_of::<SmaaParams>(), 16);
    assert_eq!(std::mem::align_of::<SmaaParams>(), 4);
}

#[test]
fn smaa_chain_has_three_passes() {
    // The documentation and the bench name the same pass count: edge detection,
    // blending weights, neighborhood blending (`gpu-aa-design.md`, phase 2).
    assert_eq!(SMAA_PASSES, 3);
}

#[test]
fn smaa_lut_layout_matches_the_reference_textures() {
    // `AreaTex` is 160×560 RG8, `SearchTex` is 64×16 R8 (SMAA 1x reference
    // data, `shaders/luts/`): the sizes are compile-time contracts of the
    // embedded blobs (`gpu_present` asserts the byte lengths).
    assert_eq!((SMAA_AREA_TEX_WIDTH, SMAA_AREA_TEX_HEIGHT), (160, 560));
    assert_eq!((SMAA_SEARCH_TEX_WIDTH, SMAA_SEARCH_TEX_HEIGHT), (64, 16));
    assert_eq!(SMAA_AREA_TEX_BYTES, 179_200);
    assert_eq!(SMAA_SEARCH_TEX_BYTES, 1_024);
    // The shader's packed search size (`SMAA_SEARCHTEX_SIZE = (66, 33)`) is
    // derived from these texels; a different texture would silently shift the
    // search lengths.
    assert_eq!(SMAA_SEARCH_TEX_WIDTH + 2, 66);
    assert_eq!(SMAA_SEARCH_TEX_HEIGHT * 2 + 1, 33);
}
