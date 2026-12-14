//! Sprite frame selection: animations, hull frames, death and connectors.
//!
//! Split from `render` under HR-2.2; behaviour-neutral.

use super::*;

/// Unit frame clock (drawing only, not part of the snapshot/CRC).
///
/// Three independent counters repeat three different C++ mechanisms, one counter
/// ports the infantry walk cycle of `UnitInfo::Move`, and one flag selects the
/// revealed infiltrator pose:
///
/// * `builder_step` — `UnitsManager_ProcessOrderBuild` (`+8`, `-16` when
///   `image_index + 8 >= 40`);
/// * `sentry_step` — `UnitsManager_ProcessOrderSentry` for units with the
///   `ANIMATED` flag: every tick `image_index + 1`, after the last —
///   `image_index = image_base`;
/// * `turret_step` — `UnitInfo::SpinningTurretAdvanceAnimation`
///   (`unitinfo.cpp:3891`), called from `UnitsManager_ProcessOrder`
///   (`units_manager.cpp:3263-3266`) for `SPINNING_TURRET` units: every tick
///   `turret_image_index + 1`, after `image_index_max` — `turret_image_base`
///   (the rotating radar of `AWAC`/`SCANNER`);
/// * `walk_step` — the `COMMANDO`/`INFANTRY` walk block of `UnitInfo::Move`
///   (`unitinfo.cpp:1826-1833`): every order tick while the unit walks
///   `image_index + 8`, wrapping at the hard-coded `image_index_max = 103`;
/// * `busted` — `DrawBustedCommando` (`unitinfo.cpp:5013`): a spotted
///   infiltrator standing in `ORDER_AWAIT` is drawn with `angle + 200`.
///
/// There are no **factory** frames here: C++ does not advance them by time. A factory with
/// `ORDER_BUILD` keeps frame `image_base + 1` (`UnitInfo::StartBuilding`,
/// `unitinfo.cpp:2789`), after `SpawnNewUnit`/`CancelBuilding` — `image_base`;
/// the visible "blinking" of a powered-on factory comes from **palette cycles**
/// (`World::InitColorCycles`, `world.cpp:542`: slots 9–30, 6/9/2 fps), not from
/// sprite frames (DOS capture §7.2/§7.3 and the `MAX.RES` frames:
/// `TRAINHAL`/`LIGHTPLT`/`AIRPLT` have exactly 2 body frames).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FrameAnimation {
    /// Number of the builder working cycle frame (`0..BUILDER_WORK_FRAME_STEPS`).
    pub builder_step: u8,
    /// `ProcessOrderSentry` tick number (ANIMATED).
    pub sentry_step: u32,
    /// `SpinningTurretAdvanceAnimation` tick number (`SPINNING_TURRET`).
    pub turret_step: u32,
    /// `Move()` walk block (`0..INFANTRY_WALK_BLOCKS`); `0` — the standing pose.
    pub walk_step: u32,
    /// Draw the infiltrator in its revealed "busted" pose (`angle + 200`).
    pub busted: bool,
}

/// `image_index_max` hard-coded for `COMMANDO`/`INFANTRY`
/// (`UnitInfo::UpdateSpriteFrame` from the constructor, `unitinfo.cpp:288-294`).
///
/// It is **not** derived from the signed `D_INFANT`/`D_COMMAN` counter: the
/// constructor reads that counter as `int8_t` (`unit.cpp:58`), so `D_INFANT[1]`
/// (`0xC8` = 200) becomes `-56` in `image_count`; the walk region keeps its own
/// literal `103`.
pub const INFANTRY_WALK_IMAGE_INDEX_MAX: usize = 103;

/// Number of 8-frame walk blocks in `0..=103` — one standing pose plus twelve
/// `+8` phases.
pub const INFANTRY_WALK_BLOCKS: u32 = 13;

/// First frame of the revealed infiltrator block — `DrawBustedCommando`
/// (`unitinfo.cpp:5013`): `angle + 200` in the 208-frame `COMMANDO` sheet.
pub const BUSTED_COMMANDO_IMAGE_BASE: usize = 200;

/// Whether the builder frame-by-frame animation is active (`ProcessOrderBuild`).
///
/// C++ advances frames only for `CONSTRCT` in `ORDER_BUILD` /
/// `ORDER_STATE_BUILD_IN_PROGRESS` and only with effects enabled
/// (`ResourceManager_GetSettings()->GetNumericValue("effects")`). The engineer at this
/// time keeps the working pose `+16` without a cycle.
pub fn builder_animation_active(unit: &max_core::unit::UnitInfo) -> bool {
    unit.unit_type == UnitType::Constructor
        && unit.orders == UnitOrder::Build
        && unit.state == UnitOrderState::BuildInProgress
}

