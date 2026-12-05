//! Unit tests of the preview background compositing (`art-bank::background`).

use super::*;

#[test]
fn magenta_is_the_ai_default_and_none_restores_the_transparent_export() {
    assert_eq!(Background::default(), Background::Magenta);
    assert_eq!(Background::parse("MAGENTA").unwrap(), Background::Magenta);
    assert_eq!(Background::parse("magenta").unwrap(), Background::Magenta);
    assert_eq!(Background::parse("NONE").unwrap(), Background::None);
    assert!(Background::parse("BLUE").is_err());
    assert_eq!(Background::Magenta.name(), "MAGENTA");
    assert_eq!(Background::None.name(), "NONE");
}

#[test]
fn only_transparent_texels_take_the_fill_colour() {
    let mut rgba = vec![
        7, 0, 0, 255, // painted palette index: must survive untouched
        9, 0, 0, 0, // transparent: filled
        3, 0, 0, 128, // partially covered: still painted, not filled
        0, 0, 0, 0, // transparent black: filled as well
    ];

    Background::Magenta.composite(&mut rgba);

    assert_eq!(&rgba[0..4], &[7, 0, 0, 255]);
    assert_eq!(&rgba[4..8], &[255, 0, 255, 255]);
    assert_eq!(&rgba[8..12], &[3, 0, 0, 128], "alpha is not rewritten");
    assert_eq!(&rgba[12..16], &[255, 0, 255, 255]);
}

#[test]
fn none_leaves_the_buffer_byte_identical() {
    let original = vec![1, 2, 3, 0, 4, 5, 6, 255];
    let mut rgba = original.clone();

    Background::None.composite(&mut rgba);

    assert_eq!(rgba, original);
}

#[test]
fn a_non_rgba_buffer_is_filled_in_whole_texels_only() {
    // The function works on complete 4-byte texels; a trailing partial texel is
    // ignored by `chunks_exact_mut`, exactly like the rest of the PNG helpers.
    let mut rgba = vec![0, 0, 0, 0, 9];

    Background::Magenta.composite(&mut rgba);

    assert_eq!(&rgba[0..4], &[255, 0, 255, 255]);
    assert_eq!(rgba[4], 9);
}
