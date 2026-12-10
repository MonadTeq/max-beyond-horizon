//! Unit sprite drawing: layers, shake/bob offsets and the HD path.
//!
//! Split from `render` under HR-2.2; behaviour-neutral.

use super::*;

/// Pixel anchor of a flying projectile (`MISSILE_UNIT`).
///
/// C++ `AirPath::Execute` moves the projectile **pixel by pixel**
/// (`unit->OffsetDrawZones`, `airpath.cpp:219-242`), and `UnitInfo::Render` draws
/// it exactly at `unit->x/y`. The port keeps the same pixel position in
/// `UnitInfo::x/y` (`unit_order::missile_path_execute`), so the projectile flies
/// in a straight line instead of jumping by cell centers.
pub fn missile_pixel_anchor(unit: &max_core::unit::UnitInfo) -> Option<(i32, i32)> {
    (unit.flags & unit_flags::MISSILE_UNIT != 0).then(|| (i32::from(unit.x), i32::from(unit.y)))
}

/// Pixel anchor of a trail effect unit (rocket smoke/torpedo bubbles).
///
/// C++ `Paths_DrawMissile` (`airpath.cpp:392-404`) puts three particles into
/// the vacated cell and spreads the **draw zones** over 0/⅓/⅔ of the segment
/// (`OffsetDrawZones`); `unit->x/y` remain the cell center. The port
/// keeps the spread in `x/y` (see `unit_order::spawn_missile_trail`), so
/// the effect renderer takes them directly.
pub fn effect_pixel_anchor(unit: &max_core::unit::UnitInfo) -> Option<(i32, i32)> {
    matches!(
        unit.unit_type,
        UnitType::RocketSmoke | UnitType::TorpedoBubble
    )
    .then(|| (i32::from(unit.x), i32::from(unit.y)))
}

/// Pixel anchor of an explosion effect (`UnitsManager_StartExplosion`,
/// `units_manager.cpp:3991-3994`).
///
/// C++ deploys the effect on the dying unit's cell and then
/// `explosion->OffsetDrawZones(unit->x - explosion->x, unit->y - explosion->y)`:
/// the blast is drawn at the **unit's own pixel**, not at the cell anchor. The
/// port stores the result in the effect's `x/y`, so a unit shot down between two
/// cells (an aircraft on its air path) explodes exactly where it was, and a unit
/// stopped by an intercept explodes on the halt cell's center.
pub fn explosion_pixel_anchor(unit: &max_core::unit::UnitInfo) -> Option<(i32, i32)> {
    (unit.flags & unit_flags::EXPLODING != 0).then(|| (i32::from(unit.x), i32::from(unit.y)))
}

/// Pixel anchor of a flying aircraft.
///
/// `AirPath::Execute` (`airpath.cpp:219-242`) moves the aircraft **pixel by pixel**
/// along the straight segment (`m_step_x += m_delta_x`, `OffsetDrawZones`), and
/// `UnitInfo::Render` draws it exactly at `unit->x/y`. The port keeps the straight
/// line in the simulation (`unit_order::air_path_execute`) and interpolates the
/// frame-side point in cells (`App::update_visual_units`): the anchor is that point
/// in world pixels, 64 px per cell — no cell-center offset, unlike
/// [`unit_anchor_world`].
pub fn air_pixel_anchor(unit: &max_core::unit::UnitInfo, visual: (f32, f32)) -> Option<(i32, i32)> {
    (unit.is_air() && unit.flags & unit_flags::MISSILE_UNIT == 0).then(|| {
        (
            (visual.0 * max_core::unit_order::GFX_MAP_TILE_SIZE as f32).round() as i32,
            (visual.1 * max_core::unit_order::GFX_MAP_TILE_SIZE as f32).round() as i32,
        )
    })
}

