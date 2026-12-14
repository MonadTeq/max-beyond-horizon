//! Unit tests of the HD presenter (`max_app::hd`, `remaster-hd.md` §R7).

use super::*;

#[test]
fn pixel_perfect_presenter_owns_no_hd_layer() {
    let presenter = HdPresenter::empty(RenderScale::PixelPerfect);

    assert!(!presenter.is_hd());
    assert_eq!(presenter.scale(), RenderScale::PixelPerfect);
    assert!(!presenter.has_any());
    assert!(!presenter.has_map_content());
    assert_eq!(presenter.bank_count(), 0);
    assert_eq!(presenter.vram_bytes(), 0);
    assert_eq!(presenter.stats().sdf_bytes, 0);
    assert_eq!(presenter.stats().sdf_frames, 0);
}

#[test]
fn an_empty_hd_presenter_falls_back_for_everything() {
    let presenter = HdPresenter::empty(RenderScale::Hd2);

    assert!(presenter.is_hd());
    assert!(!presenter.has_any(), "no layer resolved a single asset");
    assert_eq!(presenter.stats(), HdStats::default());
    // Without an HD frame the caller keeps its own background: the historical
    // 1:1 chrome (or its nearest upscale) is the fallback.
    let mut frame = RgbaBuffer::new(4, 4);

    assert!(!presenter.draw_chrome_frame(&mut frame));
    assert_eq!(frame.get(0, 0), Some(max_render::buffer::Rgba::TRANSPARENT));
}

#[test]
fn the_presenter_applies_a_captured_ui_layer_through_the_lazy_bank() {
    use std::sync::Arc;

    use max_assets::image::SimpleImage;
    use max_assets::remaster::{chrome_image_tag, RemasterManifest};
    use max_render::buffer::RgbaBuffer;
    use max_render::hd_ui::{capture_begin, capture_end, record_simple, HdUiBank, HdUiRegistry};
    use max_render::ui::Rect;

    let fixture =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../max_assets/tests/data/remaster");

    if !fixture.join("terrain_tile_ETC1S.ktx2").is_file() {
        eprintln!("skipped: the KTX2 fixture is absent");

        return;
    }

    let mut bytes = Vec::new();
    bytes.extend_from_slice(&1_i16.to_le_bytes());
    bytes.extend_from_slice(&1_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.push(1);
    let bitmap = SimpleImage::decode(&bytes).expect("synthetic image");
    let mut colors = [[0_u8; 3]; 256];
    colors[1] = [90, 100, 110];
    let registry = Arc::new(HdUiRegistry::new(
        [(bitmap.content_key(), "ENDTRN_U".to_string())],
        colors,
    ));
    let tag = chrome_image_tag("ENDTRN_U", 2);
    let manifest = RemasterManifest::parse(&format!(
        r#"{{"version":1,"assets":{{"{tag}":{{"path":"terrain_tile_ETC1S.ktx2","scale":2}}}}}}"#
    ))
    .expect("manifest");
    let cache = RemasterCache::with_manifest(&fixture, manifest);
    let bank = HdUiBank::new(cache, RenderScale::Hd2, Arc::clone(&registry));
    let mut presenter = HdPresenter::empty(RenderScale::Hd2).with_ui_bank(bank);

    assert!(presenter.ui_registry().is_some());
    assert_eq!(presenter.ui_bytes(), 0, "nothing is loaded before a draw");

    let mut layer = RgbaBuffer::new(640, 480);
    layer.set(5, 5, max_render::buffer::Rgba::rgb(90, 100, 110));

    capture_begin(&registry);
    record_simple(&bitmap, 5, 5, false, &colors, Rect::new(0, 0, 640, 480));
    let capture = capture_end().expect("capture");

    let mut frame = RgbaBuffer::filled(1280, 960, max_render::buffer::Rgba::rgb(1, 2, 3));

    assert_eq!(
        presenter.apply_ui_capture(&mut frame, &layer, &capture, 2),
        1
    );
    assert_eq!(presenter.stats().hd_ui, 1);
    assert!(presenter.stats().ui_bytes > 0);
    assert!(presenter.stats().total_bytes() <= crate::hd::vram_quota(RenderScale::Hd2));
}

#[test]
fn stats_sum_every_layer_class() {
    let stats = HdStats {
        hd_tiles: 2,
        hd_sprites: 3,
        hd_shadows: 1,
        hd_chrome: 1,
        hd_ui: 1,
        hd_fonts: 2,
        tiles_bytes: 100,
        sprites_bytes: 200,
        chrome_bytes: 300,
        ui_bytes: 50,
        fonts_bytes: 400,
        cache_bytes: 500,
        sdf_frames: 1,
        sdf_bytes: 25,
        gpu_sprite_bytes: 0,
    };

    assert_eq!(stats.total_bytes(), 1575);
    assert_eq!(stats.substituted(), 10);
    assert!((stats.total_mib() - 1575.0 / (1024.0 * 1024.0)).abs() < f64::EPSILON);
}

/// One-frame, one-pixel `MAX.RES` sprite body (the format of `sprite.rs`) —
/// enough for a bank that only carries an SDF field.
fn one_pixel_sheet() -> max_assets::sprite::SpriteSheet {
    let mut bytes = Vec::new();
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&6_u32.to_le_bytes());
    bytes.extend_from_slice(&1_i16.to_le_bytes());
    bytes.extend_from_slice(&1_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&0_i16.to_le_bytes());
    bytes.extend_from_slice(&18_u32.to_le_bytes());
    bytes.extend_from_slice(&[0_u8, 1, 1, 0xFF]);

    max_assets::sprite::decode_sprite(&bytes).expect("one-pixel sprite")
}

