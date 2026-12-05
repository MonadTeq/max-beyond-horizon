//! The panel minimap: view, colors, units and indexed drawing.
//!
//! Split from `panels` under HR-2.2; behaviour-neutral.

use super::*;

/// Map scaling into the minimap window — `World::CalculateMinimapScaling`
/// (`world.cpp:917`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MinimapView {
    /// Offset of the drawn map inside the window (minimap pixels).
    pub offset_x: i32,
    /// Offset by y.
    pub offset_y: i32,
    /// Width of the drawn map in the window.
    pub width: i32,
    /// Height of the drawn map in the window.
    pub height: i32,
    /// Map → window scale (`ResourceManager_MinimapWindowScale`).
    pub scale: f64,
}

/// Computes the scale and offset of the map in the 112×112 window (a port of
/// `World::CalculateMinimapScaling`).
pub fn minimap_view(map_width: i32, map_height: i32) -> MinimapView {
    let slot = MINIMAP_SLOT;
    let mut offset_x = 0;
    let mut offset_y = 0;
    let mut width = map_width;
    let mut height = map_height;
    let mut scale = 1.0;

    if map_width != slot || map_height != slot {
        if map_width > map_height {
            if map_width == slot {
                width = slot;
                height = map_height;
                offset_y = (slot - height) / 2;
            } else {
                scale = f64::from(slot) / f64::from(map_width);
                width = slot;
                height = (f64::from(map_height) * scale) as i32;
                offset_y = (slot - height) / 2;
            }
        } else if map_width == map_height {
            width = slot;
            height = slot;
            scale = f64::from(slot) / f64::from(map_width);
        } else if map_height == slot {
            width = map_width;
            height = slot;
            offset_x = (slot - width) / 2;
        } else {
            scale = f64::from(slot) / f64::from(map_height);
            width = (f64::from(map_width) * scale) as i32;
            height = slot;
            offset_x = (slot - width) / 2;
        }
    }

    MinimapView {
        offset_x,
        offset_y,
        width,
        height,
        scale,
    }
}

/// `GameManager_GridCenterOffset`: the top-left corner of the 2x minimap area.
///
/// In C++ the offset is updated incrementally (±4); here its limit is taken:
/// `clamp(view_center - map/4, 0, map/2)`.
pub fn minimap_center_offset(viewport: &Viewport, map_width: i32, map_height: i32) -> (i32, i32) {
    let (center_x, center_y) = viewport.center();
    let grid_x = (center_x / 64).clamp(0, map_width - 1);
    let grid_y = (center_y / 64).clamp(0, map_height - 1);

    (
        (grid_x - map_width / 4).clamp(0, map_width / 2),
        (grid_y - map_height / 4).clamp(0, map_height / 2),
    )
}

/// Window point → minimap cell (`GameManager_GetMinimapPosition`).
///
/// Takes the `2x` mode into account: it shows a 56×56 area around the camera
/// center, so the coordinate is divided by 2 and shifted by
/// [`minimap_center_offset`]. `None` — the point is outside the minimap window.
pub fn minimap_grid_at(
    x: i32,
    y: i32,
    map_width: i32,
    map_height: i32,
    viewport: &Viewport,
    two_x: bool,
) -> Option<(i16, i16)> {
    let area = layout::MINIMAP;

    if !area.contains(x, y) || map_width <= 0 || map_height <= 0 {
        return None;
    }

    let view = minimap_view(map_width, map_height);
    let scale = if view.scale > 0.0 { view.scale } else { 1.0 };
    let map_scale = f64::from(map_width.max(map_height)) / f64::from(MINIMAP_SLOT);
    let local_x = f64::from(x - area.ulx - view.offset_x) / scale;
    let local_y = f64::from(y - area.uly - view.offset_y) / scale;
    let mut grid_x = (local_x * map_scale) as i32;
    let mut grid_y = (local_y * map_scale) as i32;

    grid_x = grid_x.clamp(0, map_width - 1);
    grid_y = grid_y.clamp(0, map_height - 1);

    if two_x {
        let (offset_x, offset_y) = minimap_center_offset(viewport, map_width, map_height);

        grid_x = (grid_x / 2 + offset_x).clamp(0, map_width - 1);
        grid_y = (grid_y / 2 + offset_y).clamp(0, map_height - 1);
    }

    Some((grid_x as i16, grid_y as i16))
}