/// Diagnostics of one frame.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct RenderStats {
    /// How many map cells were drawn.
    pub map_tiles: u32,
    /// How many resource marker pixels were drawn ([`Self::resource_icon_cells`]
    /// — how many cells).
    pub resource_icons: u32,
    /// How many survey markers were drawn (`Survey_RenderMarkers`,
    /// `survey.cpp:123`): every **surveyed** cell of the view gets one — `*MK1..16`
    /// for a known deposit, `*MK0` for an explored cell without a resource.
    pub resource_icon_cells: u32,
    /// How many units were drawn with sprites.
    pub units_drawn: usize,
    /// How many units were drawn with markers (no sprite/assets).
    pub units_marker: usize,
    /// How many `BLDMRK*` construction markers were drawn (`DrawMap_RenderBuildMarker`).
    pub build_markers: usize,
    /// How many route arrows of the selected unit were drawn
    /// (`GameManager_RenderScanRangeIndicators` → `Paths_DrawMarker`).
    pub route_markers: usize,
    /// How many selection indicators were drawn (`GameManager_DrawUnitSelector`).
    pub selector_units: usize,
    /// How many units were skipped (not in the lists/not visible to the camera).
    pub units_skipped: usize,
    /// How many pixels of the 3×3 button overlays (GRID/HITS/AMMO/COLORS/STATUS/
    /// NAMES/RANGE/SCAN) were drawn — [`crate::overlays`].
    pub overlay_pixels: u32,
}

impl RenderStats {
    /// Total drawn units.
    pub fn units(self) -> usize {
        self.units_drawn + self.units_marker
    }
}

/// What was drawn for one unit (diagnostics and type coverage tests).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct UnitSpriteStats {
    /// Body pixels (together with the shadow — it only darkens what is already
    /// drawn, so on an empty frame this is exactly the body).
    pub unit: u32,
    /// Turret/gun pixels; 0 — the type has no turret or flag.
    pub turret: u32,
    /// Connector pixels (`UnitInfo::RenderWithConnectors`): for a mine — 8
    /// frames of `D_MINING.connector_image_base = 16`, for `POWGEN` — 4 pipes
    /// `D_SMLBLD.connector_image_base = 2`. 0 — no connectors/no neighbors.
    pub connectors: u32,
}

/// Draws a unit with sprites: shadow → body → connectors → turret/gun.
///
/// Repeats C++ `UnitInfo::RenderWithConnectors`/`Render`: body with
/// `zoom/64`, shadow with the `shadow_offset` shift, complex connectors as separate
/// frames `connector_image_base + n`, turret as a separate frame
/// `turret_image_base + turret_angle` with the `angle_offsets[angle]` shift.
///
/// The frame base is `unit.image_base` (without the mine clan variant). The map and HUD
/// call [`draw_unit_sprites_with_base`] with
/// `image_base_for(unit, clan)`, so the mine shows its clan.
///
/// Returns `None` if there is no loaded sprite/frame for the type — then the
/// caller draws the team marker (the only such type in the game data is
/// `MASTER`, see [`crate::assets::UNIT_TYPES_WITHOUT_SPRITE_DATA`]).
///
/// This is the common point of the map ([`App::draw_units`]), the HUD portrait
/// (`panels::draw_portrait`) and the tests that run the renderer over all 93
/// unit types.
pub fn draw_unit_sprites(
    assets: &crate::assets::Assets,
    unit: &max_core::unit::UnitInfo,
    presentation: &UnitPresentation,
    frame: &mut RgbaBuffer,
    anchor: (i32, i32),
    zoom: u32,
) -> Option<UnitSpriteStats> {
    draw_unit_sprites_with_base(
        assets,
        unit,
        presentation,
        unit.image_base,
        frame,
        anchor,
        zoom,
    )
}

/// [`draw_unit_sprites`] with an explicit body frame base (clan/save/degree of
/// building power-on). The frame is chosen by [`unit_frame_index`].
pub fn draw_unit_sprites_with_base(
    assets: &crate::assets::Assets,
    unit: &max_core::unit::UnitInfo,
    presentation: &UnitPresentation,
    image_base: i16,
    frame: &mut RgbaBuffer,
    anchor: (i32, i32),
    zoom: u32,
) -> Option<UnitSpriteStats> {
    draw_unit_sprites_with_angle(
        assets,
        unit,
        presentation,
        image_base,
        unit.angle,
        frame,
        anchor,
        zoom,
    )
}

