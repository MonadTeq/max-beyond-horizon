//! Window chrome and procedural UI box skins (`remaster-hd.md` §R5).
//!
//! Chrome carries no team colours, no brightness levels and no palette cycles: a
//! `SimpleImage` panel is drawn over the window palette and `FRAMEPIC` brings its
//! own palette, so one pre-baked RGBA picture per image is the whole HD asset. The
//! identity bank bakes exactly what `max_render::hd_chrome::ChromeSource` draws at
//! 1:1 and repeats every texel `S × S` times:
//!
//! * `FRAMEPIC` — the 640×480 window background with its **own** palette, `A = 255`;
//! * `PANELTOP` / `PANELBTM` — `SimpleImage` halves over `FRAMEPIC`'s palette, the
//!   transparent index baked as `A = 0` (so an HD button or panel still composes
//!   over the HD frame, `stretch_into` skips such texels).
//!
//! The UI slots (`ui_background`, `ui_panel`, `ui_button`, `ui_button_hover`,
//! `ui_button_disabled`, `ui_selection`) are **procedural prototypes**: each one is
//! the picture `max_render::ui::render_ui` paints for that box with the default
//! theme at a nominal `64 × 16` logical size, upscaled `×S`. They are the baseline
//! a human artist replaces in Phase 4; the geometry (`HdUiSkin::paint_box`
//! stretches the texture into the widget rectangle) is what makes them usable
//! already.

use anyhow::Result;
use max_assets::image::{BigImage, SimpleImage};
use max_render::buffer::RgbaBuffer;
use max_render::ui::{render_ui, Button, ListBox, Rect, TextBox, UiBox, UiState, UiTheme, Widget};

use crate::bank::{chrome_tag, ui_tag, Asset, AssetSink};
use crate::data::GameData;
use crate::png::nearest_upscale;

/// `MAX.RES` name of the full-screen window background (`BigImage`).
pub const CHROME_FRAME: &str = "FRAMEPIC";
/// `MAX.RES` name of the top half of the left panel (`SimpleImage`).
pub const CHROME_PANEL_TOP: &str = "PANELTOP";
/// `MAX.RES` name of the bottom half of the left panel (`SimpleImage`).
pub const CHROME_PANEL_BOTTOM: &str = "PANELBTM";
/// The three chrome images of the bank, in `HdChrome` order.
pub const CHROME_IMAGES: [&str; 3] = [CHROME_FRAME, CHROME_PANEL_TOP, CHROME_PANEL_BOTTOM];

/// Nominal logical size of a UI box prototype.
pub const UI_PROTOTYPE_WIDTH: i32 = 64;
/// Nominal logical height of a UI box prototype.
pub const UI_PROTOTYPE_HEIGHT: i32 = 16;

/// Extracts `FRAMEPIC`, `PANELTOP` and `PANELBTM` at `scale`.
pub fn extract(data: &GameData, scale: u32, sink: &mut impl AssetSink) -> Result<usize> {
    let frame = data.big_image(CHROME_FRAME)?;
    let (width, height, rgba) = frame_rgba(&frame);

    sink.asset(upscaled(
        chrome_tag(CHROME_FRAME, scale),
        width,
        height,
        &rgba,
        scale,
    )?)?;

    for (resource, panel) in [
        (CHROME_PANEL_TOP, data.simple_image(CHROME_PANEL_TOP)),
        (CHROME_PANEL_BOTTOM, data.simple_image(CHROME_PANEL_BOTTOM)),
    ] {
        let panel = panel?;
        let (width, height, rgba) = panel_rgba(&panel, &frame);

        sink.asset(upscaled(
            chrome_tag(resource, scale),
            width,
            height,
            &rgba,
            scale,
        )?)?;
    }

    Ok(CHROME_IMAGES.len())
}

/// The `FRAMEPIC` window background as RGBA8 (its own palette, fully opaque).
pub fn frame_rgba(frame: &BigImage) -> (u32, u32, Vec<u8>) {
    let width = u32::from(frame.width as u16);
    let height = u32::from(frame.height as u16);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);

    for y in 0..height {
        for x in 0..width {
            let rgb = frame.rgb(x, y).unwrap_or([0, 0, 0]);

            rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }

    (width, height, rgba)
}

/// A `SimpleImage` panel over the window palette of `frame`.
///
/// The transparent index of the image becomes `A = 0`, exactly like
/// `ChromeSource::image_color` returning `None` for it.
pub fn panel_rgba(panel: &SimpleImage, frame: &BigImage) -> (u32, u32, Vec<u8>) {
    let width = u32::from(panel.width as u16);
    let height = u32::from(panel.height as u16);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);

    for y in 0..height {
        for x in 0..width {
            match panel.pixel(x, y) {
                Some(index) if index != panel.transparent => {
                    let rgb = frame.color(index);

                    rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                }
                _ => rgba.extend_from_slice(&[0, 0, 0, 0]),
            }
        }
    }

    (width, height, rgba)
}

/// Extracts the six procedural UI box prototypes at `scale`.
pub fn extract_ui(scale: u32, sink: &mut impl AssetSink) -> Result<usize> {
    for part in UiBox::ALL {
        let (width, height, rgba) = ui_prototype(part);

        sink.asset(upscaled(
            ui_tag(part.name(), scale),
            width,
            height,
            &rgba,
            scale,
        )?)?;
    }

    Ok(UiBox::ALL.len())
}

/// One procedural UI box prototype at its nominal logical size.
///
/// The picture is produced by the client's own renderer — `render_ui` with the
/// default theme — so the prototype is not a hand-made imitation: it is what the
/// game draws today, which is precisely what an HD skin replaces box by box.
pub fn ui_prototype(part: UiBox) -> (u32, u32, Vec<u8>) {
    let theme = UiTheme::default();
    let rect = Rect::new(0, 0, UI_PROTOTYPE_WIDTH, UI_PROTOTYPE_HEIGHT);
    let ui = match part {
        // The background is the only box `render_ui` paints without a widget.
        UiBox::Background => UiState::with_theme(Vec::new(), theme),
        // A field/list background: the `Panel` slot of a text box.
        UiBox::Panel => UiState::with_theme(vec![Widget::TextBox(TextBox::new("", rect))], theme),
        UiBox::Button => UiState::with_theme(vec![Widget::Button(Button::new("", rect))], theme),
        UiBox::ButtonHover => {
            let mut ui = UiState::with_theme(vec![Widget::Button(Button::new("", rect))], theme);
            ui.hover = Some(0);

            ui
        }
        UiBox::ButtonDisabled => UiState::with_theme(
            vec![Widget::Button(Button::new("", rect).with_enabled(false))],
            theme,
        ),
        // The selected row of an empty one-line list: the `Selection` slot.
        UiBox::Selection => UiState::with_theme(
            vec![Widget::ListBox(ListBox::with_items(
                rect,
                vec![String::new()],
            ))],
            theme,
        ),
    };
    let mut buffer = RgbaBuffer::new(UI_PROTOTYPE_WIDTH as u32, UI_PROTOTYPE_HEIGHT as u32);

    render_ui(&mut buffer, &ui);

    (buffer.width(), buffer.height(), buffer.pixels().to_vec())
}

/// Wraps an RGBA picture into an asset of the `×scale` resolution.
fn upscaled(tag: String, width: u32, height: u32, rgba: &[u8], scale: u32) -> Result<Asset> {
    Asset::new(
        tag,
        width * scale,
        height * scale,
        nearest_upscale(width, height, rgba, scale),
    )
}

#[cfg(test)]
#[path = "chrome_tests.rs"]
mod tests;
