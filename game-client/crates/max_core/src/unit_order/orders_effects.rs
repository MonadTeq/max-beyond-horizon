//! Allocation, power, explosion and destruction order processors.
//! Split from `unit_order` under HR-2.2; behaviour-neutral.

use super::*;

/// `UnitsManager_ProcessOrderNewAllocate` (`units_manager.cpp:2935`).
pub(crate) fn process_order_new_allocate(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "New allocation");
    ctx.restore_orders();
}

/// `UnitsManager_ProcessOrderPowerOn` (`units_manager.cpp:2945`).
pub(crate) fn process_order_power_on(ctx: &mut OrderContext<'_>) {
    if ctx.unit.state == UnitOrderState::Init {
        ai_task_flag(ctx.world, "Power up");
        power_up(&mut ctx.unit, -1);

        if ctx.unit.unit_type == UnitType::ResearchCentre {
            // `ResearchMenu_UpdateResearchProgress(team, topic, +1)`
            // (`units_manager.cpp:2956`).
            ctx.world
                .update_research_progress(ctx.unit.team, ctx.unit.research_topic, 1);
        }
    }

    animate(&ctx.unit);
}

/// `UnitsManager_ProcessOrderPowerOff` (`units_manager.cpp:2964`).
pub(crate) fn process_order_power_off(ctx: &mut OrderContext<'_>) {
    if ctx.unit.state == UnitOrderState::Init {
        power_down(ctx.world, &mut ctx.unit);

        if ctx.unit.unit_type == UnitType::ResearchCentre {
            // `UnitInfo::PowerDown` (`unitinfo.cpp:5134`).
            ctx.world
                .update_research_progress(ctx.unit.team, ctx.unit.research_topic, -1);
        }
    }

    animate(&ctx.unit);
}

/// `UnitsManager_ProcessOrderExplode` (`units_manager.cpp:2972`).
pub(crate) fn process_order_explode(ctx: &mut OrderContext<'_>) {
    ai_task_flag(ctx.world, "Exploding");

    match ctx.unit.state {
        UnitOrderState::Init => start_explosion(ctx),
        UnitOrderState::Destroy => progress_explosion(ctx),
        UnitOrderState::Explode => {
            ctx.unit.hits = 0;
            check_if_destroyed(&mut ctx.unit);
            start_explosion(ctx);
        }
        _ => {}
    }
}