/// [`draw_unit_sprites_with_base`] with an explicit body angle for the frame.
///
/// `body_angle` — the direction with which the sprite **currently** moves on the map
/// (in the window loop this is `App::visual_angle`). The body takes the frame
/// `image_base + body_angle`, and the turret — its own `turret_image_base +
/// turret_angle` with the `angle_offsets[body_angle]` shift, as in
/// `UnitInfo::RenderWithConnectors` (`unitinfo.cpp:4838`). The other
/// callers (HUD portrait, tests) pass `unit.angle`.
pub fn draw_unit_sprites_with_angle(
    assets: &crate::assets::Assets,
    unit: &max_core::unit::UnitInfo,
    presentation: &UnitPresentation,
    image_base: i16,
    body_angle: u8,
    frame: &mut RgbaBuffer,
    anchor: (i32, i32),
    zoom: u32,
) -> Option<UnitSpriteStats> {
    draw_unit_sprites_with_animation(
        assets,
        &assets.system_palette,
        unit,
        presentation,
        image_base,
        body_angle,
        FrameAnimation::default(),
        true,
        unit.connectors,
        frame,
        anchor,
        zoom,
    )
}

/// `UnitInfo::ShakeAir` (`unitinfo.cpp:4636-4678`) — the hovering flight bob.
///
/// C++ calls `Animate()` once per order tick for airborne units (`HOVERING`);
/// `ShakeAir` advances the 6-bit `moved` counter and, on every **even** tick,
/// applies `OffsetDrawZones(Р’В±DIRECTION_OFFSETS[moved / 8])`:
///
/// ```text
/// distance = moved / 8;                       // 0..7, one direction per 8 ticks
/// if (moved >= distance * 8 + 4)   offset = -DIRECTION_OFFSETS[distance];
/// else                             offset = +DIRECTION_OFFSETS[distance];
/// ```
///
/// The offsets add up inside an 8-tick block (two even ticks per half) and cancel
/// out at the end of the block: the hull swings at most **2 px** along the current
/// direction. The shadow is shifted on top of the hull by `shadow_offset -= 2 *
/// offset` (`unitinfo.cpp:4666-4667`), i.e. its absolute motion is three times
/// the hull's.
///
/// Returns the hull offset in map pixels for `moved` (`0..64`) — the same
/// absolute offset that the cumulative `OffsetDrawZones` calls produce.
pub fn shake_air_offset(moved: u8) -> (i32, i32) {
    let distance = usize::from(moved / 8) % max_core::geo::DIRECTION_OFFSETS.len();
    let within_block = moved % 8;
    let direction = max_core::geo::DIRECTION_OFFSETS[distance];
    let mut dx = 0;
    let mut dy = 0;

    for step in 0..=u32::from(within_block) {
        if step & 1 != 0 {
            continue;
        }

        // The first half of the block pushes out, the second half pulls back.
        let sign = if step < 4 { 1 } else { -1 };

        dx += sign * i32::from(direction.x);
        dy += sign * i32::from(direction.y);
    }

    (dx, dy)
}

/// `UnitInfo::ShakeWater` (`unitinfo.cpp:4592-4634`) — the ship rock on water.
///
/// C++ calls `Animate()` once per order tick for `MOBILE_SEA_UNIT`/`SEAMINE`
/// units standing on water and advances the unbounded `moved` counter. On every
/// **32nd** tick it applies `OffsetDrawZones(±DIRECTION_OFFSETS[moved / 64])`:
///
/// ```text
/// distance = moved / 64;
/// if (moved >= distance * 64 + 32)   offset = -DIRECTION_OFFSETS[distance];
/// else                               offset = +DIRECTION_OFFSETS[distance];
/// ```
///
/// so a ship is pushed one pixel along the current direction for 32 ticks and
/// pulled back on the next 32; the direction rotates every 64 ticks. The
/// cumulative displacement is therefore just the current half-block:
/// `moved % 64 < 32` — one pixel out, otherwise back at the anchor.
///
/// `moved` is unbounded in the oracle (the array is read past its end after 512
/// ticks); the presentation wraps the direction like [`shake_air_offset`] does,
/// so a harbor guard keeps a repeating rock instead of panicking.
///
/// Returns the hull offset in map pixels. The shadow moves twice as far
/// (`shadow_offset -= offset`, `unitinfo.cpp:4622-4623`, on top of the hull's
/// `OffsetDrawZones(offset)`).
pub fn shake_water_offset(moved: u32) -> (i32, i32) {
    if moved % 64 >= 32 {
        return (0, 0);
    }

    let distance = ((moved / 64) as usize) % max_core::geo::DIRECTION_OFFSETS.len();
    let direction = max_core::geo::DIRECTION_OFFSETS[distance];

    (i32::from(direction.x), i32::from(direction.y))
}

