//! Preparing, progressing and aiming a shot.
//! Split from `combat` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// PrepareFire / ProgressFire / AimAtTarget
// ---------------------------------------------------------------------------

/// `UnitInfo::UpdateInfoDisplay` (`unitinfo.cpp:4195-4211`) — the speed part.
///
/// A shot costs a share of the base speed: with `S = ATTRIB_SPEED`,
/// `R = ATTRIB_ROUNDS` and `shots` already decremented, the shot subtracts
/// `floor((shots + 1) * S / R) - floor(shots * S / R)` from the current speed,
/// saturating at zero. Over `R` shots the unit spends the whole `S`, and after
/// each shot `speed == floor(shots * S / R)`.
///
/// C++ computes the delta from the **current** speed (not from `S`), so a unit
/// that is already slowed spends only its remaining share; the port keeps that
/// subtraction. `group_speed` is not touched (the oracle does not touch it).
///
/// C++ also refreshes the selected unit's panel here (`GameManager_UpdateInfoDisplay`);
/// that is presentation and the client reads `speed` from the snapshot instead.
pub(crate) fn update_info_display(unit: &mut UnitInfo) {
    let base_speed = unit.base_values.get_attribute(ATTRIB_SPEED);
    let base_rounds = unit.base_values.get_attribute(ATTRIB_ROUNDS);

    // C++ divides by `ATTRIB_ROUNDS` unconditionally. Every type that can fire
    // has `rounds > 0`, so a zero here is unreachable in the oracle too; the
    // port documents the guard instead of panicking (see the module header on
    // divisions by zero).
    if base_rounds <= 0 {
        return;
    }

    let shots = i32::from(unit.shots);
    let cost = (((shots + 1) * base_speed) / base_rounds) - ((shots * base_speed) / base_rounds);
    let unit_speed = i32::from(unit.speed) - cost;

    // C++ assigns an `int32_t` back into a `uint16_t`: negative values are
    // clamped to 0, not wrapped.
    unit.speed = u16::try_from(unit_speed.max(0)).unwrap_or(0);
}

/// `UnitInfo::PrepareFire` (`unitinfo.cpp:4709`).
///
/// Deducts ammo and, with `FIRES_MISSILES`, creates a projectile and moves
/// `live_attack` onto it, moving the order to `FIRE_IN_PROGRESS`.
///
/// In the turn-based branch the shot also spends its share of speed for a
/// non-`MOVE_AND_FIRE` unit (`UpdateInfoDisplay`, `unitinfo.cpp:4815-4817`);
/// real time does not charge speed (`:4807-4810`).
pub(crate) fn prepare_fire(state: &mut GameState, unit: &mut UnitInfo) {
    unit.firing_recoil_frames = 3;
    if unit.unit_type == UnitType::AntiAir {
        unit.firing_recoil_frames *= 5;
    } else if unit.unit_type == UnitType::MobileAntiAir || unit.unit_type == UnitType::Escort {
        unit.firing_recoil_frames *= 2;
    }

    if unit.flags & HAS_FIRING_SPRITE != 0
        && (unit.unit_type == UnitType::Infiltrator || unit.unit_type == UnitType::Infantry)
    {
        unit.firing_recoil_frames = 8;
    }

    // `UnitInfo::PrepareFire` (`unitinfo.cpp:4718-4726`):
    // `PlaySfx(this, Unit::SFX_TYPE_FIRE)` — the unit gun firing. C++ plays
    // it only when the target is visible to the local team (`team_visibility`) or
    // via the heat map; `GameManager_PlayerTeam` is a UI field, so in the lockstep
    // simulation the event is always accumulated (DESIGN §6.1), and the client filters it.
    state.unit_sounds.push(crate::game::UnitSound {
        unit: unit.id,
        unit_type: unit.unit_type,
        grid: unit.grid,
        kind: crate::game::UnitSoundKind::Fire,
    });

    if unit.flags & FIRES_MISSILES != 0 {
        let particle_unit = match unit.unit_type {
            UnitType::Submarine | UnitType::Corvette => UnitType::Torpedo,
            UnitType::AlienTank => UnitType::AlienTankBall,
            UnitType::AlienAssaultGun | UnitType::Juggernaut => UnitType::AlienArtilleryBall,
            UnitType::AlienPlane => UnitType::AlienMissile,
            _ => UnitType::Rocket,
        };

        let fire_on = state.order_data(unit.id).fire_on;
        let angle = if particle_unit == UnitType::AlienTankBall
            || particle_unit == UnitType::AlienArtilleryBall
        {
            0
        } else {
            let firing_angle = (get_firing_angle(
                i32::from(fire_on.x) - i32::from(unit.grid.x),
                i32::from(fire_on.y) - i32::from(unit.grid.y),
            ) & 0x0F) as u8;
            if particle_unit == UnitType::AlienMissile {
                firing_angle.wrapping_mul(2)
            } else {
                firing_angle
            }
        };

        let flags = access::unit_type_flags(particle_unit);
        if let Some(particle_id) = state.spawn_unit(particle_unit, unit.team, unit.grid, flags) {
            let mut data = state.order_data(particle_id);
            data.move_to = fire_on;
            data.fire_on = fire_on;
            state.set_order_data(particle_id, data);

            if let Some(mut particle) = state.unit(particle_id).cloned() {
                // `UnitsManager_DeployUnit(particle_unit, team, nullptr, grid_x, grid_y,
                // unit_angle, true)` (`unitinfo.cpp:4788`) passes the **16-direction**
                // firing angle and `UnitInfo::UnitInfo` stores it unchanged
                // (`unitinfo.cpp:188`): `image_index = image_base + angle`
                // (`:285`), and the projectile sprites are 16/32-frame rotations
                // (`D_ROCKET` 16 frames, `D_ALNMISSL` 32 — `ALNMISSL` doubles the
                // angle, `unitinfo.cpp:4783-4785`). Masking it to three bits
                // (`angle & 0x07`) collapsed every 16-direction rotation onto the first
                // eight frames — a projectile fired south (angle 8) was drawn pointing
                // north, i.e. "missiles fly backwards". `Attack` divides by two
                // (`unitinfo.cpp:2730`) and expects the same unmasked value.
                particle.angle = angle;
                particle.target_grid = fire_on;
                particle.parent_unit = Some(unit.id);
                particle.live_attack = unit.live_attack;
                particle.orders = UnitOrder::Move;
                particle.state = UnitOrderState::Init;
                state.write_unit(particle_id, particle);
            }

            unit.live_attack = 0;
        }

        state.add_to_delayed_reaction_list(unit.id);
    }

    unit.ammo = unit.ammo.wrapping_sub(1);

    if state.real_time {
        if unit.shots > unit.ammo {
            unit.shots = unit.ammo;
        }
    } else {
        unit.shots = unit.shots.wrapping_sub(1);

        if unit.base_values.get_attribute(ATTRIB_MOVE_AND_FIRE) == 0 {
            update_info_display(unit);
        }
    }

    unit.state = UnitOrderState::FireInProgress;
}

