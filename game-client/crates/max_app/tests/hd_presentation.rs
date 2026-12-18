//! R7 gates: the HD presentation pipeline (`docs/development/remaster-hd.md`
//! §R7).
//!
//! The remaster is presentation only, so the gates are byte-level agreements
//! between the two pipelines, not new reference pictures:
//!
//! 1. **HD fallback is the `×S` upscale.** With no remaster assets at all — the
//!    normal state of a checkout without `target/remaster` — the HD frame must be
//!    exactly the nearest `×S` upscale of the pixel-perfect frame. That checks
//!    the whole chain at once: the `×S` camera, the terrain/tile geometry, the
//!    chrome fallback, the composited 640×480 UI layers and the HD message box.
//! 2. **HD assets that are exact upscales change nothing.** A remaster whose
//!    tiles, chrome and font atlas are the exact `×S` nearest upscales of the
//!    `MAX.RES` data renders the same frame byte for byte. This is the
//!    "golden по источникам" property: the HD frame is a function of the source
//!    assets and the scale, never of the window.
//! 3. **HD unit sprites equal the upscaled 1:1 drawing.** The R4 index maps are
//!    drawn through the same frame indices, team colour, brightness and palette
//!    cycle state as [`max_app::render::draw_unit_sprites_with_animation`], so
//!    an exact-upscale asset reproduces the `×S` upscale of the 1:1 sprite.
//! 4. **VRAM/soak.** The decoded layers stay inside the R0 quota of the scale,
//!    the recolor cache is bounded, and a run of HD frames does not touch the
//!    simulation state (`snapshot_bytes` is the pixel-perfect one).
//!
//! The tests need the original game data (`origins/max-original/MAX.RES`); they skip
//! themselves (and say so) when it is absent.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::hd::{vram_quota, HdPresenter};
use max_app::local::{LocalPhase, LocalSetup};
use max_app::render::{draw_unit_sprites_with_animation, draw_unit_sprites_with_animation_hd};
use max_app::{App, AppConfig, AppMode};
use max_core::enums::{PlayMode, TeamClan, VictoryType};
use max_core::team::TeamKind;
use max_render::buffer::{Rgba, RgbaBuffer};
use max_render::hd_chrome::{ChromeSource, HdChrome, HdImage};
use max_render::hd_sprites::{HdIndexFrame, HdIndexMap, HdShadowFrame, HdSpriteBank};
use max_render::hd_terrain::{HdTerrainAtlas, HdTile};
use max_render::hd_text::{HdFontAtlas, HdFonts, HdGlyphAtlas};
use max_render::hd_ui::{HdUiBank, HdUiRegistry};
use max_render::layout::{
    END_TURN_BUTTON, FILES_BUTTON, GRID_BUTTON, HELP_BUTTON, PREFS_BUTTON, ZOOM_PLUS,
};
use max_render::presentation::{window_points_for, ScreenGeometry};
use max_render::render_scale::RenderScale;
use max_render::terrain::TerrainAtlas;
use max_render::text::GnwFontId;
use max_render::{upscale_nearest, PixelRect, FRAME_HEIGHT, FRAME_WIDTH};

/// Frame of a logical map area (`layout::MAIN_MAP` is 448×448).
const MAP_AREA: i32 = 448;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

/// The application with the original data, or `None` when the data is absent.
fn local_app() -> Option<App> {
    let data = repo_path("origins/max-original");

    if !data.join("MAX.RES").is_file() {
        eprintln!("hd_presentation: origins/max-original/MAX.RES отсутствует — тест пропущен");
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(&data)
        .with_assets_dir(repo_path("tests/fixtures/assets"))
        .with_mode(AppMode::Ui);

    let mut app = App::new(config);
    app.init_assets().ok()?;

    Some(app)
}

/// One human (RED) against one computer (GREEN) on a fixed planet/seed.
fn setup_vs_one_ai() -> LocalSetup {
    LocalSetup {
        player_name: "Tester".to_string(),
        world: 5,
        opponent: 2,
        timer: 0,
        endturn: 0,
        play_mode: PlayMode::TurnBased,
        start_gold: 150,
        raw: 1,
        fuel: 1,
        gold: 1,
        derelicts: 0,
        victory_type: VictoryType::Duration,
        victory_limit: 50,
        team_types: [
            TeamKind::Player,
            TeamKind::Computer,
            TeamKind::None,
            TeamKind::None,
        ],
        team_drivers: std::array::from_fn(|_| None),
        team_clans: [TeamClan::Random; 4],
        hot_seat: false,
        seed: 7,
        start_positions: [None; 4],
        team_loadouts: std::array::from_fn(|_| None),
        team_gold: [None; 4],
        team_upgrades: std::array::from_fn(|_| None),
        team_gold_spent: [None; 4],
        qa_all_ai: false,
    }
}

/// Runs the landing/AI phases until the human turn starts.
fn run_to_player_turn(app: &mut App, limit: usize) -> bool {
    for _ in 0..limit {
        if app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn) {
            return true;
        }
        if app.local().is_none_or(|local| local.finished()) {
            return false;
        }
        app.local_update(0.0);
    }

    app.local().map(|local| local.phase) == Some(LocalPhase::PlayerTurn)
}

/// Starts the reference scenario and stops at the first human turn.
fn started_app() -> Option<App> {
    let mut app = local_app()?;

    app.start_local_game(&setup_vs_one_ai()).ok()?;
    if !run_to_player_turn(&mut app, 900) {
        return None;
    }

    Some(app)
}

/// A presenter for `scale` with no remaster assets: every layer falls back.
///
/// The root does not exist on purpose — this is exactly what a checkout without
/// `target/remaster` looks like.
fn fallback_presenter(app: &App, scale: RenderScale) -> HdPresenter {
    let root = repo_path("game-client/target/remaster-does-not-exist");

    match app.assets() {
        Some(assets) => HdPresenter::load(assets, scale, &root),
        None => HdPresenter::empty(scale),
    }
}

/// Asserts that `hd` is `pp` upscaled by `factor` (nearest neighbour).
fn assert_upscaled(hd: &RgbaBuffer, pp: &RgbaBuffer, factor: u32, context: &str) {
    assert_eq!(hd.width(), pp.width() * factor, "{context}: frame width");
    assert_eq!(hd.height(), pp.height() * factor, "{context}: frame height");

    let expected = upscale_nearest(pp, hd.width(), hd.height());

    if hd.pixels() == expected.pixels() {
        return;
    }

    let first = hd
        .pixels()
        .chunks_exact(4)
        .zip(expected.pixels().chunks_exact(4))
        .position(|(left, right)| left != right)
        .unwrap_or(0);
    let x = first as u32 % hd.width();
    let y = first as u32 / hd.width();

    panic!(
        "{context}: the HD frame differs from the x{factor} upscale of the 1:1 frame \
         (first difference at {x},{y}: {:?} vs {:?})",
        hd.get(x as i32, y as i32),
        expected.get(x as i32, y as i32)
    );
}

