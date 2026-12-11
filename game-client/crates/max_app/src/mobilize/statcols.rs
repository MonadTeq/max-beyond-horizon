//! Stat columns and drawing primitives of the mobilization window.
//!
//! Split from `mobilize` under HR-2.2; behaviour-neutral.

use super::*;

/// Team color (the team-slot recolor LUT).
pub(crate) fn team_lut(team: TeamId) -> ColorLut {
    ColorLut::for_team(
        TeamColors::ALL
            .get(team.0 as usize)
            .copied()
            .unwrap_or(TeamColors::Derelict),
    )
}

/// `Cargo_GetRawConsumptionRate(Builder_GetBuilderType(team, unit), 1)` —
/// rate of the `Cost` row (`UnitStats_DrawCost`); see [`Mobilization::build_rate`].
pub(crate) fn build_rate_for(unit: UnitType) -> i32 {
    builder_type(unit).map_or(0, |builder| cargo_raw_consumption_rate(builder, 1))
}

/// Vertical coordinate of single-line text centered in the rectangle
/// (`Text_TextBox`: `((height + 1) - font_height) / 2`).
pub(crate) fn center_y(rect: PixelRect, font: &max_render::text::GnwFont) -> i32 {
    rect.uly + ((rect.height + 1) - font.height()).max(0) / 2
}

/// Horizontal line (C++ `draw_line`).
pub(crate) fn draw_hline(frame: &mut RgbaBuffer, color: Rgba, x1: i32, x2: i32, y: i32) {
    for x in x1..=x2 {
        frame.set(x, y, color);
    }
}

/// Text right-aligned to `right` (`ReportStats_DrawText`).
pub(crate) fn draw_text_right(
    frame: &mut RgbaBuffer,
    right: i32,
    y: i32,
    font: &max_render::text::GnwFont,
    text: &str,
    color: Rgba,
) -> u32 {
    let width = font.text_width(text);
    draw_text_gnw(frame, right - width, y, font, text, color).max(0) as u32
}

/// Clips a string by width like `Text_Blit` (`swidth`): the glyph is drawn while
/// its end has not crossed the boundary.
pub(crate) fn clip_gnw_text<'a>(text: &'a str, max_width: i32, font: &GnwFont) -> &'a str {
    let mut width = 0;

    for (index, character) in text.char_indices() {
        width += font.char_width(character);

        if width > max_width {
            return &text[..index];
        }
    }

    text
}

/// `ReportStats_DrawNumber`: `> 1e6` → `%.1fM`, `> 1000` → `%.1fk`, otherwise
/// an integer (`%lld`).
pub(crate) fn report_stats_number(value: i32) -> String {
    let number = i64::from(value);

    if number > 1_000_000 {
        format!("{:.1}M", number as f64 / 1_000_000.0)
    } else if number > 1_000 {
        format!("{:.1}k", number as f64 / 1_000.0)
    } else {
        number.to_string()
    }
}

/// Unit description over the portrait.
///
/// `Text_TextBox(unit_portrait_window.buffer, dialog_window.width, description,
/// 16, 17, <width>, 230, GNW_TEXT_OUTLINE | 0xA2, false, false)`:
/// font 5, line spacing `Text_GetHeight + 1` (outline), a black copy at
/// `(x+1, y+1)` (`Text_BlitTTF` + `GNW_TEXT_OUTLINE`).
///
/// `rect` is the text box: the `CargoMenu` passes [`DESCRIPTION`]
/// (16, 17 of the portrait window, 280×230), the `BuildMenu` its own
/// `(16, 17, 290, 230)` (`buildmenu.cpp:541`).
pub(crate) fn draw_description(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    unit: UnitType,
    rect: PixelRect,
) -> u32 {
    let text = cargo_unit_data::unit_description(unit);

    if text.is_empty() {
        return 0;
    }

    let font = GnwFontId::Font5.font();
    let color = palette.rgba(STAT_COLOR_LABEL);
    let outline = palette.rgba(STAT_COLOR_OUTLINE);
    let line_height = font.height() + 1;
    let max_rows = (rect.height / line_height).max(0) as usize;
    let lines = wrap_gnw_text(text, rect.width);
    let mut painted = 0;

    for (row, line) in lines.iter().take(max_rows).enumerate() {
        let y = rect.uly + row as i32 * line_height;

        painted += draw_text_gnw(frame, rect.ulx + 1, y + 1, font, line, outline).max(0) as u32;
        painted += draw_text_gnw(frame, rect.ulx, y, font, line, color).max(0) as u32;
    }

    painted
}