/// `UnitInfo::ProgressFire` (`unitinfo.cpp:4788`).
///
/// Returns `true` when the recoil has ended and damage is due (at that moment
/// C++ calls `Attack(fire_on)`); `false` — the animation is still running.
pub(crate) fn progress_fire(state: &mut GameState, unit: &mut UnitInfo) -> bool {
    unit.firing_recoil_frames = unit.firing_recoil_frames.wrapping_sub(1);

    if unit.firing_recoil_frames != 0 {
        return false;
    }

    unit_order::restore_orders(unit);

    if unit.flags & FIRES_MISSILES == 0 {
        state.end_attack(unit.id);
        unit.live_attack = 0;
        state.add_to_delayed_reaction_list(unit.id);
        return true;
    }

    false
}

/// `UnitInfo::AimAtTarget` (`unitinfo.cpp:5207`).
///
/// Rotates the hull/turret one step toward `fire_on`; `true` when the angle
/// matches (the order moves to `READY_TO_FIRE`).
pub(crate) fn aim_at_target(state: &GameState, unit: &mut UnitInfo, fire_on: Point) -> bool {
    let unit_angle = if unit.flags & TURRET_SPRITE != 0 {
        i32::from(unit.turret_angle)
    } else {
        i32::from(unit.angle)
    };

    let distance_x = i32::from(fire_on.x) - i32::from(unit.grid.x);
    let distance_y = i32::from(fire_on.y) - i32::from(unit.grid.y);
    let target_angle = get_target_angle(distance_x, distance_y);

    if unit_angle == target_angle {
        unit.state = UnitOrderState::ReadyToFire;

        // C++ `SpotByTeam` for teams whose cell is revealed in the heat map
        // (`HeatMap::GetComplete`): scan coverage — P6.
        for team_index in 0..PLAYER_TEAM_COUNT {
            let team = TeamId(team_index as u8);
            if unit.team != team
                && state.teams[team_index].team_type != TeamKind::None
                && state.ai_heat_map_complete(team, i32::from(unit.grid.x), i32::from(unit.grid.y))
                    > 0
            {
                unit.spot_by_team(team);
            }
        }

        true
    } else {
        let direction = if ((target_angle - unit_angle + 8) & 0x07) > 4 {
            -1
        } else {
            1
        };

        let angle = ((unit_angle + direction) & 0x07) as u8;

        if unit.flags & TURRET_SPRITE != 0 {
            unit.turret_angle = angle;
        } else {
            unit.angle = angle;
        }

        false
    }
}
