//! max_render — rendering of the M.A.X. world: palette, sprites, map tiles, camera.
//!
//! The crate is split into two parts:
//!
//! * **pure** — [`palette`], [`buffer`], [`sprite_atlas`], [`map_render`],
//!   [`viewport`], [`text`], [`ui`], [`terrain`], [`hd_terrain`], [`hd_sprites`],
//!   [`hd_chrome`], [`render_scale`], [`frame_scale`], [`window_resolution`]:
//!   only data and integer arithmetic, no SDL.
//!   Everything is tested without a window — this is the main, always buildable
//!   layer.
//!   [`hd_terrain`] is the R3 presentation adapter: it reads decoded RGBA8
//!   textures through `max_assets::remaster` and never touches `max_core`.
//!   [`hd_sprites`] is the R4 adapter: HD index maps recolored on the CPU by a
//!   palette LUT (`ColorLut`/`BrightnessLut`/`ColorCycles`), with per-asset
//!   fallback to [`SpriteRenderer`].
//!   [`hd_chrome`] is the R5 adapter: pre-baked RGBA8 window chrome
//!   (`FRAMEPIC`/`PANELTOP`/`PANELBTM`, buttons and menus by `MAX.RES` name)
//!   and UI box skins, drawn at the presentation scale with per-asset fallback
//!   to the original palette images and the procedural [`ui`] theme.
//!   [`hd_text`] is the R6 adapter: HD **raster** GNW font atlases (no TTF),
//!   metrics and the `Text_TextLine` relief scaled exactly by `S`, with
//!   per-font fallback to the original GNW bitmap (nearest `×S`).
//!   [`gpu_aa`] is the pure part of the GPU anti-aliasing layer: the swapchain
//!   blit regions and the FXAA pass parameters (`gpu-aa-design.md`).
//!   [`bloom`] is the pure part of the presentation glow: the emissive sets of
//!   the palette cycles (factory lights), the measured explosion/muzzle flashes
//!   and the fuel strip, the settings of `display.bloom*` and the Gaussian /
//!   composite parameters of the output-layer post pass (`bloom-design.md`).
//! * **SDL layer** — [`sdl_window`] and [`gpu_present`] behind the `sdl` feature:
//!   window, output of [`RgbaBuffer`] to the screen (Canvas, or the GPU FXAA
//!   pass) and the event queue. Without the feature the modules do not build
//!   and the `sdl3` dependency is not pulled in.
//!
//! Correspondence with the original (`origins/max-original-dasm/formats/spw.md`):
//!
//! * the `COLOR.PAL` palette — 256 × RGB at 6 bits, scaled to 8 bits by multiplying by 4 (§6.1);
//! * team slots 32–39 and 48–63 are recolored by the team LUT (§6.2);
//! * brightness — 7 levels plus identity, shadow — level 5 (§6.3);
//! * a sprite is drawn as `palette[brightness[team[index]]]`, transparent
//!   pixels are not written, the shadow darkens the already drawn map (§5.2, §4.3);
//! * sprite position — `anchor - hot` (§5.1), unit order — by `y` (§5.4).
//!
//! Running with a window (SDL3):
//!
//! ```text
//! # system SDL3 (dev package) — the usual path:
//! cargo run -p max_render --features sdl --example window
//! # without a system SDL3: build it from source (cmake required):
//! cargo run -p max_render --features sdl-from-source --example window
//! ```
//!
//! The `examples/window.rs` example draws a map and a sprite from `COLOR.PAL`/`TANK`
//! (if `origins/max-original/MAX.RES` is next to the working directory).

#![forbid(unsafe_code)]

pub mod adaptive_scale;
pub mod bloom;
pub mod buffer;
pub mod frame_scale;
pub mod gpu_aa;
pub mod gpu_adapter;
pub mod gpu_sprites;
pub mod hd_chrome;
pub mod hd_sprites;
pub mod hd_terrain;
pub mod hd_text;
pub mod hd_ui;
pub mod layout;
pub mod map_render;
pub mod palette;
pub mod presentation;
pub mod render_scale;
pub mod sprite_atlas;
pub mod terrain;
pub mod text;
pub mod ui;
pub mod viewport;
pub mod widescreen;
pub mod window_resolution;

#[cfg(feature = "sdl")]
pub mod gpu_present;

#[cfg(feature = "sdl")]
pub mod sdl_window;

#[cfg(all(feature = "sdl", feature = "telemetry"))]
pub use gpu_present::FrameStatsHook;
#[cfg(feature = "sdl")]
pub use gpu_present::{GpuFrameStats, FRAME_STAGES};

