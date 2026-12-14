//! Z-layers of the unit sprite pass — `UnitInfoGroup::RenderGroups`.
//!
//! Split from `frames` under HR-2.2; behaviour-neutral.

use super::*;

/// Z-layer of a unit in the sprite pass — the group order of
/// `UnitInfoGroup::RenderGroups` (`origins/max-cpp-port/src/unitinfogroup.cpp:181-237`).
///
/// The oracle does not sort every sprite by its cell: it draws whole groups in a
/// fixed order. [`DrawLayer`] keeps two levels of that order:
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
/// sorts ascending), still needs a Reverse-Engineer confirmation; the group
/// separation (and the fixed group sub-order within layer 0) is ported here.
///
/// Layers 2 and 4 are what guarantee that an aircraft is **always** drawn over the
/// ground, sea and building sprite of its cell (and over the sprite next to it
/// while the rounded visual cell lags behind the pixel it flies over).
///
/// The `sub_layer` restores the fixed `RenderGroups` order **inside** layer 0:
/// `torpedos` and `water_platform` come first, then the passable ground covers,
/// rubble, mines, `ground_covers` (tape/cones/`LANDPAD`) and finally the
/// land/sea mobiles (`:181-208`). The water platform is therefore always below
/// the site tape and the constructor, whatever their `grid_y`.
pub fn unit_draw_layer(unit: &max_core::unit::UnitInfo) -> DrawLayer {
    let flags = unit.flags;

    // `sea_land_units` (`unitinfogroup.cpp:97-98`): mobile land/sea units are
    // drawn after the ground-cover groups; inside layer 0 they use the last
    // sub-layer.
    if flags & (unit_flags::MOBILE_LAND_UNIT | unit_flags::MOBILE_SEA_UNIT) != 0 {
        return DrawLayer::new(0, GROUND_MOBILE_SUB_LAYER);
    }

    // `GROUND_COVER` (`unitinfogroup.cpp:100-140`): tapes, cones, rubble, roads,
    // slabs, mines, torpedoes and the water platform are all layer 0.
    // `Populate` tests `GROUND_COVER` before `STATIONARY`, `MISSILE_UNIT` and
    // `EXPLODING` (`:100-140`), so `Torpedo`/`TorpedoBubble`
    // (`GROUND_COVER | MISSILE_UNIT`) stay in `torpedos` and the site tape stays
    // below the builder. These checks must come first too.
    if flags & unit_flags::GROUND_COVER != 0 {
        // An elevated `BRIDGE` leaves `passeable_ground_cover` for
        // `elevated_bridge` (`unitinfogroup.cpp:110-117`): it joins the building
        // layer above the land/sea mobiles, not the ground covers.
        if unit.unit_type == UnitType::Bridge && max_core::unit_order::is_bridge_elevated(unit) {
            return DrawLayer::new(1, 0);
        }

        return DrawLayer::new(0, ground_sub_layer(unit));
    }

    // `air_particles_explosions` (`unitinfogroup.cpp:150-156`): `EXPLODING`
    // effects; `RKTSMOKE` stays in the `rockets` group of the oracle. Explosion
    // particle types carry `STATIONARY` in `SC_UNITS`, so this check must stay
    // before the stationary branch.
    if flags & unit_flags::EXPLODING != 0 && unit.unit_type != UnitType::RocketSmoke {
        return DrawLayer::new(5, 0);
    }

    // `rockets`: projectiles and trail particles (`MISSILE_UNIT`).
    if flags & unit_flags::MISSILE_UNIT != 0 {
        return DrawLayer::new(3, 0);
    }

    if flags & unit_flags::MOBILE_AIR_UNIT != 0 {
        // `air_units_in_air` / `air_units_on_ground` (`unitinfogroup.cpp:158-165`).
        return if flags & unit_flags::HOVERING != 0 || unit.orders == UnitOrder::Move {
            DrawLayer::new(4, 0)
        } else {
            DrawLayer::new(2, 0)
        };
    }

    // `elevated_bridge` (`unitinfogroup.cpp:142-148`): a stationary building is
    // drawn after all land/sea mobiles; the `LANDPAD` is the only exception
    // (it joins `ground_covers` in the oracle).
    if flags & unit_flags::STATIONARY != 0 {
        if unit.unit_type == UnitType::LandingPad {
            return DrawLayer::new(0, GROUND_COVER_SUB_LAYER);
        }

        return DrawLayer::new(1, 0);
    }

    DrawLayer::new(0, GROUND_MOBILE_SUB_LAYER)
}

/// The sub-layer of `sea_land_units` — the last group of layer 0
/// (`unitinfogroup.cpp:206-208`).
const GROUND_MOBILE_SUB_LAYER: u8 = 6;
/// The sub-layer of `ground_covers` (`unitinfogroup.cpp:202-204`) — tape,
/// cones and the `LANDPAD`.
const GROUND_COVER_SUB_LAYER: u8 = 5;

/// The fixed within-layer order of the ground-cover groups
/// (`unitinfogroup.cpp:181-204`).
///
/// `UnitInfo::GetDrawLayer` (`unitinfo.cpp:1191-1228`) is the same order:
/// torpedoes 1, water platform 2, road/bridge/waldo/slab 3, rubble 4, mines 5,
/// and everything else (tape, cones, `LANDPAD`) 6. It is reused rather than
/// re-derived; the default `6` is split so `ground_covers` stay below the
/// land/sea mobiles of its own default bucket.
fn ground_sub_layer(unit: &max_core::unit::UnitInfo) -> u8 {
    let layer = max_core::game::ground_draw_layer(unit.unit_type);
    let sub = u8::try_from(layer.saturating_sub(1)).unwrap_or(0);

    sub.min(GROUND_COVER_SUB_LAYER)
}