/// Whether the `UnitsManager_ProcessOrderSentry` frame-by-frame animation is active.
///
/// C++ (`units_manager.cpp:3029-3041`) advances frames **only** for units with
/// the `ANIMATED` flag and only in the `ORDER_SENTRY` order:
///
/// ```text
/// if (image_index + 1 <= image_index_max) image_index += 1;
/// else                                   image_index = image_base;
/// ```
///
/// Of the buildings this flag is present for `RADAR` (`SC_UNITS`: `ANIMATED`); mines and
/// factories do not have it — C++ does not animate them by time.
pub fn sentry_animation_active(unit: &max_core::unit::UnitInfo) -> bool {
    unit.flags & unit_flags::ANIMATED != 0 && unit.orders == UnitOrder::Sentry
}

/// Whether the `COMMANDO`/`INFANTRY` walk block of `UnitInfo::Move` is active.
///
/// C++ calls `Move()` once per order tick for a unit that walks a route, and the
/// hull block below advances the frame there (`unitinfo.cpp:1826-1833`). The
/// port's simulation paces the same units by the per-tick movement budget
/// ([`max_core::unit::UnitInfo::route_pending`]), so that predicate — and not a
/// distance estimate — drives the walk clock. The `103` bound inside the block
/// stays hard-coded (see [`INFANTRY_WALK_IMAGE_INDEX_MAX`]).
///
/// A **movement order** is required on top of the pending route. The oracle's move
/// end is `UnitInfo::MoveFinished` (`unitinfo.cpp:3654-3674`), which resets the walk
/// frame (`UpdateSpriteFrame(0, image_index_max)`) and is driven by the movement
/// order. The task layer removes its `TaskMove` task without touching
/// `UnitInfo::path`, so a forced retreat can leave a route installed on a unit that
/// no longer walks it; gating on [`max_core::unit::UnitInfo::has_move_order`] returns
/// the sprite to the standing pose instead of spinning the walk clock over the stale
/// path.
pub fn walk_animation_active(unit: &max_core::unit::UnitInfo) -> bool {
    matches!(unit.unit_type, UnitType::Infiltrator | UnitType::Infantry)
        && unit.has_move_order()
        && unit.route_pending()
}

/// Whether the infiltrator is drawn with the revealed "busted" hull pose.
///
/// `UnitInfo::SpotByTeam` (`unitinfo.cpp:2810-2823`) calls
/// `DrawBustedCommando()` when a **standing** (`ORDER_AWAIT`) `COMMANDO` becomes
/// visible to a team; `TestBustedVisibility` (`:5015-5023`) re-applies it on
/// `MoveFinished`, and `UnitInfo::Draw` returns to the normal pose once no
/// enemy sees the unit. There is no separate icon: the indication is the
/// `angle + 200` block of the `INFIL` sprite.
///
/// `observer` is `GameManager_PlayerTeam` — the team the frame is drawn for.
pub fn busted_animation_active(
    unit: &max_core::unit::UnitInfo,
    observer: max_core::team::TeamId,
) -> bool {
    unit.unit_type == UnitType::Infiltrator
        && unit.orders == UnitOrder::Await
        && unit.is_detected_by_team(observer)
}

/// Whether the `SpinningTurretAdvanceAnimation` turret cycle is active.
///
/// C++ `UnitsManager_ProcessOrder` (`units_manager.cpp:3263-3266`) advances the
/// turret frame of **every** `SPINNING_TURRET` unit on each order tick, for any
/// order except `ORDER_DISABLE` and only with `settings["effects"]` enabled:
///
/// ```text
/// if (turret_image_index + 1 > image_index_max) turret_image_index = turret_image_base;
/// else                                          turret_image_index += 1;
/// ```
///
/// `image_index_max` for these units is `turret_image_base + turret_image_count - 1`
/// (`UnitsManager_DeployUnit`, `units_manager.cpp:2446-2449`), so the dish cycles
/// through exactly the `turret_image_count` frames of `D_*`: `AWAC` — 30,
/// `SCANNER` — 16. The flag is present on both in `SC_UNITS` (and on no building).
pub fn spinning_turret_animation_active(unit: &max_core::unit::UnitInfo) -> bool {
    unit.flags & unit_flags::SPINNING_TURRET != 0 && unit.orders != UnitOrder::Disable
}

/// Turret frame index of a `SPINNING_TURRET` unit for `animation.turret_step`.
///
/// The C++ sequence starts at the frame written by `UpdateTurretAngle`
/// (`turret_image_base + turret_angle`, `unitinfo.cpp:2690-2696`) — for the
/// `AWAC`/`SCANNER` radars `turret_angle` stays 0, because these types never aim
/// (no `TURRET_SPRITE`, `UpdateAngle` does not touch the turret) — then goes
/// `+1` per tick and wraps to `turret_image_base` after `turret_image_count`
/// frames. `None` — the `D_*` header declares no turret frames.
pub fn spinning_turret_frame_index(
    info: &max_assets::sprite::FrameInfo,
    unit: &max_core::unit::UnitInfo,
    animation: FrameAnimation,
) -> Option<usize> {
    let count = usize::from(info.turret_image_count);
    if count == 0 {
        return None;
    }

    let phase = (usize::from(unit.turret_angle % 8) + animation.turret_step as usize) % count;

    Some(usize::from(info.turret_image_base) + phase)
}