/// `UnitsManager_StartExplosion` (`units_manager.cpp:3915`).
///
/// Spawns an effect unit (`HITEXPLD`/`BLDEXPLD`/`LNDEXPLD`/`AIREXPLD`/`SEAEXPLD`)
/// with class flags, as C++ (`base_unit.SetFlags(...)`).
pub(crate) fn start_explosion(ctx: &mut OrderContext<'_>) {
    refresh_screen(&ctx.unit);

    // `UnitsManager_StartExplosion` (`units_manager.cpp:3915-3930`):
    // `if (unit->hits > 0) PlaySfx(unit, SFX_TYPE_HIT);   // hit
    //  else                PlaySfx(unit, SFX_TYPE_EXPLOAD); // explosion`
    // The sound belongs to the **unit itself** (its `SC_UNITS` table), so in the
    // event вЂ” the target id; resource/volume is chosen by the client (`max_app::sfx`).
    ctx.world.unit_sounds.push(crate::game::UnitSound {
        unit: ctx.id,
        unit_type: ctx.unit.unit_type,
        grid: ctx.unit.grid,
        kind: if ctx.unit.hits > 0 {
            crate::game::UnitSoundKind::Hit
        } else {
            crate::game::UnitSoundKind::Explode
        },
    });

    if (ctx.unit.unit_type == UnitType::Infiltrator || ctx.unit.unit_type == UnitType::Infantry)
        && ctx.unit.hits == 0
    {
        // `units_manager.cpp:3932-3946`: infantry/saboteur die with their own
        // 8-frame animation `image_base = 168 + (angle / 2) * 8`.
        let image_base = 168 + (i16::from(ctx.unit.angle) / 2) * 8;
        ctx.unit.image_base = image_base;
        ctx.unit.image_index = image_base;
        ctx.unit.image_index_max = image_base + 7;
        ctx.unit.state = UnitOrderState::Destroy;
        ctx.unit.moved = 0;
        ctx.unit.parent_unit = None;
        return;
    }

    let unit_flags = ctx.unit.flags;
    let explosion_type = if ctx.unit.hits > 0 {
        UnitType::HitExplosion
    } else if ctx.unit.is_quad() {
        // Layout footprint (`Footprint::Quad`), not `is_building()`: for turrets
        // (`Building` + `Single`) the explosion is ground (`LandExplosion`), as in C++.
        UnitType::BuildingExplosion
    } else if ctx.unit.is_ground() || ctx.unit.is_amphibious() {
        UnitType::LandExplosion
    } else if ctx.unit.is_air() {
        UnitType::AirExplosion
    } else if ctx.unit.is_sea() || ctx.unit.is_amphibious() {
        UnitType::SeaExplosion
    } else {
        UnitType::LandExplosion
    };

    // The explosion effect's own flags are part of serializable state (`SC_UNITS`
    // of the explosion): the mask is built from the dead unit's bits, not classified.
    let explosion_flags = if unit_flags & GROUND_COVER != 0 {
        MOBILE_LAND_UNIT
    } else if unit_flags & (MOBILE_SEA_UNIT | MOBILE_LAND_UNIT) != 0 {
        STATIONARY
    } else if unit_flags & STATIONARY != 0 {
        MOBILE_AIR_UNIT
    } else {
        MISSILE_UNIT
    };

    // The effect is spawned on the cell where the unit **really is** at death вЂ”
    // `UnitsManager_StartExplosion` (`units_manager.cpp:3991`):
    // `UnitsManager_DeployUnit(unit_type, unit->team, nullptr, unit->grid_x, unit->grid_y, 0, true)`.
    // The order data (`move_to`) and `target_grid` are the interrupted route's
    // **destination** and are never a position source here: a unit stopped by an
    // intercept explodes on the halt cell, not on the cell it was walking to.
    let explosion = ctx.world.spawn_unit(
        explosion_type,
        ctx.unit.team,
        ctx.unit.grid,
        explosion_flags,
    );

    // `if (unit_type != BLDEXPLD) explosion->OffsetDrawZones(unit->x - explosion->x,
    // unit->y - explosion->y)` (`units_manager.cpp:3991-3994`): the effect is aligned
    // with the dying unit's **pixel** position. For a unit stopped on a cell that is
    // the cell center; for an aircraft shot down mid-flight it is the air-path pixel
    // (`airpath.cpp:219-242`), so the blast is drawn exactly where the aircraft was.
    // `BLDEXPLD` keeps the cell anchor, as C++ skips the offset for it.
    if let Some(explosion_id) = explosion {
        let visible = ctx.unit.visible_to_team;
        let explosion_pixel =
            (explosion_type != UnitType::BuildingExplosion).then_some((ctx.unit.x, ctx.unit.y));

        if let Some(mut effect) = ctx.world.unit(explosion_id).cloned() {
            // The explosion is a unit of the dead unit's team, but those who saw
            // the target itself must see it (`UnitInfo::InitStealthStatus` leaves the effect visible only
            // to its own team, and `Access_UpdateMapStatus` is skipped for it in C++:
            // `DeployUnit(..., skip_map_status_update = true)`). We transfer the target's
            // visibility to the effect вЂ” otherwise the hit animation is not drawn for the attacker.
            effect.visible_to_team = visible;

            if let Some((x, y)) = explosion_pixel {
                effect.x = x;
                effect.y = y;
            }

            ctx.world.write_unit(explosion_id, effect);
        }
    }

    // `unit->RestoreOrders()` (`units_manager.cpp:3993`) — **one** call, exactly as
    // in C++. An extra manual `orders = prior_orders` before it made the special
    // case of `UnitInfo::RestoreOrders` (`unitinfo.cpp:3784`) fire: because of that
    // assignment the call saw `prior == orders == BUILD` and reset a dying
    // `CONSTRCT` to `AWAIT`/`EXECUTING_ORDER`. `UnitsManager_BuildClearing`
    // (`:3759`) reads the order of the dead builder to remove its construction
    // site, so the site survived the builder. With the single call the dead
    // constructor keeps `orders == prior_orders == BUILD` (its pre-explosion order,
    // recorded by `SetNewOrderInt`), the invariant the C++ cleanup relies on.
    restore_orders(&mut ctx.unit);

    if ctx.unit.hits == 0 {
        if let Some(explosion_id) = explosion {
            if let Some(mut explosion_unit) = ctx.world.unit(explosion_id).cloned() {
                explosion_unit.parent_unit = Some(ctx.id);
                ctx.world.write_unit(explosion_id, explosion_unit);
            }
        }
        ctx.unit.state = UnitOrderState::Destroy;
    }
}

