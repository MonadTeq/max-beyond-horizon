//! Setup drawing primitives: backgrounds, captions, text and minimaps.
//!
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

/// Draws the current setup screen.
///
/// `status` — the UI context line; if the form has set its own line
/// (`GameSetupForm::status`, e.g. "two players required"), it is shown.
pub fn draw_setup(
    frame: &mut RgbaBuffer,
    menu: &MenuAssets,
    form: &GameSetupForm,
    status: &str,
    mouse: Option<(i32, i32)>,
) -> u32 {
    let status = if form.status.is_empty() {
        status
    } else {
        form.status.as_str()
    };

    match form.screen {
        SetupScreen::Options => {
            let view = form.options_view();
            draw_options(frame, menu, &view, status, mouse)
        }
        SetupScreen::Planet => draw_planet(frame, menu, form, status, mouse),
        SetupScreen::Players => draw_players(frame, menu, form, status, mouse),
        SetupScreen::Clan => draw_clan(
            frame,
            menu,
            form.clan_selection,
            Some(form.clan_team),
            status,
            mouse,
        ),
    }
}

/// Screen background: `OPTNFRM`/`PLANETSE`/`CHOSPLYR` (fallback — `MAINPIC`).
pub(crate) fn draw_background(frame: &mut RgbaBuffer, menu: &MenuAssets, background: &str) -> u32 {
    match background {
        OPTIONS_BACKGROUND => menu
            .optnfrm
            .as_ref()
            .map(|image| draw_big_image(frame, image))
            .unwrap_or_else(|| draw_big_image(frame, &menu.mainpic)),
        PLAYERS_BACKGROUND => menu
            .chosplyr
            .as_ref()
            .map(|image| draw_big_image(frame, image))
            .unwrap_or_else(|| draw_big_image(frame, menu.planet_background())),
        _ => draw_big_image(frame, menu.planet_background()),
    }
}

/// Panel title: `GNW_TEXT_OUTLINE | COLOR_GREEN` (green + black shadow).
pub(crate) fn draw_panel_title(
    frame: &mut RgbaBuffer,
    palette: &crate::panels::UiPalette,
    item: &ConfigItem,
) {
    let font = GnwFontId::Font5.font();
    let rect = item.rect;
    let width = font.text_width(item.text);
    let x = rect.ulx + (rect.width - (width + 1)).max(0) / 2;
    let y = rect.uly + ((rect.height + 1) - (font.height() + 1)).max(0) / 2;

    // `GNW_TEXT_OUTLINE` is a black drop shadow under the **solid** glyph fill
    // (`text.cpp:492-495`, `:521-523`), not the relief overwrite of
    // `Text_TextLine`. [`draw_text_gnw_outlined`] draws the shadow copy first and
    // the green fill on top; `Color_RGB2Color(0)` is palette index `0x00`.
    draw_text_gnw_outlined(
        frame,
        x,
        y,
        font,
        item.text,
        palette.rgba(GREEN),
        palette.rgba(0x00),
    );
}

/// `FontColor` label (yellow/brown), centered or left.
pub(crate) fn draw_caption(
    frame: &mut RgbaBuffer,
    palette: &crate::panels::UiPalette,
    rect: PixelRect,
    text: &str,
    color: (u8, u8, u8),
    centered: bool,
) {
    let font = GnwFontId::Font5.font();
    // `Text_TextBox` with `FontColor`: the text is wrapped by words inside
    // the rectangle (`Simultaneous Moves` — two lines in (480,115,100,30)).
    let lines = wrap_text(text, rect.width);
    let line_height = font.height() + 1;
    let block = line_height * lines.len() as i32;
    let mut y = rect.uly + ((rect.height + 1) - block).max(0) / 2;

    for line in lines {
        let x = if centered {
            rect.ulx + (rect.width - (font.text_width(&line) + 1)).max(0) / 2
        } else {
            rect.ulx
        };

        draw_text_gnw_shadowed(
            frame,
            x,
            y,
            font,
            &line,
            palette.rgba(color.0),
            palette.rgba(color.1),
            palette.rgba(color.2),
        );
        y += line_height;
    }
}

/// Multiline `FontColor` label in a rectangle (`Text_TextBox`).
pub(crate) fn draw_wrapped(
    frame: &mut RgbaBuffer,
    palette: &crate::panels::UiPalette,
    rect: PixelRect,
    text: &str,
    color: (u8, u8, u8),
) {
    let font = GnwFontId::Font5.font();
    let mut y = rect.uly;

    for line in wrap_text(text, rect.width) {
        if y + font.height() > rect.uly + rect.height {
            break;
        }
        draw_text_gnw_shadowed(
            frame,
            rect.ulx,
            y,
            font,
            &line,
            palette.rgba(color.0),
            palette.rgba(color.1),
            palette.rgba(color.2),
        );
        y += font.height() + 1;
    }
}

/// Selection frame (`GameConfigMenu::DrawSelector` — `draw_box` in color 0xFF).
pub(crate) fn draw_selector(
    frame: &mut RgbaBuffer,
    palette: &crate::panels::UiPalette,
    rect: PixelRect,
) {
    let color = palette.rgba(0xFF);
    let x0 = rect.ulx - 1;
    let y0 = rect.uly - 1;
    let x1 = rect.ulx + rect.width;
    let y1 = rect.uly + rect.height;

    for x in x0..=x1 {
        frame.set(x, y0, color);
        frame.set(x, y1, color);
    }
    for y in y0..=y1 {
        frame.set(x0, y, color);
        frame.set(x1, y, color);
    }
}