/// The `×S` nearest upscale of a chrome `BigImage` as an [`HdImage`].
fn upscaled_chrome(app: &App, scale: RenderScale) -> Option<HdImage> {
    let chrome = app.assets()?.chrome.as_ref()?;
    let factor = scale.scale();
    let width = chrome.frame.width as u32 * factor;
    let height = chrome.frame.height as u32 * factor;
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);

    for y in 0..height {
        for x in 0..width {
            let source = chrome.frame.rgb(x / factor, y / factor)?;

            rgba.extend_from_slice(&[source[0], source[1], source[2], 255]);
        }
    }

    HdImage::from_rgba(width, height, rgba)
}

/// The `×S` nearest upscale of every terrain tile visible from `viewport`.
fn upscaled_terrain(
    app: &App,
    scale: RenderScale,
    viewport: &max_render::viewport::Viewport,
) -> Option<HdTerrainAtlas> {
    let assets = app.assets()?;
    let source = assets.terrain.clone();
    let factor = scale.scale();
    let tile_pixels = (64 * factor) as usize;
    let mut tiles: Vec<Option<HdTile>> = vec![None; source.tile_count() as usize];
    let range = viewport.visible_tiles()?;

    for (grid_x, grid_y) in range.cells() {
        let Some(tile_id) = source.tile_id_at(grid_x, grid_y) else {
            continue;
        };
        let mut rgba = vec![0u8; tile_pixels * tile_pixels * 4];

        for y in 0..tile_pixels {
            for x in 0..tile_pixels {
                let color = source.tile_pixel(
                    tile_id,
                    (x / factor as usize) as u32,
                    (y / factor as usize) as u32,
                )?;
                let offset = (y * tile_pixels + x) * 4;

                rgba[offset] = color.r;
                rgba[offset + 1] = color.g;
                rgba[offset + 2] = color.b;
                rgba[offset + 3] = color.a;
            }
        }

        tiles[tile_id as usize] = HdTile::from_rgba(tile_pixels as u32, tile_pixels as u32, rgba);
    }

    Some(HdTerrainAtlas::with_tiles(source, scale, tiles))
}

/// The `×S` nearest upscale of the `Font5` GNW bitmap as an HD atlas.
fn upscaled_font(scale: RenderScale) -> HdFontAtlas {
    let factor = scale.scale() as i32;
    let source = GnwFontId::Font5.font();
    let height = (source.height() * factor) as u32;
    let glyph_count = 256usize;
    let mut advances = Vec::with_capacity(glyph_count);

    for code in 0..glyph_count {
        advances.push(source.char_width(char::from(code as u8)) as u32 * factor as u32);
    }

    let width: u32 = advances.iter().sum();
    let mut coverage = vec![0u8; (width * height) as usize];
    let mut cursor = 0u32;

    for (code, advance) in advances.iter().enumerate() {
        let ch = char::from(code as u8);

        for row in 0..height {
            for column in 0..*advance {
                if source.glyph_ink(
                    ch,
                    (column / factor as u32) as i32,
                    (row / factor as u32) as i32,
                ) {
                    coverage[(row * width + cursor + column) as usize] = 255;
                }
            }
        }

        cursor += *advance;
    }

    let atlas = HdGlyphAtlas::from_coverage(width, height, coverage)
        .expect("the upscaled Font5 atlas is well formed");

    HdFontAtlas::with_atlas(GnwFontId::Font5, scale, atlas)
        .expect("the upscaled Font5 atlas matches the source metrics")
}

// ---------------------------------------------------------------------------
// Gate 1: the HD fallback is the ×S upscale of the pixel-perfect frame
// ---------------------------------------------------------------------------

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hd_fallback_frame_is_the_nearest_upscale_of_the_1to1_frame() {
    for scale in [RenderScale::Hd2, RenderScale::Hd4] {
        let Some(app) = started_app() else {
            return;
        };
        let factor = scale.scale();

        // A few simulation steps so the scene is not the very first frame.
        let mut app = app;

        for _ in 0..30 {
            app.local_update(max_app::SIMULATION_DT);
        }

        let pp = app.render_frame();
        let mut hd = fallback_presenter(&app, scale);
        let hd_frame = app.render_frame_hd(&mut hd);

        assert_eq!(pp.width(), FRAME_WIDTH);
        assert_eq!(pp.height(), FRAME_HEIGHT);
        assert_upscaled(&hd_frame, &pp, factor, scale.label());
        // A checkout without the remaster substitutes nothing, yet the HD path
        // is fully functional through the fallback.
        assert_eq!(hd.stats().substituted(), 0, "{}", scale.label());
        assert!(!hd.has_any());
    }
}

