//! Stat row drawing: rows, icons, cover and the panel stats block.
//!
//! Split from `panels` under HR-2.2; behaviour-neutral.

use super::*;

/// One drawn row (`GameManager_DrawInfoDisplayRow`): the `current/base` value
/// in the threshold color, the label `0xA2` and the pip icons after the 75 px
/// label area, font `GNW_TEXT_FONT_2`.
pub(crate) fn draw_stat_row(
    frame: &mut RgbaBuffer,
    row: PixelRect,
    stat: &StatRow,
    palette: &UiPalette,
    icons: &StatIcons,
) {
    let font = GnwFontId::Font2.font();
    let value_rect = PixelRect::new(row.ulx, row.uly, 45, row.height);

    draw_centered(
        frame,
        value_rect,
        font,
        &stat.text(),
        palette.rgba(stat.color()),
    );
    draw_text_gnw(
        frame,
        row.ulx + 45,
        row.uly + ((row.height + 1) - font.height()).max(0) / 2,
        font,
        stat.label.caption(),
        palette.rgba(TEXT),
    );
    draw_stat_row_icons(frame, row, stat, palette, icons);
}

/// One of the four rows of a `ReportStats` block — `ReportStats_DrawRowEx`
/// (`reportstats.cpp:196-211`): the block height is split into quarters and every
/// row is inset by one pixel (`uly + 1` … `lry - 1`).
pub fn stat_row_rect(bounds: PixelRect, row_id: usize) -> PixelRect {
    let height = bounds.height;
    let row_id = row_id as i32;

    PixelRect::from_corners(
        bounds.ulx,
        (height * row_id) / 4 + bounds.uly + 1,
        bounds.lrx(),
        (height * (row_id + 1)) / 4 + bounds.uly - 1,
    )
}

/// The four [`StatRow`]s of [`report_rows_for`] drawn as a `ReportStats` block —
/// `ReportStats_Draw` (`reportstats.cpp:508-612`) over `ReportStats_DrawRowEx`:
/// rows the oracle does not draw stay empty (the window background shows through).
///
/// Returns the number of rows drawn.
pub fn draw_stat_rows(
    frame: &mut RgbaBuffer,
    bounds: PixelRect,
    rows: &[Option<StatRow>; 4],
    palette: &UiPalette,
    icons: &StatIcons,
) -> u32 {
    let mut drawn = 0;

    for (row_id, row) in rows.iter().enumerate() {
        if let Some(row) = row {
            draw_stat_row(frame, stat_row_rect(bounds, row_id), row, palette, icons);
            drawn += 1;
        }
    }

    drawn
}