/// Statistics table (`UnitStats_DrawStats`): rows of 19 px, the number to the right
/// from x=24, the label from x=28 (clip 49 px), the pips from x=76, the red line under the row.
pub(crate) fn draw_stats(
    frame: &mut RgbaBuffer,
    cargo: &CargoMenuAssets,
    palette: &UiPalette,
    rows: &[StatRow],
) -> u32 {
    let font = GnwFontId::Font5.font();
    let number_color = palette.rgba(STAT_COLOR_NUMBER);
    let label_color = palette.rgba(STAT_COLOR_LABEL);
    let line_color = palette.rgba(STAT_COLOR_LINE);
    let mut painted = 0;

    for row in rows {
        // `UnitStats_DrawText`: `((19 - Text_GetHeight()) / 2)`.
        let text_y = row.y + (STAT_ROW - font.height()).max(0) / 2;

        if let Some(value) = row.value {
            let text = report_stats_number(value);
            painted += draw_text_right(frame, STATS.ulx + 24, text_y, font, &text, number_color);
        }

        let label = clip_gnw_text(row.label, STAT_LABEL_WIDTH, font);
        painted +=
            draw_text_gnw(frame, STATS.ulx + 28, text_y, font, label, label_color).max(0) as u32;

        // `draw_line(buffer, sw, 2, 18, line_length - 2, 18, COLOR_RED)`.
        if row.separator {
            draw_hline(
                frame,
                line_color,
                STATS.ulx + 2,
                STATS.ulx + STATS.width - 2,
                row.y + 18,
            );
        }

        let mut offset = STAT_ICON_X;
        for icons in &row.icons {
            offset += draw_stat_icons(
                frame,
                palette,
                cargo,
                STATS.ulx + offset,
                row.y,
                STATS.width - offset,
                icons,
            );
        }
    }

    painted
}

/// One pips group — `UnitStats_DrawIcons`: the step scale fits the width, the upgrade
/// delta (`original - current`) is drawn with empty icons after the red line.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_stat_icons(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    cargo: &CargoMenuAssets,
    base_x: i32,
    row_y: i32,
    max_width: i32,
    icons: &StatIcon,
) -> i32 {
    let Some(normal) = cargo.stat_icon(icons.resource) else {
        return 0;
    };
    let empty = cargo.stat_icon(icons.empty_resource).unwrap_or(normal);

    // `original -= current` — the upgrade delta (may be negative).
    let original = icons.original - icons.current;
    let mut max_width = max_width;

    if original != 0 {
        max_width -= 5;
    }

    let image_width = i32::from(normal.width);
    let image_height = i32::from(normal.height);
    let row_step = if icons.current >= 6 {
        (18 - image_height) / 4
    } else {
        0
    };
    // `address = &buffer[(((18 - (height * 4)) - image_height) / 2) * sw]`.
    let top = row_y + ((18 - row_step * 4) - image_height) / 2;

    let current_scaled = (icons.current + 4) / 5;
    let current_offset = icons.current - (current_scaled - 1) * 5;
    let original_scaled = (original + 4) / 5;
    let original_offset = original - (original_scaled - 1) * 5;
    let mut full_scaled = current_scaled + original_scaled;

    max_width -= image_width * full_scaled;

    // `var_2C` — the total width of the steps that would remain at the full
    // icon scale.
    let mut full_step_width = full_scaled * 4 - (5 - current_offset);

    if original_scaled != 0 {
        full_step_width -= 5 - original_offset;
    }

    let (spacing, shrink) = if full_step_width != 0 {
        if max_width < full_step_width {
            if original_scaled != 0 {
                full_scaled -= 1;
            }

            let denominator = full_scaled - 1;
            let shrink = if denominator > 0 {
                (full_scaled + (full_step_width - max_width) - 2) / denominator
            } else {
                0
            };

            (1, shrink.max(0))
        } else {
            ((max_width / full_step_width).min(image_width), 0)
        }
    } else {
        (image_width, 0)
    };

    let stride = spacing * 4 + image_width - shrink;
    let mut advance = draw_stat_pips(
        frame,
        palette,
        base_x,
        top,
        normal,
        icons.current,
        spacing,
        stride,
        row_step,
    );

    if original != 0 {
        // `draw_line(&buffer[var_24 + 2], sw, 0, 2, 0, 16, COLOR_RED)` —
        // a vertical line over the full row height.
        let x = base_x + advance + 2;

        for y in (row_y + 2)..=(row_y + 16) {
            frame.set(x, y, palette.rgba(STAT_COLOR_LINE));
        }

        advance += 5;
        advance += draw_stat_pips(
            frame,
            palette,
            base_x + advance,
            top,
            empty,
            original,
            spacing,
            stride,
            row_step,
        );
    }

    advance
}