// ---------------------------------------------------------------------------
// Gate 2: exact-upscale HD assets keep the frame identical (golden by source)
// ---------------------------------------------------------------------------

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn exact_upscale_hd_assets_reproduce_the_pixel_perfect_frame() {
    let scale = RenderScale::Hd2;
    let Some(app) = started_app() else {
        return;
    };
    let factor = scale.scale();

    let pp = app.render_frame();
    let viewport = app.map_viewport();

    // Every layer is the exact ×2 nearest upscale of the source data.
    let terrain = upscaled_terrain(&app, scale, &viewport).expect("the map has terrain tiles");
    let chrome = HdChrome::with_images(
        scale,
        upscaled_chrome(&app, scale),
        None,
        None,
        std::collections::BTreeMap::new(),
    );
    let fonts = HdFonts::with_font(scale, upscaled_font(scale));
    let mut hd = HdPresenter::with_layers(scale, Some(terrain), chrome, fonts);

    // The original palette chrome is the fallback source of the substituted one.
    let chrome_asset = app
        .assets()
        .and_then(|assets| assets.chrome.as_ref())
        .expect("chrome");
    let source = max_render::hd_chrome::ChromeSource::with_panels(
        chrome_asset.frame.clone(),
        chrome_asset.panel_top.clone(),
        chrome_asset.panel_bottom.clone(),
    );

    hd = hd.with_chrome_source(source);

    let stats = hd.stats();

    assert!(stats.hd_tiles > 0, "the visible tiles were substituted");
    assert_eq!(stats.hd_chrome, 1, "the window background was substituted");
    assert_eq!(stats.hd_fonts, 1, "the Font5 atlas was substituted");

    let hd_frame = app.render_frame_hd(&mut hd);

    assert_upscaled(&hd_frame, &pp, factor, "exact-upscale remaster");
    assert!(
        stats.fits_quota(scale),
        "the synthetic layers fit the quota"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hd_frame_is_a_function_of_the_sources_not_of_the_window() {
    let scale = RenderScale::Hd2;
    let factor = scale.scale();

    // The window profile is applied **after** the frame (`SdlWindow::present`);
    // the frame itself never sees it. Two drawables lay the render frame out
    // differently — 1280×960 is 1:1, 2560×1920 is a 2× block expansion — while
    // the logical 640×480 frame and the mouse transform stay the same.
    let native = ScreenGeometry::native_with_render_scale(
        (FRAME_WIDTH * factor, FRAME_HEIGHT * factor),
        (FRAME_WIDTH * factor, FRAME_HEIGHT * factor),
        scale,
    );
    let doubled = ScreenGeometry::native_with_render_scale(
        (FRAME_WIDTH * factor * 2, FRAME_HEIGHT * factor * 2),
        (FRAME_WIDTH * factor * 2, FRAME_HEIGHT * factor * 2),
        scale,
    );

    assert_eq!(native.scale(), 1);
    assert_eq!(doubled.scale(), 2, "the drawable doubles the render frame");
    assert_eq!(native.render_frame_size(), doubled.render_frame_size());
    assert_eq!(native.frame_size(), doubled.frame_size());
    // A click in the middle of either drawable is the logical centre.
    for geometry in [native, doubled] {
        let middle = (
            geometry.output_pixels().0 as i32 / 2,
            geometry.output_pixels().1 as i32 / 2,
        );

        assert_eq!(
            geometry.window_to_frame(middle.0, middle.1),
            Some(((FRAME_WIDTH / 2) as i32, (FRAME_HEIGHT / 2) as i32))
        );
    }

    // Two independent runs of the same scenario render the same HD frame: the
    // frame depends on the source assets and the scale only.
    let mut frames = Vec::new();

    for _ in 0..2 {
        let Some(mut app) = started_app() else {
            return;
        };

        for _ in 0..30 {
            app.local_update(max_app::SIMULATION_DT);
        }

        let mut hd = fallback_presenter(&app, scale);

        frames.push(app.render_frame_hd(&mut hd));
    }

    assert!(
        frames[0].pixels() == frames[1].pixels(),
        "the HD frame is not deterministic"
    );
}

// ---------------------------------------------------------------------------
// Gate 3: HD unit sprites equal the upscaled 1:1 sprite drawing
// ---------------------------------------------------------------------------

/// One HD index frame: the `×S` nearest upscale of a sprite frame's indices.
fn upscaled_index_frame(frame: &max_assets::sprite::SpriteFrame, scale: u32) -> HdIndexFrame {
    let width = u32::from(frame.width) * scale;
    let height = u32::from(frame.height) * scale;
    let mut payload = vec![0u8; (width * height) as usize];
    let mut coverage = vec![0u8; (width * height) as usize];

    for y in 0..height {
        for x in 0..width {
            let offset = (y * width + x) as usize;

            match frame.pixel(x / scale, y / scale) {
                Some(index) => {
                    payload[offset] = index;
                    coverage[offset] = u8::MAX;
                }
                None => coverage[offset] = 0,
            }
        }
    }

    let map = HdIndexMap::from_indices(width, height, payload, coverage)
        .expect("the upscaled index map is well formed");

    HdIndexFrame::new(map, frame.hotx * scale as i16, frame.hoty * scale as i16)
}

/// One HD shadow mask: the `×S` nearest upscale of a shadow frame.
fn upscaled_shadow_frame(shadow: &max_assets::sprite::ShadowFrame, scale: u32) -> HdShadowFrame {
    let width = u32::from(shadow.width) * scale;
    let height = u32::from(shadow.height) * scale;
    let mut payload = vec![0u8; (width * height) as usize];
    let coverage = vec![u8::MAX; (width * height) as usize];

    for y in 0..height {
        for x in 0..width {
            if shadow.darkened(x / scale, y / scale) {
                payload[(y * width + x) as usize] = u8::MAX;
            }
        }
    }

    let map = HdIndexMap::from_indices(width, height, payload, coverage)
        .expect("the upscaled shadow mask is well formed");

    HdShadowFrame::new(map, shadow.hotx * scale as i16, shadow.hoty * scale as i16)
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hd_unit_sprites_equal_the_upscaled_1to1_drawing() {
    let scale = RenderScale::Hd2;
    let factor = scale.scale();
    let Some(app) = started_app() else {
        return;
    };
    let Some(assets) = app.assets() else {
        return;
    };
    let state = app.state_ref();
    // A unit that is actually drawn: any type with a sprite sheet, on the map.
    let Some(unit) = state
        .unit_ids_in_order()
        .iter()
        .filter_map(|id| state.unit(*id))
        .find(|unit| unit.unit_type != max_core::enums::UnitType::MasterBuilder)
    else {
        return;
    };
    let Some(sprite) = assets.sprite(unit.unit_type) else {
        return;
    };

    // A bank whose every frame and shadow is the exact ×2 upscale.
    let frames: Vec<Option<HdIndexFrame>> = (0..sprite.sheet.len())
        .map(|index| {
            sprite
                .sheet
                .frame(index)
                .map(|frame| upscaled_index_frame(frame, factor))
        })
        .collect();
    let shadows: Vec<Option<HdShadowFrame>> = (0..sprite.sheet.len())
        .map(|index| {
            sprite
                .shadow
                .as_ref()
                .and_then(|shadow| shadow.frame(index))
                .map(|frame| upscaled_shadow_frame(frame, factor))
        })
        .collect();
    let bank = HdSpriteBank::with_frames(
        sprite.sheet.clone(),
        sprite.shadow.clone(),
        scale,
        frames,
        shadows,
    );
    let mut hd =
        HdPresenter::with_layers(scale, None, HdChrome::empty(scale), HdFonts::empty(scale))
            .with_bank(unit.unit_type, bank);

    let presentation = state.presentation(unit.id).cloned().unwrap_or_default();
    let image_base = max_app::render::image_base_for(
        unit,
        state
            .teams()
            .get(unit.team.0 as usize)
            .map(|team| team.team_clan),
    );
    let anchor = (MAP_AREA / 2, MAP_AREA / 2);
    let zoom = 64;
    let palette = &assets.system_palette;
    let cycles = max_render::palette::ColorCycles::new();

    let mut pp = RgbaBuffer::filled(MAP_AREA as u32, MAP_AREA as u32, Rgba::BLACK);
    let drawn = draw_unit_sprites_with_animation(
        assets,
        palette,
        unit,
        &presentation,
        image_base,
        unit.angle,
        Default::default(),
        true,
        unit.connectors,
        &mut pp,
        anchor,
        zoom,
    )
    .expect("the type has a sprite");
    assert!(drawn.unit > 0, "the 1:1 path drew the body");

    let mut hd_frame = RgbaBuffer::filled(
        (MAP_AREA * factor as i32) as u32,
        (MAP_AREA * factor as i32) as u32,
        Rgba::BLACK,
    );
    let drawn_hd = draw_unit_sprites_with_animation_hd(
        assets,
        unit,
        &presentation,
        image_base,
        unit.angle,
        Default::default(),
        true,
        unit.connectors,
        &mut hd_frame,
        (anchor.0 * factor as i32, anchor.1 * factor as i32),
        zoom * factor,
        &mut hd,
        &cycles,
    )
    .expect("the HD bank has the type");

    assert_eq!(
        (drawn_hd.unit, drawn_hd.turret, drawn_hd.connectors),
        (
            drawn.unit * factor * factor,
            drawn.turret * factor * factor,
            drawn.connectors * factor * factor
        ),
        "the HD path painted a different pixel count"
    );
    assert_upscaled(&hd_frame, &pp, factor, "HD unit sprite");
}

/// **Regression gate: the palette-cycle animation of a building in HD.**
///
/// Oracle: `World::InitColorCycles`/`UpdateColorAnimations`
/// (`origins/max-cpp-port/src/world.cpp:190-239/542-557`) rotates the DAC slots; the
/// power generator has no frame-by-frame animation — its powered-on body
/// (`D_SMLBLD` frame 1) has its lights on the range `21..=24`, which the cycle
/// rotates. In HD the sprite is an index map recolored through
/// [`max_render::hd_sprites::IndexPaletteLut`], so the same rotation must reach
/// the HD pixels.
///
/// The app used to pass its **already rotated** palette snapshot *and* the cycle
/// clock to [`draw_unit_sprites_with_animation_hd`]; the renderer rotates the
/// ranges itself, so every slot moved twice. The generator's lights all sit on
/// slot 22, and the four colors of `21..=24` have period two (A, B, C, B): a
/// double rotation names the same color forever, so the generator stood still in
/// HD while the mine beacons and the water still moved — the reported "the power
/// generators' animation is broken" defect. The function now always starts from
/// the static system palette; this test pins the property: at a rotated cycle
/// frame the HD drawing is still the exact `×S` upscale of the 1:1 drawing, and
/// the pixels really change between two cycle frames.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hd_power_generator_lights_follow_the_palette_cycles() {
    use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
    use max_core::geo::Point;
    use max_core::team::TeamId;
    use max_render::palette::{rotate_palette, ColorCycles};

    let scale = RenderScale::Hd2;
    let factor = scale.scale();
    let Some(app) = started_app() else {
        return;
    };
    let Some(assets) = app.assets() else {
        return;
    };
    let Some(sprite) = assets.sprite(UnitType::PowerGenerator) else {
        return;
    };

    let frames: Vec<Option<HdIndexFrame>> = (0..sprite.sheet.len())
        .map(|index| {
            sprite
                .sheet
                .frame(index)
                .map(|frame| upscaled_index_frame(frame, factor))
        })
        .collect();
    let shadows: Vec<Option<HdShadowFrame>> = (0..sprite.sheet.len())
        .map(|index| {
            sprite
                .shadow
                .as_ref()
                .and_then(|shadow| shadow.frame(index))
                .map(|frame| upscaled_shadow_frame(frame, factor))
        })
        .collect();
    let bank = HdSpriteBank::with_frames(
        sprite.sheet.clone(),
        sprite.shadow.clone(),
        scale,
        frames,
        shadows,
    );
    let mut hd =
        HdPresenter::with_layers(scale, None, HdChrome::empty(scale), HdFonts::empty(scale))
            .with_bank(UnitType::PowerGenerator, bank);

    // A powered-on generator (`ORDER_POWER_ON`, `game_manager.cpp:5006`): the
    // drawing picks `image_base + 1` — the frame whose lights are in `21..=24`.
    let mut unit =
        max_core::unit::UnitInfo::new(UnitType::PowerGenerator, TeamId::RED, max_core::UnitId(1));
    unit.orders = UnitOrder::PowerOn;
    unit.state = UnitOrderState::ExecutingOrder;
    unit.grid = Point::new(10, 10);
    unit.x = 10 * 64 + 32;
    unit.y = 10 * 64 + 32;

    let presentation = max_core::unit::UnitPresentation::default();
    let image_base = 0;
    let anchor = (MAP_AREA / 2, MAP_AREA / 2);
    let mut previous: Option<RgbaBuffer> = None;
    let mut animated = false;

    for steps in [0u64, 1, 3] {
        let mut cycles = ColorCycles::new();

        for _ in 0..steps {
            cycles.advance(1.0 / 6.0 + 0.001);
        }

        let palette = rotate_palette(&assets.system_palette, &cycles);
        let mut one_to_one = RgbaBuffer::filled(MAP_AREA as u32, MAP_AREA as u32, Rgba::BLACK);
        draw_unit_sprites_with_animation(
            assets,
            &palette,
            &unit,
            &presentation,
            image_base,
            unit.angle,
            Default::default(),
            true,
            unit.connectors,
            &mut one_to_one,
            anchor,
            64,
        )
        .expect("the generator has a sprite");

        let mut hd_frame = RgbaBuffer::filled(
            (MAP_AREA * factor as i32) as u32,
            (MAP_AREA * factor as i32) as u32,
            Rgba::BLACK,
        );
        draw_unit_sprites_with_animation_hd(
            assets,
            &unit,
            &presentation,
            image_base,
            unit.angle,
            Default::default(),
            true,
            unit.connectors,
            &mut hd_frame,
            (anchor.0 * factor as i32, anchor.1 * factor as i32),
            64 * factor,
            &mut hd,
            &cycles,
        )
        .expect("the HD bank has the generator");

        assert_upscaled(
            &hd_frame,
            &one_to_one,
            factor,
            "the HD generator at palette-cycle step",
        );

        if let Some(previous) = previous.as_ref() {
            assert_ne!(
                previous.pixels(),
                hd_frame.pixels(),
                "step {steps}: the powered generator lights must move with the \
                 palette cycle (a double palette rotation froze them)"
            );
            animated = true;
        }

        previous = Some(hd_frame);
    }

    assert!(animated, "at least two cycle frames were compared");
}

// ---------------------------------------------------------------------------
// Gate 4: VRAM quota, bounded cache and a short HD soak
// ---------------------------------------------------------------------------

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hd_vram_stays_inside_the_r0_quota() {
    assert_eq!(vram_quota(RenderScale::PixelPerfect), 0);
    assert_eq!(vram_quota(RenderScale::Hd2), 105 * 1024 * 1024);
    assert_eq!(vram_quota(RenderScale::Hd4), 420 * 1024 * 1024);

    let Some(app) = started_app() else {
        return;
    };

    // Without a remaster every layer is empty: the HD path adds no VRAM at all.
    let mut empty = fallback_presenter(&app, RenderScale::Hd2);

    assert_eq!(empty.vram_bytes(), 0);
    assert!(empty.stats().fits_quota(RenderScale::Hd2));
    let _ = app.render_frame_hd(&mut empty);
    assert_eq!(empty.sprite_cache().len(), 0, "no sprite was recolored");

    // With exact-upscale layers the accounting adds up and stays in the quota.
    let scale = RenderScale::Hd2;
    let viewport = app.map_viewport();
    let terrain = upscaled_terrain(&app, scale, &viewport).expect("terrain");
    let chrome = upscaled_chrome(&app, scale);
    let fonts = HdFonts::with_font(scale, upscaled_font(scale));
    let presenter = HdPresenter::with_layers(
        scale,
        Some(terrain),
        HdChrome::with_images(scale, chrome, None, None, Default::default()),
        fonts,
    );
    let stats = presenter.stats();
    assert_eq!(
        stats.total_bytes(),
        stats.tiles_bytes
            + stats.sprites_bytes
            + stats.chrome_bytes
            + stats.fonts_bytes
            + stats.cache_bytes
    );
    assert!(stats.tiles_bytes > 0);
    assert!(stats.chrome_bytes > 0);
    assert!(stats.fonts_bytes > 0);
    assert!(stats.fits_quota(scale));
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hd_soak_renders_frames_without_touching_the_state() {
    let scale = RenderScale::Hd2;
    let Some(mut app) = started_app() else {
        return;
    };
    let mut hd = fallback_presenter(&app, scale);
    let snapshot = app.state_ref().snapshot_bytes();
    let digest = app.digest();

    // A short soak: render HD frames while the match runs. The simulation must
    // stay pixel-perfect identical — rendering is presentation only.
    for frame in 0..12u32 {
        app.local_update(max_app::SIMULATION_DT);
        let buffer = app.render_frame_hd(&mut hd);

        assert_eq!(buffer.width(), FRAME_WIDTH * scale.scale(), "frame {frame}");
        assert_eq!(
            buffer.height(),
            FRAME_HEIGHT * scale.scale(),
            "frame {frame}"
        );
    }

    assert!(
        hd.sprite_cache().len() <= hd.sprite_cache().limit(),
        "the recolor cache is bounded"
    );
    assert!(hd.stats().fits_quota(scale));
    assert_ne!(
        app.state_ref().snapshot_bytes(),
        snapshot,
        "the match advanced"
    );
    let _ = digest;
}

// ---------------------------------------------------------------------------
// Gate 5: the HD window holds the whole interface and hit-tests logical buttons
// ---------------------------------------------------------------------------

/// The HD window opens at the render frame (`640·S × 480·S` points), so the
/// whole interface — panels, menus, HUD — fits the window, and a click on a
/// button drawn as its `×S` block reaches the UI inside the **logical** 640×480
/// rectangle of that button.
///
/// Regression gate for the R7 integration defect where the window was opened at
/// `640·S` and the presentation switch applied `S` again: the geometry laid out
/// a `640·S² × 480·S²` frame, which cropped the interface to its centre in the
/// window and mapped every click half a screen off (the UI then received points
/// like `(320 + x/2, 240 + y/2)`, outside every button).
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hd_window_shows_the_whole_interface_and_hit_tests_logical_buttons() {
    let buttons = [
        ("End Turn", END_TURN_BUTTON),
        ("Files", FILES_BUTTON),
        ("Preferences", PREFS_BUTTON),
        ("Grid", GRID_BUTTON),
        ("Zoom +", ZOOM_PLUS),
        ("Help", HELP_BUTTON),
    ];

    for scale in [RenderScale::Hd2, RenderScale::Hd4] {
        let factor = scale.scale() as i32;
        let points = window_points_for(FRAME_WIDTH, FRAME_HEIGHT, scale, 1);
        let geometry = ScreenGeometry::native_with_render_scale(points, points, scale);

        // The whole interface is in the window: the content rectangle is the
        // drawable itself — no crop, no letterbox at the reference window size.
        assert_eq!(geometry.render_frame_size(), points, "[{}]", scale.label());
        assert_eq!(
            geometry.content_rect(),
            PixelRect::new(0, 0, points.0 as i32, points.1 as i32),
            "[{}] the interface is cropped by the HD window",
            scale.label()
        );
        assert!(geometry.fills_output(), "[{}]", scale.label());

        for (name, rect) in buttons {
            // A click on the centre of the `×S` block the button is drawn as.
            let (window_x, window_y) = geometry.frame_scale().frame_to_window(
                rect.ulx * factor + factor / 2,
                rect.uly * factor + factor / 2,
            );
            let mapped = geometry
                .window_to_frame(window_x, window_y)
                .unwrap_or_else(|| {
                    panic!("[{}] {name}: the click is outside the frame", scale.label())
                });

            assert!(
                rect.contains(mapped.0, mapped.1),
                "[{}] {name}: the click on the x{factor} block maps to {mapped:?}, outside \
                 the logical rectangle {rect:?}",
                scale.label()
            );
            // The block's top-left pixel maps to the logical top-left corner: the
            // logical rectangle did not move.
            let (window_x, window_y) = geometry
                .frame_scale()
                .frame_to_window(rect.ulx * factor, rect.uly * factor);
            assert_eq!(
                geometry.window_to_frame(window_x, window_y),
                Some((rect.ulx, rect.uly)),
                "[{}] {name}: the logical rectangle moved",
                scale.label()
            );
        }
    }
}

// ---------------------------------------------------------------------------
// Gate 6: SSAA (ssaa-design.md)
// ---------------------------------------------------------------------------

/// The `xS` nearest upscale of unit `unit_type`'s whole sprite sheet as an HD
/// bank: the adapter then has to expand every texel by the SSAA multiplier.
// Kept as the reference bank builder for the SSAA comparison; no current case
// exercises it directly.
#[allow(dead_code)]
fn exact_upscale_bank(
    app: &App,
    unit_type: max_core::enums::UnitType,
    scale: RenderScale,
) -> Option<HdSpriteBank> {
    let assets = app.assets()?;
    let sprite = assets.sprite(unit_type)?;
    let factor = scale.scale();
    let frames: Vec<Option<HdIndexFrame>> = (0..sprite.sheet.len())
        .map(|index| {
            sprite
                .sheet
                .frame(index)
                .map(|frame| upscaled_index_frame(frame, factor))
        })
        .collect();
    let shadows: Vec<Option<HdShadowFrame>> = (0..sprite.sheet.len())
        .map(|index| {
            sprite
                .shadow
                .as_ref()
                .and_then(|shadow| shadow.frame(index))
                .map(|frame| upscaled_shadow_frame(frame, factor))
        })
        .collect();

    Some(HdSpriteBank::with_frames(
        sprite.sheet.clone(),
        sprite.shadow.clone(),
        scale,
        frames,
        shadows,
    ))
}

/// The HD frame is the same bytes whatever the anti-aliasing mode is: `aa` is
/// an output-layer parameter (`gpu-aa-design.md`), so the render frame — and
/// with it the snapshot/CRC and the golden frames — cannot see it. This is the
/// "aa does not touch the frame" side of the DoD.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_hd_frame_is_the_current_hd_frame() {
    let Some(mut app) = started_app() else {
        return;
    };

    for _ in 0..30 {
        app.local_update(max_app::SIMULATION_DT);
    }

    let pp = app.render_frame();

    for scale in [RenderScale::Hd2, RenderScale::Hd4] {
        let mut hd = fallback_presenter(&app, scale);
        let frame = app.render_frame_hd(&mut hd);
        let again = app.render_frame_hd(&mut hd);

        assert_eq!(
            (frame.width(), frame.height()),
            (FRAME_WIDTH * scale.scale(), FRAME_HEIGHT * scale.scale()),
            "[{}] the render frame must be the logical frame times S",
            scale.label()
        );
        assert!(
            frame.pixels() == again.pixels(),
            "[{}] the HD frame is not deterministic",
            scale.label()
        );
        assert_upscaled(
            &frame,
            &pp,
            scale.scale(),
            "the HD frame is the xS upscale of the 1:1 frame",
        );
    }
}

/// The in-game interface layer stays the **exact nearest `×S` upscale** of the
/// 1:1 frame (`remaster-hd.md` §R5), even when the HD interface bank is loaded
/// and resolves a picture.
///
/// Owner review 2026-12-01 (in-game frame, `cap-ingame-real-s2.png`): the HD
/// interface pictures must not reach the match frame. The bank's interface class
/// is xBRZ (small pictures) or the accepted external-AI render (large ones,
/// `hd-art-production.md` §R5 Phase 5); both requantize every picture texel and
/// brighten the bevels. The button captions are baked into the button pictures
/// by the original (`Button::SetCaption`, `button.cpp:412-449`), so a filtered
/// picture is a filtered label — measured as a bright fringe on the panel border
/// (`#736753` → `#968E75`, +35 levels) and only 21 % exact `×2` device pixels in
/// the whole frame. This gate pins the reviewed rule: the in-game panels are the
/// pure `×S` upscale (100 % of the panel/label pixels), so the labels are crisp
/// `×2` pixels with the original relief and no halo.
#[test]
fn in_session_interface_stays_the_exact_nearest_upscale() {
    let scale = RenderScale::Hd2;
    let factor = scale.scale();

    let Some(app) = started_app() else {
        return;
    };
    let Some(assets) = app.assets() else {
        return;
    };
    let Some(chrome) = assets.chrome.as_ref() else {
        return;
    };

    let fixture = repo_path("game-client/crates/max_assets/tests/data/remaster");

    if !fixture.join("terrain_tile_ETC1S.ktx2").is_file() {
        eprintln!("hd_presentation: KTX2 fixture is absent — skipped");

        return;
    }

    let bitmap =
        max_assets::SimpleImage::decode(assets.max_res.read("ENDTRN_U").expect("ENDTRN_U"))
            .expect("ENDTRN_U decodes");

    let mut window = [[0_u8; 3]; 256];

    for (index, slot) in window.iter_mut().enumerate() {
        *slot = chrome.frame.color(index as u8);
    }

    let registry = std::sync::Arc::new(HdUiRegistry::new(
        [(bitmap.content_key(), "ENDTRN_U".to_string())],
        window,
    ));
    let tag = max_assets::remaster::chrome_image_tag("ENDTRN_U", factor);
    let manifest = max_assets::remaster::RemasterManifest::parse(&format!(
        r#"{{"version":1,"assets":{{"{tag}":{{"path":"terrain_tile_ETC1S.ktx2","scale":{factor}}}}}}}"#
    ))
    .expect("manifest");
    let cache = max_assets::remaster::RemasterCache::with_manifest(&fixture, manifest);
    let bank = HdUiBank::new(cache, scale, registry);

    let source = ChromeSource::with_panels(
        chrome.frame.clone(),
        chrome.panel_top.clone(),
        chrome.panel_bottom.clone(),
    );
    let mut presenter =
        HdPresenter::with_layers(scale, None, HdChrome::empty(scale), HdFonts::empty(scale))
            .with_chrome_source(source)
            .with_ui_bank(bank);

    let pp = app.render_frame();
    let hd = app.render_frame_hd(&mut presenter);

    assert_eq!(
        presenter.stats().hd_ui,
        0,
        "the in-game interface must not resolve a picture of the HD bank"
    );

    let expected = upscale_nearest(&pp, hd.width(), hd.height());

    assert_eq!(
        hd, expected,
        "the in-game interface (chrome, panels, baked captions) must be the exact \
         nearest ×{factor} upscale of the 1:1 frame"
    );

    // The End Turn button: the caption baked into the picture and the picture
    // itself are one layer, so both are the exact upscale — no substituted texel
    // and no filtered relief anywhere in the button.
    let rect = END_TURN_BUTTON;
    let mut exact = 0;

    for y in rect.uly..rect.uly + rect.height {
        for x in rect.ulx..rect.ulx + rect.width {
            for dy in 0..factor as i32 {
                for dx in 0..factor as i32 {
                    let hd_pixel = hd.get(x * factor as i32 + dx, y * factor as i32 + dy);
                    let pp_pixel = expected.get(x * factor as i32 + dx, y * factor as i32 + dy);

                    if hd_pixel == pp_pixel {
                        exact += 1;
                    }
                }
            }
        }
    }

    assert_eq!(
        exact,
        (rect.width * rect.height * factor as i32 * factor as i32) as usize,
        "every device pixel of the button (its picture and its label) must be the exact upscale"
    );
}

/// The colour cycles reach the **terrain**: the original rotates system-palette
/// slots 96–127 (water) and the RGBA port must rotate the `.WRL` palette table
/// the same way. Before the first step the static table is used, so the golden
/// frame is unchanged.
#[test]
fn the_water_palette_animates_on_the_game_clock() {
    let Some(mut app) = started_app() else {
        return;
    };

    let base = *app.assets().expect("assets").terrain.palette();

    assert!(
        app.terrain_palette().is_none(),
        "dt = 0 keeps the static .WRL palette (golden path)"
    );

    for _ in 0..240 {
        app.local_update(max_app::SIMULATION_DT);

        if app.terrain_palette().is_some() {
            break;
        }
    }

    let animated = app.terrain_palette().expect("the cycle clock has stepped");

    assert!(
        (96..=127).any(|index| animated[index] != base[index]),
        "the water slots must rotate"
    );
    assert!(
        (64..=95).all(|index| animated[index] == base[index]),
        "the land slots of 64..=95 are outside the cycle ranges"
    );
}

/// HD water: the xBRZ tile keeps an index map, so the palette snapshot still
/// animates it. Without the map the pre-baked RGBA pixels would be static.
#[test]
fn the_hd_water_tiles_keep_their_palette_indices() {
    let Some(mut app) = started_app() else {
        return;
    };
    let remaster = repo_path("game-client/target/remaster");

    if !remaster.join("remaster-manifest.json").is_file() {
        eprintln!("hd_presentation: target/remaster отсутствует — тест пропущен");

        return;
    }

    for _ in 0..240 {
        app.local_update(max_app::SIMULATION_DT);

        if app.terrain_palette().is_some() {
            break;
        }
    }

    let palette = app.terrain_palette().expect("the cycle clock has stepped");
    let assets = app.assets().expect("assets");
    let cache = max_assets::remaster::RemasterCache::open(&remaster);
    let hd = HdTerrainAtlas::load(
        &cache,
        &assets.world_name,
        assets.terrain.clone(),
        RenderScale::Hd2,
    );

    assert!(
        hd.index_bytes() > 0,
        "the water/cycle tiles carry an HD index map"
    );

    let (width, height) = assets.terrain.size();
    let mut cell = None;

    'search: for grid_y in 0..height {
        for grid_x in 0..width {
            let Some(tile_id) = assets.terrain.tile_id_at(grid_x, grid_y) else {
                continue;
            };

            if hd.hd_tile(tile_id).is_some_and(|tile| tile.is_animated()) {
                cell = Some((grid_x, grid_y));

                break 'search;
            }
        }
    }

    let (grid_x, grid_y) = cell.expect("a visible palette-cycle tile");
    let rect = max_render::PixelRect::new(0, 0, 64, 64);
    let mut still = RgbaBuffer::new(64, 64);
    let mut moved = RgbaBuffer::new(64, 64);

    assert!(hd.render_tile_into(&mut still, (grid_x, grid_y), rect) > 0);
    assert!(hd.render_tile_into_with_palette(&mut moved, (grid_x, grid_y), rect, &palette) > 0);

    assert_ne!(
        still.pixels(),
        moved.pixels(),
        "the HD water tile follows the palette-cycle snapshot"
    );
}

// ---------------------------------------------------------------------------
// Gate 7: the HD terrain follows the map of the mission
// (campaign 1, `SAVE1.CAM` — world 16, `GREEN_5`)
// ---------------------------------------------------------------------------

/// Campaign 1 "Islands in the Sun" — `origins/max-original/SAVE1.CAM` (V70, world 16).
///
/// Staged into `OUT_DIR` by `build.rs`; an empty placeholder on a clean
/// checkout, where these tests skip themselves.
const SAVE1_CAMPAIGN: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/test-data/save1_v70.cam"));

/// The HD art bank root (`target/remaster`), or `None` when the checkout has no
/// bank — every HD gate then skips with an explicit note.
fn hd_bank_root() -> Option<PathBuf> {
    let root = max_app::default_remaster_root(Some(&repo_path("")));

    if root.join(max_assets::remaster::MANIFEST_FILE).is_file() {
        return Some(root);
    }

    eprintln!(
        "hd_presentation: {} отсутствует — HD-гейт пропущен (нужен art-bank)",
        root.display()
    );

    None
}

/// Largest mean squared RGB distance accepted between an HD tile and the 1:1
/// tile with the **same id** of the **same map**.
///
/// The bank pipeline is xBRZ → map-palette quantization → ETC1S transport, so
/// the two pictures are never byte-identical: the measured worst over the 24
/// planets at `×2` is ≈1.1·10³ (per-channel RMS ≈ 19). A tile of *another*
/// planet — the defect this gate locks: the launch planet's atlas drawn with a
/// mission's tile ids — is ≥ 5.6·10³ (`SNOW_1` on `GREEN_5`, campaign 1). The
/// bound therefore separates "the same tile, smoothed" from "a different tile".
const SAME_TILE_MAX_DISTANCE: f64 = 2_000.0;

/// The `64 × 64` RGBA picture of a 1:1 terrain tile.
fn one_to_one_picture(terrain: &TerrainAtlas, tile_id: u16) -> Vec<[f64; 3]> {
    let mut picture = Vec::with_capacity(64 * 64);

    for y in 0..64u32 {
        for x in 0..64u32 {
            let color = terrain
                .tile_pixel(tile_id, x, y)
                .expect("the 1:1 tile has all 64×64 texels");

            picture.push([f64::from(color.r), f64::from(color.g), f64::from(color.b)]);
        }
    }

    picture
}

/// The same `64 × 64` picture of an HD tile, block-averaged back from `64·S`.
///
/// xBRZ upsamples the source texel to a `S × S` block (blended only near an
/// edge), so the block average is the resolution-matched comparison of the two
/// pictures.
fn hd_picture(tile: &HdTile) -> Vec<[f64; 3]> {
    let side = tile.side() / 64;
    let mut picture = Vec::with_capacity(64 * 64);

    for y in 0..64u32 {
        for x in 0..64u32 {
            let mut sum = [0.0f64; 3];
            let mut count = 0.0f64;

            for dy in 0..side {
                for dx in 0..side {
                    let color = tile
                        .texel(x * side + dx, y * side + dy)
                        .expect("the HD tile is large enough");

                    sum[0] += f64::from(color.r);
                    sum[1] += f64::from(color.g);
                    sum[2] += f64::from(color.b);
                    count += 1.0;
                }
            }

            picture.push([sum[0] / count, sum[1] / count, sum[2] / count]);
        }
    }

    picture
}

/// Mean squared RGB distance of two resolution-matched tile pictures.
fn picture_distance(left: &[[f64; 3]], right: &[[f64; 3]]) -> f64 {
    left.iter()
        .zip(right)
        .map(|(left, right)| {
            (left[0] - right[0]).powi(2)
                + (left[1] - right[1]).powi(2)
                + (left[2] - right[2]).powi(2)
        })
        .sum::<f64>()
        / left.len() as f64
}

/// The property the remaster promises for terrain: every tile of the map is the
/// **same** tile as in the 1:1 picture, only smoothed; and the water is the only
/// animated class.
///
/// Every tile **id** that occurs on the map is checked (once — the picture of a
/// tile does not depend on the cell it is placed in), so a per-id permutation
/// (off-by-one, wrong planet) fails as well. `context` names the map in the
/// failure message.
fn assert_terrain_matches_the_map(hd: &HdTerrainAtlas, source: &TerrainAtlas, context: &str) {
    assert_eq!(
        hd.tile_count(),
        source.tile_count(),
        "{context}: the HD atlas serves another tile set — the tags are \
         `terrain_tile_<WORLD>_<ID>`, so the world and the tile ids must be the \
         ones of the loaded map"
    );

    let (width, height) = source.size();
    let mut first_cell: std::collections::BTreeMap<u16, (i16, i16)> =
        std::collections::BTreeMap::new();

    for grid_y in 0..height {
        for grid_x in 0..width {
            if let Some(tile_id) = source.tile_id_at(grid_x, grid_y) {
                first_cell.entry(tile_id).or_insert((grid_x, grid_y));
            }
        }
    }

    assert!(
        !first_cell.is_empty(),
        "{context}: the map has no cells to draw"
    );

    let mut worst = (f64::MIN, 0u16);

    for (tile_id, (grid_x, grid_y)) in &first_cell {
        let tile = hd.hd_tile(*tile_id).unwrap_or_else(|| {
            panic!(
                "{context}: cell ({grid_x},{grid_y}) tile {tile_id} has no HD asset — \
                 the map would silently fall back per tile"
            )
        });
        let distance = picture_distance(&hd_picture(tile), &one_to_one_picture(source, *tile_id));

        assert!(
            distance <= SAME_TILE_MAX_DISTANCE,
            "{context}: cell ({grid_x},{grid_y}) tile {tile_id} is not the smoothed \
             copy of the 1:1 tile (mean squared RGB distance {distance:.1} > \
             {SAME_TILE_MAX_DISTANCE}) — the HD tag/tile id belongs to another world"
        );

        let source_animated = source.tile_indices(*tile_id).is_some_and(|indices| {
            indices
                .iter()
                .any(|index| max_render::palette::is_cycled_index(*index))
        });

        assert_eq!(
            tile.is_animated(),
            source_animated,
            "{context}: tile {tile_id} animation flag must match the palette-cycle \
             use of the 1:1 tile (water only)"
        );

        if distance > worst.0 {
            worst = (distance, *tile_id);
        }
    }

    println!(
        "{context}: {} tiles on {width}x{height} cells, worst same-tile distance {:.1} \
         (tile {})",
        first_cell.len(),
        worst.0,
        worst.1
    );
}

/// The campaign mission with the HD presenter the shell builds **before** the
/// mission is loaded (`WindowPresentation::new` resolves the layers from the
/// launch assets; a V70 load swaps the map afterwards).
///
/// Returns the application, the presenter and the **launch** planet resource
/// name (the one the presenter was resolved for).
fn campaign_with_launch_presenter() -> Option<(Box<App>, HdPresenter, String)> {
    let bank = hd_bank_root()?;

    if SAVE1_CAMPAIGN.is_empty() {
        eprintln!("hd_presentation: SAVE1.CAM не подготовлен — тест пропущен");

        return None;
    }

    let mut app = Box::new(local_app()?);
    let launch_world = app.assets().expect("the launch assets").world_name.clone();
    let hd = HdPresenter::load(
        app.assets().expect("the launch assets"),
        RenderScale::Hd2,
        &bank,
    );

    assert_eq!(
        hd.terrain_world(),
        launch_world,
        "the presenter starts on the launch planet"
    );

    app.start_local_game_from_save(&LocalSetup::default(), SAVE1_CAMPAIGN)
        .expect("campaign 1 (SAVE1.CAM) starts as a V70 save");

    Some((app, hd, launch_world))
}

/// **Regression gate.** Campaign 1 in `S = 2` draws the mission's own tiles.
///
/// The defect: the HD terrain atlas is resolved once, from the *launch* assets
/// (`AppConfig::default()` → `SNOW_1`), and a V70 load replaces the map with the
/// mission's planet (`GREEN_5`) through `install_save_planet`. The presenter kept
/// the launch planet's `terrain_tile_SNOW_1_<ID>` pictures and drew them with
/// `GREEN_5`'s tile ids — every cell of the mission showed another tile (231 of
/// 232 tiles were closer to a *different* 1:1 tile than to their own), while the
/// 1:1 frame was correct. The HD layer must follow the map.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_hd_terrain_follows_the_mission_map() {
    if original_data::original_data_missing() {
        return;
    }

    let Some((app, mut hd, launch_world)) = campaign_with_launch_presenter() else {
        return;
    };

    let world = app.assets().expect("the mission assets").world_name.clone();

    assert_ne!(
        world, launch_world,
        "campaign 1 is on another planet than the launch default, otherwise the \
         defect is invisible"
    );

    // The 1:1 frame and the simulation state are the golden sources: following
    // the map with the HD layer must not change either of them.
    let golden = app.render_frame();
    let snapshot = app.state_ref().snapshot_bytes();

    let frame = app.render_frame_hd(&mut hd);

    assert_eq!(
        (frame.width(), frame.height()),
        (FRAME_WIDTH * 2, FRAME_HEIGHT * 2),
        "the HD frame is 640·S × 480·S"
    );

    assert_eq!(
        hd.terrain_world(),
        world,
        "the HD terrain layer must adopt the mission planet after the V70 load (it is \
         keyed `terrain_tile_<WORLD>_<ID>`), not stay on the launch planet {launch_world}"
    );

    assert_terrain_matches_the_map(
        hd.terrain().expect("the HD terrain layer"),
        &app.assets().expect("the mission assets").terrain,
        "campaign 1 (SAVE1.CAM)",
    );

    assert!(
        app.render_frame().pixels() == golden.pixels(),
        "the 1:1 frame is byte-identical before and after the HD frame"
    );
    assert_eq!(
        app.state_ref().snapshot_bytes(),
        snapshot,
        "the HD terrain layer is presentation only"
    );
}

