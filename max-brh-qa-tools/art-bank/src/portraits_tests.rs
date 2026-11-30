//! Unit tests of the portrait tag contract and the index expansion.

use super::{expand_indices, portrait_frame_tag, portrait_tag, PORTRAIT_PREFIX};
use crate::tile_scale::MapPalette;

/// A palette whose entry `i` is `(i, i * 2, i * 3)`, so a mapping error is visible.
fn palette() -> MapPalette {
    let mut rgb = [[0_u8; 3]; 256];

    for (index, entry) in rgb.iter_mut().enumerate() {
        let index = index as u8;

        *entry = [index, index.wrapping_mul(2), index.wrapping_mul(3)];
    }

    MapPalette::from_rgb(rgb)
}

#[test]
fn the_static_tag_follows_the_r5_contract() {
    assert_eq!(portrait_tag("TANK", 2), "unit_portrait_TANK_x2");
    assert_eq!(portrait_tag("TANK", 4), "unit_portrait_TANK_x4");
    assert_eq!(portrait_tag("CNCT_4W", 2), "unit_portrait_CNCT_4W_x2");
    assert!(portrait_tag("TANK", 2).starts_with(PORTRAIT_PREFIX));
}

#[test]
fn a_frame_tag_is_zero_padded_and_keeps_the_scale_suffix() {
    assert_eq!(
        portrait_frame_tag("TANK", 0, 2),
        "unit_portrait_TANK_f000_x2"
    );
    assert_eq!(
        portrait_frame_tag("TANK", 7, 4),
        "unit_portrait_TANK_f007_x4"
    );
    assert_eq!(
        portrait_frame_tag("BOMBER", 29, 4),
        "unit_portrait_BOMBER_f029_x4"
    );
}

#[test]
fn static_and_frame_tags_never_collide() {
    let mut seen = std::collections::BTreeSet::new();

    for scale in [2, 4] {
        assert!(seen.insert(portrait_tag("TANK", scale)));

        for frame in 0..30 {
            assert!(seen.insert(portrait_frame_tag("TANK", frame, scale)));
        }
    }

    assert_eq!(seen.len(), 2 + 2 * 30);
}

#[test]
fn indices_expand_through_the_window_palette() {
    let palette = palette();
    let rgba = expand_indices(&[0, 1, 255], &palette);

    assert_eq!(rgba, vec![0, 0, 0, 255, 1, 2, 3, 255, 255, 254, 253, 255]);
}
