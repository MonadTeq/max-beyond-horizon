//! Zoom controls and panel hit testing in screen coordinates.
//!
//! Split from `panels` under HR-2.2; behaviour-neutral.

use super::*;

/// Zoom pointer offset.
///
/// C++ `GameManager_UpdateZoomSlider` (`game_manager.cpp:1731-1740`):
/// `offset = ((window.lrx - window.ulx - width) * (64 - zoom)) / 60 + width / 2`,
/// i.e. `101 * (64 - zoom) / 60 + 14` in the original 640×480 frame (`width = 28`).
/// The port keeps the slider graphics and this exact mapping; only the smallest
/// zoom is clamped to [`max_render::viewport::MIN_ZOOM`] (8) instead of the
/// original 4.
pub fn zoom_slider_offset(zoom: u32) -> i32 {
    let zoom = zoom.clamp(max_render::viewport::MIN_ZOOM, 64);

    (ZOOM_SLIDER_KNOB_SPAN * (64 - zoom) as i32) / ZOOM_RANGE + ZOOM_SLIDER_KNOB_OFFSET
}

/// Screen position of the zoom pointer's top-left corner.
///
/// Oracle: `GameManager_UpdateZoomSlider` (`game_manager.cpp:1731-1740`) loads
/// `ZOOMPTR` at `offset + window.ulx` / `window.uly + 1`, and
/// `WindowManager_DecodeSimpleImage` (`window_manager.cpp:784-785`) subtracts the
/// image's own hotspot: `ulx -= image->ulx; uly -= image->uly;`. `ZOOMPTR` is
/// 25×14 with `ulx = 12` (hot spot — a half of the 25 px knob), so the knob's
/// *hot spot* lands on `window.ulx + offset` and the pointer's left edge is 12 px
/// to its left. Without the subtraction the port drew the knob at the hot-spot
/// position and it sat 12 px right of the slider position — at the maximum zoom
/// (the leftmost position) the knob looked shifted off the track.
pub fn zoom_pointer_position(zoom: u32, pointer_ulx: i32, pointer_uly: i32) -> (i32, i32) {
    (
        layout::ZOOM_SLIDER.ulx + zoom_slider_offset(zoom) - pointer_ulx,
        layout::ZOOM_SLIDER.uly + 1 - pointer_uly,
    )
}

/// The inverse conversion: slider x → scale.
///
/// C++ `GameManager_ProcessInput`, `WINDOW_ZOOM_SLIDER_BUTTON`
/// (`game_manager.cpp:6651-6672`): on `MOUSE_PRESS_LEFT`
/// `mouse_x -= window.ulx + 14`, clamped to `[0, lrx - ulx - 30]`, then
/// `zoom = 64 - (mouse_x * 60) / (lrx - ulx - 30)` — 99 px of travel over the
/// 60 zoom steps. The result is clamped to the port's viewport range (8…64).
pub fn zoom_from_slider_x(x: i32) -> u32 {
    let relative =
        (x - layout::ZOOM_SLIDER.ulx - ZOOM_SLIDER_KNOB_OFFSET).clamp(0, ZOOM_SLIDER_TRAVEL);
    let zoom = 64 - (relative * ZOOM_RANGE) / ZOOM_SLIDER_TRAVEL;

    (zoom as u32).clamp(max_render::viewport::MIN_ZOOM, 64)
}

/// Panel button under the window point (`None` — the point is not on a button).
pub fn panel_button_at(x: i32, y: i32) -> Option<PanelButton> {
    PanelButton::ALL
        .into_iter()
        .find(|button| button.rect().contains(x, y))
}

/// Window point → local map coordinates (`None` — not in [`layout::MAIN_MAP`]).
pub fn screen_to_map(x: i32, y: i32) -> Option<(i32, i32)> {
    if !layout::MAIN_MAP.contains(x, y) {
        return None;
    }

    Some((x - layout::MAIN_MAP.ulx, y - layout::MAIN_MAP.uly))
}

/// 448×448 map window camera: the same center/zoom as the application's.
pub fn map_viewport(viewport: &Viewport) -> Viewport {
    map_viewport_for(viewport, layout::MAIN_MAP)
}

/// Map-window camera for an explicit resolved map rectangle (the wide map
/// window of widescreen W1; `MAIN_MAP` is the native case).
pub fn map_viewport_for(viewport: &Viewport, area: PixelRect) -> Viewport {
    Viewport::with_center(
        area.width as u32,
        area.height as u32,
        viewport.center(),
        viewport.zoom(),
    )
}

/// Unit name for the panels — `UnitInfo::GetName` (`unitinfo.cpp:757-779`).
///
/// The stored user name ([`UnitInfo::name`], `None` = never renamed) or
/// `"{Type} {unit_id}"` — the UFN of the type and the instance number
/// (`"Tank 7"`). The formatting lives in [`crate::unit_names::unit_name`];
/// this wrapper keeps the panel call sites short.
///
/// The type part is the UFN ([`crate::unit_names::unit_user_friendly_name`]),
/// not the variant's `Debug` name (`MiningStation` → «Mining Station»).
pub fn unit_name(unit: &UnitInfo) -> String {
    crate::unit_names::unit_name(unit)
}

/// Unit caption of the original — `UnitInfo::GetDisplayName`
/// (`unitinfo.cpp:781-803`): `"Mk I Tank 7"`.
///
/// The corner portrait, the description bar (`hover`), the `UnitStats` title,
/// the repair-shop list and the map name overlay all use this form.
pub fn unit_display_name(unit: &UnitInfo) -> String {
    crate::unit_names::unit_display_name(unit)
}