/// `UnitInfo::ShakeSabotage` (`unitinfo.cpp:4680-4700`) — the target shake of a
/// capture/disable action.
///
/// The oracle advances `shake_effect_state` once per order tick and, unless the
/// unit is a `BUILDING`, shifts the draw zones by
/// `±DIRECTION_OFFSETS[shake_effect_state / 2]`: the sign is positive on odd
/// states and negative on even ones (`:4691-4696`). State `0` is the resting
/// state (the state machine advances to `EXECUTING_ORDER` as soon as the counter
/// wraps back to it), so it draws no offset. The simulation already advances the
/// counter; the renderer only turns it into a sprite shift, and `dt = 0`
/// (QA/headless) leaves a frozen state, so the golden frames do not drift.
pub fn sabotage_shake_offset(shake_effect_state: u8, is_building: bool) -> (i32, i32) {
    if shake_effect_state == 0 || is_building {
        return (0, 0);
    }

    let distance = usize::from((shake_effect_state / 2) & 0x07);
    let direction = max_core::geo::DIRECTION_OFFSETS[distance];
    let sign = if shake_effect_state & 0x01 != 0 {
        1
    } else {
        -1
    };

    (sign * i32::from(direction.x), sign * i32::from(direction.y))
}

/// Presentation shadow offset of a ship rocking on water.
///
/// `UnitInfo::ShakeWater` (`unitinfo.cpp:4622-4623`) applies the hull's
/// `OffsetDrawZones(offset)` and `shadow_offset -= offset`; the hull anchor is
/// moved by `offset` by the renderer, so subtracting the offset once places the
/// shadow `2 * offset` from its base while the hull moves `offset` (the flight bob
/// of [`bobbed_shadow_offset`] subtracts twice — `3 * offset`).
pub fn water_bobbed_shadow_offset(presentation: &UnitPresentation, bob: (i32, i32)) -> Point {
    Point::new(
        presentation.shadow_offset.x - bob.0 as i16,
        presentation.shadow_offset.y - bob.1 as i16,
    )
}

/// Presentation shadow offset of a bobbing hovering unit.
///
/// `UnitInfo::ShakeAir` (`unitinfo.cpp:4666-4667`) applies the hull's
/// `OffsetDrawZones(offset)` **and** `shadow_offset -= 2 * offset`; the hull
/// anchor is moved by `offset` by the renderer, so subtracting `2 * offset` from
/// the stored value places the shadow `3 * offset` from its base while the hull
/// moves `offset`. Sign convention: the stored value is negated by
/// [`shadow_render_offset`], hence the same `-=`.
pub fn bobbed_shadow_offset(presentation: &UnitPresentation, bob: (i32, i32)) -> Point {
    Point::new(
        presentation.shadow_offset.x - (2 * bob.0) as i16,
        presentation.shadow_offset.y - (2 * bob.1) as i16,
    )
}

/// Shadow shift handed to the sprite renderer — `UnitInfo::RenderShadow`
/// (`unitinfo.cpp:3067`: `point -= shadow_offset`).
///
/// [`UnitPresentation::shadow_offset`] stores the C++ value verbatim (`(-64, -64)`
/// for a hovering aircraft, see `max_core::unit_order::air_shadow_offset`), while
/// [`SpriteRenderer::draw_unit_scaled`] places the shadow at `anchor + offset`;
/// hence the sign flip. A flying aircraft therefore gets its shadow one cell
/// down-right of the hull — the original's "airborne" look that the port was
/// missing (defect 1 of the manual 1.2 run: aircraft drawn like parked units).
pub fn shadow_render_offset(presentation: &UnitPresentation) -> (i32, i32) {
    (
        -i32::from(presentation.shadow_offset.x),
        -i32::from(presentation.shadow_offset.y),
    )
}