/// Whether a **stationary factory** is working — C++ keeps its frame
/// `image_base + 1` (`UnitInfo::StartBuilding`, `unitinfo.cpp:2789`).
///
/// C++ does not advance factory frames by time: `TRAINHAL`/`LIGHTPLT`/`LANDPLT`/
/// `AIRPLT`/`SHIPYARD` in `MAX.RES` have exactly two body frames (`image_base` —
/// off, `image_base + 1` — working) and 8 connector frames. The change of
/// `image_base` ↔ `image_base + 1` follows the order: `StartBuilding` draws
/// `+1`, `SpawnNewUnit`/`CancelBuilding`/`PowerDown` — the base frame. The visible
/// "blinking" comes from palette cycles (`World::InitColorCycles`), not from frames
/// (`origins/max-original-dasm/formats/unit-animation.md` §7).
/// The oracle's frame decision is "the factory is actually building **this turn**",
/// not merely "the order is `ORDER_BUILD`": a factory without raw material in its
/// complex switches to `ORDER_BUILD`/`ORDER_STATE_BUILD_ABORT`
/// (`ProductionManager::ValidateIndustry`, `production_manager.cpp:702`), which
/// `UnitsManager_ProcessOrderBuild` handles by `CancelBuilding` — the body frame
/// goes back to `image_base` while the queue and `build_time` are kept
/// (`units_manager.cpp:2900-2904`, `unitinfo.cpp:4262`). The port pauses without
/// leaving `ORDER_BUILD` (the `build_paused` flag, `production.rs:1781-1804`), so
/// the frame must use the same predicate as the panel's `USAGE` row and the
/// per-turn charge — [`max_core::production::is_construction_running`] — or a
/// paused factory keeps drawing its smoke.
pub fn factory_on_frame_active(unit: &max_core::unit::UnitInfo) -> bool {
    max_core::production::is_factory(unit.unit_type)
        && max_core::production::is_construction_running(unit)
}

/// Connector frame indices for the `connectors` mask in C++ drawing order.
///
/// Empty if the mask is zero, the type has no `connector_image_base`/`count`, or
/// the frame goes beyond the tape length.
pub fn connector_frame_indices(sprite: &crate::assets::LoadedSprite, mask: u16) -> Vec<usize> {
    let Some(info) = sprite.frame_info else {
        return Vec::new();
    };

    if mask == 0 || info.connector_image_count == 0 {
        return Vec::new();
    }

    let base = usize::from(info.connector_image_base);
    let count = usize::from(info.connector_image_count);
    let mut frames = Vec::new();

    for (bit, offset) in CONNECTOR_FRAMES {
        if mask & bit == 0 || offset >= count {
            continue;
        }

        let index = base + offset;

        if sprite.sheet.frame(index).is_some() {
            frames.push(index);
        }
    }

    frames
}

/// Team building in a cell — `Access_GetTeamBuilding` (`access.cpp:2157`).
///
/// C++ looks for the first unit of the cell with the same team, not `ORDER_IDLE`, and
/// `IsComplexMember()`; `Hash_MapHash` registers all four cells for 2×2 buildings,
/// so a query by any of them finds the building.
pub(crate) fn team_building_at(
    state: StateRef<'_>,
    team: max_core::team::TeamId,
    x: i16,
    y: i16,
) -> Option<&max_core::unit::UnitInfo> {
    state
        .units_at(max_core::geo::Point::new(x, y))
        .iter()
        .filter_map(|id| state.unit(*id))
        .find(|unit| {
            unit.team == team && unit.orders != UnitOrder::Idle && unit.is_complex_member()
        })
}

/// Building connector mask — **for the frame** (duplicates the simulation
/// `complex::update_connectors`).
///
/// C++ computes the bits when the complex is built/rebuilt and stores them in
/// `UnitInfo::connectors` (in the port this is a simulation field
/// [`max_core::complex::update_connectors`], saved in V70 and included in the
/// snapshot/CRC). This function repeats the same formula over the map **only for
/// the frame**: it does not write to the state. The real mask is merged with it in
/// [`drawn_connector_mask`] — this way the loaded V70 saves, where the bits are already set,
/// and a fresh simulation are drawn the same.
///
/// Rules (exactly as in C++): the neighbor above `(gx, gy-1)` gives `NORTH_LEFT`,
/// above-right `(gx+1, gy-1)` — `NORTH_RIGHT`; below `(gx, gy+size)` —
/// `SOUTH_LEFT`, below-right `(gx+1, gy+size)` — `SOUTH_RIGHT`; right
/// `(gx+size, gy)` — `EAST_TOP`, right-below `(gx+size, gy+1)` —
/// `EAST_BOTTOM`; left `(gx-1, gy)` — `WEST_TOP`, left-below
/// `(gx-1, gy+1)` — `WEST_BOTTOM`. 1×1 buildings (`POWGEN`) have only
/// `NORTH_LEFT`/`SOUTH_LEFT`/`EAST_TOP`/`WEST_TOP`.
pub fn connector_mask_for(state: StateRef<'_>, unit: &max_core::unit::UnitInfo) -> u16 {
    use max_core::enums::{
        CONNECTOR_EAST_BOTTOM, CONNECTOR_EAST_TOP, CONNECTOR_NORTH_LEFT, CONNECTOR_NORTH_RIGHT,
        CONNECTOR_SOUTH_LEFT, CONNECTOR_SOUTH_RIGHT, CONNECTOR_WEST_BOTTOM, CONNECTOR_WEST_TOP,
    };

    if !unit.is_complex_member() {
        return 0;
    }

    let size: i16 = if unit.is_quad() { 2 } else { 1 };
    let (gx, gy) = (unit.grid.x, unit.grid.y);
    let team = unit.team;
    let has = |x: i16, y: i16| team_building_at(state, team, x, y).is_some();
    let mut mask = 0u16;

    if has(gx, gy - 1) {
        mask |= CONNECTOR_NORTH_LEFT;
    }
    if has(gx, gy + size) {
        mask |= CONNECTOR_SOUTH_LEFT;
    }
    if size == 2 {
        if has(gx + 1, gy - 1) {
            mask |= CONNECTOR_NORTH_RIGHT;
        }
        if has(gx + 1, gy + size) {
            mask |= CONNECTOR_SOUTH_RIGHT;
        }
    }
    if has(gx + size, gy) {
        mask |= CONNECTOR_EAST_TOP;
    }
    if size == 2 && has(gx + size, gy + 1) {
        mask |= CONNECTOR_EAST_BOTTOM;
    }
    if has(gx - 1, gy) {
        mask |= CONNECTOR_WEST_TOP;
    }
    if size == 2 && has(gx - 1, gy + 1) {
        mask |= CONNECTOR_WEST_BOTTOM;
    }

    mask
}

