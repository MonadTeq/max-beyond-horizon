//! Grid and range overlays: the cell grid, scan ranges and radii.
//!
//! Split from `overlays` under HR-2.2; behaviour-neutral.

use super::*;

/// Copies a `SimpleImage` with transparency (the `image.transparent` index).
pub(crate) fn blit_simple(
    frame: &mut RgbaBuffer,
    image: &max_assets::image::SimpleImage,
    ulx: i32,
    uly: i32,
    palette: &UiPalette,
) -> u32 {
    let mut painted = 0u32;

    for y in 0..u32::from(image.height.max(0) as u16) {
        for x in 0..u32::from(image.width.max(0) as u16) {
            let Some(index) = image.pixel(x, y) else {
                continue;
            };

            if index == image.transparent {
                continue;
            }

            if frame.set(ulx + x as i32, uly + y as i32, palette.rgba(index)) {
                painted += 1;
            }
        }
    }

    painted
}

/// `GameManager_RenderScanRangeIndicators` (`game_manager.cpp:933-960`):
/// circles of radius `ATTRIB_RANGE` (RANGE) and `ATTRIB_SCAN` (SCAN) around
/// the selected unit.
///
/// The RANGE color is `COLOR_RED`, but `COLOR_CHROME_YELLOW` if the unit can hit
/// air (`Access_GetValidAttackTargetTypes(type) & MOBILE_AIR_UNIT`);
/// SCAN — `COLOR_YELLOW`.
pub fn draw_range_scan<D: Dispatcher>(
    frame: &mut RgbaBuffer,
    app: &App<D>,
    viewport: &Viewport,
    palette: &UiPalette,
) -> u32 {
    let panel = &app.hud().panels;

    if !panel.range && !panel.scan {
        return 0;
    }

    let state = app.state_ref();
    let player_team = state.player_team();
    let Some(id) = app.hud().selected else {
        return 0;
    };
    let zoom = viewport.zoom() as i32;
    let mut painted = 0u32;

    // The selected unit's indicators: C++ draws them only while the unit is
    // visible and its order state is one of the moving/building states
    // (`game_manager.cpp:936-960`).
    if let Some(unit) = state.unit(id) {
        let visible = app.no_fow() || unit.is_visible_to_team(player_team);
        let drawable = matches!(
            unit.state,
            UnitOrderState::ExecutingOrder
                | UnitOrderState::MoveGettingPath
                | UnitOrderState::ReadyToExecuteOrder
        ) || unit.orders == UnitOrder::Build;

        if visible && drawable {
            let world_size = if unit.is_quad() {
                MAP_TILE_PIXELS
            } else {
                MAP_TILE_PIXELS / 2
            };
            // `bounds.ulx = grid_x * GFX_MAP_TILE_SIZE + unit_size` (world pixels).
            let center_world_x = i32::from(unit.grid.x) * MAP_TILE_PIXELS + world_size;
            let center_world_y = i32::from(unit.grid.y) * MAP_TILE_PIXELS + world_size;
            let (cx, cy) = viewport.world_to_screen(center_world_x, center_world_y);

            painted += draw_radii(frame, palette, unit, cx, cy, zoom, panel.range, panel.scan);
        }
    }

    // LOCK: the SCAN/RANGE circles of the pinned enemy units stay on the map
    // (`GameManager_RenderScanRangeIndicators`, `game_manager.cpp:961-987`).
    // C++ walks `GameManager_LockedUnits` only with a selected unit and at least one
    // of the two radius buttons on, and draws a unit in
    // `ORDER_STATE_EXECUTING_ORDER`/`ORDER_STATE_READY_TO_EXECUTE_ORDER` only.
    if panel.lock && !app.hud().locked_units.is_empty() {
        for id in &app.hud().locked_units {
            let Some(locked) = state.unit(*id) else {
                continue;
            };

            if locked.team == player_team {
                continue;
            }

            if !matches!(
                locked.state,
                UnitOrderState::ExecutingOrder | UnitOrderState::ReadyToExecuteOrder
            ) {
                continue;
            }

            if !app.no_fow() && !locked.is_visible_to_team(player_team) {
                continue;
            }

            let world_size = if locked.is_quad() {
                MAP_TILE_PIXELS
            } else {
                MAP_TILE_PIXELS / 2
            };
            let center_world_x = i32::from(locked.grid.x) * MAP_TILE_PIXELS + world_size;
            let center_world_y = i32::from(locked.grid.y) * MAP_TILE_PIXELS + world_size;
            let (cx, cy) = viewport.world_to_screen(center_world_x, center_world_y);

            painted += draw_radii(
                frame,
                palette,
                locked,
                cx,
                cy,
                zoom,
                panel.range,
                panel.scan,
            );
        }
    }

    painted
}