/// `GameManager_DrawInfoDisplayRowIcons` (`game_manager.cpp:7290-7367`): `base`
/// scaled pips starting at 75 px, `current` of them in the "full" image and the rest
/// in the "empty" one (C++ `icon + 1`), five icons per column block.
///
/// The visible pip size is picked by the remaining width (`factor`), the scale of the
/// row (`factor` of the C++ call, e.g. 4 for hits) caps the number of pips at
/// 25 (`20` for fuel/gold).
pub(crate) fn draw_stat_row_icons(
    frame: &mut RgbaBuffer,
    row: PixelRect,
    stat: &StatRow,
    palette: &UiPalette,
    icons: &StatIcons,
) {
    let mut factor = stat.factor.max(1);
    let base = stat.base.max(0);
    let current = stat.current.clamp(0, base);

    // `size = (icon == SI_FUEL || icon == SI_GOLD) ? 20 : 25;`
    let size = match stat.icon {
        StatIcon::Fuel | StatIcon::Gold => 20,
        _ => 25,
    };

    if (factor + base - 1) / factor > size {
        factor = (size + base - 1) / size;
    }

    let current_scaled = (factor + current - 1) / factor;
    let base_scaled = (factor + base - 1) / factor;

    // Hits change colour with the value (`SI_HITSR`/`SI_HITSY`).
    let (normal, empty) = stat.icon.names();
    let (normal, empty) = if stat.icon == StatIcon::Hits {
        match stat.color() {
            RED => ("SI_HITSR", "EI_HITSR"),
            YELLOW => ("SI_HITSY", "EI_HITSY"),
            _ => (normal, empty),
        }
    } else {
        (normal, empty)
    };

    let Some((full, used)) = icons.pair(normal, empty) else {
        return;
    };

    let height = row.height;
    let icon_width = full.width as i32;
    let icon_height = full.height as i32;
    let mut width = row.width - 75;

    // `if (base_value > 5) height = (18 - image->height) / 4; else 0;`
    let height_offset = if base_scaled > 5 {
        ((height - 1) - icon_height) / 4
    } else {
        0
    };
    let origin_y = row.uly + (((height - 1) - height_offset * 4) - icon_height) / 2;
    let origin_x = row.ulx + 75;

    // `base_value_scaled = (base_value + 4) / 5` — the number of icon columns.
    let blocks = (base_scaled + 4) / 5;
    let diff = base_scaled - (blocks - 1) * 5;
    width -= icon_width * blocks;

    let width_offset = blocks * 4 - (5 - diff);
    let (pip_width, pip_offset) = if width_offset != 0 {
        if width >= width_offset {
            ((width / width_offset).min(icon_width), 0)
        } else {
            (
                1,
                (blocks + (width_offset - width) - 2) / (blocks - 1).max(1),
            )
        }
    } else {
        (icon_width, 0)
    };

    let pitch = icon_width + pip_width * 4 - pip_offset;

    // C++ `GameManager_DrawInfoDisplayRowIcons` (`game_manager.cpp:7304-7310`):
    // `if (current_value) image = icon; else image = icon + 1;` — a row with
    // nothing left is drawn entirely with the **empty** (`EI_*`, contour) pips,
    // and the switch to `icon + 1` happens after the filled ones
    // (`:7360-7365`). The empty part is what is spent/unfilled, so the full/empty
    // direction must not be inverted.
    let mut image = if current_scaled > 0 { full } else { used };
    let mut remaining = current_scaled;
    for index in 0..base_scaled {
        let icon_index = index % 5;
        let px = origin_x + pitch * (index / 5) + pip_width * icon_index;
        let py = origin_y + icon_index * height_offset;

        blit_icon(frame, palette, image, px, py);

        remaining -= 1;

        if remaining == 0 {
            image = used;
        }
    }
}

/// One `ReportStats_DrawRow` (`reportstats.cpp:213-284`) — the statistics line of a
/// repair-shop slot (and of a report row).
///
/// The oracle splits the row into three columns: the `current/base` value centered
/// in the first 45 px (colour by the ratio, the hits icon recoloured to
/// yellow/red), the label at `45..75` in `0xA2` and the pips from 75 px. The value
/// is only **horizontally** centered (`Text_TextBox(..., color, true)`), so it
/// starts at the top edge of the row — unlike the panel rows of
/// [`draw_stat_row`], which are vertically centered. A `drawline` row paints the
/// `0x3C` rule one pixel below the row (`:230-232`).
///
/// `stat.base == 0` draws nothing but the rule (`if (base_value)`, `:234`).
pub fn draw_report_stat_row(
    frame: &mut RgbaBuffer,
    bounds: PixelRect,
    stat: &StatRow,
    drawline: bool,
    palette: &UiPalette,
    icons: &StatIcons,
) -> u32 {
    let mut painted = 0;

    if drawline {
        let y = bounds.uly + bounds.height;

        for x in bounds.ulx..bounds.lrx() {
            if frame.set(x, y, palette.rgba(0x3C)) {
                painted += 1;
            }
        }
    }

    if stat.base <= 0 {
        return painted;
    }

    let font = GnwFontId::Font2.font();
    let current = stat.current.min(stat.base);
    let value = format!("{current}/{}", stat.base);
    let width = font.text_width(&value) + 1;
    let x = bounds.ulx + (45 - width).max(0) / 2;

    painted += draw_text_gnw(
        frame,
        x,
        bounds.uly,
        font,
        &value,
        palette.rgba(stat.color()),
    )
    .max(0) as u32;

    painted += draw_text_gnw(
        frame,
        bounds.ulx + 45,
        bounds.uly,
        font,
        stat.label.caption(),
        palette.rgba(TEXT),
    )
    .max(0) as u32;

    draw_stat_row_icons(frame, bounds, stat, palette, icons);

    painted
}

