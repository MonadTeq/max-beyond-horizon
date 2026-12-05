//! Status bars: the hit/ammo bars and their fill helpers.
//!
//! Split from `overlays` under HR-2.2; behaviour-neutral.

use super::*;

/// `DrawMap_RenderBarDisplay` (`drawmap.cpp:429`) — rectangle fill.
pub(crate) fn fill_bar(
    frame: &mut RgbaBuffer,
    ulx: i32,
    uly: i32,
    lrx: i32,
    lry: i32,
    color: Rgba,
) -> u32 {
    let width = lrx - ulx + 1;
    let height = lry - uly + 1;

    if width <= 0 || height <= 0 {
        return 0;
    }

    frame.fill_rect(PixelRect::new(ulx, uly, width, height), color)
}

/// `DrawMap_RenderStatusDisplay` (`drawmap.cpp:444-509`): status icons.
pub(crate) fn draw_status_icons(
    frame: &mut RgbaBuffer,
    rect: PixelRect,
    unit: &UnitInfo,
    palette: &UiPalette,
    icons: &crate::panels::StatusIcons,
) -> u32 {
    // C++ calls `DrawMap_RenderStatusDisplay(unit, ulx - 1, uly - 1, lrx + 2, lry + 2)`.
    let ulx = rect.ulx - 1;
    let uly = rect.uly - 1;
    let mut width = rect.lrx() + 2;
    let height = rect.lry() + 2;
    let mut painted = 0u32;

    if unit.orders == UnitOrder::Disable {
        let Some(image) = icons.disabled.as_ref() else {
            return 0;
        };

        if i32::from(image.width) <= width - ulx && i32::from(image.height) <= height - uly {
            painted += blit_simple(
                frame,
                image,
                (width + ulx - i32::from(image.width)) / 2,
                (height + uly - i32::from(image.height)) / 2,
                palette,
            );
        }

        return painted;
    }

    if unit.speed == 0 && unit.shots == 0 {
        return 0;
    }

    width -= ulx;

    let speed = if unit.speed != 0 && icons.speed.is_some() {
        icons.speed.as_ref()
    } else {
        None
    };

    if let Some(image) = speed {
        if i32::from(image.height) > height - uly {
            return 0;
        }

        width -= i32::from(image.width);
    }

    let show_shots = unit.shots > 0 && width >= 0;
    let shots = if show_shots && icons.shots.is_some() {
        icons.shots.as_ref()
    } else {
        None
    };

    if let Some(image) = shots {
        if i32::from(image.height) > height - uly {
            return 0;
        }

        width -= i32::from(image.width);
    }

    if width < 0 {
        return 0;
    }

    if shots.is_some() && speed.is_some() {
        width /= 3;
    } else {
        width /= 2;
    }

    if let Some(image) = speed {
        painted += blit_simple(
            frame,
            image,
            width + ulx,
            height - i32::from(image.height) - 1,
            palette,
        );

        width = width * 2 + i32::from(image.width);
    }

    if let Some(image) = shots {
        painted += blit_simple(
            frame,
            image,
            width + ulx,
            height - i32::from(image.height) - 1,
            palette,
        );
    }

    painted
}

/// `DrawMap_RenderUnitDisplays` (`drawmap.cpp:605-669`): two bars —
/// `hits` and `ammo` — under the unit.
#[allow(clippy::too_many_arguments)]
pub(crate) fn draw_hit_ammo_bars(
    frame: &mut RgbaBuffer,
    rect: PixelRect,
    size: i32,
    unit: &UnitInfo,
    palette: &UiPalette,
    player_team: max_core::team::TeamId,
    zoom: i32,
    hits_enabled: bool,
    ammo_enabled: bool,
) -> u32 {
    let mut display_size = size / 8;

    if display_size < 3 {
        display_size = 3;
    }

    // `unit_size -= 0x100000 / Gfx_MapScalingFactor` = zoom / 4;
    // `ulx += 0x80000 / scaling` = zoom / 8; `uly += 0x60000 / scaling` = 3·zoom/8.
    let bar_width = size - zoom / 4;
    let bar_ulx = rect.ulx + zoom / 8;
    let mut bar_uly = rect.uly + 3 * zoom / 8;
    let mut painted = 0u32;

    for index in 0..2 {
        let (value_max, value_actual) = if index == 0 {
            if hits_enabled {
                let max = unit
                    .base_values
                    .get_attribute(max_core::unit_values::ATTRIB_HITS);
                (max, i32::from(unit.hits).min(max))
            } else {
                (0, 0)
            }
        } else if ammo_enabled && unit.team == player_team {
            let max = unit
                .base_values
                .get_attribute(max_core::unit_values::ATTRIB_AMMO);
            (max, i32::from(unit.ammo).min(max))
        } else {
            (0, 0)
        };

        if value_max > 0 {
            painted += fill_bar(
                frame,
                bar_ulx,
                bar_uly,
                bar_ulx + bar_width - 1,
                bar_uly + display_size - 1,
                palette.rgba(COLOR_BLACK),
            );

            let width = ((bar_width - 2) * value_actual) / value_max;

            if width > 0 {
                let color = if value_actual > value_max / 4 {
                    if value_actual > value_max / 2 {
                        COLOR_GREEN
                    } else {
                        COLOR_YELLOW
                    }
                } else {
                    COLOR_RED
                };

                painted += fill_bar(
                    frame,
                    bar_ulx + 1,
                    bar_uly + 1,
                    bar_ulx + width,
                    bar_uly + display_size - 2,
                    palette.rgba(color),
                );
            }
        }

        bar_uly += display_size - 1;
    }

    painted
}