/// The mask the connectors are actually drawn with: stored ∪ computed.
///
/// The stored mask — from the V70 save/simulation (`UnitInfo::connectors`,
/// [`max_core::complex::update_connectors`]); the computed one — [`connector_mask_for`]
/// (in case the state was loaded without recomputing connectors).
pub fn drawn_connector_mask(state: StateRef<'_>, unit: &max_core::unit::UnitInfo) -> u16 {
    unit.connectors | connector_mask_for(state, unit)
}

/// "Growth" scale from `scaler_adjust`: `2^-scaler` (`UnitInfo::RenderSprite`).
///
/// C++ `UnitInfo::RenderSprite`/`RenderShadow` (`unitinfo.cpp:3085/3050`)
/// divide the frame size by `scaling_factor = 1 << (scaler_adjust + 1)`, i.e.
/// relative to a normal frame (`scaler_adjust = 0`, divisor 2) — `1 / 2^n`:
/// `4 → 1/16`, `3 → 1/8`, `2 → 1/4`, `1 → 1/2`, `0 → 1`. `0` — full size.
pub fn scaler_scale(scaler_adjust: u8) -> f32 {
    let scaler = scaler_adjust.min(4);
    1.0 / f32::from(1u16 << scaler)
}

/// Body frame base taking the clan into account.
///
/// C++ `UnitInfo::UnitInfo` (`unitinfo.cpp:281`): for a mine
/// `image_base = (team_clan - 1) * sizeof(uint16_t)` — 8 clan variants of
/// 2 frames (off/on). The other types take the base from `D_*` (`unit.image_base`).
/// `TeamClan::Random` (0) is not resolved to a specific clan in max_core, so
/// for it and for saves with a zero base clan 1 (base 0) is used — as it was
/// drawn before.
pub fn image_base_for(unit: &max_core::unit::UnitInfo, team_clan: Option<TeamClan>) -> i16 {
    if unit.unit_type == UnitType::MiningStation && unit.image_base <= 0 {
        let clan = team_clan.map(|clan| clan as i16).unwrap_or(0);
        let clan = if (1..=8).contains(&clan) { clan } else { 1 };

        (clan - 1) * 2
    } else {
        unit.image_base
    }
}