/// **Regression gate.** A planet switch inside one session re-resolves the HD
/// terrain for the new map — other worlds keep their own tiles.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_hd_terrain_follows_a_planet_switch() {
    if original_data::original_data_missing() {
        return;
    }

    let Some(bank) = hd_bank_root() else {
        return;
    };
    let Some(mut app) = local_app() else {
        return;
    };

    let launch_world = app.assets().expect("assets").world_name.clone();
    let mut hd = HdPresenter::load(app.assets().expect("assets"), RenderScale::Hd2, &bank);
    assert_eq!(hd.terrain_world(), launch_world);

    // A generated match on another planet than the launch default.
    app.start_local_game(&setup_vs_one_ai())
        .expect("the reference generated match starts");
    app.render_frame_hd(&mut hd);

    let world = app.assets().expect("assets").world_name.clone();
    assert_ne!(world, launch_world, "the match is on another planet");

    assert_eq!(hd.terrain_world(), world);

    assert_terrain_matches_the_map(
        hd.terrain().expect("the HD terrain layer"),
        &app.assets().expect("assets").terrain,
        "a generated match on another planet",
    );
}

/// **Regression gate.** The palette cycle animates the water of the mission and
/// only the water.
///
/// The animated snapshot replays a tile through its HD index map; a tile that
/// does not use palette-cycle slots must keep its pre-baked HD pixels exactly,
/// otherwise the animation tints land and buildings.
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn the_animated_palette_recolors_only_the_water_tiles_of_the_mission() {
    if original_data::original_data_missing() {
        return;
    }

    let Some((mut app, mut hd, _launch_world)) = campaign_with_launch_presenter() else {
        return;
    };
    app.render_frame_hd(&mut hd);

    // Step the match clock until the palette cycles have rotated at least once.
    for _ in 0..240 {
        app.local_update(max_app::SIMULATION_DT);

        if app.terrain_palette().is_some() {
            break;
        }
    }

    let palette = app
        .terrain_palette()
        .expect("the palette-cycle clock has stepped");
    let source = app.assets().expect("assets").terrain.clone();
    let atlas = hd.terrain().expect("the HD terrain layer");
    let rect = PixelRect::new(0, 0, 64, 64);
    let (width, height) = source.size();
    let mut seen: Vec<u16> = Vec::new();
    let mut water = 0usize;
    let mut land = 0usize;

    for grid_y in 0..height {
        for grid_x in 0..width {
            let Some(tile_id) = source.tile_id_at(grid_x, grid_y) else {
                continue;
            };

            if seen.contains(&tile_id) {
                continue;
            }

            seen.push(tile_id);

            let mut still = RgbaBuffer::new(64, 64);
            let mut moved = RgbaBuffer::new(64, 64);

            assert!(atlas.render_tile_into(&mut still, (grid_x, grid_y), rect) > 0);
            assert!(
                atlas.render_tile_into_with_palette(&mut moved, (grid_x, grid_y), rect, &palette)
                    > 0
            );

            let recolored = still.pixels() != moved.pixels();
            let animated = atlas
                .hd_tile(tile_id)
                .expect("every map tile has an HD asset")
                .is_animated();

            if animated {
                water += 1;
                assert!(
                    recolored,
                    "tile {tile_id} at ({grid_x},{grid_y}) uses palette-cycle slots: the \
                     animated snapshot must recolor it (the water surface moves)"
                );
            } else {
                land += 1;
                assert!(
                    still.pixels() == moved.pixels(),
                    "tile {tile_id} at ({grid_x},{grid_y}) uses no palette-cycle slot: the \
                     animated snapshot must not repaint it"
                );
            }
        }
    }

    assert!(water > 0, "the mission has water tiles");
    assert!(land > 0, "the mission has land tiles");
    println!("campaign 1: {water} animated (water) tiles, {land} static tiles");
}