/// `UnitStats_DrawIcon`: up to `count` icons in blocks of 5, with the shift
/// `reminder * row_step` vertically.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_stat_pips(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    base_x: i32,
    base_y: i32,
    image: &SimpleImage,
    count: i32,
    spacing: i32,
    stride: i32,
    row_step: i32,
) -> i32 {
    let mut offset = 0;

    for index in 0..count.max(0) {
        let reminder = index % 5;
        offset = stride * (index / 5) + spacing * reminder;

        draw_stat_image(
            frame,
            palette,
            image,
            base_x + offset,
            base_y + reminder * row_step,
        );
    }

    i32::from(image.width) + offset
}

/// `UnitStats_DrawImage`: copies `SimpleImage` pixels, skipping the
/// transparent index (the first pixel of the resource).
pub(crate) fn draw_stat_image(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    image: &SimpleImage,
    x: i32,
    y: i32,
) -> u32 {
    let mut painted = 0;

    for py in 0..image.height as u32 {
        for px in 0..image.width as u32 {
            let Some(index) = image.pixel(px, py) else {
                continue;
            };

            if index == image.transparent {
                continue;
            }

            if frame.set(x + px as i32, y + py as i32, palette.rgba(index)) {
                painted += 1;
            }
        }
    }

    painted
}

/// Text centered in a rectangle with wrapping and vertical centering
/// (`Text_TextBox`), at most `max_rows` lines.
pub(crate) fn draw_wrapped(
    frame: &mut RgbaBuffer,
    rect: PixelRect,
    font: &max_render::text::GnwFont,
    text: &str,
    color: Rgba,
    max_rows: usize,
) -> u32 {
    let mut lines = wrap_gnw_text(text, rect.width);
    if lines.len() > max_rows {
        lines.truncate(max_rows);
        if let Some(last) = lines.last_mut() {
            last.push_str("..");
        }
    }
    let rows = lines.len() as i32;
    let mut y = rect.uly + ((rect.height + 1) - font.height() * rows).max(0) / 2;
    let mut painted = 0;

    for line in &lines {
        painted += draw_text_gnw(frame, rect.ulx, y, font, line, color).max(0) as u32;
        y += font.height();
    }

    painted
}

/// Selected row frame (a port of `GameManager_DrawUnitSelector`: 1 px, color
/// 0xFF; for the "Purchased" list — double).
pub(crate) fn draw_selection(
    frame: &mut RgbaBuffer,
    color: Rgba,
    x: i32,
    y: i32,
    width: i32,
    height: i32,
    thickness: i32,
) -> u32 {
    let mut painted = 0;

    for step in 0..thickness {
        let left = x + step;
        let top = y + step;
        let right = x + width - 1 - step;
        let bottom = y + height - 1 - step;

        for px in left..=right {
            if frame.set(px, top, color) {
                painted += 1;
            }
            if frame.set(px, bottom, color) {
                painted += 1;
            }
        }
        for py in top..=bottom {
            if frame.set(left, py, color) {
                painted += 1;
            }
            if frame.set(right, py, color) {
                painted += 1;
            }
        }
    }

    painted
}

