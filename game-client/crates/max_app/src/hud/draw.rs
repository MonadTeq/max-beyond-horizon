//! HUD drawing: minimap, resource line, unit panel, lines and the log.
//!
//! Split from `hud` under HR-2.2; behaviour-neutral.

use super::*;

/// Draws the HUD over the ready map frame.
///
/// Order: path preview → resource bar → log → bottom panel
/// (minimap, unit panel, buttons) → status line. Nothing panics:
/// all rectangles are clamped to the frame, outside the frame `RgbaBuffer::set`
/// returns `false`.
pub fn render_hud(buffer: &mut RgbaBuffer, view: &HudView<'_>) {
    let layout = hud_layout(buffer.width(), buffer.height());

    // Route arrows of the selected unit (`GameManager_RenderScanRangeIndicators`,
    // `game_manager.cpp:936-951`). The original has no other route preview: nothing is
    // drawn between the click and the path of the order, so the port draws nothing
    // either (the former polyline of the "order clicked" state is gone).
    let markers = view
        .hud
        .selected
        .and_then(|id| view.state.unit(id))
        .filter(|unit| crate::render::draws_unit_path(unit, view.team))
        .map(|unit| view.state.path_markers(unit))
        .unwrap_or_default();

    if !markers.is_empty() {
        // The HUD frame has no game palette in scope: the markers use the fixed
        // preview colors, the shape/color split comes from the simulation path.
        crate::render::draw_path_markers_hud(buffer, view.viewport, &markers);
    }
    // Resource bar.
    if !layout.top_bar.is_empty() {
        buffer.fill_rect(layout.top_bar, HUD_PANEL);
        buffer.fill_rect(
            PixelRect::new(
                layout.top_bar.ulx,
                layout.top_bar.lry() - 1,
                layout.top_bar.width,
                1,
            ),
            HUD_BORDER,
        );
        draw_line_limited(
            buffer,
            layout.top_bar.ulx + 4,
            layout.top_bar.uly + 3,
            layout.top_bar.width - 8,
            &resources_line(view.state, view.team),
            HUD_TEXT,
        );
    }

    // The message log and the status line are the port's own diagnostics
    // (`LOCAL · turn …`, `IN SESSION · … tick=… turn=…`, `PATH n steps`): they
    // are drawn only with the explicit `--debug-text` switch, so a normal run
    // shows the original screen without them.
    if crate::debug_text::enabled() {
        draw_log(buffer, &layout, view.hud);
    }

    // Bottom panel.
    if !layout.bar.is_empty() {
        buffer.fill_rect(layout.bar, HUD_PANEL);
        buffer.fill_rect(
            PixelRect::new(layout.bar.ulx, layout.bar.uly, layout.bar.width, 1),
            HUD_BORDER,
        );
    }

    draw_minimap(
        buffer,
        layout.minimap,
        view.state,
        view.viewport,
        view.team,
        view.hud.selected,
    );
    draw_unit_panel(buffer, &layout, view);

    let status = crate::debug_text::status(view.status);

    if !layout.status.is_empty() && !status.is_empty() {
        draw_line_limited(
            buffer,
            layout.status.ulx,
            layout.status.uly + 2,
            layout.status.width,
            status,
            HUD_TEXT_DIM,
        );
    }

    render_ui(buffer, &hud_ui(&layout, view.hud));
    draw_chat_input(buffer, &layout, view.hud);
}

/// Chat input line rectangle: the bar above the HUD bottom panel.
///
/// A separate function so that tests and drawing see the same rect.
pub fn chat_input_rect(width: u32, height: u32, layout: &HudLayout) -> PixelRect {
    let bar_width = width.max(1) as i32;
    let bar_height = height.max(1) as i32;
    let rect_height = (GLYPH_HEIGHT + 8).max(0);
    let rect_width = (bar_width - HUD_MARGIN * 2).clamp(0, 420);
    let above_bar = layout.bar.uly - rect_height - HUD_MARGIN;
    let max_y = (bar_height - rect_height).max(0);
    let y = above_bar.clamp(0, max_y);

    PixelRect::new(HUD_MARGIN, y, rect_width, rect_height)
}

