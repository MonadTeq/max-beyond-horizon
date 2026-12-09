//! Render markers, resource icons and the PPM output.
//!
//! Split from `render` under HR-2.2; behaviour-neutral.

use super::*;

/// Cells where `DrawMap_RedrawUnit` (`drawmap.cpp:304`) draws construction
/// markers: around the **parent** of the selected unit.
///
/// C++ condition: `unit->team == PlayerTeam` and `(order == ORDER_IDLE ||
/// (order == ORDER_BUILD && state == ORDER_STATE_UNIT_READY && !(flags &
/// STATIONARY)))`, the parent exists and it is not `AIRTRANS`. The start РІР‚вЂќ
/// `(parent.x - 1, parent.y + 1)`, for a building `(+1 in y, limit = 3)`, then
/// four directions (`N, E, S, W` — `direction += 2`) for `limit` steps,
/// cumulatively; only passable cells get into the list
/// (`Access_IsAccessible(... AccessModifier_SameClassBlocks)`).
pub fn build_marker_cells(
    state: StateRef<'_>,
    unit: &max_core::unit::UnitInfo,
) -> Vec<max_core::geo::Point> {
    if unit.team != state.player_team() {
        return Vec::new();
    }

    let eligible = unit.orders == UnitOrder::Idle
        || (unit.orders == UnitOrder::Build
            && unit.state == UnitOrderState::UnitReady
            && unit.is_mobile());

    if !eligible {
        return Vec::new();
    }

    let Some(parent) = unit.parent_unit.and_then(|id| state.unit(id)) else {
        return Vec::new();
    };

    if parent.unit_type == UnitType::AirTransport {
        return Vec::new();
    }

    let building = parent.is_quad();
    let mut position = max_core::geo::Point::new(parent.grid.x - 1, parent.grid.y + 1);
    let limit = if building {
        position.y += 1;
        3
    } else {
        2
    };
    let mut cells = Vec::new();

    for direction in (0..8).step_by(2) {
        for _ in 0..limit {
            position += max_core::geo::DIRECTION_OFFSETS[direction];

            if state.is_accessible(
                unit.unit_type,
                state.player_team(),
                position,
                max_core::access::ACCESS_MODIFIER_SAME_CLASS_BLOCKS,
            ) > 0
            {
                cells.push(position);
            }
        }
    }

    cells
}

/// Window system palette for simple images (resource markers, cursors).
///
/// In game this is the `FRAMEPIC` palette (C++ sets it as the system one when loading the chrome);
/// without the chrome — `COLOR.PAL` as a reasonable fallback.
pub fn window_palette(assets: &crate::assets::Assets) -> PaletteRgba {
    if let Some(chrome) = assets.chrome.as_ref() {
        return UiPalette::from_big_image(&chrome.frame).palette_rgba();
    }

    let mut palette = [[0u8, 0, 0, 255]; 256];

    for (index, entry) in palette.iter_mut().enumerate() {
        let [r, g, b] = assets.palette.rgb(index as u8);

        *entry = [r, g, b, 255];
    }

    palette
}

/// Resource markers: real `RAWMSK*`/`FUELMK*`/`GOLDMK*`, otherwise dots.
///
/// Returns `(pixels, cells)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn render_resources(
    frame: &mut RgbaBuffer,
    assets: &crate::assets::Assets,
    map: &max_core::map::Map,
    viewport: &max_render::viewport::Viewport,
    style: &TileStyle,
    team: u8,
    max_survey: bool,
) -> (u32, u32) {
    if assets.resource_markers.is_ready() {
        max_render::map_render::render_resource_icons_into(
            frame,
            map,
            viewport,
            &assets.resource_markers,
            &window_palette(assets),
            team,
            max_survey,
        )
    } else {
        // Simplified rendering (without `MAX.RES` data): resource dots are drawn
        // always — this is a debug map, not a game frame.
        (
            max_render::map_render::render_resources_into(frame, map, viewport, style),
            0,
        )
    }
}

/// 6×6 unit marker at the `anchor` point (cell center), scaled with
/// the map (`zoom`, 64 — 1:1). Returns the number of painted pixels.
pub(crate) fn draw_marker(frame: &mut RgbaBuffer, anchor: (i32, i32), team: u8, zoom: u32) -> u32 {
    let color = MARKER_COLORS
        .get(usize::from(team))
        .copied()
        .unwrap_or(MARKER_COLORS[4]);
    let radius = ((6 * i64::from(zoom.max(1))) / 64).max(2) as i32;
    let mut painted = 0;

    for y in -radius..=radius {
        for x in -radius..=radius {
            if frame.set(anchor.0 + x, anchor.1 + y, color) {
                painted += 1;
            }
        }
    }

    painted
}

/// Writes a [`RgbaBuffer`] into a binary PPM (`P6`) — viewing a frame without SDL.
///
/// PPM was chosen because the format is three header lines and raw RGB, without
/// codecs and dependencies: a frame from a headless run can be opened by any
/// image viewer.
pub fn write_ppm(path: impl AsRef<Path>, buffer: &RgbaBuffer) -> io::Result<()> {
    let path = path.as_ref();
    let file = fs::File::create(path)?;
    let mut writer = io::BufWriter::new(file);

    write!(writer, "P6\n{} {}\n255\n", buffer.width(), buffer.height())?;

    let mut rgb = Vec::with_capacity(buffer.len() * 3);
    for pixel in buffer.pixels().chunks_exact(4) {
        rgb.extend_from_slice(&pixel[..3]);
    }

    writer.write_all(&rgb)?;
    writer.flush()
}
