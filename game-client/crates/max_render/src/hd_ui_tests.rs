//! Unit tests of the interface-picture substitution (`max_render::hd_ui`).

use super::*;
use max_assets::remaster::RemasterManifest;

fn simple(width: i16, height: i16, pixels: Vec<u8>) -> SimpleImage {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&pixels);

    SimpleImage::decode(&bytes).expect("synthetic simple image")
}

fn palette() -> [[u8; 3]; 256] {
    let mut colors = [[0_u8; 3]; 256];
    colors[0] = [10, 20, 30];
    colors[1] = [40, 50, 60];
    colors[2] = [70, 80, 90];
    colors
}

fn registry(image: &SimpleImage) -> Arc<HdUiRegistry> {
    Arc::new(HdUiRegistry::new(
        [(image.content_key(), "ENDTRN_U".to_string())],
        palette(),
    ))
}

#[test]
fn a_content_collision_is_ambiguous_and_never_substituted() {
    let mut registry = HdUiRegistry::new(
        [
            (7, "A".to_string()),
            (7, "B".to_string()),
            (8, "C".to_string()),
        ],
        palette(),
    );

    assert!(registry.name(7).is_none(), "two names share one key");
    assert_eq!(registry.name(8), Some("C"));

    registry = HdUiRegistry::new([(8, "C".to_string())], palette());

    assert_eq!(registry.len(), 1);
    assert!(!registry.is_empty());
}

#[test]
fn a_simple_draw_is_captured_as_its_1to1_picture() {
    // 2×2: index 0 (the transparent index), index 1, index 2, index 1.
    let image = simple(2, 2, vec![0, 1, 2, 1]);
    let registry = registry(&image);

    capture_begin(&registry);
    assert!(capture_active());
    record_simple(&image, 10, 20, true, &palette(), Rect::new(0, 0, 640, 480));
    let capture = capture_end().expect("capture");

    assert!(!capture_active());
    assert_eq!(capture.len(), 1);

    let draw = &capture.draws()[0];

    assert_eq!(draw.name, "ENDTRN_U");
    assert_eq!(draw.rect, Rect::new(10, 20, 2, 2));
    assert_eq!(
        &draw.picture[..4],
        &[0, 0, 0, 0],
        "transparent index cut out"
    );
    assert_eq!(&draw.picture[4..8], &[40, 50, 60, 255]);
    assert_eq!(&draw.picture[8..12], &[70, 80, 90, 255]);
}

#[test]
fn a_palette_mismatch_disables_the_capture_of_a_simple_picture() {
    let image = simple(1, 1, vec![0]);
    let registry = registry(&image);
    let mut other = palette();
    other[0] = [255, 255, 255];

    capture_begin(&registry);
    record_simple(&image, 0, 0, true, &other, Rect::new(0, 0, 640, 480));

    let capture = capture_end().expect("capture");

    assert!(
        capture.is_empty(),
        "the HD texture bakes the window palette; a different palette keeps the 1:1 picture"
    );
}

#[test]
fn a_big_picture_is_captured_with_its_own_palette() {
    let mut bytes = vec![0_u8; max_assets::image::BIG_HEADER + 3];
    bytes[4..6].copy_from_slice(&1_i16.to_le_bytes());
    bytes[6..8].copy_from_slice(&1_i16.to_le_bytes());
    bytes[8..11].copy_from_slice(&[11, 22, 33]);
    bytes[max_assets::image::BIG_HEADER..max_assets::image::BIG_HEADER + 2]
        .copy_from_slice(&1_i16.to_le_bytes());
    bytes[max_assets::image::BIG_HEADER + 2] = 0;
    let image = BigImage::decode(&bytes).expect("synthetic big image");
    let registry = Arc::new(HdUiRegistry::new(
        [(image.content_key(), "MAINPIC".to_string())],
        palette(),
    ));

    capture_begin(&registry);
    record_big(&image, 0, 0, Rect::new(0, 0, 640, 480));
    let capture = capture_end().expect("capture");

    assert_eq!(capture.len(), 1);
    assert_eq!(capture.draws()[0].name, "MAINPIC");
    assert_eq!(&capture.draws()[0].picture[..4], &[11, 22, 33, 255]);
}