/// Minimap index palette: the window system palette in which indices
/// 64…159 are replaced by the `.WRL` palette (`World::ApplyPaletteAndTints`).
pub(crate) fn minimap_palette(ui: &UiPalette, wrl: &[u8; 768]) -> max_render::terrain::PaletteRgba {
    let mut palette = ui.palette_rgba();
    let wrl_palette = max_render::terrain::palette_from_wrl(wrl);

    palette[64..160].copy_from_slice(&wrl_palette[64..160]);
    palette
}

/// `ResourceManager_DarkeningColorIndexTable` (`world.cpp:493-508`).
///
/// The index color is dimmed by half (`max(7, c/4) * 31 / 63`), then the
/// nearest palette index is searched (`Color_MapColor`, the 9..31 and 96..127 ranges
/// are skipped). The table is applied to unexplored FOV cells.
pub fn darkening_table(palette: &max_render::terrain::PaletteRgba) -> [u8; 256] {
    let mut palette6 = [[0u8; 3]; 256];

    for (index, entry) in palette6.iter_mut().enumerate() {
        *entry = [
            palette[index][0] / 4,
            palette[index][1] / 4,
            palette[index][2] / 4,
        ];
    }

    let mut table = [0u8; 256];

    for (index, slot) in table.iter_mut().enumerate() {
        let [r, g, b] = palette6[index];
        let dark = [
            ((i32::from(r.max(7)) * 31 / 63) as u8),
            ((i32::from(g.max(7)) * 31 / 63) as u8),
            ((i32::from(b.max(7)) * 31 / 63) as u8),
        ];

        *slot = map_color(&palette6, dark);
    }

    table
}

/// `Color_MapColor(..., full_scan = false)` — the nearest palette color.
pub(crate) fn map_color(palette: &[[u8; 3]; 256], target: [u8; 3]) -> u8 {
    let mut best = 0u8;
    let mut best_distance = i32::MAX;

    for (index, color) in palette.iter().enumerate() {
        // C++ skips the 9..=31 and 96..=127 ranges (in byte offsets —
        // the same indices after /3).
        if (9..=31).contains(&index) || (96..=127).contains(&index) {
            continue;
        }

        let dr = i32::from(color[0]) - i32::from(target[0]);
        let dg = i32::from(color[1]) - i32::from(target[1]);
        let db = i32::from(color[2]) - i32::from(target[2]);
        let distance = dr * dr + dg * dg + db * db;

        if distance < best_distance {
            best_distance = distance;
            best = index as u8;

            if distance == 0 {
                break;
            }
        }
    }

    best
}

/// Color index of the unit dot on the minimap (`DrawMap_RenderMiniMapUnitList`).
pub(crate) fn minimap_unit_color(team: max_core::TeamId) -> u8 {
    match team.0 {
        0 => 0x01, // COLOR_RED
        1 => 0x02, // COLOR_GREEN
        2 => 0x03, // COLOR_BLUE
        3 => 0xFF, // "gray" — white
        _ => 0x04, // COLOR_YELLOW (aliens/other)
    }
}

