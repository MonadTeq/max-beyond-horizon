//! Attack-power bar: segment evaluation and the cursor overlay.
//!
//! Split from `cursor` under HR-2.2; behaviour-neutral.

use super::*;

/// Expected damage of one shot — the two segments of the attack-power bar.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AttackPower {
    /// Remaining hits after the shot, in bar pixels (palette index 2).
    pub remaining: u32,
    /// Hits the shot takes, in bar pixels (palette index 1).
    pub damage: u32,
}

/// The bar painted into the cursor's indexed data.
///
/// Both oracle functions share the geometry — a 37×5 `COLOR_BLACK` frame and a
/// 35×3 interior at `(ulx - 18, uly + 15)`; only the interior differs:
///
/// * [`CursorBar::AttackPower`] — `Cursor_DrawAttackPowerCursorHelper`
///   (`cursor.cpp:202-240`), two segments (index 2 — hits left, index 1 — damage);
/// * [`CursorBar::StealthChance`] — `Cursor_DrawStealthActionChanceCursor`
///   (`cursor.cpp:533-552`), one index-1 segment of `chance * 35 / 100` px.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorBar {
    /// The damage preview of the attack cursor (`CURSOR_ENEMY`/`CURSOR_FAR_TARGET`).
    AttackPower(AttackPower),
    /// The capture/disable success chance (`0..90`) of the steal/disable cursor.
    StealthChance(u32),
}

impl CursorBar {
    /// Widths of the two interior segments in bar pixels: index 2, then index 1.
    fn segments(self) -> (u32, u32) {
        match self {
            Self::AttackPower(power) => (power.remaining, power.damage),
            Self::StealthChance(chance) => (0, stealth_chance_pixels(chance)),
        }
    }

    /// Signature of the bar for the SDL cursor cache: the edited image depends on
    /// it even when the cursor id and its frame do not
    /// (`Cursor_RegenerateHardwareCursor`, `cursor.cpp:486-518`).
    pub fn cache_key(self) -> u32 {
        match self {
            Self::AttackPower(power) => {
                1 | ((power.remaining & 0x3F) << 1) | ((power.damage & 0x3F) << 7)
            }
            Self::StealthChance(chance) => 2 | ((chance & 0x7F) << 2),
        }
    }
}

/// `int32_t chance = experience_level * 35 / 100` (`cursor.cpp:538`): the filled
/// width of the single-segment stealth-chance bar, in bar pixels.
pub fn stealth_chance_pixels(chance: u32) -> u32 {
    (chance.saturating_mul(ATTACK_POWER_BAR_WIDTH) / 100).min(ATTACK_POWER_BAR_WIDTH)
}

/// `Cursor_DrawAttackPowerCursorHelper` (`cursor.cpp:202-237`) without the blit:
/// the widths of the "remaining" and "damage" segments of the 35 px bar.
///
/// C++:
/// ```text
/// if (attacker_damage > target_current_hits) attacker_damage = target_current_hits;
/// target_current_hits -= attacker_damage;
/// attacker_damage = (attacker_damage + target_current_hits) * 35 / target_base_hits;
/// target_current_hits = target_current_hits * 35 / target_base_hits;
/// attacker_damage -= target_current_hits;
/// ```
/// `None` — the target has no `ATTRIB_HITS`: C++ clears the bar area instead of
/// drawing segments.
pub fn attack_power_segments(
    current_hits: i32,
    attack_damage: i32,
    base_hits: i32,
) -> Option<AttackPower> {
    if base_hits <= 0 {
        return None;
    }

    let mut damage = attack_damage.max(0);
    let mut remaining = current_hits.max(0);

    if damage > remaining {
        damage = remaining;
    }

    remaining -= damage;

    let mut bar_damage = (damage + remaining) * ATTACK_POWER_BAR_WIDTH as i32 / base_hits;
    let bar_remaining = remaining * ATTACK_POWER_BAR_WIDTH as i32 / base_hits;
    bar_damage -= bar_remaining;

    Some(AttackPower {
        remaining: bar_remaining.max(0) as u32,
        damage: bar_damage.max(0) as u32,
    })
}

/// `Cursor_DrawAttackPowerCursor` (`cursor.cpp:520-531`): the damage preview of
/// `selected` against `target` (`UnitsManager_GetAttackDamage(selected, target, 0)`).
pub fn attack_power(selected: &UnitInfo, target: &UnitInfo) -> Option<AttackPower> {
    attack_power_segments(
        i32::from(target.hits),
        max_core::combat::get_attack_damage(selected, target, 0),
        target
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_HITS),
    )
}

