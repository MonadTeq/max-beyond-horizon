//! Unit tests of the chrome and UI identity assets (`art-bank::chrome`).

use super::*;

#[test]
fn the_ui_prototypes_are_the_procedural_boxes_of_the_default_theme() {
    let theme = UiTheme::default();

    let (width, height, background) = ui_prototype(UiBox::Background);
    assert_eq!((width, height), (64, 16));
    assert_eq!(&background[..4], &theme.background.to_rgba());

    let (_, _, button) = ui_prototype(UiBox::Button);
    // The 1 px border of `render_ui` is painted over the fill: the edge is the
    // border, the interior is the fill.
    assert_eq!(&button[..4], &theme.border.to_rgba());
    assert_eq!(
        &button[(2 * 64 + 2) * 4..(2 * 64 + 2) * 4 + 4],
        &theme.button.to_rgba()
    );
    assert_eq!(button[4 * 63..4 * 64], theme.border.to_rgba());

    let (_, _, hover) = ui_prototype(UiBox::ButtonHover);
    assert_eq!(
        &hover[(2 * 64 + 2) * 4..(2 * 64 + 2) * 4 + 4],
        &theme.button_hover.to_rgba()
    );
    assert_ne!(hover, button, "hover has its own fill");

    let (_, _, disabled) = ui_prototype(UiBox::ButtonDisabled);
    assert_eq!(
        &disabled[(2 * 64 + 2) * 4..(2 * 64 + 2) * 4 + 4],
        &theme.button_disabled.to_rgba()
    );
    assert_ne!(disabled, button);

    let (_, _, panel) = ui_prototype(UiBox::Panel);
    assert_eq!(
        &panel[(2 * 64 + 2) * 4..(2 * 64 + 2) * 4 + 4],
        &theme.panel.to_rgba()
    );

    let (_, _, selection) = ui_prototype(UiBox::Selection);
    // The selected row starts at the list inset of `render_ui` (2 px) and is
    // painted with the selection colour.
    assert_eq!(
        &selection[4 * 4..4 * 4 + 4],
        &theme.selection.to_rgba(),
        "the selection row is filled"
    );
}

#[test]
fn every_ui_slot_is_fully_opaque_and_deterministic() {
    for part in UiBox::ALL {
        let first = ui_prototype(part);
        let second = ui_prototype(part);

        assert_eq!(first, second, "{} is deterministic", part.name());
        assert_eq!((first.0, first.1), (64, 16));
        assert_eq!(first.2.len(), 64 * 16 * 4);

        // No texel is left transparent: the skin is stretched over a widget and a
        // transparent texel would leave a hole instead of a box.
        assert!(
            first.2.chunks_exact(4).all(|texel| texel[3] == 255),
            "{} has transparent texels",
            part.name()
        );
    }
}

#[test]
fn a_panel_over_the_window_palette_bakes_the_transparent_index_as_zero_alpha() {
    let frame = frame_from_palette();
    // 2x1 `SimpleImage`: the first pixel is the transparent index, the second is
    // palette entry 5 of the window palette.
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&2_i16.to_le_bytes());
    bytes.extend_from_slice(&1_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&[0, 5]);
    let panel = SimpleImage::decode(&bytes).expect("the minimal simple image decodes");

    let (width, height, rgba) = panel_rgba(&panel, &frame);

    assert_eq!((width, height), (2, 1));
    assert_eq!(
        &rgba[..4],
        &[0, 0, 0, 0],
        "the transparent index is cut out"
    );
    assert_eq!(
        &rgba[4..],
        &[frame.color(5)[0], frame.color(5)[1], frame.color(5)[2], 255]
    );
}

#[test]
fn the_frame_background_is_opaque_and_uses_its_own_palette() {
    let frame = frame_from_palette();
    let (width, height, rgba) = frame_rgba(&frame);

    assert_eq!((width, height), (1, 1));
    assert_eq!(&rgba[..4], &[255, 255, 255, 255]);
}

#[test]
fn the_chrome_set_is_the_three_interface_images() {
    assert_eq!(
        CHROME_IMAGES,
        ["FRAMEPIC", "PANELTOP", "PANELBTM"],
        "the bank covers the window frame and both panel halves"
    );
}

/// A 1×1 `BigImage` whose palette entry 0 is white and entry 5 is (10, 20, 30).
fn frame_from_palette() -> BigImage {
    // A real `FRAMEPIC` is far too large for a unit test, so the smallest
    // decodable image of the format is built here.
    let mut bytes = vec![0_u8; max_assets::image::BIG_HEADER + 8];
    bytes[0..2].copy_from_slice(&0_i16.to_le_bytes());
    bytes[2..4].copy_from_slice(&0_i16.to_le_bytes());
    bytes[4..6].copy_from_slice(&1_i16.to_le_bytes());
    bytes[6..8].copy_from_slice(&1_i16.to_le_bytes());
    // The palette starts at byte 8: entry 0 white, entry 5 (10, 20, 30).
    bytes[8..11].copy_from_slice(&[255, 255, 255]);
    bytes[8 + 5 * 3..8 + 5 * 3 + 3].copy_from_slice(&[10, 20, 30]);
    // One RLE row at `BIG_HEADER`: `n = 1` literal byte, the index 0.
    let rle = max_assets::image::BIG_HEADER;
    bytes[rle..rle + 2].copy_from_slice(&1_i16.to_le_bytes());
    bytes[rle + 2] = 0;

    BigImage::decode(&bytes).expect("the minimal big image decodes")
}