/// Status line in green with a shadow (`Text_TextLine`, `Fonts_BrightSilverColor` style).
///
/// The row is Rust-client chrome (the original `OptionsMenu`/`ChoosePlayerMenu`
/// has no status line), so it is drawn only with the explicit `--debug-text`
/// switch.
pub(crate) fn draw_status(
    frame: &mut RgbaBuffer,
    palette: &crate::panels::UiPalette,
    status: &str,
    rect: PixelRect,
) {
    let status = crate::debug_text::status(status);

    if status.is_empty() {
        return;
    }
    let status = clean_status(status);
    let text = truncate_to_width(&status, rect.width, GnwFontId::Font5.font());

    draw_text_gnw_shadowed(
        frame,
        rect.ulx,
        rect.uly,
        GnwFontId::Font5.font(),
        &text,
        palette.rgba(GREEN),
        palette.rgba(0xA7),
        palette.rgba(0xE6),
    );
}

/// `thickness` frame inside the rectangle.
pub(crate) fn draw_box(frame: &mut RgbaBuffer, rect: PixelRect, color: Rgba, thickness: i32) {
    for inset in 0..thickness.max(1) {
        let x = rect.ulx + inset;
        let y = rect.uly + inset;
        let width = rect.width - inset * 2;
        let height = rect.height - inset * 2;

        if width <= 0 || height <= 0 {
            break;
        }

        for dx in 0..width {
            frame.set(x + dx, y, color);
            frame.set(x + dx, y + height - 1, color);
        }
        for dy in 0..height {
            frame.set(x, y + dy, color);
            frame.set(x + width - 1, y + dy, color);
        }
    }
}

/// Draws a big image at `origin` with the window palette.
pub(crate) fn draw_big_image_at(
    frame: &mut RgbaBuffer,
    image: &max_assets::image::BigImage,
    palette: &crate::panels::UiPalette,
    origin: (i32, i32),
) -> u32 {
    let mut painted = 0;

    for y in 0..image.height as u32 {
        for x in 0..image.width as u32 {
            if let Some(index) = image.pixel(x, y) {
                if frame.set(
                    origin.0 + x as i32,
                    origin.1 + y as i32,
                    palette.rgba(index),
                ) {
                    painted += 1;
                }
            }
        }
    }

    painted
}

/// Copies a 112×112 minimap (RGBA) into the slot.
pub(crate) fn blit_minimap(frame: &mut RgbaBuffer, rect: PixelRect, rgba: &[u8]) -> u32 {
    let size = 112usize;
    let mut painted = 0;

    for y in 0..size {
        for x in 0..size {
            let base = (y * size + x) * 4;
            let color =
                Rgba::from_rgba([rgba[base], rgba[base + 1], rgba[base + 2], rgba[base + 3]]);

            if frame.set(rect.ulx + x as i32, rect.uly + y as i32, color) {
                painted += 1;
            }
        }
    }

    painted
}

/// Splits text by width (by words) — `Text_SplitText`
/// (shared with the turn-transition window, see [`crate::menu::wrap_gnw_text`]).
pub(crate) fn wrap_text(text: &str, width: i32) -> Vec<String> {
    wrap_gnw_text(text, width)
}

/// Loads a planet minimap from `.WRL` the same way as
/// `Menu_LoadPlanetMinimap` (`menu.cpp:663`).
///
/// Returns 112×112 RGBA. The C++ palette is stored 6-bit:
/// `Menu_LoadPlanetMinimap` divides the raw `.WRL` bytes by 4 (`menu.cpp:695-697`)
/// and the 6-bit `WindowManager_ColorPalette` is divided by 4 on load
/// (`window_manager.cpp:590-598`), so the `/4` cancels in `Color_MapColor`. This
/// port keeps both sides at 8 bits (`UiPalette` is loaded from `FRAMEPIC` without
/// the `*4`), so the raw `.WRL` channel is mapped directly — the exact 8-bit
/// analogue of the C++ match.
pub fn load_minimap(
    world_dir: &Path,
    world: usize,
    palette: &crate::panels::UiPalette,
) -> Option<Vec<u8>> {
    let name = WORLD_ASSETS.get(world)?;
    let path = world_dir.join(format!("{name}.WRL"));

    if !path.is_file() {
        return None;
    }

    let map = max_assets::wrl::WrlMap::open(&path).ok()?;
    let minimap = map.minimap();
    let colors = map.palette();
    let width = usize::try_from(map.width()).ok()?;
    let height = usize::try_from(map.height()).ok()?;

    if minimap.len() < width * height {
        return None;
    }

    let mut out = vec![0u8; 112 * 112 * 4];

    for y in 0..112usize {
        for x in 0..112usize {
            let source_x = x * width / 112;
            let source_y = y * height / 112;
            let index = minimap[source_y * width + source_x] as usize;
            let rgb = [
                colors[index * 3],
                colors[index * 3 + 1],
                colors[index * 3 + 2],
            ];
            let rgba = palette.map_color(rgb).to_rgba();
            let base = (y * 112 + x) * 4;
            out[base..base + 4].copy_from_slice(&rgba);
        }
    }

    Some(out)
}
