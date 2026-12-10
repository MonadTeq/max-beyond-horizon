//! Firing frames: the shot flash of `UnitInfo::PrepareFire`/`ProgressFire`.
//!
//! Split from `frames` under HR-2.2; behaviour-neutral.

use super::*;

/// Whether the shot flash (recoil) is active.
///
/// C++ `UnitInfo::PrepareFire` (`unitinfo.cpp:4709`) sets
/// `firing_recoil_frames` (3; ×5 for `ANTIAIR`, ×2 for `SP_FLAK`/`FASTBOAT`;
/// 8 for `COMMANDO`/`INFANTRY`) and draws the firing frame; each
/// `UnitInfo::ProgressFire` (`:4824`) decrements the counter and at zero returns
/// the normal frame. The counter is a state field, so the flash is deterministic and
/// part of the snapshot/CRC.
///
/// Both functions are reached only from `UnitsManager_ProcessOrderFire`
/// (`units_manager.cpp:2781-2812`), i.e. while the unit is in the fire sequence:
/// `orders == ORDER_FIRE` and `state == ORDER_STATE_FIRE_IN_PROGRESS`. Outside it the
/// C++ renderer draws the stored `image_index`/`turret_image_index` and never looks at
/// the counter. The V70 save, however, carries a single `recoil_delay` byte that
/// `UnitInfo::FileLoad` (`unitinfo.cpp:2461-2473`) restores straight into
/// `firing_recoil_frames`; the scenario mission files hold arbitrary non-zero values
/// there (1…255) for units outside the fire sequence. Deriving the frame from the
/// counter alone — the port does not draw the saved `image_index` — painted the shot
/// flash over those units from the first frame of a mission. The order/state gate is
/// what keeps the flash inside the actual firing sequence, exactly as in C++.
pub fn firing_frame_active(unit: &max_core::unit::UnitInfo) -> bool {
    unit.orders == UnitOrder::Fire
        && unit.state == UnitOrderState::FireInProgress
        && unit.firing_recoil_frames > 0
        && unit.flags & unit_flags::HAS_FIRING_SPRITE != 0
}

/// The **body** frame during recoil (`UnitInfo::PrepareFire`).
///
/// * `COMMANDO`/`INFANTRY` — the special 8-frame C++ queue: `DrawSpriteFrame(
///   unit_angle + 104)`, then every `ProgressFire` — `image_index + 8`
///   (unitinfo.cpp:4732-4742/4831-4832), i.e. the frame
///   `104 + angle + 8 × (8 — firing_recoil_frames)`;
/// * other units without a turret (`flags & TURRET_SPRITE == 0`) —
///   `DrawSpriteFrame(unit_angle + firing_image_base)`;
/// * units with a turret keep the body unchanged (C++ draws only the turret).
///
/// `None` — the body is drawn with the normal frame ([`unit_frame_index_with_animation`]).
pub fn firing_body_frame_index(
    info: &max_assets::sprite::FrameInfo,
    unit: &max_core::unit::UnitInfo,
    body_angle: u8,
) -> Option<usize> {
    if !firing_frame_active(unit) {
        return None;
    }

    let angle = usize::from(body_angle % 8);

    if matches!(unit.unit_type, UnitType::Infiltrator | UnitType::Infantry) {
        // `unit_angle + 104`, then +8 for each recoil tick (8 → 0).
        let step = 8usize.saturating_sub(usize::from(unit.firing_recoil_frames));
        return Some(104 + angle + 8 * step);
    }

    if unit.flags & unit_flags::TURRET_SPRITE != 0 {
        return None;
    }

    if info.firing_image_count == 0 {
        return None;
    }

    Some(usize::from(info.firing_image_base) + angle)
}

/// **Turret** frame during recoil (`UnitInfo::PrepareFire`/`ProgressFire`).
///
/// C++ `DrawSpriteTurretFrame(turret_angle + firing_image_base)`, and for
/// `ANTIAIR`/`SP_FLAK`/`FASTBOAT` each `ProgressFire` additionally
/// toggles `turret_image_index ± 8` (`unitinfo.cpp:4828-4830`), so the
/// flash alternates with the normal turret frame. The sign of the first toggle
/// depends on the parity of the initial counter (15 for `ANTIAIR`, 6 for
/// `SP_FLAK`/`FASTBOAT`) — here it is computed from `firing_recoil_frames`.
///
/// `None` — the unit has no turret/firing frames, the turret is drawn with the normal frame.
pub fn firing_turret_frame_index(
    info: &max_assets::sprite::FrameInfo,
    unit: &max_core::unit::UnitInfo,
) -> Option<usize> {
    if !firing_frame_active(unit) || unit.flags & unit_flags::TURRET_SPRITE == 0 {
        return None;
    }

    if info.firing_image_count == 0 {
        return None;
    }

    let base = i32::from(info.firing_image_base);
    let angle = i32::from(unit.turret_angle % 8);
    let recoil = i32::from(unit.firing_recoil_frames);

    let special = matches!(
        unit.unit_type,
        UnitType::AntiAir | UnitType::MobileAntiAir | UnitType::Escort
    );

    let shift = if special {
        // Initial `PrepareFire` counter: 3 × 5 for ANTIAIR, 3 × 2 for the others.
        let initial = if unit.unit_type == UnitType::AntiAir {
            15
        } else {
            6
        };

        if initial % 2 == 1 {
            // ANTIAIR: 15 → 14 (even) toggles to firing+8.
            if recoil % 2 == 0 {
                8
            } else {
                0
            }
        } else if recoil % 2 == 0 {
            0
        } else {
            -8
        }
    } else {
        0
    };

    let index = base + angle + shift;

    (index >= 0).then_some(index as usize)
}