/// Minimap from the `minimap` layer of `.WRL` (112×112 for standard planets).
pub(crate) fn draw_minimap<D: max_core::universe::Dispatcher>(
    frame: &mut RgbaBuffer,
    app: &crate::App<D>,
    assets: &Assets,
    palette: &UiPalette,
) -> u32 {
    let world = &assets.world;
    let minimap = world.minimap();
    let map_width = i32::from(world.width());
    let map_height = i32::from(world.height());

    if minimap.len() < (map_width * map_height) as usize || map_width <= 0 || map_height <= 0 {
        return 0;
    }

    let state = app.state_ref();
    let panel = &app.hud().panels;
    let viewport = app.viewport();
    let combined = minimap_palette(palette, world.palette());
    let dark = darkening_table(&combined);

    // 1. FOV: `Access_UpdateMinimapFogOfWar` — cells with `HeatMap::complete == 0`
    // are darker; the fog **closes** again when the last scanner leaves
    // (`Access_OnCellHidden`, `access.cpp:576-584`). The debug `--no-fow` mode
    // lifts the shading (`GameManager_AllVisible`).
    //
    // While the frame follows the visual anchors, the live coverage is the
    // frame-side one ([`crate::vision::VisionView`]): the radar of a moving unit
    // reveals the cells it has **visibly** reached, as
    // `Access_UpdateMapStatus` does on the cell crossing in `UnitInfo::Move`
    // (`unitinfo.cpp:1787-1816`). `dt = 0` (QA/headless) uses the simulation heat
    // map verbatim, so the golden frames do not drift.
    let all_visible = state.ai().all_visible || app.no_fow();
    let vision = app.vision();
    let follow_visual = vision.follow_visual() && !all_visible;
    let heat = state
        .ai()
        .heat_maps
        .get(usize::from(state.player_team().0))
        .map(|map| map.cells())
        .unwrap_or(&[]);
    let mut layer = Vec::with_capacity((map_width * map_height) as usize);

    for (index, &color) in minimap.iter().enumerate() {
        let covered = if follow_visual {
            vision.covered_mask().get_index(index)
        } else {
            heat.get(index).is_some_and(|cell| cell.complete > 0)
        };

        layer.push(if all_visible || covered {
            color
        } else {
            dark[usize::from(color)]
        });
    }

    // 2. Unit dots (`DrawMap_RenderMiniMapUnitList`).
    paint_minimap_units(
        &mut layer,
        state,
        map_width,
        map_height,
        panel.minimap_tnt,
        panel.minimap_2x,
        app.no_fow(),
        Some(vision),
    );

    // 3. Map into the 112×112 window (`GameManager_RenderMinimap` + `cscale`).
    let view = minimap_view(map_width, map_height);
    let mut window = vec![0u8; (MINIMAP_SLOT * MINIMAP_SLOT) as usize];
    let inner_width = MINIMAP_SLOT - view.offset_x * 2;
    let inner_height = MINIMAP_SLOT - view.offset_y * 2;

    for y in 0..inner_height {
        let source_y = y * map_height / inner_height;

        for x in 0..inner_width {
            let source_x = x * map_width / inner_width;
            let value = layer[(source_y * map_width + source_x) as usize];
            let dest = ((y + view.offset_y) * MINIMAP_SLOT + x + view.offset_x) as usize;

            if let Some(slot) = window.get_mut(dest) {
                *slot = value;
            }
        }
    }

    // 4. Camera frame (`draw_box(..., COLOR_RED)`); in 2x mode C++ overwrites it
    //    by scaling, so we draw it before 2x.
    let map_view = map_viewport(viewport);

    if let Some(range) = map_view.visible_tiles() {
        let scale = view.scale;
        let x0 = view.offset_x + (f64::from(range.x0) * scale) as i32;
        let y0 = view.offset_y + (f64::from(range.y0) * scale) as i32;
        let x1 = view.offset_x + ((f64::from(range.x1) + 0.9) * scale) as i32;
        let y1 = view.offset_y + ((f64::from(range.y1) + 0.9) * scale) as i32;

        draw_box_indexed(&mut window, MINIMAP_SLOT, (x0, y0, x1, y1), 0x01);
    }

    // 5. 2x mode (`GameManager_RenderMinimap`): the 56×56 area around the camera
    //    center is stretched over the whole window.
    if panel.minimap_2x {
        let (center_x, center_y) = minimap_center_offset(&map_view, map_width, map_height);
        let start_x = view.offset_x / 2 + (f64::from(center_x) * view.scale) as i32;
        let start_y = view.offset_y / 2 + (f64::from(center_y) * view.scale) as i32;
        let mut scaled = vec![0u8; window.len()];

        for y in 0..MINIMAP_SLOT / 2 {
            for x in 0..MINIMAP_SLOT / 2 {
                let source_x = (start_x + x).clamp(0, MINIMAP_SLOT - 1);
                let source_y = (start_y + y).clamp(0, MINIMAP_SLOT - 1);
                let value = window[(source_y * MINIMAP_SLOT + source_x) as usize];

                for dy in 0..2 {
                    for dx in 0..2 {
                        scaled[((2 * y + dy) * MINIMAP_SLOT + 2 * x + dx) as usize] = value;
                    }
                }
            }
        }

        window = scaled;
    }

    // 6. Indices → RGBA into `WINDOW_MINIMAP`.
    let area = layout::MINIMAP;
    let mut painted = 0u32;

    for y in 0..MINIMAP_SLOT {
        for x in 0..MINIMAP_SLOT {
            let index = window[(y * MINIMAP_SLOT + x) as usize];
            let [r, g, b, a] = combined[usize::from(index)];

            if frame.set(area.ulx + x, area.uly + y, Rgba::from_rgba([r, g, b, a])) {
                painted += 1;
            }
        }
    }

    painted
}