#[test]
fn the_lazy_bank_applies_the_hd_texture_and_restores_the_overlay() {
    let image = simple(2, 2, vec![1, 1, 1, 1]);
    let registry = registry(&image);
    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../max_assets/tests/data/remaster");

    if !fixture.join("terrain_tile_ETC1S.ktx2").is_file() {
        eprintln!("skipped: the KTX2 fixture is absent");

        return;
    }

    let manifest = RemasterManifest::parse(
        r#"{"version":1,"assets":{"chrome_ENDTRN_U_x2":{"path":"terrain_tile_ETC1S.ktx2","scale":2}}}"#,
    )
    .expect("manifest");
    let cache = RemasterCache::with_manifest(&fixture, manifest);
    let mut bank = HdUiBank::new(cache.clone(), RenderScale::Hd2, Arc::clone(&registry));
    let hd = cache
        .resolve("chrome_ENDTRN_U_x2")
        .expect("fixture decodes");

    let mut layer = RgbaBuffer::new(640, 480);
    let intended = Rgba::rgb(40, 50, 60);
    let overlay = Rgba::rgb(200, 100, 50);
    layer.set(10, 20, intended);
    layer.set(11, 20, intended);
    layer.set(10, 21, intended);
    layer.set(11, 21, overlay);

    capture_begin(&registry);
    // `transparent = false` paints the transparent index too, so all four
    // picture texels are opaque (a plain button face).
    record_simple(&image, 10, 20, false, &palette(), Rect::new(0, 0, 640, 480));
    let capture = capture_end().expect("capture");

    let mut dst = RgbaBuffer::filled(1280, 960, Rgba::rgb(9, 9, 9));

    assert_eq!(bank.apply(&mut dst, &layer, &capture, 2), 1);
    assert_eq!(bank.count(), 1);
    assert_eq!(bank.bytes(), hd.pixels().len());

    // The HD texture is stretched to the 4×4 destination: a destination pixel
    // takes the start of its equal source block.
    let texture = HdImage::from_texture(&hd).expect("HD image");

    assert_eq!(dst.get(20, 40), texture.texel(0, 0));
    assert_eq!(dst.get(21, 41), texture.texel(16, 16));
    // The overlay pixel is restored as the exact ×2 block, not as the texture.
    assert_eq!(dst.get(22, 42), Some(overlay));
    assert_eq!(dst.get(23, 43), Some(overlay));
}

#[test]
fn a_missing_hd_texture_keeps_the_1to1_picture() {
    let image = simple(1, 1, vec![1]);
    let registry = registry(&image);
    let cache = RemasterCache::open("__no_such_remaster_root__");
    let mut bank = HdUiBank::new(cache, RenderScale::Hd2, Arc::clone(&registry));
    let mut layer = RgbaBuffer::new(640, 480);
    layer.set(0, 0, Rgba::rgb(1, 2, 3));

    capture_begin(&registry);
    record_simple(&image, 0, 0, true, &palette(), Rect::new(0, 0, 640, 480));
    let capture = capture_end().expect("capture");

    let mut dst = RgbaBuffer::filled(1280, 960, Rgba::rgb(9, 9, 9));

    assert_eq!(bank.apply(&mut dst, &layer, &capture, 2), 0);
    assert_eq!(dst.get(0, 0), Some(Rgba::rgb(9, 9, 9)));
}

#[test]
fn pixel_perfect_never_draws_an_interface_texture() {
    let image = simple(1, 1, vec![1]);
    let registry = registry(&image);
    let cache = RemasterCache::open("__no_such_remaster_root__");
    let mut bank = HdUiBank::new(cache, RenderScale::PixelPerfect, Arc::clone(&registry));

    assert_eq!(bank.resolve("ENDTRN_U"), None);
    assert_eq!(ui_cache_budget(RenderScale::PixelPerfect), 0);
}
