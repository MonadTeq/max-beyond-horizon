//! Frame without SDL: map + units in [`RgbaBuffer`].
//!
//! Only the **pure** parts of [`max_render`] are collected here:
//! [`render_map_into`] (tiles/surfaces/resources), [`SpriteRenderer`]
//! (palette, team LUTs, shadows) and [`draw_order`] (unit order by `y`,
//! §5.4). The SDL layer (`max_render::sdl_window`) is connected exclusively in
//! `src/main.rs` behind the `sdl` feature, so the application and its tests draw frames
//! without a window and without a display.
//!
//! If the assets are not loaded ([`App::init_assets`] was not called) or the type
//! resource is absent from [`crate::assets::UNIT_SPRITES`], the unit is drawn as a square
//! team-colored marker. In the game data there is exactly one such type — `MASTER`
//! (`UNIT_TYPES_WITHOUT_SPRITE_DATA`); the map is always drawn with
//! the real surface/resource colors from [`TileStyle`].
//!
//! The common unit drawing point — [`draw_unit_sprites`]: it is used by the map
//! (`App::draw_units`) and the HUD portrait (`panels::draw_portrait`), so all
//! 93 types are drawn the same way (body, shadow, turret with an offset).

use std::fs;
use std::io::{self, Write};
use std::path::Path;

use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::hd_chrome::scaled_pixel_rect_by;
use max_render::map_render::{render_map_into, TileStyle};
use max_render::palette::{ColorLut, TeamColors, FULL_BRIGHTNESS_LEVEL};

use max_render::sprite_atlas::SpriteRenderer;
use max_render::terrain::PaletteRgba;
use max_render::viewport::{draw_order_layered, DrawLayer, Viewport};