/// Simulation steps per explosion frame.
///
/// Oracle: `UnitsManager_ProgressExplosion` (`units_manager.cpp:4030-4036`) advances
/// the frame only when `moved & 0x01` вЂ” **one frame per two order ticks**. The
/// oracle's order tick is set by `GameManager_IsTickDue` (`game_manager.cpp:5103`):
/// `TickTimer_HaveTimeToThink(TIMER_FPS_TO_MS(24))`, i.e. `1000/24 в‰€ 42 ms`
/// (`timer.h:27`), so a frame lasts `2 Г— 42 ms в‰€ 83 ms` and `LNDEXPLD` (14 frames)
/// is visible for `28 Г— 42 ms в‰€ 1.17 s`; `BLDEXPLD` (28 frames) for ~2.3 s.
///
/// The port's simulation step is fixed at 60 Hz (`max_app::presentation::SIMULATION_DT`),
/// so one oracle tick is 2.5 port steps and the same wall-clock frame rate needs one
/// frame per five simulation steps. Advancing on `moved & 0x01` here made every
/// explosion 2.5Г— too fast (the "explosions of buildings/units are too fast" playtest
/// defect). The step count enters the snapshot (`moved`, `image_index`, the effect's
/// lifetime), so this legitimately changes the CRC of a scenario that has explosions;
/// the wall-clock animation now matches the oracle.
pub const EXPLOSION_FRAME_STEPS: u32 = 5;

/// `UnitsManager_ProgressExplosion` (`units_manager.cpp:4006`).
pub(crate) fn progress_explosion(ctx: &mut OrderContext<'_>) {
    if ctx.unit.image_index == ctx.unit.image_index_max {
        ctx.world.destroy_unit(ctx.id);
    } else {
        // `units_manager.cpp:4015-4023`: in the middle of the animation the explosion releases
        // the parent (the dead unit); if its `hits == 0`, it is deleted by
        // `UnitsManager_BuildClearing(parent, true)`. Without this the dead unit
        // would remain in `ORDER_STATE_DESTROY` forever, and `UnitsManager_ProcessOrder`
        // would set `OrdersPending` every tick вЂ” the AI turn would not close.
        //
        // `BuildClearing` (not `DestroyUnit`) вЂ” this is exactly where C++ leaves
        // rubble: `SMLRUBLE` for a unit and `LRGRUBLE` for a building
        // (`access::build_clearing`).
        if let Some(parent_id) = ctx.unit.parent_unit {
            if ctx.unit.image_index == ctx.unit.image_index_max / 2 {
                ctx.unit.parent_unit = None;

                if ctx
                    .world
                    .unit(parent_id)
                    .is_some_and(|parent| parent.hits == 0)
                {
                    access::build_clearing(ctx.world, parent_id, true);
                }
            }
        }

        // `units_manager.cpp:4030-4036`: one frame per [`EXPLOSION_FRAME_STEPS`]
        // simulation steps вЂ” the oracle's two order ticks.
        if ctx.unit.moved % (EXPLOSION_FRAME_STEPS as u8) == (EXPLOSION_FRAME_STEPS as u8) - 1 {
            ctx.unit.image_index = ctx.unit.image_index.wrapping_add(1);
        }
        ctx.unit.moved = ctx.unit.moved.wrapping_add(1);
    }
}