/// Chat input line over the HUD: `Say: <text>_`.
///
/// Drawn last, so it is not overlapped by the log/buttons; while the input
/// is closed, it takes not a single pixel.
pub(crate) fn draw_chat_input(buffer: &mut RgbaBuffer, layout: &HudLayout, hud: &HudState) {
    if !hud.chat.is_active() {
        return;
    }

    let rect = chat_input_rect(buffer.width(), buffer.height(), layout);

    if rect.is_empty() {
        return;
    }

    buffer.fill_rect(rect, HUD_PANEL);
    stroke(buffer, rect, HUD_BORDER);

    let line = format!("Say: {}_", hud.chat.message());

    draw_line_limited(
        buffer,
        rect.ulx + 4,
        rect.uly + 4,
        rect.width - 8,
        &line,
        HUD_TEXT,
    );
}

/// UI state of the HUD buttons (End Turn / Menu) for [`render_ui`].
///
/// The theme has a transparent background: `render_ui` does not fill the frame and draws only
/// the buttons themselves over the map.
pub fn hud_ui(layout: &HudLayout, hud: &HudState) -> UiState {
    let theme = UiTheme {
        background: Rgba::TRANSPARENT,
        panel: Rgba::TRANSPARENT,
        ..UiTheme::default()
    };
    let widgets = HudButton::ALL
        .into_iter()
        .map(|button| Widget::Button(Button::new(button.label(), layout.button(button))))
        .collect();
    let mut ui = UiState::with_theme(widgets, theme);
    ui.hover = hud.hover_button.map(HudButton::index);

    ui
}

/// Team resource line: gold + total complex stocks.
pub fn resources_line(state: StateRef<'_>, team: TeamId) -> String {
    let index = usize::from(team.0);
    let units = state.team_units().get(index);
    let gold = units.map(|units| units.gold()).unwrap_or(0);
    let mut raw = 0i32;
    let mut fuel = 0i32;
    let mut complex_gold = 0i32;
    let mut power = 0i32;
    let mut workers = 0i32;
    let mut buildings = 0i32;

    if let Some(units) = units {
        for complex in units.complexes() {
            raw += i32::from(complex.raw);
            fuel += i32::from(complex.fuel);
            complex_gold += i32::from(complex.gold);
            power += i32::from(complex.power);
            workers += i32::from(complex.workers);
            buildings += i32::from(complex.buildings);
        }
    }

    format!(
        "TEAM {index}  GOLD {gold}  RAW {raw}  FUEL {fuel}  GOLD+ {complex_gold}  POWER {power}  WORKERS {workers}  BLD {buildings}"
    )
}

/// Panel lines of the selected unit: name/type, HP, ammo, order, cell.
pub fn unit_panel_lines(state: StateRef<'_>, id: UnitId) -> Vec<String> {
    let Some(unit) = state.unit(id) else {
        return vec!["(unit gone)".to_string()];
    };

    // `UnitInfo::GetName`: the user name or `"Type <unit_id>"` — the same caption
    // as the 1:1 panels ([`crate::panels::unit_name`]).
    let name = crate::panels::unit_name(unit);
    let max_hits = unit.base_values.get_attribute(ATTRIB_HITS);
    let max_ammo = unit.base_values.get_attribute(ATTRIB_AMMO);

    vec![
        format!("{name} [{:?}]", unit.unit_type),
        format!("HP {}/{}", unit.hits, max_hits.max(0)),
        format!("AMMO {}/{}", unit.ammo, max_ammo.max(0)),
        format!("ORDER {:?} {:?}", unit.orders, unit.state),
        format!("GRID {},{}  TEAM {}", unit.grid.x, unit.grid.y, unit.team.0),
    ]
}