use max_core::enums::{unit_flags, TeamClan, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::tracy_zone;
use max_core::unit::UnitPresentation;
use max_core::universe::{Dispatcher, StateRef};

use crate::hd::HdPresenter;
use crate::panels::UiPalette;
use crate::App;

// The `render` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::render::*` paths are unchanged.
mod firing;
mod frames;
mod layers;
mod markers;
mod path;
mod screen;
mod screens;
mod selector;
mod sprite_emit;
mod sprite_layers;
mod sprites;
mod units;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::firing::firing_body_frame_index;
pub use self::firing::firing_frame_active;
pub use self::firing::firing_turret_frame_index;
pub use self::frames::builder_animation_active;
pub use self::frames::busted_animation_active;
pub use self::frames::connector_frame_indices;
pub use self::frames::connector_mask_for;
pub use self::frames::dead_unit_sprite_drawn;
pub use self::frames::drawn_connector_mask;
pub use self::frames::factory_on_frame_active;
pub use self::frames::hull_sprite_drawn;
pub use self::frames::image_base_for;
pub use self::frames::scaler_scale;
pub use self::frames::sentry_animation_active;
pub use self::frames::spinning_turret_animation_active;
pub use self::frames::spinning_turret_frame_index;
pub use self::frames::unit_anchor_world;
pub use self::frames::unit_frame_index;
pub use self::frames::unit_frame_index_for_angle;
pub use self::frames::unit_frame_index_for_animation;
pub use self::frames::unit_frame_index_with_animation;
pub use self::frames::walk_animation_active;
pub use self::frames::FrameAnimation;
pub use self::frames::BUSTED_COMMANDO_IMAGE_BASE;
pub use self::frames::INFANTRY_WALK_BLOCKS;
pub use self::frames::INFANTRY_WALK_IMAGE_INDEX_MAX;
pub use self::layers::unit_draw_layer;
pub use self::markers::build_marker_cells;
pub(crate) use self::markers::draw_marker;
pub(crate) use self::markers::render_resources;
pub use self::markers::window_palette;
pub use self::markers::write_ppm;
pub use self::path::draw_path_markers;
pub use self::path::draw_path_markers_hud;
pub use self::path::draws_unit_path;
pub(crate) use self::selector::blit_at;
pub(crate) use self::selector::composite_upscaled;
pub use self::selector::draw_unit_selector;
pub(crate) use self::selector::fallback_selector_palette;
pub(crate) use self::selector::Foreground;
pub use self::sprite_emit::emit_unit_sprite_draws;
pub use self::sprite_layers::SpriteLayers;
pub use self::sprites::air_pixel_anchor;
pub use self::sprites::bobbed_shadow_offset;
pub use self::sprites::draw_unit_sprites;
pub use self::sprites::draw_unit_sprites_with_angle;
pub use self::sprites::draw_unit_sprites_with_animation;
pub use self::sprites::draw_unit_sprites_with_animation_hd;
pub use self::sprites::draw_unit_sprites_with_base;
pub use self::sprites::effect_pixel_anchor;
pub use self::sprites::explosion_pixel_anchor;
pub use self::sprites::missile_pixel_anchor;
pub use self::sprites::sabotage_shake_offset;
pub use self::sprites::shadow_render_offset;
pub use self::sprites::shake_air_offset;
pub use self::sprites::shake_water_offset;
pub use self::sprites::water_bobbed_shadow_offset;
pub use self::sprites::RenderStats;
pub use self::sprites::UnitSpriteStats;

/// `COLOR_GREEN` (`color.h:38`) — a route cell reachable within this turn.
pub const PATH_MARKER_GREEN_INDEX: u8 = 0x02;

/// `COLOR_BLUE` (`color.h:39`) — a route cell of a following turn.
pub const PATH_MARKER_BLUE_INDEX: u8 = 0x03;

/// Shift of the building (`flags & BUILDING`) anchor from the cell center.
///
/// C++ `UnitInfo::SetPosition` (`unitinfo.cpp:1301`): `x = grid*64 + 32`, then
/// for `flags & BUILDING` — `x += (GFX_MAP_TILE_SIZE / 2) - 1`, i.e. **+31**.
/// A 2×2 building with hotspot `(58,55)` (`MININGST`) is drawn in its 2×2
/// rectangle, not half a cell up-left. Without this the mine "drifted"
/// onto the generator cell and their sprites overlapped.
pub const BUILDING_ANCHOR_OFFSET: i32 = (64 / 2) - 1;

/// Shift of the builder frame into the working pose (`DrawSpriteFrame(image_index + 16)`).
///
/// C++ `UnitInfo::StartBuilding` (`unitinfo.cpp:2789`) for the engineer and
/// `UnitInfo::PositionInTape` (`unitinfo.cpp:4451`) for the constructor. In
/// the `ENGINEER` sprites there are 32 frames, `CONSTRCT` — 40, so `angle + 16` always
/// falls into the working animation block.
pub const BUILDER_WORK_FRAME_OFFSET: usize = 16;

/// Shift of the bulldozer frame into the clearing pose (`DrawSpriteFrame(image_index + 8)`).
///
/// C++ `UnitsManager_StartClearing` (`units_manager.cpp:4124`) switches the
/// bulldozer to the working pose when the clear order starts; the drive-off
/// `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3469`) returns it with `image_index - 8`.
pub const BULLDOZER_CLEAR_FRAME_OFFSET: usize = 8;

/// Step of the constructor working cycle (`DrawSpriteFrame(image_index + 8)`).
///
/// C++ `UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2856`): while the order is
/// `ORDER_BUILD`/`ORDER_STATE_BUILD_IN_PROGRESS`, the constructor's frame shifts
/// by `+8` every second tick; if `image_index + 8 >= 40`, instead of
/// that `image_index - 16` is taken — i.e. the frames loop
/// `+16 РІвЂ вЂ™ +24 РІвЂ вЂ™ +32 РІвЂ вЂ™ +16`. For the engineer the cycle does not advance: it keeps `+16`.
pub const BUILDER_WORK_FRAME_STEP: usize = 8;

/// How many different frames are in the constructor working cycle (`+16`, `+24`, `+32`).
pub const BUILDER_WORK_FRAME_STEPS: u8 = 3;

/// Whether the mine drill frames `1..15` are advanced.
///
/// **There are no drill frames, so this cannot be enabled.** `MININGST` has 16 body
/// frames in `MAX.RES`, but they are **eight clan variants × two state frames**:
/// C++ `UnitInfo::UnitInfo` (`unitinfo.cpp:281-283`) sets
/// `image_base = (team_clan - 1) * sizeof(uint16_t)`, i.e. frames `0/1`, `2/3`, …,
/// `14/15` are the same mine body with the eight clan emblems (`image_base` — off,
/// `+1` — on). All 16 frames have an identical alpha mask; only the palette indices
/// change (the emblem recolour and the on-state beacon/indicator slots). Frames
/// `16..23` are complex connectors (`D_MINING.connector_image_base = 16`), not
/// drilling particles. The DOS capture (`origins/max-original-dasm/formats/unit-animation.md`
/// §7.2) saw no `0 → 1 → … → 15` transition in ~118 s; the visible activity of a
/// working mine is the palette cycle of the drill indicator (slots 21–24,
/// `World::InitColorCycles`, §7.3). Advancing this block would repaint the mine
/// with another clan's emblem, so the switch stays `false`. **Rust-port artifact, not
/// a C++/DOS feature: do NOT enable without a separate owner decision** (oracle-true,
/// SDL/UI C1/C2 2026-11-24).
pub const MINING_DRILL_FRAMES_ENABLED: bool = false;

// ---------------------------------------------------------------------------
// Building connectors (`UnitInfo::RenderWithConnectors`)
// ---------------------------------------------------------------------------

/// Connector frames: the `CONNECTOR_*` bit → offset from `connector_image_base`.
///
/// The literal order of `UnitInfo::RenderWithConnectors` (`unitinfo.cpp:3151`):
/// first north/south (two connectors each for a 2×2 building), then east/west.
/// The offsets are the same as in C++: `CONNECTOR_NORTH_LEFT РІвЂ вЂ™ +0`,
/// `NORTH_RIGHT РІвЂ вЂ™ +4`, `SOUTH_LEFT РІвЂ вЂ™ +2`, `SOUTH_RIGHT РІвЂ вЂ™ +6`,
/// `EAST_TOP РІвЂ вЂ™ +1`, `EAST_BOTTOM РІвЂ вЂ™ +5`, `WEST_TOP РІвЂ вЂ™ +3`, `WEST_BOTTOM РІвЂ вЂ™ +7`.
///
/// It is these frames that the DOS capture took for the mine's "8 drilling particles"
/// (`unit-animation.md` §7.1): `D_MINING.connector_image_base = 16`,
/// `connector_image_count = 8`, and in a dense base all eight bits were set
/// at the mine. For `POWGEN` (`D_SMLBLD`: base 2, 4 connectors) — four
/// "smoke puffs", actually N/E/S/W pipes.
pub const CONNECTOR_FRAMES: [(u16, usize); 8] = [
    (max_core::enums::CONNECTOR_NORTH_LEFT, 0),
    (max_core::enums::CONNECTOR_NORTH_RIGHT, 4),
    (max_core::enums::CONNECTOR_SOUTH_LEFT, 2),
    (max_core::enums::CONNECTOR_SOUTH_RIGHT, 6),
    (max_core::enums::CONNECTOR_EAST_TOP, 1),
    (max_core::enums::CONNECTOR_EAST_BOTTOM, 5),
    (max_core::enums::CONNECTOR_WEST_TOP, 3),
    (max_core::enums::CONNECTOR_WEST_BOTTOM, 7),
];

/// First frame of the `INFANTRY`/`COMMANDO` own death animation.
///
/// `UnitsManager_StartExplosion` (`units_manager.cpp:3932-3946`):
/// `image_base = 168 + (angle / 2) * 8`, `image_index_max = image_base + 7`;
/// the unit plays this block itself before it is removed.
pub const DEATH_ANIMATION_IMAGE_BASE: i16 = 168;

/// Team marker colors (fallback without sprites): the original team order —
/// `RED, GREEN, BLUE, GRAY, ALIEN`.
pub const MARKER_COLORS: [Rgba; 5] = [
    Rgba::rgb(224, 48, 48),
    Rgba::rgb(48, 192, 72),
    Rgba::rgb(64, 112, 224),
    Rgba::rgb(192, 192, 192),
    Rgba::rgb(212, 168, 64),
];

/// Blink period of the selection indicator (`GameManager_MarkerColor`).
///
/// C++ (`game_manager.cpp:1189-1192`): `GameManager_MarkerColor ^= 0xFF` every
/// `TIMER_FPS_TO_MS(24) * 5` = 42 ms × 5 = **210 ms**. The color is the palette index
/// `0xFF` (white) or `0x00` (black); `DrawUnitSelector` draws three nested
/// frames with alternation (`color ^= 0xFF` after each).
pub const UNIT_SELECTOR_BLINK_SECONDS: f32 = 0.210;

impl<D: Dispatcher> App<D> {}

#[cfg(test)]
#[path = "render_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "render_draw_tests.rs"]
mod draw_tests;