/// Button: picture (or an honest frame), when unavailable — `_X`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_button(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    pair: Option<&MenuButtonPair>,
    disabled: Option<&SimpleImage>,
    rect: PixelRect,
    label: &str,
    _mouse: Option<(i32, i32)>,
    enabled: bool,
) -> u32 {
    let image = if enabled {
        pair.map(|pair| pair.image(false))
    } else {
        disabled.or_else(|| pair.map(|pair| pair.image(false)))
    };

    match image {
        Some(image) => {
            let down = pair.map(|pair| pair.image(true));
            let down = down.unwrap_or(image);
            draw_image_button(frame, palette, image, down, rect, label, false)
        }
        None => {
            let mut painted = frame.fill_rect(rect, palette.rgba(crate::setup::TEXT));
            if !label.is_empty() {
                painted += draw_text_gnw_centered(
                    frame,
                    rect,
                    GnwFontId::Font1.font(),
                    label,
                    palette.rgba(crate::setup::GREEN),
                )
                .max(0) as u32;
            }
            painted
        }
    }
}

/// Domain filter: `_D` (pressed) for the active one, `CRGSELDX` in buy mode.
pub(crate) fn draw_filter(
    frame: &mut RgbaBuffer,
    cargo: &CargoMenuAssets,
    palette: &UiPalette,
    filter: UpgradeFilter,
    index: usize,
    active: bool,
    mode: CargoMode,
) -> u32 {
    let rect = filter.rect();

    if mode == CargoMode::Buy {
        if let Some(disabled) = cargo.filter_disabled.as_ref() {
            return blit_simple(frame, palette, disabled, rect.ulx, rect.uly, true);
        }
        return 0;
    }

    match cargo.filters.get(index).and_then(|pair| pair.as_ref()) {
        Some(pair) => blit_simple(frame, palette, pair.image(active), rect.ulx, rect.uly, true),
        None => 0,
    }
}

/// Toggle button (`BLDDES`): `_D` when the description is on.
pub(crate) fn draw_filter_button(
    frame: &mut RgbaBuffer,
    pair: Option<&MenuButtonPair>,
    palette: &UiPalette,
    rect: PixelRect,
    active: bool,
) -> u32 {
    match pair {
        Some(pair) => blit_simple(frame, palette, pair.image(active), rect.ulx, rect.uly, true),
        None => 0,
    }
}

/// List scroll arrow with an `_X` variant.
pub(crate) fn draw_scroll(
    frame: &mut RgbaBuffer,
    pair: Option<&MenuButtonPair>,
    disabled: Option<&SimpleImage>,
    palette: &UiPalette,
    rect: PixelRect,
    enabled: bool,
    _mouse: Option<(i32, i32)>,
) -> u32 {
    if enabled {
        match pair {
            Some(pair) => blit_simple(frame, palette, pair.image(false), rect.ulx, rect.uly, true),
            None => 0,
        }
    } else if let Some(disabled) = disabled {
        blit_simple(frame, palette, disabled, rect.ulx, rect.uly, true)
    } else {
        0
    }
}

/// Upgrade arrow (`UPGLFT`/`UPGRGT`, the unavailable one — `*_X`).
pub(crate) fn draw_upgrade_arrow(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    image: Option<&SimpleImage>,
    disabled: Option<&SimpleImage>,
    rect: PixelRect,
    enabled: bool,
) -> u32 {
    let chosen = if enabled { image } else { disabled.or(image) };
    match chosen {
        Some(chosen) => blit_simple(frame, palette, chosen, rect.ulx, rect.uly, true),
        None => 0,
    }
}