/// [`draw_unit_sprites_with_angle`] with the unit frame clock.
///
/// `animation` — [`FrameAnimation`] from [`crate::App::unit_animation`]:
/// the builder (`+16 РІвЂ вЂ™ +24 РІвЂ вЂ™ +32`), the `ANIMATED` building
/// (`ProcessOrderSentry`) and the `SPINNING_TURRET` radar
/// (`SpinningTurretAdvanceAnimation`: AWAC/SCANNER). Mines and factories have
/// **no** time-based frame cycle
/// (they hold the C++ state frame; the blinking is the palette). The HUD and tests
/// pass [`FrameAnimation::default()`] (the static C++ frame, as with `dt = 0`).
///
/// `effects` — `settings["effects"]`; `false` disables frame-by-frame animations,
/// as in C++.
///
/// The palette — the game system palette (`Assets::system_palette`); the map
/// passes a snapshot with palette cycles here (`App::animated_palette`),
/// so that the building beacons blink. Connectors are drawn by the `connectors` mask
/// (see [`connector_frame_indices`]).
#[allow(clippy::too_many_arguments)]
pub fn draw_unit_sprites_with_animation(
    assets: &crate::assets::Assets,
    palette: &max_render::palette::Palette,
    unit: &max_core::unit::UnitInfo,
    presentation: &UnitPresentation,
    image_base: i16,
    body_angle: u8,
    animation: FrameAnimation,
    effects: bool,
    connectors: u16,
    frame: &mut RgbaBuffer,
    anchor: (i32, i32),
    zoom: u32,
) -> Option<UnitSpriteStats> {
    let sprite = assets.sprite(unit.unit_type)?;
    // `UnitInfo::SpotByTeam` surfaces a spotted submarine / personnel carrier:
    // `image_base = 8` (`unitinfo.cpp:2825-2829`), i.e. the **second** block of
    // eight hull frames of the same `D_*`/`S_*` resource; the simulation field is
    // `0` while the boat is submerged. `SUBMARNE`/`CLNTRANS` sprites have exactly
    // 16 frames, so the base is used verbatim — adding another 8 addressed frames
    // 16..23 that do not exist and the surfaced unit vanished from the frame.
    // The frame inside the block is still derived from the order state.
    // `FrameInfo` (`D_*`) defines the length of the animation frame block; for RADAR it is 16,
    // although the sprite has 20 frames (the last 4 are connectors).
    let sentry_frames = sprite
        .frame_info
        .map(|info| usize::from(info.image_count))
        .filter(|frames| *frames > 0)
        .unwrap_or(sprite.sheet.len());
    let image_index = {
        let mut index = unit_frame_index_with_animation(
            unit,
            image_base,
            sprite.sheet.len(),
            sentry_frames,
            body_angle,
            animation,
            effects,
        );

        // Shot flash (`UnitInfo::PrepareFire`/`ProgressFire`): the frame
        // `firing_image_base` (or 104+… for infantry) is held for the whole recoil.
        if let Some(info) = sprite.frame_info.as_ref() {
            if let Some(fire) = firing_body_frame_index(info, unit, body_angle) {
                index = fire.min(sprite.sheet.len().saturating_sub(1));
            }
        }

        index
    };
    let sprite_frame = sprite.frame_at(image_index)?;
    let shadow = sprite.shadow_at(image_index);
    let colors = TeamColors::ALL
        .get(unit.team.0 as usize)
        .copied()
        .unwrap_or(TeamColors::Derelict);
    let level = presentation.brightness.min(FULL_BRIGHTNESS_LEVEL);
    let renderer = SpriteRenderer::new(
        palette,
        &assets.brightness,
        ColorLut::for_team(colors),
        level,
    );

    // `UnitInfo::RenderShadow` (`unitinfo.cpp:3067`): `point -= shadow_offset`.
    // `UnitPresentation::shadow_offset` keeps the C++ sign convention (a hovering
    // aircraft has `(-64, -64)`, see `max_core::unit_order::air_shadow_offset`), and
    // the sprite renderer places the shadow at `anchor + offset`, so the value is
    // negated here — the shadow of a flying aircraft lands one cell **down-right**
    // of the hull, which is the original's "airborne" look.
    let shadow_offset = shadow_render_offset(presentation);
    let mut stats = UnitSpriteStats::default();

    stats.unit = renderer
        .draw_unit_scaled(frame, sprite_frame, shadow, anchor, shadow_offset, zoom)
        .drawn;

    // Complex connectors — `UnitInfo::RenderWithConnectors`
    // (`unitinfo.cpp:3157`): each has its own frame `connector_image_base + n`,
    // drawn at the same anchor as the body (the frame hotspot defines
    // the side), the shadow — from the same `S_*` as the body.
    stats.connectors = 0;

    for index in connector_frame_indices(sprite, connectors) {
        if let Some(connector) = sprite.sheet.frame(index) {
            stats.connectors += renderer
                .draw_unit_scaled(
                    frame,
                    connector,
                    sprite.shadow_at(index),
                    anchor,
                    shadow_offset,
                    zoom,
                )
                .drawn;
        }
    }

    // Turret/gun — a separate frame over the body with the shift
    // `angle_offsets[body_angle]` (`UnitInfo::RenderWithConnectors`).
    if unit.flags & (unit_flags::TURRET_SPRITE | unit_flags::SPINNING_TURRET) != 0 {
        // During recoil the turret is drawn with the firing frame
        // (`DrawSpriteTurretFrame(turret_angle + firing_image_base)`).
        let firing_index = sprite
            .frame_info
            .as_ref()
            .and_then(|info| firing_turret_frame_index(info, unit))
            .filter(|index| *index < sprite.sheet.len());

        // `SPINNING_TURRET` — the rotating radar (`AWAC`/`SCANNER`):
        // `UnitInfo::SpinningTurretAdvanceAnimation` (`unitinfo.cpp:3891`) walks
        // `turret_image_index` through the `turret_image_count` frames of `D_*`.
        // The stored C++ frame is `turret_image_base + turret_angle`; the port
        // keeps it in the simulation, the rotation itself is a frame-only clock
        // (`FrameAnimation::turret_step`), so the snapshot/CRC do not change.
        let spinning_index = if effects && spinning_turret_animation_active(unit) {
            sprite
                .frame_info
                .as_ref()
                .and_then(|info| spinning_turret_frame_index(info, unit, animation))
                .filter(|index| *index < sprite.sheet.len())
        } else {
            None
        };

        // The firing frame wins over the rotation (C++ draws only one turret
        // frame; `AWAC`/`SCANNER` have no firing frames at all, so this only
        // matters for a hypothetical type with both flags).
        let turret_index = firing_index.or(spinning_index);
        let turret = match turret_index {
            Some(index) => sprite.sheet.frame(index),
            None => sprite.turret_frame(unit.turret_angle),
        };
        let turret_shadow = match turret_index {
            Some(index) => sprite.shadow_at(index),
            None => sprite.turret_shadow(unit.turret_angle),
        };

        if let Some(turret) = turret {
            stats.turret = renderer
                .draw_turret_scaled(
                    frame,
                    turret,
                    turret_shadow,
                    anchor,
                    shadow_offset,
                    sprite.turret_offset(body_angle),
                    zoom,
                )
                .drawn;
        }
    }

    Some(stats)
}

