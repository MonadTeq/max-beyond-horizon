//! Unit tests of the RGBA preview of bank index maps (`art-bank::render`).

use super::*;
use max_render::palette::PALETTE_SIZE;

/// A palette whose every entry is distinct, so a swapped index is visible.
fn test_palette() -> PreviewPalette {
    let mut rgb = [[0_u8; 3]; PALETTE_SIZE];

    for (index, color) in rgb.iter_mut().enumerate() {
        *color = [index as u8, 255, 0];
    }

    PreviewPalette::from_rgb(rgb)
}

#[test]
fn painted_texels_take_the_identity_colour_and_transparent_stay_empty() {
    let index_map = [
        1, 0, 0, 255, // palette index 1, painted
        7, 0, 0, 0, // payload 7 but unpainted: the index must not leak through
        0, 0, 0, 255, // index 0 is a real colour as well
        200, 0, 0, 128, // partial coverage is still a painted texel: full alpha
    ];
    let rgba = rgba_preview(&index_map, &test_palette()).unwrap();

    assert_eq!(&rgba[0..4], &[1, 255, 0, 255]);
    assert_eq!(&rgba[4..8], &[0, 0, 0, 0], "transparent background");
    assert_eq!(&rgba[8..12], &[0, 255, 0, 255]);
    assert_eq!(&rgba[12..16], &[200, 255, 0, 255]);
    assert_eq!(rgba.len(), index_map.len(), "the preview keeps the size");
}

#[test]
fn a_buffer_that_is_not_rgba_is_rejected() {
    assert!(rgba_preview(&[1, 2, 3], &test_palette()).is_err());
}

#[test]
fn only_patterns_are_case_insensitive_substrings() {
    let none: Vec<String> = Vec::new();
    assert!(tag_selected("unit_sprite_BOMBER_000_x4", &none));

    let bomber = vec!["unit_sprite_bomber".to_string()];
    assert!(tag_selected("unit_sprite_BOMBER_000_x4", &bomber));
    assert!(!tag_selected("unit_sprite_TANK_000_x4", &bomber));

    let several = vec!["BOMBER".to_string(), "TANK".to_string()];
    assert!(
        tag_selected("unit_sprite_TANK_000_x4", &several),
        "any pattern selects the tag"
    );
}

#[test]
fn render_writes_only_the_selected_scale_of_a_unit_sprite() {
    let root =
        std::env::temp_dir().join(format!("art-bank-render-selection-{}", std::process::id()));
    let input = root.join("sources_x4");
    let output = root.join("preview");
    std::fs::create_dir_all(&input).unwrap();

    let one_pixel = [3_u8, 0, 0, 255];

    png::write(
        &input.join("unit_sprite_BOMBER_000_x4.png"),
        1,
        1,
        &one_pixel,
    )
    .unwrap();
    png::write(&input.join("unit_sprite_TANK_000_x4.png"), 1, 1, &one_pixel).unwrap();
    png::write(
        &input.join("unit_sprite_BOMBER_001_x2.png"),
        1,
        1,
        &one_pixel,
    )
    .unwrap();
    png::write(
        &input.join("unit_shadow_BOMBER_000_x4.png"),
        1,
        1,
        &[9, 0, 0, 255],
    )
    .unwrap();
    png::write(
        &input.join("terrain_tile_GREEN_1_000_x4.png"),
        1,
        1,
        &one_pixel,
    )
    .unwrap();

    let mut paths = Vec::new();
    collect_pngs(&input, &mut paths).unwrap();
    paths.sort();

    let summary = render_files(
        &paths,
        &output,
        &test_palette(),
        &[4],
        &["bomber".to_string()],
        Background::None,
    )
    .unwrap();

    assert_eq!(summary.scales.get(&4), Some(&1));
    assert_eq!(summary.filtered, 1, "TANK was filtered out by --only");
    assert_eq!(summary.skipped, 2, "shadow and terrain are not index maps");
    assert_eq!(
        summary.bytes,
        std::fs::metadata(output.join("unit_sprite_BOMBER_000_x4.png"))
            .unwrap()
            .len()
    );

    let (width, height, rgba) = png::read(&output.join("unit_sprite_BOMBER_000_x4.png")).unwrap();
    assert_eq!((width, height), (1, 1));
    assert_eq!(rgba, vec![3, 255, 0, 255], "colour comes from the palette");

    assert!(!output.join("unit_sprite_TANK_000_x4.png").exists());
    assert!(!output.join("unit_sprite_BOMBER_001_x2.png").exists());

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn the_review_background_is_composited_under_the_preview() {
    let root = std::env::temp_dir().join(format!("art-bank-render-bg-{}", std::process::id()));
    let input = root.join("sources_x4");
    std::fs::create_dir_all(&input).unwrap();

    // Two texels: one painted (index 3), one transparent.
    png::write(
        &input.join("unit_sprite_BOMBER_000_x4.png"),
        2,
        1,
        &[3, 0, 0, 255, 4, 0, 0, 0],
    )
    .unwrap();

    let mut paths = Vec::new();
    collect_pngs(&input, &mut paths).unwrap();

    render_files(
        &paths,
        &root.join("preview"),
        &test_palette(),
        &[4],
        &[],
        Background::Magenta,
    )
    .unwrap();

    let (_width, _height, rgba) =
        png::read(&root.join("preview/unit_sprite_BOMBER_000_x4.png")).unwrap();

    assert_eq!(&rgba[0..4], &[3, 255, 0, 255], "palette colour is kept");
    assert_eq!(
        &rgba[4..8],
        &[255, 0, 255, 255],
        "background fills only A = 0"
    );

    std::fs::remove_dir_all(&root).ok();
}

#[test]
fn a_selection_that_matches_nothing_is_an_error() {
    let root = std::env::temp_dir().join(format!("art-bank-render-empty-{}", std::process::id()));
    let input = root.join("sources_x4");
    std::fs::create_dir_all(&input).unwrap();
    png::write(
        &input.join("unit_sprite_BOMBER_000_x4.png"),
        1,
        1,
        &[1, 0, 0, 255],
    )
    .unwrap();

    let mut paths = Vec::new();
    collect_pngs(&input, &mut paths).unwrap();

    let error = render_files(
        &paths,
        &root.join("preview"),
        &test_palette(),
        &[4],
        &["COMMANDO".to_string()],
        Background::None,
    )
    .unwrap_err();

    assert!(error.to_string().contains("no unit-sprite index map"));

    std::fs::remove_dir_all(&root).ok();
}