/// Bar (`LoadVerticalBar`): a 20-pixel texture from bottom to top.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_vertical_bar(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    bar: &SimpleImage,
    x: i32,
    y: i32,
    width: i32,
    capacity: i32,
    fill: i32,
) -> u32 {
    if fill <= 0 || capacity <= 0 {
        return 0;
    }

    let sprite_width = bar.width as i32;
    let sprite_height = bar.height as i32;
    let fill = fill.min(sprite_height).min(capacity);
    let offset = (width - sprite_width).max(0) / 2;
    let mut painted = 0;

    for row in 0..fill {
        let target_y = y + capacity - fill + row;
        for column in 0..sprite_width {
            let Some(index) = bar.pixel(column as u32, row as u32) else {
                continue;
            };
            if index == bar.transparent {
                continue;
            }
            if frame.set(x + offset + column, target_y, palette.rgba(index)) {
                painted += 1;
            }
        }
    }

    painted
}

/// Unit icon (`ReportStats_DrawListItemIcon`): the frame with the hotspot in
/// the center, scale `zoom` (64 — 1:1), team slot recoloring.
pub(crate) fn draw_icon(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    unit: UnitType,
    icon: &UnitIcon,
    anchor: (i32, i32),
    zoom: u32,
    lut: &ColorLut,
) -> u32 {
    let mut painted = draw_icon_frame(frame, palette, &icon.body, anchor, zoom, lut);

    // `ReportStats_DrawListItemIcon`: for turret types — the second `I_*` frame
    // with the `angle_offsets[2] >> divisor` shift.
    if unit_type_flags(unit) & (unit_flags::TURRET_SPRITE | unit_flags::SPINNING_TURRET) != 0 {
        if let Some(turret) = icon.turret.as_ref() {
            let divisor = if !unit.is_mobile() { 2 } else { 1 };
            let offset = (
                icon.turret_offset.0 >> divisor,
                icon.turret_offset.1 >> divisor,
            );

            painted += draw_icon_frame(
                frame,
                palette,
                turret,
                (anchor.0 + offset.0, anchor.1 + offset.1),
                zoom,
                lut,
            );
        }
    }

    painted
}

/// One `I_*` icon frame with the `zoom` scale (64 — 1:1) and team recoloring.
pub(crate) fn draw_icon_frame(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    icon: &SpriteFrame,
    anchor: (i32, i32),
    zoom: u32,
    lut: &ColorLut,
) -> u32 {
    let zoom = zoom.max(1);
    let width = ((u32::from(icon.width) * zoom) / 64).max(1) as i32;
    let height = ((u32::from(icon.height) * zoom) / 64).max(1) as i32;
    let ulx = anchor.0 - ((i32::from(icon.hotx) * zoom as i32) / 64);
    let uly = anchor.1 - ((i32::from(icon.hoty) * zoom as i32) / 64);
    let mut painted = 0;

    for y in 0..height {
        let source_y = ((y as i64 * 64) / i64::from(zoom)) as u32;
        let source_y = source_y.min(u32::from(icon.height).saturating_sub(1));
        for x in 0..width {
            let source_x = ((x as i64 * 64) / i64::from(zoom)) as u32;
            let source_x = source_x.min(u32::from(icon.width).saturating_sub(1));
            let Some(index) = icon.pixel(source_x, source_y) else {
                continue;
            };
            if frame.set(ulx + x, uly + y, palette.rgba(lut.map(index))) {
                painted += 1;
            }
        }
    }

    painted
}

/// Name clipping by width (like `Text_Blit` with `swidth`).
pub(crate) fn fit_label(text: &str, max_width: i32, font: &max_render::text::GnwFont) -> String {
    if font.text_width(text) <= max_width {
        return text.to_string();
    }

    let mut out = String::new();
    for character in text.chars() {
        let mut candidate = out.clone();
        candidate.push(character);
        if font.text_width(&format!("{candidate}..")) > max_width {
            break;
        }
        out = candidate;
    }

    format!("{out}..")
}