/// Transparent blit of a row pip (`UnitStats_DrawImage`, `unitstats.cpp:82`).
pub(crate) fn blit_icon(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    image: &SimpleImage,
    ulx: i32,
    uly: i32,
) {
    for y in 0..image.height as u32 {
        for x in 0..image.width as u32 {
            let Some(index) = image.pixel(x, y) else {
                continue;
            };

            if index == image.transparent {
                continue;
            }

            frame.set(ulx + x as i32, uly + y as i32, palette.rgba(index));
        }
    }
}

/// The two cover halves of the left panel at `offset` pixels —
/// `MenuLandingSequence::AnimateStep` (`menulandingsequence.cpp:99-110`).
///
/// `OpenPanel`/`ClosePanel` blit `PANELTOP` at `(ulx, uly - offset)` and
/// `PANELBTM` at `(ulx, uly + offset)` with the window palette (`:100-101`):
/// the top half travels **up**, the bottom half **down**, so the plates slide
/// apart from the middle of the panel. The blit is clipped by the main window
/// (`WindowManager_DecodeSimpleImage` writes only the rows `uly >= 0` and stops
/// at the window height, `window_manager.cpp:800-816`), which is the frame here.
///
/// The plates are an in-game 1:1 layer: the HD presentation never substitutes the
/// interface pictures of a match frame (`App::composite_foreground`), so the
/// `record_simple` capture of [`crate::menu::blit_simple`] has nothing to feed.
pub fn draw_panel_cover(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    top: &SimpleImage,
    bottom: &SimpleImage,
    offset: i32,
) -> u32 {
    // The anchor correction (`ulx -= image->ulx`) is part of the oracle's blit;
    // both plates carry `(0,0)`, so this only guards a rescaled resource.
    let mut painted = crate::menu::blit_simple_anchored(frame, palette, top, 0, -offset, true);

    painted += crate::menu::blit_simple_anchored(
        frame,
        palette,
        bottom,
        0,
        layout::SIDE_PANEL_TOP_HEIGHT + offset,
        true,
    );

    painted
}

/// Four statistics lines of the selected unit ([`rows_for`]).
///
/// Rows that C++ does not draw remain the window background — [``None``].
///
/// The panel is drawn only for a unit visible to the player team:
/// `GameManager_UpdateInfoDisplay` (`game_manager.cpp:7668`) opens with
/// `if (unit->IsVisibleToTeam(GameManager_PlayerTeam) || GameManager_MaxSpy)`.
/// The debug `MaxSpy` mode is not ported, so a foreign unit that left the
/// player's scan loses the panel (the own team always sees its units,
/// `UnitInfo::InitStealthStatus`).
pub(crate) fn draw_stats(
    frame: &mut RgbaBuffer,
    state: StateRef<'_>,
    selected: Option<&UnitInfo>,
    palette: &UiPalette,
    icons: &StatIcons,
    display_speed: Option<u16>,
) -> u32 {
    let Some(unit) = selected else {
        return 0;
    };

    if !unit.is_visible_to_team(state.player_team()) {
        return 0;
    }

    let rows = rows_for_with_speed(state, unit, state.player_team(), display_speed);
    let rects = [
        layout::STAT_ROW_1,
        layout::STAT_ROW_2,
        layout::STAT_ROW_3,
        layout::STAT_ROW_4,
    ];

    for (rect, row) in rects.iter().zip(rows.iter()) {
        if let Some(row) = row {
            draw_stat_row(frame, *rect, row, palette, icons);
        }
    }

    (layout::STAT_WINDOW.width * layout::STAT_WINDOW.height) as u32
}