/// Minimap cell color by its surface.
pub fn surface_color(surface: Surface) -> Rgba {
    TileStyle::default().base_color(surface).darken(5)
}

/// Draws the minimap 112×112 → `rect`: surface, camera, own team units.
///
/// Cells are sampled (`px * 112 / width`), so the minimap works at
/// any panel size, not only 112×112.
pub fn draw_minimap(
    buffer: &mut RgbaBuffer,
    rect: PixelRect,
    state: StateRef<'_>,
    viewport: &Viewport,
    team: TeamId,
    selected: Option<UnitId>,
) {
    if rect.is_empty() {
        return;
    }

    for py in 0..rect.height {
        for px in 0..rect.width {
            let tile_x = (px * i32::from(MAP_WIDTH) / rect.width) as i16;
            let tile_y = (py * i32::from(MAP_HEIGHT) / rect.height) as i16;
            let color = surface_color(state.map().surface.get(tile_x, tile_y));

            buffer.set(rect.ulx + px, rect.uly + py, color);
        }
    }

    // Camera view rectangle.
    if let Some(range) = viewport.visible_tiles() {
        let x0 = rect.ulx + range.x0 as i32 * rect.width / i32::from(MAP_WIDTH);
        let y0 = rect.uly + range.y0 as i32 * rect.height / i32::from(MAP_HEIGHT);
        let x1 = rect.ulx + (range.x1 as i32 + 1) * rect.width / i32::from(MAP_WIDTH);
        let y1 = rect.uly + (range.y1 as i32 + 1) * rect.height / i32::from(MAP_HEIGHT);
        let view = PixelRect::from_corners(
            x0.min(rect.lrx() - 1),
            y0.min(rect.lry() - 1),
            x1.max(x0 + 1).min(rect.lrx()),
            y1.max(y0 + 1).min(rect.lry()),
        );

        stroke(buffer, view, HUD_TEXT_DIM);
    }

    // Own team units (and the selected one — larger and in the team color).
    for id in state.unit_ids_in_order() {
        let Some(unit) = state.unit(id) else {
            continue;
        };
        if unit.team != team {
            continue;
        }

        let px = rect.ulx + i32::from(unit.grid.x) * rect.width / i32::from(MAP_WIDTH);
        let py = rect.uly + i32::from(unit.grid.y) * rect.height / i32::from(MAP_HEIGHT);
        let color = team_color(unit.team);
        let radius = if selected == Some(id) { 1 } else { 0 };

        for dy in -radius..=radius {
            for dx in -radius..=radius {
                buffer.set(px + dx, py + dy, color);
            }
        }
    }

    stroke(buffer, rect, HUD_BORDER);
}

/// Cell center on the screen (in frame pixels).
pub fn tile_center(viewport: &Viewport, grid: Point) -> (i32, i32) {
    let rect = viewport.tile_rect(grid.x, grid.y);

    (rect.ulx + rect.width / 2, rect.uly + rect.height / 2)
}

/// Bresenham line (inclusive) in `color`; outside the frame — ignored.
pub fn draw_line(buffer: &mut RgbaBuffer, from: (i32, i32), to: (i32, i32), color: Rgba) {
    let (mut x, mut y) = from;
    let dx = (to.0 - from.0).abs();
    let dy = -(to.1 - from.1).abs();
    let step_x = if from.0 < to.0 { 1 } else { -1 };
    let step_y = if from.1 < to.1 { 1 } else { -1 };
    let mut error = dx + dy;

    loop {
        buffer.set(x, y, color);

        if x == to.0 && y == to.1 {
            break;
        }

        let doubled = 2 * error;

        if doubled >= dy {
            error += dy;
            x += step_x;
        }
        if doubled <= dx {
            error += dx;
            y += step_y;
        }
    }
}