/// Z-layer of a unit in the sprite pass — the group order of
/// `UnitInfoGroup::RenderGroups` (`origins/max-cpp-port/src/unitinfogroup.cpp:181-237`).
///
/// The oracle does not sort every sprite by its cell: it draws whole groups in a
/// fixed order. The layers keep the important part of that order:
///
/// | layer | oracle group |
/// |---|---|
/// | 0 | torpedoes, water platforms, ground covers, land/sea units, `LANDPAD` |
/// | 1 | `elevated_bridge`: stationary buildings (`unitinfogroup.cpp:142-148`) |
/// | 2 | `air_units_on_ground` (a landed aircraft) |
/// | 3 | `rockets` (projectiles and their trail particles) |
/// | 4 | `air_units_in_air` (`HOVERING` or `ORDER_MOVE`) |
/// | 5 | `air_particles_explosions` (`EXPLODING`, except `RKTSMOKE`) |
///
/// Layer 1 is the **fixed building-versus-mobile** order of `Populate`/`RenderGroups`:
/// a `STATIONARY` unit that is not a `LANDPAD` goes to `elevated_bridge` and is
/// drawn after every land/sea mobile (`DrawMap_RenderUnit` of `sea_land_units`
/// at `:206-208`, then `elevated_bridge` at `:210-212`). It is not a Y-sort
/// across categories, so a mobile unit's `grid_y` no longer decides who covers
/// whom. `LANDPAD` is the oracle's exception — it stays in `ground_covers`
/// (`:143-145`). The whole `GROUND_COVER` group also keeps layer 0 whatever its
/// other flags are: `Populate` tests `GROUND_COVER` before `STATIONARY`
/// (`:100-148`), so construction tapes, cones, roads, slabs and mines are not
/// promoted to the building layer (the builder works inside the tape and must
/// stay visible).
///
/// **Open question (Analyst, `owner-bugs-2026-12-07.md` §2.3).** The Klei oracle's
/// fixed "building always on top" is itself a re-grouping of the Interplay
/// original. Whether the DOS game sorts a building against a mobile by `grid_y`
/// (painter's algorithm — the unit in front on top), and the within-group
/// `y` direction (the oracle iterates its category arrays descending,
/// `unitinfogroup.cpp:182`, while [`max_render::viewport::draw_order_layered`]
/// sorts ascending), still needs a Reverse-Engineer confirmation; only the
/// layer separation is ported here.
///
/// Layers 2 and 4 are what guarantee that an aircraft is **always** drawn over the
/// ground, sea and building sprite of its cell (and over the sprite next to it
/// while the rounded visual cell lags behind the pixel it flies over).
pub fn unit_draw_layer(unit: &max_core::unit::UnitInfo) -> u8 {
    let flags = unit.flags;

    // `air_particles_explosions` (`unitinfogroup.cpp:150-156`): `EXPLODING`
    // effects; `RKTSMOKE` stays in the `rockets` group of the oracle. Explosion
    // particle types carry `STATIONARY` in `SC_UNITS`, so this check must stay
    // before the stationary branch.
    if flags & unit_flags::EXPLODING != 0 && unit.unit_type != UnitType::RocketSmoke {
        return 5;
    }

    // `rockets`: projectiles and trail particles (`MISSILE_UNIT`).
    if flags & unit_flags::MISSILE_UNIT != 0 {
        return 3;
    }

    if flags & unit_flags::MOBILE_AIR_UNIT != 0 {
        // `air_units_in_air` / `air_units_on_ground` (`unitinfogroup.cpp:158-165`).
        return if flags & unit_flags::HOVERING != 0 || unit.orders == UnitOrder::Move {
            4
        } else {
            2
        };
    }

    // `GROUND_COVER` (`unitinfogroup.cpp:100-140`): tapes, cones, rubble, roads,
    // slabs and mines are the ground-cover group of layer 0 even when they also
    // carry `STATIONARY` (a construction tape does). `Populate` tests
    // `GROUND_COVER` before `STATIONARY`, so this check must come first too —
    // otherwise the site tape would be drawn over the builder working at its
    // center.
    if flags & unit_flags::GROUND_COVER != 0 {
        return 0;
    }

    // `elevated_bridge` (`unitinfogroup.cpp:142-148`): a stationary building is
    // drawn after all land/sea mobiles; the `LANDPAD` is the only exception
    // (it joins `ground_covers` in the oracle).
    if flags & unit_flags::STATIONARY != 0 && unit.unit_type != UnitType::LandingPad {
        return 1;
    }

    0
}

/// Whether the unit dies by its own sprite block (`INFANTRY`/`COMMANDO`).
///
/// The oracle gives these two types no separate blast sprite: it replaces their
/// hull frames with the death block above (`units_manager.cpp:3932-3946`), so the
/// unit sprite **is** the death animation and must stay drawn.
pub(crate) fn plays_own_death_animation(unit: &max_core::unit::UnitInfo) -> bool {
    matches!(unit.unit_type, UnitType::Infantry | UnitType::Infiltrator)
        && unit.image_base >= DEATH_ANIMATION_IMAGE_BASE
}

/// Whether the unit's own hull sprite is drawn in the sprite pass.
///
/// Death rule: when a unit reaches `hits == 0` the blast is spawned at its pixel
/// and the unit enters `ORDER_STATE_DESTROY` (`UnitsManager_StartExplosion`,
/// `units_manager.cpp:3915-4004`); from that frame on the game shows only the
/// death animation there — the hull sprite must not linger under the blast until
/// `UnitsManager_BuildClearing` removes the unit half-way through the animation
/// (`UnitsManager_ProgressExplosion`, `units_manager.cpp:4015-4023`).
///
/// Exceptions, where the sprite is the effect itself or the death animation:
/// * `EXPLODING` units (`LNDEXPLD`/`HITEXPLD`/`RKTSMOKE`/`TRPBUBLE`) have
///   `hits == 0` for their whole life by `SC_ATTRI` — they are the effect drawn
///   at the death pixel;
/// * `INFANTRY`/`COMMANDO` — see [`plays_own_death_animation`].
pub fn hull_sprite_drawn(unit: &max_core::unit::UnitInfo) -> bool {
    if unit.hits > 0 || unit.flags & unit_flags::EXPLODING != 0 {
        return true;
    }

    plays_own_death_animation(unit) || unit.state != UnitOrderState::Destroy
}

