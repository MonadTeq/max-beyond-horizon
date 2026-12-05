//! Integration test of the R5 interface-picture substitution through the public
//! API (`max-brh-docs/development/test-organization.md`).
//!
//! The HD payload is the real R1 `.ktx2` fixture; the registry and the capture are
//! driven exactly like the client does it (`HdUiBank`/`capture_begin`/
//! `record_simple`/`HdUiBank::apply`), so this is the addressing + composition
//! contract of the UI pictures, not a unit of one helper.

use std::path::Path;
use std::sync::Arc;

use max_assets::image::SimpleImage;
use max_assets::remaster::{chrome_image_tag, RemasterCache, RemasterManifest};
use max_render::buffer::{Rgba, RgbaBuffer};
use max_render::hd_chrome::HdImage;
use max_render::hd_ui::{capture_begin, capture_end, record_simple, HdUiBank, HdUiRegistry};
use max_render::render_scale::RenderScale;
use max_render::ui::Rect;

fn fixture_root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../max_assets/tests/data/remaster")
}

fn palette() -> [[u8; 3]; 256] {
    let mut colors = [[0_u8; 3]; 256];
    colors[0] = [20, 30, 40];
    colors[1] = [90, 100, 110];

    colors
}

fn simple(width: i16, height: i16, pixels: Vec<u8>) -> SimpleImage {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&width.to_le_bytes());
    bytes.extend_from_slice(&height.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&pixels);

    SimpleImage::decode(&bytes).expect("synthetic simple image")
}

#[test]
fn the_client_resolves_a_ui_tag_and_substitutes_it_per_asset() {
    let root = fixture_root();

    if !root.join("terrain_tile_ETC1S.ktx2").is_file() {
        eprintln!("skipped: the KTX2 fixture is absent");

        return;
    }

    let bitmap = simple(2, 2, vec![1, 1, 1, 1]);
    let registry = Arc::new(HdUiRegistry::new(
        [(bitmap.content_key(), "ENDTRN_U".to_string())],
        palette(),
    ));
    let tag = chrome_image_tag("ENDTRN_U", 2);
    let manifest = RemasterManifest::parse(&format!(
        r#"{{"version":1,"assets":{{"{tag}":{{"path":"terrain_tile_ETC1S.ktx2","scale":2}}}}}}"#
    ))
    .expect("manifest");
    let cache = RemasterCache::with_manifest(&root, manifest);
    let hd = cache
        .resolve(&tag)
        .expect("the R1 loader resolves the UI tag");
    let texture = HdImage::from_texture(&hd).expect("HD image");

    let mut bank = HdUiBank::new(cache, RenderScale::Hd2, Arc::clone(&registry));

    // The 1:1 layer: the button face plus a label pixel drawn over it.
    let mut layer = RgbaBuffer::new(640, 480);
    let face = Rgba::rgb(90, 100, 110);
    let label = Rgba::rgb(250, 240, 10);

    for y in 0..2 {
        for x in 0..2 {
            layer.set(100 + x, 50 + y, face);
        }
    }

    layer.set(101, 50, label);

    capture_begin(&registry);
    record_simple(
        &bitmap,
        100,
        50,
        false,
        &palette(),
        Rect::new(0, 0, 640, 480),
    );
    let capture = capture_end().expect("capture");

    let mut frame = RgbaBuffer::filled(1280, 960, Rgba::rgb(5, 6, 7));

    assert_eq!(bank.apply(&mut frame, &layer, &capture, 2), 1);
    // The HD picture covers the button (2×2 → 4×4): source block starts.
    assert_eq!(frame.get(200, 100), texture.texel(0, 0));
    assert_eq!(frame.get(202, 102), texture.texel(32, 32));
    // The label pixel drawn over the face is restored as its exact ×2 block.
    assert_eq!(frame.get(202, 100), Some(label));
    assert_eq!(frame.get(203, 101), Some(label));
}

#[test]
fn an_unknown_ui_tag_falls_back_per_asset() {
    let root = fixture_root();
    let bitmap = simple(1, 1, vec![1]);
    let registry = Arc::new(HdUiRegistry::new(
        [(bitmap.content_key(), "ENDTRN_U".to_string())],
        palette(),
    ));
    let cache = RemasterCache::with_manifest(
        &root,
        RemasterManifest::parse(r#"{"version":1,"assets":{}}"#).expect("manifest"),
    );
    let mut bank = HdUiBank::new(cache, RenderScale::Hd2, Arc::clone(&registry));
    let mut layer = RgbaBuffer::new(640, 480);
    layer.set(0, 0, Rgba::rgb(90, 100, 110));

    capture_begin(&registry);
    record_simple(&bitmap, 0, 0, false, &palette(), Rect::new(0, 0, 640, 480));
    let capture = capture_end().expect("capture");

    let mut frame = RgbaBuffer::filled(1280, 960, Rgba::rgb(5, 6, 7));

    assert_eq!(bank.apply(&mut frame, &layer, &capture, 2), 0);
    assert_eq!(frame.get(0, 0), Some(Rgba::rgb(5, 6, 7)));
}
