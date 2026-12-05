//! The rename dialog and the session frame rendering.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

/// Input of the in-place unit rename (C++ `GameManager_TextEditUnitName`).
///
/// Oracle: `GameManager_ProcessKey` (`game_manager.cpp:5371-5381`) offers the
/// key to `TextEdit::ProcessKeyPress` first and swallows it (`key = -1`) when
/// the field handles it — printable characters arrive through
/// `ProcessUTF8Input`, `Backspace` deletes, `Enter` commits
/// (`UnitInfo::SetName` + `Remote_SendNetPacket_43`), `Esc` restores the
/// previous value. The port closes the field on `Esc` instead of leaving an
/// inactive `TextEdit`: the visible result is the same (the name is unchanged)
/// and the editor cannot swallow keys afterwards.
pub(crate) fn session_rename_input<D: Dispatcher>(app: &mut App<D>, key: Key) -> Transition
where
    App<D>: SessionLocal,
{
    match key {
        Key::Char(character) => {
            if let Some(editor) = app.hud_mut().rename_mut() {
                editor.push_char(character);
            }
        }
        Key::Backspace => {
            if let Some(editor) = app.hud_mut().rename_mut() {
                editor.backspace();
            }
        }
        Key::Enter => return submit_rename(app),
        Key::Escape => {
            if app.close_unit_rename().is_some() {
                app.hud_mut().push_log("Rename cancelled");
            }
        }
        Key::Tab
        | Key::Up
        | Key::Down
        | Key::Left
        | Key::Right
        | Key::PageUp
        | Key::PageDown
        | Key::Alt(_)
        | Key::Other
        | Key::F1 => {}
    }

    Transition::None
}

/// Commits the open rename field as [`Command::Rename`] — packet **43**
/// (`Remote_SendNetPacket_43`, `remote.cpp`).
///
/// The command channel decides like for every other UI command: a lockstep
/// match queues packet 43 for `net::flush_hud_orders`, the local match applies
/// it in this frame. An empty field is a valid commit — `UnitInfo::SetName("")`
/// clears the own name (the corner portrait falls back to `GetName`).
pub(crate) fn submit_rename<D: Dispatcher>(app: &mut App<D>) -> Transition
where
    App<D>: SessionLocal,
{
    let Some(editor) = app.close_unit_rename() else {
        return Transition::None;
    };
    let line = editor.log_line();
    let command = editor.command();

    app.hud_mut().push_log(line);

    if app.session_channel().is_lockstep() {
        app.hud_mut().pending.push(command);
    } else {
        app.apply_immediate(command);
    }

    Transition::None
}