/// Whether a **dead** unit still has its own sprite drawn — a presentation corpse
/// ([`crate::CorpseVisual`]) or the frame of an `INFANTRY`/`COMMANDO` death.
///
/// Unlike [`hull_sprite_drawn`] this does not look at the order state: a corpse
/// is created for a unit the simulation killed, and its hull is never drawn from
/// the death frame on — only the own death animation is.
pub fn dead_unit_sprite_drawn(unit: &max_core::unit::UnitInfo) -> bool {
    unit.flags & unit_flags::EXPLODING != 0 || plays_own_death_animation(unit)
}

/// Body frame index: `image_base + angle`, and for a powered-on building — +1.
///
/// C++ `UnitsManager_ProcessOrderPowerOn` (`units_manager.cpp:2945`) with
/// `ORDER_POWER_ON` draws `DrawSpriteFrame(image_base + 1)`, `PowerDown` —
/// `DrawSpriteFrame(image_base)` (`unitinfo.cpp:5132`). This is not frame-by-frame
/// animation by time: buildings have exactly two state frames (off/
/// on), the other frames are connectors/directions.
pub fn unit_frame_index(
    unit: &max_core::unit::UnitInfo,
    image_base: i16,
    image_count: usize,
) -> usize {
    unit_frame_index_for_angle(unit, image_base, image_count, unit.angle)
}

/// [`unit_frame_index`] with an explicit body angle.
///
/// The unit sprite — `image_base + angle` (8 directions), so the frame must
/// be chosen by the angle with which the sprite actually moves on the map
/// (`App::visual_angle`), not only by the simulation one: the visual route
/// lags behind the simulation, and otherwise the frame would turn before the turn cell.
///
/// The bridge is the exception: its frames are the **elevation states**
/// (`UnitInfo::IsBridgeElevated` — `image_index != image_base`,
/// `unitinfo.cpp:3030`; `ORDER_STATE_ELEVATE`/`LOWER` walk `image_index` one
/// frame at a time through the `BRIDGE` sprite). C++ renders the stored
/// `image_index` (`UnitInfo::Render`, `unitinfo.cpp:3141`), so the raised bridge
/// must be drawn with it — otherwise the animation never shows and the bridge
/// looks lowered while a ship passes under.
///
/// During construction C++ draws the builder working pose:
/// `DrawSpriteFrame(image_index + 16)` (`unitinfo.cpp:2789` for the engineer and
/// `4451` for the constructor), and `UnitsManager_ProcessOrderBuild` for the constructor
/// additionally advances `+8` (`units_manager.cpp:2856-2868`). The sprites
/// `ENGINEER` (32 frames) and `CONSTRCT` (40) contain these frames, so here
/// exactly `+16` is added while the order is `ORDER_BUILD`, the state —
/// `ORDER_STATE_BUILD_IN_PROGRESS`. After completion (`ORDER_AWAIT`) the frame is
/// base again: C++ returns `DrawSpriteFrame(image_index - 16)`.
pub fn unit_frame_index_for_angle(
    unit: &max_core::unit::UnitInfo,
    image_base: i16,
    image_count: usize,
    angle: u8,
) -> usize {
    let last = image_count.saturating_sub(1);

    // `UnitInfo::IsBridgeElevated` — the stored elevation frame.
    if max_core::unit_order::is_bridge_elevated(unit) {
        return usize::try_from(unit.image_index.max(0))
            .unwrap_or(0)
            .min(last);
    }

    let base = usize::try_from(image_base.max(0)).unwrap_or(0);
    // C++ `UnitInfo::UnitInfo` (`unitinfo.cpp:285`): `image_index = image_base + angle`
    // and `UnitInfo::Render` draws exactly `GetImageIndex()`. For every 8-direction
    // unit `angle` is `0..7`; projectiles keep the **16-direction** firing angle
    // (`D_ROCKET` 16 frames, `D_ALNMISSL` 32), so the angle must not be masked to
    // three bits — `image_base + angle % 8` drew a missile fired south (8) with the
    // north frame. `min(last)` still clips a type with fewer frames than the angle.
    let mut index = base.saturating_add(usize::from(angle));

    // C++ `UnitsManager_ProcessOrderPowerOn` (`units_manager.cpp:2945`) and
    // `UnitInfo::StartBuilding` (`unitinfo.cpp:2789`) draw `image_base + 1`
    // (a powered-on building/working factory), `PowerDown`/`SpawnNewUnit`/
    // `CancelBuilding` — `image_base`.
    //
    // The on-frame of a **storage** building can also live in the save: the
    // mission files store `image_index = image_base + 1` for `AWAIT`
    // depots/hangars/docks/barracks, and C++ renders the stored `image_index`
    // verbatim (`unitinfo.cpp:3138-3141`). A two-body-frame building in `AWAIT`
    // therefore draws the stored working frame. Factories are excluded: their
    // on-frame is an order side effect (`SpawnNewUnit` draws the base frame) and a
    // stored `+1` would otherwise stay on after a build. `PowerOff` is excluded
    // too — `PowerDown` re-draws `image_base` (`unitinfo.cpp:5132`).
    let stored_on_frame = !unit.is_mobile()
        && image_count == 2
        && unit.image_index == image_base.saturating_add(1)
        && unit.orders == UnitOrder::Await
        && !max_core::production::is_factory(unit.unit_type);

    if index < last
        && (unit.orders == UnitOrder::PowerOn || factory_on_frame_active(unit) || stored_on_frame)
    {
        index += 1;
    }

    if matches!(unit.unit_type, UnitType::Engineer | UnitType::Constructor)
        && unit.orders == UnitOrder::Build
        && unit.state == UnitOrderState::BuildInProgress
    {
        index = index.saturating_add(BUILDER_WORK_FRAME_OFFSET);
    }

    // `UnitsManager_StartClearing` (`units_manager.cpp:4124`): the bulldozer
    // switches to the working pose `image_index + 8` when the clear starts, and
    // `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3469`) returns it with `- 8` on
    // completion. Both the clearing order and the tape drive-in that precedes it
    // (`StartClearing` issues `AWAIT_TAPE_POSITIONING`, prior `CLEAR`/`IN_PROGRESS`)
    // draw the working pose; the drive-off after completion (prior `AWAIT`) draws
    // the idle one.
    if unit.unit_type == UnitType::Bulldozer
        && (unit.orders == UnitOrder::Clear
            || (unit.orders == UnitOrder::AwaitTapePositioning
                && unit.prior_orders == UnitOrder::Clear))
    {
        index = index.saturating_add(BULLDOZER_CLEAR_FRAME_OFFSET);
    }

    index.min(last)
}