#[test]
fn the_presenter_counts_sdf_fields_in_the_vram_accounting() {
    let field = max_assets::remaster::SdfField::from_distance(2, 2, vec![112, 112, 112, 143])
        .expect("2x2 field");
    let bank = max_render::hd_sprites::HdSpriteBank::new(one_pixel_sheet(), None, RenderScale::Hd2)
        .with_sdf_frames(vec![Some(max_render::hd_sprites::HdSdfFrame::new(
            field, 0, 0,
        ))]);
    let presenter = HdPresenter::with_layers(
        RenderScale::Hd2,
        None,
        max_render::hd_chrome::HdChrome::empty(RenderScale::Hd2),
        max_render::hd_text::HdFonts::empty(RenderScale::Hd2),
    )
    .with_bank(UnitType::Tank, bank);
    let stats = presenter.stats();

    assert_eq!(stats.sdf_frames, 1);
    assert_eq!(stats.sdf_bytes, 4);
    assert_eq!(stats.total_bytes(), 4);
    assert!(presenter.has_map_content());
}

/// Unique temporary directory of the test.
fn temp_dir(tag: &str) -> PathBuf {
    let stamp = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|duration| duration.as_nanos())
        .unwrap_or(0);
    let dir = std::env::temp_dir().join(format!("max_brh_hd_{tag}_{}_{stamp}", std::process::id()));

    std::fs::create_dir_all(&dir).expect("temp dir");
    dir
}

/// The portable catalog keeps the HD package next to the game; a development
/// checkout keeps the R2 artifact location under `game-client/target/`.
#[test]
fn default_remaster_root_follows_the_game_catalog_layout() {
    let root = temp_dir("portable");
    std::fs::create_dir_all(root.join(REMASTER_DIR)).expect("remaster dir");

    assert_eq!(
        default_remaster_root(Some(&root)),
        root.join(REMASTER_DIR),
        "установленная раскладка: <каталог игры>/remaster"
    );

    // A development checkout has no catalog `remaster/`, but carries the
    // `game-client/` workspace: the historical artifact path is kept.
    let dev = temp_dir("dev");
    std::fs::create_dir_all(dev.join("game-client")).expect("workspace dir");

    assert_eq!(
        default_remaster_root(Some(&dev)),
        dev.join("game-client/target/remaster")
    );

    // Without a game root the path stays relative: `RemasterCache::open` then
    // sees an empty manifest and every layer falls back.
    assert_eq!(
        default_remaster_root(None),
        Path::new("target/remaster").to_path_buf()
    );

    std::fs::remove_dir_all(root).ok();
    std::fs::remove_dir_all(dev).ok();
}

#[test]
fn layers_without_assets_keep_the_fallback_and_an_empty_budget() {
    let fonts = max_render::hd_text::HdFonts::empty(RenderScale::Hd4);
    let presenter = HdPresenter::with_layers(
        RenderScale::Hd4,
        None,
        max_render::hd_chrome::HdChrome::empty(RenderScale::Hd4),
        fonts,
    );

    assert!(presenter.is_hd());
    assert_eq!(presenter.scale(), RenderScale::Hd4);
    assert!(!presenter.has_any());
    assert_eq!(presenter.fonts().hd_count(), 0);
    assert_eq!(presenter.chrome().hd_count(), 0);
    assert_eq!(presenter.stats().total_bytes(), 0);
}

/// The terrain layer of a caller-supplied presenter is not re-resolved.
///
/// `with_layers` hands the atlas in; there is no remaster root behind it, so the
/// "#the HD terrain follows the map" sync cannot rebuild it and must not clear
/// the caller's tiles either. Only a presenter built by [`HdPresenter::load`]
/// owns the root and follows the map.
#[test]
fn caller_supplied_layers_are_never_re_resolved() {
    let scale = RenderScale::Hd2;
    let presenter = HdPresenter::with_layers(
        scale,
        None,
        max_render::hd_chrome::HdChrome::empty(scale),
        max_render::hd_text::HdFonts::empty(scale),
    );

    assert_eq!(presenter.terrain_world(), "");
    assert!(presenter.root().as_os_str().is_empty());
    assert_eq!(
        presenter.terrain().map(|terrain| terrain.tile_count()),
        None
    );
}
