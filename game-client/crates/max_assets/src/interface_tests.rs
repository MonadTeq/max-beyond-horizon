//! Unit tests of the interface-picture classification (`max_assets::interface`).

use super::*;
use crate::res::ResArchive;

/// Builds a minimal `RES0` archive with the given `(name, bytes)` records.
fn archive(records: &[(&str, Vec<u8>)]) -> ResArchive {
    let header = HEADER;
    let mut table = Vec::new();
    let mut offset = header + records.len() * 16;

    for (name, bytes) in records {
        let mut tag = [0_u8; 8];
        let length = name.len().min(8);
        tag[..length].copy_from_slice(&name.as_bytes()[..length]);
        table.extend_from_slice(&tag);
        table.extend_from_slice(&(offset as u32).to_le_bytes());
        table.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        offset += bytes.len();
    }

    let mut file = Vec::new();
    file.extend_from_slice(b"RES0");
    file.extend_from_slice(&(header as u32).to_le_bytes());
    file.extend_from_slice(&(table.len() as u32).to_le_bytes());
    file.extend_from_slice(&table);

    for (_, bytes) in records {
        file.extend_from_slice(bytes);
    }

    ResArchive::from_vec(file).expect("synthetic MAX.RES")
}

const HEADER: usize = 12;

/// An exact-size 2×1 `SimpleImage`: the first index is transparent.
fn simple_2x1() -> Vec<u8> {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&2_i16.to_le_bytes());
    bytes.extend_from_slice(&1_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&[0, 5]);
    bytes
}

/// A 1×1 `BigImage`: white palette entry 0, one literal RLE pixel.
fn big_1x1() -> Vec<u8> {
    let mut bytes = vec![0_u8; BIG_HEADER + 3];
    bytes[4..6].copy_from_slice(&1_i16.to_le_bytes());
    bytes[6..8].copy_from_slice(&1_i16.to_le_bytes());
    bytes[8..11].copy_from_slice(&[255, 255, 255]);
    bytes[BIG_HEADER..BIG_HEADER + 2].copy_from_slice(&1_i16.to_le_bytes());
    bytes[BIG_HEADER + 2] = 0;

    bytes
}

#[test]
fn simple_and_big_ui_pictures_are_classified_in_archive_order() {
    let archive = archive(&[
        ("PANELTOP", simple_2x1()),
        ("MAINPIC", big_1x1()),
        ("I_TANK", simple_2x1()),
        ("P_TANK", big_1x1()),
    ]);
    let images = ui_images(&archive);

    assert_eq!(
        images
            .iter()
            .map(|image| (image.name.as_str(), image.kind))
            .collect::<Vec<_>>(),
        [
            ("PANELTOP", UiImageKind::Simple),
            ("MAINPIC", UiImageKind::Big),
        ],
        "icons (`I_*`) and portraits (`P_*`) are `misc`, not chrome"
    );
}

#[test]
fn cursors_and_shadows_are_never_interface_pictures() {
    let archive = archive(&[
        ("ARROW_N", simple_2x1()),
        ("S_TANK", simple_2x1()),
        ("ENDTRN_U", simple_2x1()),
    ]);
    let images = ui_images(&archive);

    assert_eq!(images.len(), 1);
    assert_eq!(images[0].name, "ENDTRN_U");
}

#[test]
fn a_simple_image_with_a_trailing_tail_is_not_accepted() {
    let mut bytes = simple_2x1();
    bytes.push(0xFF);
    let archive = archive(&[("ENDTRN_U", bytes)]);

    assert!(ui_images(&archive).is_empty(), "the size must be exact");
}

#[test]
fn a_decoded_picture_keeps_its_format_and_content_key_is_stable() {
    let archive = archive(&[("PANELTOP", simple_2x1()), ("MAINPIC", big_1x1())]);
    let images = ui_images(&archive);

    for image in &images {
        let data = decode_ui_image(&archive, image).expect("decodes");
        assert_eq!(data.width(), image.width);
        assert_eq!(data.height(), image.height);
        assert_eq!(
            data.content_key(),
            decode_ui_image(&archive, image)
                .expect("decodes again")
                .content_key(),
            "the content key is a pure function of the bytes"
        );
    }

    assert!(matches!(
        decode_ui_image(&archive, &images[0]),
        Some(UiImageData::Simple(_))
    ));
    assert!(matches!(
        decode_ui_image(&archive, &images[1]),
        Some(UiImageData::Big(_))
    ));
}

#[test]
fn a_duplicated_tag_is_one_picture() {
    let archive = archive(&[
        ("PRFDNE_D", simple_2x1()),
        ("PRFDNE_D", simple_2x1()),
        ("PANELTOP", simple_2x1()),
    ]);
    let images = ui_images(&archive);

    assert_eq!(images.len(), 2, "the archive repeats one interface tag");
    assert_eq!(
        images
            .iter()
            .filter(|image| image.name == "PRFDNE_D")
            .count(),
        1
    );
}

#[test]
fn the_palette_is_part_of_a_big_image_key() {
    let mut other = big_1x1();
    other[8] = 0;
    other[9] = 0;
    let archive = archive(&[("MAINPIC", big_1x1()), ("OTHER", other)]);
    let images = ui_images(&archive);
    let keys: Vec<u64> = images
        .iter()
        .map(|image| {
            decode_ui_image(&archive, image)
                .expect("decodes")
                .content_key()
        })
        .collect();

    assert_ne!(keys[0], keys[1], "the same indices, a different palette");
}

#[test]
fn the_real_archive_has_536_interface_pictures() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../origins/max-original/MAX.RES");

    if !path.is_file() {
        eprintln!("skipped: origins/max-original/MAX.RES is absent");

        return;
    }

    let archive = ResArchive::open(&path).expect("MAX.RES opens");
    let images = ui_images(&archive);

    assert_eq!(
        images.len(),
        536,
        "the report's `ui` category, one tag each"
    );
    assert_eq!(
        images
            .iter()
            .filter(|image| image.kind == UiImageKind::Simple)
            .count(),
        497,
        "buttons, fields, lists and panels"
    );
    assert_eq!(
        images
            .iter()
            .filter(|image| image.kind == UiImageKind::Big)
            .count(),
        39,
        "menu and dialog backgrounds"
    );

    for required in ["FRAMEPIC", "PANELTOP", "PANELBTM", "ENDTRN_U", "MAINPIC"] {
        assert!(
            images.iter().any(|image| image.name == required),
            "{required} is an interface picture"
        );
    }
}