/// The RANGE/SCAN circles of one unit — `GameManager_DrawCircle` calls of
/// `GameManager_RenderScanRangeIndicators` (`game_manager.cpp:947-958`).
pub(crate) fn draw_radii(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    unit: &UnitInfo,
    cx: i32,
    cy: i32,
    zoom: i32,
    range: bool,
    scan: bool,
) -> u32 {
    let mut painted = 0u32;

    if range && unit.orders != UnitOrder::Disable {
        let radius = unit
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_RANGE);

        if radius > 0 {
            let color = if max_core::access::valid_attack_target_types(unit.unit_type)
                & unit_flags::MOBILE_AIR_UNIT
                != 0
            {
                COLOR_CHROME_YELLOW
            } else {
                COLOR_RED
            };

            painted += draw_circle(frame, cx, cy, radius * zoom, palette.rgba(color));
        }
    }

    if scan && unit.orders != UnitOrder::Disable {
        let radius = unit
            .base_values
            .get_attribute(max_core::unit_values::ATTRIB_SCAN);

        if radius > 0 {
            // `if (color == COLOR_YELLOW) ++scaled_radius;`
            painted += draw_circle(frame, cx, cy, radius * zoom + 1, palette.rgba(COLOR_YELLOW));
        }
    }

    painted
}

/// `DrawMap_RenderMapTiles(..., display_button_grid)` (`drawmap.cpp:1050-1060`):
/// grid of cells over the tiles, under the units.
///
/// * `complex_grid_overlay = 0` → `DrawMap_RenderSimpleGridOverlay`: lines
///   in the **land** color (`GetGridOverlayColor(SURFACE_TYPE_LAND)`);
/// * `complex_grid_overlay = 1` → `DrawMap_RenderComplexGridOverlay`: the top and
///   left border of each cell in the color of its surface.
///
/// The screen positions come from [`max_render::viewport::Viewport::grid_lines`],
/// which closes the grid on **all four** map-window edges. The 7×7 map window is an
/// exact multiple of the 64-pixel cell, so its last boundary falls one pixel past
/// the map buffer; and because the camera origin is not cell-aligned in general,
/// the first boundary lies inside the window. Without the left/top closing lines
/// the border strip of the outer cells stayed outside the grid, and the panels
/// that abut the map made those cells look cut off (defect 7 of the manual run 1.2,
/// second pass).
pub fn draw_grid<D: Dispatcher>(
    frame: &mut RgbaBuffer,
    app: &App<D>,
    viewport: &Viewport,
    palette: &UiPalette,
    complex: bool,
) -> u32 {
    let state = app.state_ref();
    let width = frame.width() as i32;
    let height = frame.height() as i32;

    if width <= 0 || height <= 0 {
        return 0;
    }

    let lines = viewport.grid_lines(width, height);
    let mut painted = 0u32;

    if !complex {
        let color = grid_color(palette, Surface::LAND);

        for screen_x in lines.xs {
            for y in 0..height {
                if frame.set(screen_x, y, color) {
                    painted += 1;
                }
            }
        }

        for screen_y in lines.ys {
            for x in 0..width {
                if frame.set(x, screen_y, color) {
                    painted += 1;
                }
            }
        }

        return painted;
    }

    let (x0, y0) = viewport.screen_to_grid(0, 0);
    let (x1, y1) = viewport.screen_to_grid(width - 1, height - 1);
    let zoom = viewport.zoom() as i32;

    for grid_y in y0..=y1 {
        for grid_x in x0..=x1 {
            let surface = state.map().surface_at(grid_x, grid_y);
            let color = grid_color(palette, surface);
            let (screen_x, screen_y) = viewport.grid_to_screen(grid_x, grid_y);

            for offset in 0..=zoom {
                if frame.set(screen_x + offset, screen_y, color) {
                    painted += 1;
                }

                if frame.set(screen_x, screen_y + offset, color) {
                    painted += 1;
                }
            }
        }
    }

    // Closing left/top edges of the playable viewport. When the camera origin is
    // not cell-aligned the first cell boundary lies inside the map window, so the
    // outer strip of the border cells had no line at the window edge (defect 7).
    for y in 0..height {
        let (grid_x, grid_y) = viewport.screen_to_grid(0, y);
        let color = grid_color(palette, state.map().surface_at(grid_x, grid_y));

        if frame.set(0, y, color) {
            painted += 1;
        }
    }

    for x in 0..width {
        let (grid_x, grid_y) = viewport.screen_to_grid(x, 0);
        let color = grid_color(palette, state.map().surface_at(grid_x, grid_y));

        if frame.set(x, 0, color) {
            painted += 1;
        }
    }

    // Closing right/bottom edges of the playable viewport. The complex overlay
    // colors every border by the surface of the cell it belongs to, so the
    // closing line takes the color of the edge cell that touches it
    // (`world.cpp:536-539`), not the fixed land color of the simple grid.
    for y in 0..height {
        let (grid_x, grid_y) = viewport.screen_to_grid(width - 1, y);
        let color = grid_color(palette, state.map().surface_at(grid_x, grid_y));

        if frame.set(width - 1, y, color) {
            painted += 1;
        }
    }

    for x in 0..width {
        let (grid_x, grid_y) = viewport.screen_to_grid(x, height - 1);
        let color = grid_color(palette, state.map().surface_at(grid_x, grid_y));

        if frame.set(x, height - 1, color) {
            painted += 1;
        }
    }

    painted
}