/// 1 px frame along the rectangle edges.
pub(crate) fn stroke(buffer: &mut RgbaBuffer, rect: PixelRect, color: Rgba) {
    if rect.is_empty() {
        return;
    }

    buffer.fill_rect(PixelRect::new(rect.ulx, rect.uly, rect.width, 1), color);
    buffer.fill_rect(
        PixelRect::new(rect.ulx, rect.lry() - 1, rect.width, 1),
        color,
    );
    buffer.fill_rect(PixelRect::new(rect.ulx, rect.uly, 1, rect.height), color);
    buffer.fill_rect(
        PixelRect::new(rect.lrx() - 1, rect.uly, 1, rect.height),
        color,
    );
}

/// A text line clipped to `max_width` (monospace font).
pub(crate) fn draw_line_limited(
    buffer: &mut RgbaBuffer,
    x: i32,
    y: i32,
    max_width: i32,
    text: &str,
    color: Rgba,
) {
    let max_chars = (max_width.max(0) / GLYPH_WIDTH) as usize;

    if max_chars == 0 {
        return;
    }

    let line: String = text.chars().take(max_chars).collect();

    draw_text_line(buffer, x, y, &line, color);
}

/// Log panel: the last lines that fit into the rectangle.
pub(crate) fn draw_log(buffer: &mut RgbaBuffer, layout: &HudLayout, hud: &HudState) {
    let panel = layout.log_panel;

    if panel.is_empty() || hud.log.is_empty() {
        return;
    }

    buffer.fill_rect(panel, HUD_PANEL);
    stroke(buffer, panel, HUD_BORDER);

    let max_lines = ((panel.height - 8).max(0) / GLYPH_HEIGHT).max(1) as usize;
    let start = hud.log.len().saturating_sub(max_lines);

    for (row, (kind, line)) in hud.log.iter().skip(start).enumerate() {
        // An "AI thinking" or strategy-switch line is diagnostics, not a game message: it
        // stays muted so it cannot be mistaken for a chat line or a turn report.
        let color = if kind.is_ai_thinking() || kind.is_strategy() {
            HUD_TEXT_DIM
        } else {
            HUD_TEXT
        };

        draw_line_limited(
            buffer,
            panel.ulx + 4,
            panel.uly + 4 + row as i32 * GLYPH_HEIGHT,
            panel.width - 8,
            line,
            color,
        );
    }
}

/// Selected unit panel (or a control hint without a selection).
pub(crate) fn draw_unit_panel(buffer: &mut RgbaBuffer, layout: &HudLayout, view: &HudView<'_>) {
    let panel = layout.unit_panel;

    if panel.is_empty() {
        return;
    }

    buffer.fill_rect(panel, HUD_PANEL);
    stroke(buffer, panel, HUD_BORDER);

    let lines = match view.hud.selected {
        Some(id) if view.state.unit(id).is_some() => {
            let mut lines = unit_panel_lines(view.state, id);

            // `PATH n steps` is a route diagnostic of the port, not original UI:
            // only with `--debug-text`.
            if crate::debug_text::enabled() {
                if let Some(preview) = view
                    .hud
                    .preview
                    .as_ref()
                    .filter(|preview| preview.unit == id)
                {
                    lines.push(format!("PATH {} steps", preview.len()));
                }
            }

            lines
        }
        // No control hints: the original game window has no instruction text
        // (the map area shows only the units and the message box), so this
        // fallback panel keeps a single neutral line (manual-run defect: debug
        // labels left over in the UI).
        _ => vec!["No unit selected".to_string()],
    };

    let max_lines = ((panel.height - 8).max(0) / GLYPH_HEIGHT).max(1) as usize;

    for (row, line) in lines.iter().take(max_lines).enumerate() {
        draw_line_limited(
            buffer,
            panel.ulx + 4,
            panel.uly + 4 + row as i32 * GLYPH_HEIGHT,
            panel.width - 8,
            line,
            HUD_TEXT,
        );
    }
}