/// The HD counterpart of [`draw_unit_sprites_with_animation`]
/// (`docs/development/remaster-hd.md` §R4/§R7).
///
/// The frame indices, the team colour, the brightness level and the palette
/// cycle frame are resolved exactly like the 1:1 path ([`unit_frame_index_with_animation`],
/// the firing flash, [`connector_frame_indices`], the turret frames and the
/// `angle_offsets` shift). The drawing itself goes through
/// [`max_render::hd_sprites::HdSpriteRenderer`]: the body, the connector frames
/// and the turret use the HD index map of their frame when the remaster has one
/// and the original [`SpriteRenderer`] geometry otherwise, so a partial remaster
/// still renders.
///
/// At `zoom = 64·S` (the HD camera) an asset authored `×S` covers exactly the
/// `×S` nearest upscale of the 1:1 sprite, which is what makes the HD frame and
/// the upscaled 1:1 frame agree when every asset is an exact upscale.
///
/// # Palette cycles
///
/// The recolor state carries the **cycle frame** (`cycles`) and
/// [`max_render::hd_sprites::HdSpriteRenderer::new`] builds its palette LUT from
/// the **static** system palette rotated by that frame — the contract documented
/// on the renderer. Passing an already rotated palette *and* the cycle frame
/// rotated the ranges twice, and the power-generator lights sit on a palette
/// range whose four colors have period two (`21..=24` = A, B, C, B), so a double
/// rotation returned the same color on every step: the generators' blink stopped
/// in HD while the mine beacons (R, G, C, G) still moved. The function therefore
/// takes no palette and always starts from [`Assets::system_palette`]; the 1:1
/// path keeps receiving [`crate::App::animated_palette`].
#[allow(clippy::too_many_arguments)]
pub fn draw_unit_sprites_with_animation_hd(
    assets: &crate::assets::Assets,
    unit: &max_core::unit::UnitInfo,
    presentation: &UnitPresentation,
    image_base: i16,
    body_angle: u8,
    animation: FrameAnimation,
    effects: bool,
    connectors: u16,
    frame: &mut RgbaBuffer,
    anchor: (i32, i32),
    zoom: u32,
    hd: &mut HdPresenter,
    cycles: &max_render::palette::ColorCycles,
) -> Option<UnitSpriteStats> {
    let sprite = assets.sprite(unit.unit_type)?;
    // `D_*` `FrameInfo` bounds the animation block (RADAR: 16 of 20 frames).
    let sentry_frames = sprite
        .frame_info
        .map(|info| usize::from(info.image_count))
        .filter(|frames| *frames > 0)
        .unwrap_or(sprite.sheet.len());
    let mut image_index = unit_frame_index_with_animation(
        unit,
        image_base,
        sprite.sheet.len(),
        sentry_frames,
        body_angle,
        animation,
        effects,
    );

    // Shot flash (`UnitInfo::PrepareFire`/`ProgressFire`), as in the 1:1 path.
    if let Some(info) = sprite.frame_info.as_ref() {
        if let Some(fire) = firing_body_frame_index(info, unit, body_angle) {
            image_index = fire.min(sprite.sheet.len().saturating_sub(1));
        }
    }

    // Without a source frame there is nothing to draw in either path.
    sprite.frame_at(image_index)?;

    let colors = TeamColors::ALL
        .get(unit.team.0 as usize)
        .copied()
        .unwrap_or(TeamColors::Derelict);
    let level = presentation.brightness.min(FULL_BRIGHTNESS_LEVEL);
    let state = max_render::hd_sprites::HdRecolorState::new(colors, level).with_cycles(cycles);
    let (renderer, cache) = hd.sprite_render_context(
        unit.unit_type,
        &assets.system_palette,
        &assets.brightness,
        state,
    )?;

    let shadow_offset = shadow_render_offset(presentation);
    let mut stats = UnitSpriteStats::default();

    stats.unit = renderer
        .draw_unit_scaled(frame, cache, image_index, anchor, shadow_offset, zoom)
        .drawn;

    for index in connector_frame_indices(sprite, connectors) {
        stats.connectors += renderer
            .draw_unit_scaled(frame, cache, index, anchor, shadow_offset, zoom)
            .drawn;
    }

    if unit.flags & (unit_flags::TURRET_SPRITE | unit_flags::SPINNING_TURRET) != 0 {
        let firing_index = sprite
            .frame_info
            .as_ref()
            .and_then(|info| firing_turret_frame_index(info, unit))
            .filter(|index| *index < sprite.sheet.len());
        let spinning_index = if effects && spinning_turret_animation_active(unit) {
            sprite
                .frame_info
                .as_ref()
                .and_then(|info| spinning_turret_frame_index(info, unit, animation))
                .filter(|index| *index < sprite.sheet.len())
        } else {
            None
        };
        // The firing frame wins over the rotation; otherwise the stored
        // `turret_image_base + turret_angle` frame of `D_*` (the same index
        // `LoadedSprite::turret_frame` uses).
        let turret_index = firing_index.or(spinning_index).or_else(|| {
            sprite
                .frame_info
                .as_ref()
                .filter(|info| info.turret_image_count > 0)
                .map(|info| info.turret_frame_index(unit.turret_angle))
        });

        if let Some(index) = turret_index {
            // `angle_offsets[body_angle]`, scaled in source-sprite pixels like
            // `SpriteRenderer::draw_turret_scaled`.
            let offset =
                max_render::hd_sprites::scaled_offset(sprite.turret_offset(body_angle), zoom);

            stats.turret = renderer
                .draw_unit_scaled(
                    frame,
                    cache,
                    index,
                    (anchor.0 + offset.0, anchor.1 + offset.1),
                    shadow_offset,
                    zoom,
                )
                .drawn;
        }
    }

    Some(stats)
}