pub use adaptive_scale::{
    adaptive_scale, adaptive_scale_for_window, ADAPTIVE_MAX_SCALE, ADAPTIVE_SCALES,
};
pub use bloom::{
    BloomCompositeParams, BloomFlagError, BloomRegions, BloomSettings, BlurParams, BrightParams,
    BLOOM_COMPOSITE_PARAMS_BYTES, BLOOM_DOWNSCALE, BLOOM_EPS, BLOOM_EPS_BYTES, BLOOM_FIRE_RGB,
    BLOOM_FLASH_COLORS, BLOOM_FLASH_LEMON_RGB, BLOOM_FLASH_ORANGE_RGB, BLOOM_FLASH_RED_RGB,
    BLOOM_FLASH_YELLOW_RGB, BLOOM_FUEL_COLORS, BLOOM_FUEL_HIGHLIGHT_RGB, BLOOM_FUEL_MID_RGB,
    BLOOM_FUEL_REGIONS, BLOOM_FUEL_RGB, BLOOM_INTENSITY_CHOICES, BLOOM_INTENSITY_MAX,
    BLOOM_INTENSITY_MIN, BLOOM_MASK_FACTORY, BLOOM_MASK_FLASH, BLOOM_MAX_TAPS, BLOOM_OFF, BLOOM_ON,
    BLOOM_PASSES, BLOOM_RADIUS_CHOICES, BLOOM_RADIUS_MAX, BLOOM_RADIUS_MIN, BLOOM_TEAL_RGB,
    BLUR_PARAMS_BYTES, BRIGHT_PARAMS_BYTES, DEFAULT_BLOOM_ENABLED, DEFAULT_BLOOM_FLASH_INTENSITY,
    DEFAULT_BLOOM_FLASH_RADIUS, DEFAULT_BLOOM_FUEL_INTENSITY, DEFAULT_BLOOM_INTENSITY,
    DEFAULT_BLOOM_RADIUS,
};
pub use buffer::{PixelRect, Rgba, RgbaBuffer, BYTES_PER_PIXEL};
pub use frame_scale::{
    upscale_nearest, FractionalFrameScale, FrameScale, FRAME_HEIGHT, FRAME_WIDTH, MAX_SCALE,
};
pub use gpu_aa::{
    blit_regions, BlitRegions, FxaaParams, SmaaParams, FXAA_LUMA_THRESHOLD, SMAA_AREA_TEX_BYTES,
    SMAA_AREA_TEX_HEIGHT, SMAA_AREA_TEX_WIDTH, SMAA_PASSES, SMAA_SEARCH_TEX_BYTES,
    SMAA_SEARCH_TEX_HEIGHT, SMAA_SEARCH_TEX_WIDTH,
};
pub use gpu_adapter::{
    requested_adapter, GpuAdapterClass, GpuAdapterResolution, GpuAdapters, AUTO_ADAPTER,
};
pub use gpu_sprites::{
    instance_bytes, BatchKey, BatchRun, ColorSource, IndexTextureKey, IndexTextureKind,
    SdfTextureKey, SpriteDraw, SpriteDrawList, SpriteInstance, SpritePrim, SpriteSource,
    COLOR_INDEX_LUT, COLOR_SILHOUETTE, COLOR_TEXTURE, EDGE_HARD, EDGE_SMOOTH,
    SPRITE_INSTANCE_BYTES,
};
pub use hd_chrome::{
    scaled_pixel_rect, scaled_pixel_rect_by, scaled_rect, scaled_rect_by, stretch_into,
    stretch_into_clipped, ChromePanel, ChromeSource, HdChrome, HdImage, HdUiSkin, CHROME_FRAME,
    CHROME_PANEL_BOTTOM, CHROME_PANEL_TOP, PANEL_BOTTOM_RECT, PANEL_TOP_RECT,
};
pub use hd_sprites::{
    is_silhouette_zoom, scaled_offset, sdf_coverage, sdf_hard_coverage, sdf_sample,
    sdf_smooth_coverage, HdIndexFrame, HdIndexMap, HdRecolorState, HdSdfFrame, HdShadowFrame,
    HdSpriteBank, HdSpriteCache, HdSpriteKey, HdSpriteRenderer, HdSpriteTexture, IndexPaletteLut,
    SdfEdgeMode, COVERAGE_CHANNEL, DEFAULT_CACHE_LIMIT, PAYLOAD_CHANNEL, SDF_CONTOUR,
    SDF_MAX_WIDTH, SDF_MIN_WIDTH, SDF_SPREAD, SILHOUETTE_ZOOM,
};
pub use hd_terrain::{HdTerrainAtlas, HdTile};
pub use hd_text::{
    draw_text_hd, draw_text_hd_outlined, draw_text_hd_outlined_scaled, draw_text_hd_scaled,
    draw_text_hd_shadowed, draw_text_line_hd, line_width_hd, HdFontAtlas, HdFonts, HdGlyphAtlas,
    FONT_COVERAGE_CHANNEL, GLYPH_COUNT, INK_THRESHOLD,
};
pub use hd_ui::{
    capture_active, capture_begin, capture_end, record_big, record_simple, ui_cache_budget,
    HdUiBank, HdUiCapture, HdUiDraw, HdUiRegistry, UI_CACHE_BUDGET_X2_BYTES,
    UI_CACHE_BUDGET_X4_BYTES,
};
pub use layout::{
    AMMO_BUTTON, COLORS_BUTTON, CORNER_FLIC, END_TURN_BUTTON, FILES_BUTTON, GRID_BUTTON,
    HITS_BUTTON, MAIN_MAP, MINIMAP, NAME_BUTTON, PREFS_BUTTON, RANGE_BUTTON, SCAN_BUTTON,
    SIDE_PANEL_TOP_HEIGHT, SIDE_PANEL_WIDTH, STATUS_BUTTON, STAT_WINDOW, SURVEY_BUTTON,
    WINDOW_HEIGHT, WINDOW_WIDTH,
};
pub use map_render::{
    blit_simple_image, dot_radius_for, map_from_wrl, pattern_cell_size, render_map_into,
    render_tile, render_tile_into, tile_base_color, tile_pixel_color, TileStyle, PATTERN_CELLS,
    TILE_PIXELS,
};
pub use palette::{
    command_slots, map_color, BrightnessLut, ColorLut, Palette, PaletteError, TeamColors,
    BRIGHTNESS_LEVELS, COLOR_PAL_FILE_SIZE, COMMAND_SLOT_COUNT, FULL_BRIGHTNESS_LEVEL,
    PALETTE_BYTES, PALETTE_SIZE, SHADOW_BRIGHTNESS_LEVEL, TEAM_BLUE_COLORS, TEAM_DERELICT_COLORS,
    TEAM_GRAY_COLORS, TEAM_GREEN_COLORS, TEAM_RED_COLORS,
};
pub use presentation::{window_points_for, PresentationState, ScreenGeometry};
pub use render_scale::{
    AaMode, AaModeError, FilterMode, PresentationFilter, PresentationFilterError, PresentationMode,
    PresentationModeError, RenderScale, HD_SCALES, HD_SCALE_X2, HD_SCALE_X4, PIXEL_PERFECT_SCALE,
};
pub use sprite_atlas::{DrawStats, SpriteRenderer};
pub use terrain::{palette_from_wrl, PaletteRgba, TerrainAtlas};
pub use text::{
    button_caption_position, draw_text, draw_text_gnw, draw_text_gnw_centered,
    draw_text_gnw_centered_shadowed, draw_text_gnw_shadowed, draw_text_line, draw_text_wrapped,
    glyph, line_width, text_height, wrap_text, GnwFont, GnwFontError, GnwFontId, GnwGlyph,
    TextMetrics, ASCII_CHARS, FALLBACK_GLYPH, FONT_8X8, GLYPH_HEIGHT, GLYPH_WIDTH,
};
pub use ui::{
    hit_test, layout, layout_uniform, render_ui, render_ui_with_skin, Button, Label, ListBox,
    Point, Rect, TextBox, UiBox, UiBoxPainter, UiState, UiTheme, Widget,
};
pub use viewport::{
    draw_order, draw_order_layered, DrawLayer, GridLines, TileRange, Viewport, DEFAULT_ZOOM,
    MAP_TILE_PIXELS, MAX_ZOOM, MIN_ZOOM, ZOOM_STEP,
};
pub use widescreen::{WideLayout, NATIVE as NATIVE_WIDE_LAYOUT};
pub use window_resolution::{TargetResolution, TargetResolutionError};

#[cfg(feature = "sdl")]
pub use gpu_present::{GpuPresentError, GpuPresenter, SdfTextureCache};
#[cfg(feature = "sdl")]
pub use sdl_window::{SdlWindow, WindowError, WindowInput, WindowKey};

#[cfg(test)]
#[path = "lib_tests.rs"]
mod tests;
