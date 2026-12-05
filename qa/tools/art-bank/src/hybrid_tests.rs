//! Unit tests of the hybrid interface split (`art-bank::hybrid`).

use std::path::PathBuf;

use super::*;
use crate::chrome::Picture;
use crate::data::GameData;
use crate::tile_scale::MapPalette;

/// A 256-entry palette: entries 10 and 20 are `(index, 0, 0)`, the rest white, so
/// a nearest search cannot accidentally find a value that is not a palette entry.
fn palette() -> MapPalette {
    let mut rgb = [[255_u8; 3]; 256];

    for index in [10_u8, 20] {
        rgb[usize::from(index)] = [index, 0, 0];
    }

    MapPalette::from_rgb(rgb)
}

/// A synthetic interface picture with an identity RGBA buffer.
fn picture(name: &str, kind: UiImageKind, width: u32, height: u32) -> Picture {
    let mut rgba = vec![0_u8; (width * height * 4) as usize];

    // Colours of palette entries 10 and 20, and one cut-out in the last texel.
    for (texel, slot) in rgba.chunks_exact_mut(4).enumerate() {
        let color = if texel + 1 == (width * height) as usize {
            [0, 0, 0, 0]
        } else if texel % 2 == 0 {
            [10, 0, 0, 255]
        } else {
            [20, 0, 0, 255]
        };

        slot.copy_from_slice(&color);
    }

    Picture {
        name: name.to_string(),
        kind,
        width,
        height,
        rgba,
        palette: palette(),
    }
}

/// The canonical AI picture of `source`: the exact ×4 nearest upscale.
fn upscale_x4(source: &Picture) -> Vec<u8> {
    crate::png::nearest_upscale(source.width, source.height, &source.rgba, 4)
}

/// A fresh scratch directory for one test.
fn scratch(tag: &str) -> PathBuf {
    let directory =
        std::env::temp_dir().join(format!("art-bank-hybrid-{}-{tag}", std::process::id()));

    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("the scratch directory is created");

    directory
}

#[test]
fn the_split_rule_is_every_big_image_plus_simple_images_at_six_thousand_four_hundred_px2() {
    // 80 × 80 = 6400 px² is the threshold; 79 × 80 = 6320 is below it.
    let at_threshold = picture("AT_6400", UiImageKind::Simple, 80, 80);
    let below = picture("BELOW", UiImageKind::Simple, 79, 80);
    // A small BigImage is large anyway: the class is the full-screen background.
    let big = picture("BIG_1X1", UiImageKind::Big, 1, 1);

    assert!(is_large(&at_threshold), "80x80 is exactly 6400 px²");
    assert!(!is_large(&below), "79x80 is 6320 px²");
    assert!(is_large(&big), "a BigImage is large regardless of its area");
    assert_eq!(LARGE_MIN_AREA_PX2, 6400);
}

#[test]
fn the_split_counts_the_branches_and_freezes_the_sorted_names() {
    let pictures = vec![
        picture("FRAMEPIC", UiImageKind::Big, 640, 480),
        picture("PANELTOP", UiImageKind::Simple, 80, 80),
        picture("MNUBTN1U", UiImageKind::Simple, 42, 21),
        picture("MAINPIC", UiImageKind::Big, 320, 200),
        picture("BARFUEL", UiImageKind::Simple, 342, 17),
        picture("STATNUM0", UiImageKind::Simple, 5, 5),
    ];
    let split = split(&pictures);

    assert_eq!(split.pictures, 6);
    assert_eq!(split.large, 3, "two BigImage + PANELTOP (6400 px²)");
    assert_eq!(split.small, 3);
    assert_eq!(split.large_big_images, 2);
    assert_eq!(split.large_simple_images, 1);
    assert_eq!(
        split.large_names,
        vec![
            "FRAMEPIC".to_string(),
            "MAINPIC".to_string(),
            "PANELTOP".to_string()
        ],
        "the frozen list is sorted, so the recipe is deterministic"
    );
}

#[test]
fn decimation_samples_the_even_texels_and_keeps_the_silhouette() {
    // 4 × 4 source: every column is a different palette entry, the bottom-right
    // texel is a cut-out. The ×8 picture is the exact nearest upscale, so the
    // decimated ×4 must be the source again, texel for texel.
    let mut source = Vec::new();

    for y in 0..4_u8 {
        for x in 0..4_u8 {
            let cut_out = (x, y) == (3, 3);

            source.extend_from_slice(&[x * 10, y, 0, if cut_out { 0 } else { 255 }]);
        }
    }

    let upscaled = crate::png::nearest_upscale(4, 4, &source, 2);
    let decimated = decimate_half(&upscaled, 8, 8).expect("the decimation runs");

    assert_eq!(decimated, source, "2:1 nearest decimation is exact");
    assert_eq!(
        decimated[decimated.len() - 1],
        0,
        "the cut-out stays fully transparent"
    );
}