/// Unit frame taking the builder frame-by-frame animation into account (`build_step`).
///
/// `build_step` — number of the constructor working cycle frame (0, 1, 2) from
/// [`crate::App::build_animation_step`]; `0` — the construction start frame `+16`, as
/// `DrawSpriteFrame(image_index + 16)` in C++. Then the C++ cycle repeats
/// `UnitsManager_ProcessOrderBuild` (`units_manager.cpp:2856`):
///
/// ```text
/// index = index + 8;                    // DrawSpriteFrame(image_index + 8)
/// if index + 8 >= 40 { index -= 16; }   // frames 40+ do not fit into CONSTRCT
/// ```
///
/// The exact C++ formula is applied to the current index (not to `angle+16+8n`),
/// so the sequence wraps exactly as in the original:
/// `16 → 24 → 32 → 16` (for angle 0). `ENGINEER` has no cycle — frame `+16`
/// is constant, like `DrawSpriteFrame(image_index + 16)` in `StartBuilding`.
pub fn unit_frame_index_for_animation(
    unit: &max_core::unit::UnitInfo,
    image_base: i16,
    image_count: usize,
    angle: u8,
    build_step: u8,
) -> usize {
    unit_frame_index_with_animation(
        unit,
        image_base,
        image_count,
        image_count,
        angle,
        FrameAnimation {
            builder_step: build_step,
            ..FrameAnimation::default()
        },
        true,
    )
}