/// Session frame: the map from [`App::render_frame`] + the HUD (M4.2) over it.
///
/// If the 1:1 window chrome (`FRAMEPIC`) is loaded and the frame is 640×480, the original HUD is already
/// drawn in the picture itself — the procedural HUD is not drawn and no extra text is
/// put over the map area. Without chrome — the former look.
///
/// Without `App` (headless rendering before the network) the former background with the status line remains.
pub(crate) fn render_session<D: Dispatcher>(buffer: &mut RgbaBuffer, view: ScreenView<'_, D>)
where
    App<D>: SessionLocal,
{
    if let Some(app) = view.app {
        let frame = app.render_frame();
        blit(buffer, &frame);

        let chrome_active = app.chrome_active();

        if chrome_active {
            // No in-game status/help line over the map: the original window has
            // none (the map area shows only the `MessageManager` box and the
            // units), so the port's launch/diagnostic text stays in the log
            // instead of being drawn here (manual-run defect: debug labels in UI).

            // M-HS: the turn-transition window over the frame — modal, like `DialogMenu`.
            draw_local_notice(buffer, app, view.mouse);
            return;
        }

        let hud_view = hud::HudView {
            state: app.state_ref(),
            hud: app.hud(),
            viewport: app.viewport(),
            team: app.player_team(),
            status: view.status,
        };

        if app.build_menu().is_none() && app.save_load().is_none() {
            hud::render_hud(buffer, &hud_view);
        }
        draw_local_notice(buffer, app, view.mouse);
        return;
    }

    buffer.fill(Rgba::rgb(8, 12, 20));

    let bar_height = (GLYPH_HEIGHT + 8).max(16);
    let y = view.height as i32 - bar_height;

    if y >= 0 {
        buffer.fill_rect(
            PixelRect::new(0, y, view.width as i32, bar_height),
            Rgba::rgb(8, 12, 20),
        );
        draw_text_line(buffer, 4, y + 4, view.status, Rgba::rgb(232, 236, 244));
    }
}

/// [`render_session`] at the HD presentation scale (`remaster-hd.md` §R7).
///
/// The frame comes from [`crate::App::render_frame_hd`]: map tiles and unit
/// sprites from the remaster layers, the window background from the HD
/// `FRAMEPIC`. The 1:1 overlays `render_session` adds on top — the HUD when
/// there is no window chrome, the hot-seat turn notice — are drawn into an
/// empty buffer and composited as the nearest `×S` upscale, the per-asset
/// fallback of the plan.
///
/// The buffer is `640·S × 480·S`, the same frame whatever the anti-aliasing
/// mode is: `aa` belongs to the output layer (`gpu-aa-design.md`) and is
/// applied to the finished frame by the window.
pub fn render_session_hd<D: Dispatcher>(
    buffer: &mut RgbaBuffer,
    view: ScreenView<'_, D>,
    hd: &mut crate::hd::HdPresenter,
) where
    App<D>: SessionLocal,
{
    let Some(app) = view.app else {
        render_session(buffer, view);

        return;
    };
    let factor = hd.scale().scale().max(1);
    let frame = app.render_frame_hd(hd);

    blit(buffer, &frame);

    let (width, height) = app.viewport().screen();
    let mut overlay = RgbaBuffer::filled(width, height, Rgba::TRANSPARENT);

    if !app.chrome_active() {
        let hud_view = hud::HudView {
            state: app.state_ref(),
            hud: app.hud(),
            viewport: app.viewport(),
            team: app.player_team(),
            status: view.status,
        };

        if app.build_menu().is_none() && app.save_load().is_none() {
            hud::render_hud(&mut overlay, &hud_view);
        }
    }

    draw_local_notice(&mut overlay, app, view.mouse);
    crate::render::composite_upscaled(buffer, &overlay, factor);
}

/// M-HS turn-transition window over the session frame (`DialogMenu`).
///
/// Drawn only when `LocalGame::notice` is open — i.e. in hot-seat on
/// a human team change (`GameManager_UpdateGuiControl`).
pub(crate) fn draw_local_notice<D: Dispatcher>(
    buffer: &mut RgbaBuffer,
    app: &App<D>,
    mouse: Option<Point>,
) where
    App<D>: SessionLocal,
{
    let Some(notice) = app.local_notice() else {
        return;
    };
    let Some(assets) = app.assets() else {
        return;
    };
    let Some(menu) = assets.menu.as_ref() else {
        return;
    };
    let Some(palette) = crate::panels::UiPalette::from_assets(assets) else {
        return;
    };

    crate::hotseat::draw_turn_notice(
        buffer,
        menu,
        &palette,
        notice,
        mouse.map(|point| (point.x, point.y)),
    );
}

/// Copies the `src` frame into `dst` clipped by the smaller size.
pub(crate) fn blit(dst: &mut RgbaBuffer, src: &RgbaBuffer) {
    let width = dst.width().min(src.width()) as usize;
    let height = dst.height().min(src.height()) as usize;

    if width == 0 || height == 0 {
        return;
    }

    let src_stride = src.stride();
    let dst_stride = dst.stride();
    let row_bytes = width * BYTES_PER_PIXEL;
    let src_pixels = src.pixels();
    let dst_pixels = dst.pixels_mut();

    for row in 0..height {
        let src_start = row * src_stride;
        let dst_start = row * dst_stride;
        dst_pixels[dst_start..dst_start + row_bytes]
            .copy_from_slice(&src_pixels[src_start..src_start + row_bytes]);
    }
}