#[test]
fn the_ai_x4_source_must_be_the_canonical_palette_and_coverage_form() {
    let source = picture("AIPIC", UiImageKind::Big, 4, 4);
    let canonical = upscale_x4(&source);
    let directory = scratch("ai-source");
    let path = directory.join("chrome_AIPIC_x4.png");

    crate::png::write(&path, 16, 16, &canonical).expect("the artifact is written");

    let ai = AiSource {
        directory: directory.clone(),
    };

    assert_eq!(
        ai.x4(&source).expect("the canonical artifact is accepted"),
        canonical
    );

    // A re-rendered pixel: the colour is no longer a picture-palette entry, so the
    // canonical form differs from the file.
    let mut edited = canonical.clone();
    edited[0] = 11;
    crate::png::write(&path, 16, 16, &edited).expect("the edited artifact is written");

    let error = ai
        .x4(&source)
        .expect_err("a non-palette colour is rejected");

    assert!(
        error.to_string().contains("not the accepted palette"),
        "unexpected error: {error}"
    );

    // A silhouette drift: the cut-out texel becomes opaque.
    let mut drifted = canonical.clone();
    let last = drifted.len() - 4;
    drifted[last..].copy_from_slice(&[10, 0, 0, 255]);
    crate::png::write(&path, 16, 16, &drifted).expect("the drifted artifact is written");

    assert!(ai.x4(&source).is_err(), "a drifted coverage is rejected");

    // A wrong size is rejected before the quantizer runs.
    crate::png::write(
        &path,
        8,
        8,
        &crate::png::nearest_upscale(4, 4, &source.rgba, 2),
    )
    .expect("the mis-sized artifact is written");

    let error = ai
        .x4(&source)
        .expect_err("a mis-sized artifact is rejected");

    assert!(
        error.to_string().contains("expected"),
        "unexpected error: {error}"
    );

    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn the_hybrid_asset_is_the_ai_picture_at_x4_and_its_decimation_at_x2() {
    let source = picture("HYBPIC", UiImageKind::Big, 4, 4);
    let canonical = upscale_x4(&source);
    let directory = scratch("asset");
    crate::png::write(&directory.join("chrome_HYBPIC_x4.png"), 16, 16, &canonical)
        .expect("the artifact is written");

    let ai = AiSource {
        directory: directory.clone(),
    };
    let x4 = asset(&source, 4, &ai).expect("the x4 asset");
    let x2 = asset(&source, 2, &ai).expect("the x2 asset");

    assert_eq!(x4.tag, "chrome_HYBPIC_x4");
    assert_eq!((x4.width, x4.height), (16, 16));
    assert_eq!(x4.rgba, canonical);
    assert_eq!(x2.tag, "chrome_HYBPIC_x2");
    assert_eq!((x2.width, x2.height), (8, 8));
    assert_eq!(
        x2.rgba,
        crate::png::nearest_upscale(4, 4, &source.rgba, 2),
        "the x2 asset is the x4 art decimated, not a second render"
    );

    let _ = std::fs::remove_dir_all(&directory);
}

#[test]
fn the_interface_split_of_the_original_archive_is_81_large_and_455_small() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();

    if !root.join("origins/max-original/MAX.RES").is_file() {
        eprintln!("skipped: origins/max-original/MAX.RES отсутствует");

        return;
    }

    let data = GameData::open(&root).unwrap();
    let split = split(&chrome::pictures(&data).unwrap());

    eprintln!(
        "interface split: {} pictures, {} large ({} big + {} simple), {} small",
        split.pictures, split.large, split.large_big_images, split.large_simple_images, split.small
    );

    assert_eq!(split.pictures, 536, "the classified `ui` pictures");
    assert_eq!(split.large, 81, "39 BigImage + 42 SimpleImage >= 6400 px²");
    assert_eq!(split.small, 455);
    assert_eq!(split.large_big_images, 39);
    assert_eq!(split.large_simple_images, 42);
    assert_eq!(split.large_names.len(), split.large);

    // The three `HdChrome` pictures are all large: FRAMEPIC (640×480), PANELTOP
    // (171×239) and PANELBTM (171×241). Small pictures must stay on xBRZ: the
    // 100×30 list field (3000 px²) and the 5×5 stat digits are below the threshold.
    assert!(split.large_names.iter().any(|name| name == "FRAMEPIC"));
    assert!(split.large_names.iter().any(|name| name == "PANELTOP"));
    assert!(split.large_names.iter().any(|name| name == "MAINPIC"));
    assert!(!split.large_names.iter().any(|name| name == "SBLNK_UP"));
    assert!(!split.large_names.iter().any(|name| name == "STATNUM0"));
}

#[test]
fn every_large_picture_has_a_validated_ai_x4_source() {
    let root = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .unwrap();

    if !root.join("origins/max-original/MAX.RES").is_file() {
        eprintln!("skipped: origins/max-original/MAX.RES отсутствует");

        return;
    }

    let Ok(ai) = AiSource::open(&root) else {
        eprintln!(
            "skipped: {} отсутствует (AI-артефакт не прогонялся)",
            AI_DIR
        );

        return;
    };

    let data = GameData::open(&root).unwrap();
    let pictures = chrome::pictures(&data).unwrap();
    let mut checked = 0;
    let mut canonical = 0;

    for picture in pictures.iter().filter(|picture| is_large(picture)) {
        let path = ai
            .directory()
            .join(format!("{}.png", chrome_tag(&picture.name, 4)));
        let (width, height, rgba) = png::read(&path).expect("the accepted artifact is readable");
        let expected = (picture.width * 4, picture.height * 4);

        assert_eq!(
            (width, height),
            expected,
            "`{}` has the x4 size",
            picture.name
        );
        assert_eq!(rgba.len(), (width * height * 4) as usize);
        checked += 1;

        // The full canonical re-quantization is the expensive half of the check;
        // one representative (the largest picture) is enough for a unit test.
        if picture.name == "FRAMEPIC" {
            assert_eq!((width, height), (2560, 1920));
            assert_eq!(ai.x4(picture).expect("canonical"), rgba);
            canonical += 1;
        }
    }

    assert_eq!(checked, 81);
    assert_eq!(canonical, 1, "FRAMEPIC was re-quantized");
}