/// Unit frame with all C++ frame-by-frame animations (builder and `ANIMATED`).
///
/// `image_count` — the number of body sprite frames (the index bound);
/// `sentry_frames` — `Unit::GetFrameInfo().image_count` (`D_*`), i.e.
/// how many frames the animation block occupies. `RADAR` has 20 frames in the sprite, but
/// `D_RADAR.image_count = 16` (the last 4 are connectors), and C++
/// `image_index_max` counts by `FrameInfo` — so the animation must
/// wrap at 16, not at 20.
///
/// Order as in C++:
///
/// 1. static frame [`unit_frame_index_for_angle`] (`image_base + angle`,
///    `+1` at `POWER_ON` and for a working factory, `+16` the builder working
///    pose) — replaced by `angle + 200` for a spotted infiltrator
///    ([`busted_animation_active`]);
/// 2. the constructor cycle `+8` / `-16` ([`builder_animation_active`]);
/// 3. the `COMMANDO`/`INFANTRY` walk block of `Move()` ([`walk_animation_active`]):
///    `image_base + angle + 8 * walk_step`, with the hard-coded `103` bound;
/// 4. `ProcessOrderSentry` for `ANIMATED` (`sentry_step`, reset to
///    image_base after the last frame).
///
/// `effects = false` disables item 4, like `settings["effects"]` in C++.
///
/// **Building frames are not advanced by time** (DOS capture §7.2,
/// `origins/max-original-dasm/formats/unit-animation.md`): factories have two state
/// frames, the visible blinking of a powered-on factory — palette cycles
/// (`World::InitColorCycles`), not the sprite. Therefore there is no factory frame
/// counter here: `dt = 0` and `dt > 0` give the same body frame, and only
/// the palette blinks ([`max_render::palette::ColorCycles`]).
#[allow(clippy::too_many_arguments)]
pub fn unit_frame_index_with_animation(
    unit: &max_core::unit::UnitInfo,
    image_base: i16,
    image_count: usize,
    sentry_frames: usize,
    angle: u8,
    animation: FrameAnimation,
    effects: bool,
) -> usize {
    let last = image_count.saturating_sub(1);

    // `UnitsManager_ProgressExplosion` (`units_manager.cpp:4006`) moves
    // the effect unit's `image_index`, and `UnitInfo::Render` draws exactly
    // `GetImageIndex()`. Explosions have no phases/rotations — the frame is taken directly.
    if unit.flags & unit_flags::EXPLODING != 0 {
        return usize::try_from(unit.image_index.max(0))
            .unwrap_or(0)
            .min(last);
    }

    // `UnitsManager_StartExplosion` (`units_manager.cpp:3932-3946`): an
    // `INFANTRY`/`COMMANDO` dies with its own hull sprite. The block is
    // `image_base = 168 + (angle / 2) * 8`, `image_index_max = image_base + 7` —
    // eight frames per pose, four poses (168..199). `UnitsManager_ProgressExplosion`
    // (`:4006-4033`) advances `image_index` one frame every two order ticks, and
    // `UnitInfo::Render` (`unitinfo.cpp:3138-3141`) draws exactly that frame, so the
    // stored `image_index` **is** the death animation. Without this branch the frame
    // fell through to `image_base + angle` (a static first death pose) and the
    // sequence never played.
    if plays_own_death_animation(unit) {
        return usize::try_from(unit.image_index.max(0))
            .unwrap_or(0)
            .min(last);
    }

    let angle = usize::from(angle % 8);

    // `DrawBustedCommando` (`unitinfo.cpp:5013`): a spotted infiltrator standing
    // in `ORDER_AWAIT` shows the revealed 8-frame block at `angle + 200`; every
    // other state falls back to the normal hull frame.
    let mut index = if animation.busted && unit.unit_type == UnitType::Infiltrator {
        BUSTED_COMMANDO_IMAGE_BASE + angle
    } else {
        unit_frame_index_for_angle(unit, image_base, image_count, angle as u8)
    };

    if builder_animation_active(unit) {
        for _ in 0..animation.builder_step % BUILDER_WORK_FRAME_STEPS {
            index = if index + BUILDER_WORK_FRAME_STEP >= image_count {
                index.saturating_sub(BUILDER_WORK_FRAME_OFFSET)
            } else {
                index + BUILDER_WORK_FRAME_STEP
            };
        }
    }

    if walk_animation_active(unit) && animation.walk_step > 0 {
        // C++ `UnitInfo::Move` (`unitinfo.cpp:1826-1833`): on every order tick
        // `image_index + 8`; when `image_index + 8 > image_index_max` (the
        // hard-coded `103`), the unit returns to the standing pose
        // `image_base + angle`. The blocks are `angle, angle + 8, …,
        // angle + 96` — thirteen in total.
        let base = usize::try_from(image_base.max(0)).unwrap_or(0);
        let phase = (animation.walk_step % INFANTRY_WALK_BLOCKS) as usize;
        let walk = base + angle + 8 * phase;

        index = if walk > INFANTRY_WALK_IMAGE_INDEX_MAX {
            base + angle
        } else {
            walk
        };
    }

    if effects && sentry_animation_active(unit) {
        let base = usize::try_from(image_base.max(0)).unwrap_or(0);
        let frames = sentry_frames.max(1);

        // C++ `ProcessOrderSentry` (`units_manager.cpp:3029-3041`): start —
        // `image_base + angle` (from the `UnitInfo` constructor), then `+1` until
        // `image_index_max`, after the last frame — `image_base` again
        // (not `image_base + angle`). This is exactly
        // `base + ((angle + step) % image_count)`; for `RADAR` (angle = 0,
        // `D_RADAR.image_count = 16`) — 16 rotation frames.
        let phase = (angle + animation.sentry_step as usize) % frames;
        index = base + phase;
    }

    index.min(last)
}

/// World point of the sprite anchor: the simulation pixel of the unit.
///
/// C++ `UnitInfo::SetPosition` (`unitinfo.cpp:1301`) and `Render` (`:3138`) draw at
/// `unit.x/unit.y`; the port keeps that pixel in [`crate::App::visual_position`]
/// (fractional cells, 64 px per cell) and the anchor is the point in world pixels.
/// A standing unit's pixel is the center of its cell (`+31` for a 2×2 `BUILDING`),
/// a routed one is wherever `UnitInfo::Move`/`AirPath::Execute` walked it.
///
/// A missile is the exception: it is not paced (the oracle flies four air steps per
/// tick), so the frame interpolates the projectile cell and the anchor is the
/// center of that cell.
pub fn unit_anchor_world(unit: &max_core::unit::UnitInfo, visual: (f32, f32)) -> (i32, i32) {
    let tile = max_core::unit_order::GFX_MAP_TILE_SIZE as f32;

    if unit.flags & unit_flags::MISSILE_UNIT != 0 {
        let mut x = (visual.0 * tile + tile / 2.0).round() as i32;
        let mut y = (visual.1 * tile + tile / 2.0).round() as i32;

        if unit.is_quad() {
            x += BUILDING_ANCHOR_OFFSET;
            y += BUILDING_ANCHOR_OFFSET;
        }

        return (x, y);
    }

    (
        (visual.0 * tile).round() as i32,
        (visual.1 * tile).round() as i32,
    )
}