/// The bar for the unit under the cursor — `GameManager_GetMilitaryCursor`
/// (`game_manager.cpp:6150-6220`) calls `Cursor_DrawAttackPowerCursor` with the
/// `Access_GetAttackTarget` result whenever the military cursor is
/// `CURSOR_ENEMY`/`CURSOR_FAR_TARGET`.
pub fn attack_power_under_cursor<D: max_core::universe::Dispatcher>(
    app: &crate::App<D>,
    grid: Point,
) -> Option<AttackPower> {
    let state = app.state_ref();
    let selected = state.unit(app.hud().selected?)?;
    let target = state.get_attack_target(selected, grid, false)?;

    attack_power(selected, state.unit(target)?)
}

/// `Cursor_DrawAttackPowerCursorHelper`/`Cursor_DrawStealthActionChanceCursor`
/// drawing part: the 37×5 black frame and the 35×3 interior at
/// `(ulx - 18, uly + 15)` of the cursor.
///
/// The colors are palette **indices** of the system (`FRAMEPIC`) palette, exactly
/// as C++ writes them into the cursor's indexed data: `COLOR_BLACK` (0) for the
/// frame, `2` for the remaining hits, `1` for the damage/the stealth chance and
/// the cursor's own transparent index for the untouched rest.
pub(crate) fn draw_cursor_bar(
    indices: &mut [u8],
    width: i32,
    height: i32,
    hot_x: i32,
    hot_y: i32,
    transparent: u8,
    bar: CursorBar,
) {
    if width <= 0 || height <= 0 {
        return;
    }

    let lrx = hot_x - 18;
    let lry = hot_y + 15;

    let mut put = |x: i32, y: i32, index: u8| {
        if x < 0 || y < 0 || x >= width || y >= height {
            return;
        }

        let offset = y as usize * width as usize + x as usize;

        if let Some(pixel) = indices.get_mut(offset) {
            *pixel = index;
        }
    };

    // `draw_box(data, cursor->width, 0, 0, 36, 4, COLOR_BLACK)` — the frame is
    // inclusive: 37 pixels wide, 5 rows tall.
    for x in 0..=36 {
        put(lrx + x, lry, 0);
        put(lrx + x, lry + 4, 0);
    }

    for y in 0..=4 {
        put(lrx, lry + y, 0);
        put(lrx + 36, lry + y, 0);
    }

    let (remaining, damage) = bar.segments();
    let remaining = remaining.min(ATTACK_POWER_BAR_WIDTH);
    let damage = damage.min(ATTACK_POWER_BAR_WIDTH.saturating_sub(remaining));

    for row in 1..=3 {
        for column in 0..ATTACK_POWER_BAR_WIDTH {
            let index = if column < remaining {
                2
            } else if column < remaining + damage {
                1
            } else {
                transparent
            };

            put(lrx + 1 + column as i32, lry + row, index);
        }
    }
}

/// [`cursor_image`] plus the bar of the cursor (`Cursor_DrawAttackPowerCursor`,
/// `cursor.cpp:520`, and `Cursor_DrawStealthActionChanceCursor`, `:533`).
///
/// `bar` is painted into the **indexed** frame before the palette lookup, so the
/// bar uses the same system-palette colors as the original (indices 0/1/2) and the
/// result is interchangeable with a plain [`cursor_image`] when `bar` is `None`.
pub fn cursor_image_with_bar(
    cursors: &CursorSet,
    palette: &PaletteRgba,
    id: CursorId,
    frame: usize,
    bar: Option<CursorBar>,
) -> Option<CursorImage> {
    let cursor = cursors.get(id.index())?;
    let pixels = cursor.frame(frame)?;
    let mut indices = pixels.to_vec();

    if let Some(bar) = bar {
        draw_cursor_bar(
            &mut indices,
            cursor.width,
            cursor.height,
            cursor.hot_x,
            cursor.hot_y,
            cursor.transparent,
            bar,
        );
    }

    let width = cursor.width as u32;
    let height = cursor.height as u32;
    let mut rgba = vec![0u8; width as usize * height as usize * 4];

    for (index, &color_index) in indices.iter().enumerate() {
        let offset = index * 4;

        if color_index == cursor.transparent {
            rgba[offset + 3] = 0;
            continue;
        }

        let [r, g, b, _] = palette[usize::from(color_index)];

        rgba[offset] = r;
        rgba[offset + 1] = g;
        rgba[offset + 2] = b;
        rgba[offset + 3] = 255;
    }

    Some(CursorImage {
        width,
        height,
        hot_x: cursor.hot_x,
        hot_y: cursor.hot_y,
        rgba,
    })
}

/// [`cursor_image_with_bar`] with the attack-power preview of
/// `Cursor_DrawAttackPowerCursor` (`cursor.cpp:520`).
pub fn cursor_image_with_attack_power(
    cursors: &CursorSet,
    palette: &PaletteRgba,
    id: CursorId,
    frame: usize,
    power: Option<AttackPower>,
) -> Option<CursorImage> {
    cursor_image_with_bar(
        cursors,
        palette,
        id,
        frame,
        power.map(CursorBar::AttackPower),
    )
}
