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

#[test]
fn a_chrome_picture_is_xbrz_upscaled_quantized_and_keeps_its_cut_out() {
    let palette = MapPalette::from_rgb(palette_with(&[(0, [255, 0, 0]), (1, [0, 255, 0])]));
    // 2×2: red, transparent / green, red. The transparent texel must stay A = 0
    // in every one of its ×2 output texels; the opaque ones take palette colours.
    let rgba = [255, 0, 0, 255, 0, 0, 0, 0, 0, 255, 0, 255, 255, 0, 0, 255];
    let asset = chrome_asset(&picture("ENDTRN_U", 2, 2, &rgba, &palette), 2).expect("asset");

    assert_eq!(asset.tag, "chrome_ENDTRN_U_x2");
    assert_eq!(asset.class, crate::bank::AssetClass::Chrome);
    assert_eq!((asset.width, asset.height), (4, 4));
    assert_eq!(asset.rgba.len(), 4 * 4 * 4);

    for y in 0..4 {
        for x in 0..4 {
            let at = ((y * 4 + x) * 4) as usize;
            let cut_out = (x / 2, y / 2) == (1, 0);

            if cut_out {
                assert_eq!(&asset.rgba[at..at + 4], &[0, 0, 0, 0], "cut-out");
            } else {
                assert_eq!(asset.rgba[at + 3], 255, "opaque at ({x}, {y})");
                assert!(
                    [palette.color(0), palette.color(1), palette.color(2)].contains(&[
                        asset.rgba[at],
                        asset.rgba[at + 1],
                        asset.rgba[at + 2]
                    ]),
                    "({x}, {y}) stays in the picture's palette"
                );
            }
        }
    }

    assert_eq!(
        asset,
        chrome_asset(&picture("ENDTRN_U", 2, 2, &rgba, &palette), 2).expect("asset"),
        "the pipeline is deterministic"
    );
}

#[test]
fn a_chrome_source_picture_has_the_tag_convention_of_r5() {
    let palette = MapPalette::from_rgb(palette_with(&[(0, [1, 2, 3])]));
    let rgba = [1, 2, 3, 255];
    let asset = chrome_asset(&picture("PANELTOP", 1, 1, &rgba, &palette), 4).expect("asset");

    assert_eq!(asset.tag, "chrome_PANELTOP_x4", "the MAX.RES name verbatim");
    assert_eq!((asset.width, asset.height), (4, 4));
}

#[test]
fn every_interface_picture_of_the_original_archive_is_banked() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();

    if !root.join("origins/max-original/MAX.RES").is_file() {
        eprintln!("skipped: origins/max-original/MAX.RES отсутствует");

        return;
    }

    let data = GameData::open(&root).unwrap();
    let images = data.ui_images();

    assert_eq!(
        images.len(),
        536,
        "the shared `ui` classification, one tag each"
    );
    assert_eq!(
        images
            .iter()
            .filter(|image| image.kind == max_assets::interface::UiImageKind::Simple)
            .count(),
        497
    );
    // The three `HdChrome` images are part of the list and extracted first.
    assert!(images.iter().any(|image| image.name == CHROME_FRAME));
    assert!(images.iter().any(|image| image.name == CHROME_PANEL_TOP));
    assert!(images.iter().any(|image| image.name == CHROME_PANEL_BOTTOM));
}

/// One synthetic interface picture with an identity RGBA buffer.
fn picture(name: &str, width: u32, height: u32, rgba: &[u8], palette: &MapPalette) -> Picture {
    Picture {
        name: name.to_string(),
        kind: max_assets::interface::UiImageKind::Simple,
        width,
        height,
        rgba: rgba.to_vec(),
        palette: palette.clone(),
    }
}

/// A 256-entry palette with the given entries; all others are blue, so the
/// nearest-colour test can never silently fall back to a black default.
fn palette_with(entries: &[(u8, [u8; 3])]) -> [[u8; 3]; 256] {
    let mut rgb = [[0_u8, 0, 255]; 256];

    for (index, color) in entries {
        rgb[usize::from(*index)] = *color;
    }

    rgb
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