/// Unit dots on the minimap layer (exactly the C++ conditions).
///
/// `no_fow` — the debug observation mode (`--no-fow`): every unit gets a dot,
/// visible or not (`GameManager_AllVisible`).
///
/// `vision` — the frame-side scan ([`crate::vision::VisionView`]). When it follows
/// the visual anchors: an own unit's dot stands on the cell its **sprite** is in
/// (`App::visual_position`, so the dot does not run ahead of the unit), and a
/// foreign one is drawn only inside the own scan at those anchors — exactly the
/// `IsVisibleToTeam(GameManager_PlayerTeam)` test of
/// `DrawMap_RenderMiniMapUnitList` (`drawmap.cpp:838`), whose `grid` in the
/// original moves with the sprite. `None`/`!follow_visual` — the simulation state
/// verbatim (`dt = 0`, QA/headless frames, goldens).
pub(crate) fn paint_minimap_units(
    layer: &mut [u8],
    state: StateRef<'_>,
    map_width: i32,
    map_height: i32,
    tnt: bool,
    two_x: bool,
    no_fow: bool,
    vision: Option<&crate::vision::VisionView>,
) {
    use max_core::enums::unit_flags;
    use max_core::enums::UnitOrder;

    let player_team = state.player_team();
    let follow_visual = vision.is_some_and(|view| view.follow_visual());

    for id in state.unit_ids_in_order() {
        let Some(unit) = state.unit(id) else {
            continue;
        };

        let own = unit.team == player_team;
        let grid = (i32::from(unit.grid.x), i32::from(unit.grid.y));

        // `IsVisibleToTeam(GameManager_PlayerTeam)` (own units are always visible
        // to their team). While the frame follows the visual anchors, a foreign
        // unit needs the own scan at the visual cells — the radar of a moving unit
        // then reveals it on arrival, not when the simulation cell did
        // ([`crate::vision::presented_visible`]).
        let visible = if no_fow || own {
            true
        } else if !unit.is_visible_to_team(player_team) {
            false
        } else if follow_visual {
            vision.is_some_and(|view| crate::vision::presented_visible(state, view, unit))
        } else {
            true
        };

        if !visible || unit.orders == UnitOrder::Idle || unit.flags & unit_flags::SELECTABLE == 0 {
            continue;
        }

        if tnt && unit.flags & (unit_flags::HAS_FIRING_SPRITE | unit_flags::FIRES_MISSILES) == 0 {
            continue;
        }

        let color = minimap_unit_color(unit.team);
        // An own unit's dot follows the sprite; a foreign one — its simulation
        // cell (the original has no difference: its `grid` is the sprite cell).
        let (grid_x, grid_y) = if own && follow_visual {
            vision
                .and_then(|view| view.anchor(id))
                .map(|(x, y)| (i32::from(x), i32::from(y)))
                .unwrap_or(grid)
        } else {
            grid
        };

        if two_x && !unit.is_quad() {
            if grid_x >= 0 && grid_y >= 0 && grid_x < map_width && grid_y < map_height {
                layer[(grid_y * map_width + grid_x) as usize] = color;
            }
        } else {
            let grid_x = grid_x.clamp(0, map_width - 2);
            let grid_y = grid_y.clamp(0, map_height - 2);

            for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                layer[((grid_y + dy) * map_width + grid_x + dx) as usize] = color;
            }
        }
    }
}

/// `draw_box` over an indexed buffer (the camera frame).
pub(crate) fn draw_box_indexed(
    buffer: &mut [u8],
    stride: i32,
    rect: (i32, i32, i32, i32),
    color: u8,
) {
    let (x0, y0, x1, y1) = rect;

    if x1 < x0 || y1 < y0 {
        return;
    }

    for x in x0..=x1 {
        set_indexed(buffer, stride, x, y0, color);
        set_indexed(buffer, stride, x, y1, color);
    }
    for y in y0..=y1 {
        set_indexed(buffer, stride, x0, y, color);
        set_indexed(buffer, stride, x1, y, color);
    }
}

pub(crate) fn set_indexed(buffer: &mut [u8], stride: i32, x: i32, y: i32, color: u8) {
    if x < 0 || y < 0 || x >= stride || y >= stride {
        return;
    }

    if let Some(slot) = buffer.get_mut((y * stride + x) as usize) {
        *slot = color;
    }
}

/// Draws a line centered in a rectangle with the GNW font.
pub(crate) fn draw_centered(
    frame: &mut RgbaBuffer,
    rect: PixelRect,
    font: &GnwFont,
    text: &str,
    color: Rgba,
) -> i32 {
    let width = font.text_width(text);
    let x = rect.ulx + (rect.width - (width + 1)).max(0) / 2;
    let y = rect.uly + ((rect.height + 1) - font.height()).max(0) / 2;

    draw_text_gnw(frame, x, y, font, text, color)
}
