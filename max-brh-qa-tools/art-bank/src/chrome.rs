//! Window chrome and UI pictures (`remaster-hd.md` §R5).
//!
//! Chrome carries no team colours, no brightness levels and no palette cycles: a
//! `SimpleImage` panel is drawn over the window palette and a `BigImage` brings
//! its own palette, so one pre-baked RGBA picture per image is the whole HD asset.
//! The bank covers **every** interface picture of `MAX.RES` — the window
//! background (`FRAMEPIC`), the panel halves (`PANELTOP`/`PANELBTM`), every GNW
//! button/field/list of the menus and dialogs (`SimpleImage`) and the menu
//! backgrounds (`BigImage`): 537 records of the original data, enumerated by the
//! shared `max_assets::interface` classifier.
//!
//! The production pipeline of the class mirrors the terrain tiles (Phase 2):
//!
//! 1. the record is expanded to its **identity** RGBA picture — the own palette
//!    of a `BigImage`, the `FRAMEPIC` window palette for a `SimpleImage` whose
//!    transparent index becomes `A = 0`;
//! 2. xBRZ upscales the picture `×2`/`×4` (the transparent cut-outs are filled
//!    with the nearest opaque colour first, so xBRZ never blends black into an
//!    edge — the cut-out itself is restored from the source);
//! 3. every output texel is quantized to the **picture's own palette** (its own
//!    palette for a `BigImage`, the window palette for a `SimpleImage`); a colour
//!    tie goes to the lower palette index, so the result is deterministic and
//!    stays a palette picture like the original interface;
//! 4. coverage is the exact nearest upscale of the source `A` (the transparent
//!    index is cut out by construction, so an HD button still composes over the
//!    HD frame).
//!
//! The UI slots (`ui_background`, `ui_panel`, `ui_button`, `ui_button_hover`,
//! `ui_button_disabled`, `ui_selection`) remain the **procedural prototypes** of
//! Phase 0 (`max_render::ui::render_ui`, exact nearest `×S`): they are the
//! baseline a human replaces in Phase 4, not `MAX.RES` pictures.

use std::collections::HashMap;

use anyhow::Result;
use max_assets::image::{BigImage, SimpleImage};
use max_assets::interface::{UiImageData, UiImageKind};
use max_render::buffer::RgbaBuffer;
use max_render::ui::{render_ui, Button, ListBox, Rect, TextBox, UiBox, UiState, UiTheme, Widget};

use crate::bank::{chrome_tag, ui_tag, Asset, AssetSink};
use crate::data::GameData;
use crate::png::nearest_upscale;
use crate::scale::xbrz_upscale;
use crate::tile_scale::MapPalette;

/// `MAX.RES` name of the full-screen window background (`BigImage`).
pub const CHROME_FRAME: &str = "FRAMEPIC";
/// `MAX.RES` name of the top half of the left panel (`SimpleImage`).
pub const CHROME_PANEL_TOP: &str = "PANELTOP";
/// `MAX.RES` name of the bottom half of the left panel (`SimpleImage`).
pub const CHROME_PANEL_BOTTOM: &str = "PANELBTM";
/// The three chrome images of `HdChrome`, in `HdChrome` order.
pub const CHROME_IMAGES: [&str; 3] = [CHROME_FRAME, CHROME_PANEL_TOP, CHROME_PANEL_BOTTOM];

/// Nominal logical size of a UI box prototype.
pub const UI_PROTOTYPE_WIDTH: i32 = 64;
/// Nominal logical height of a UI box prototype.
pub const UI_PROTOTYPE_HEIGHT: i32 = 16;

/// Extracts every `MAX.RES` interface picture at `scale`.
///
/// The three chrome images of `HdChrome` are emitted first (in
/// [`CHROME_IMAGES`] order), then every further picture in archive order.
/// Returns the number of assets written (537 at either scale).
pub fn extract(data: &GameData, scale: u32, sink: &mut impl AssetSink) -> Result<usize> {
    let frame = data.big_image(CHROME_FRAME)?;
    let panel_top = data.simple_image(CHROME_PANEL_TOP)?;
    let panel_bottom = data.simple_image(CHROME_PANEL_BOTTOM)?;
    let window = window_palette(&frame);
    let mut written = 0;

    for (resource, width, height, rgba, palette) in [
        (
            CHROME_FRAME,
            u32::from(frame.width as u16),
            u32::from(frame.height as u16),
            big_image_rgba(&frame),
            palette_of_big(&frame),
        ),
        (
            CHROME_PANEL_TOP,
            u32::from(panel_top.width as u16),
            u32::from(panel_top.height as u16),
            simple_image_rgba(&panel_top, &frame),
            window.clone(),
        ),
        (
            CHROME_PANEL_BOTTOM,
            u32::from(panel_bottom.width as u16),
            u32::from(panel_bottom.height as u16),
            simple_image_rgba(&panel_bottom, &frame),
            window.clone(),
        ),
    ] {
        sink.asset(chrome_asset(
            resource, width, height, &rgba, scale, &palette,
        )?)?;
        written += 1;
    }

    for image in data.ui_images() {
        if CHROME_IMAGES.contains(&image.name.as_str()) {
            continue;
        }

        let decoded = data.ui_image(&image)?;
        let (width, height, rgba, palette) = match (decoded, image.kind) {
            (UiImageData::Simple(simple), UiImageKind::Simple) => (
                u32::from(simple.width as u16),
                u32::from(simple.height as u16),
                simple_image_rgba(&simple, &frame),
                window.clone(),
            ),
            (UiImageData::Big(big), UiImageKind::Big) => (
                u32::from(big.width as u16),
                u32::from(big.height as u16),
                big_image_rgba(&big),
                palette_of_big(&big),
            ),
            (data, kind) => anyhow::bail!(
                "`{}` decoded as {:?}, classified as {kind:?}",
                image.name,
                match data {
                    UiImageData::Simple(_) => "Simple",
                    UiImageData::Big(_) => "Big",
                }
            ),
        };

        sink.asset(chrome_asset(
            &image.name,
            width,
            height,
            &rgba,
            scale,
            &palette,
        )?)?;
        written += 1;
    }

    Ok(written)
}

/// The `FRAMEPIC` window background as RGBA8 (its own palette, fully opaque).
pub fn frame_rgba(frame: &BigImage) -> (u32, u32, Vec<u8>) {
    let width = u32::from(frame.width as u16);
    let height = u32::from(frame.height as u16);

    (width, height, big_image_rgba(frame))
}

/// A `SimpleImage` panel over the window palette of `frame`.
///
/// The transparent index of the image becomes `A = 0`, exactly like
/// `ChromeSource::image_color` returning `None` for it.
pub fn panel_rgba(panel: &SimpleImage, frame: &BigImage) -> (u32, u32, Vec<u8>) {
    let width = u32::from(panel.width as u16);
    let height = u32::from(panel.height as u16);

    (width, height, simple_image_rgba(panel, frame))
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

/// The opaque RGBA picture of a `BigImage` (its own palette).
fn big_image_rgba(image: &BigImage) -> Vec<u8> {
    let width = u32::from(image.width as u16);
    let height = u32::from(image.height as u16);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);

    for y in 0..height {
        for x in 0..width {
            let rgb = image.rgb(x, y).unwrap_or([0, 0, 0]);

            rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
        }
    }

    rgba
}

/// The RGBA picture of a `SimpleImage` over the window palette of `frame`
/// (the transparent index is `A = 0`).
fn simple_image_rgba(image: &SimpleImage, frame: &BigImage) -> Vec<u8> {
    let width = u32::from(image.width as u16);
    let height = u32::from(image.height as u16);
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);

    for y in 0..height {
        for x in 0..width {
            match image.pixel(x, y) {
                Some(index) if index != image.transparent => {
                    let rgb = frame.color(index);

                    rgba.extend_from_slice(&[rgb[0], rgb[1], rgb[2], 255]);
                }
                _ => rgba.extend_from_slice(&[0, 0, 0, 0]),
            }
        }
    }

    rgba
}

/// The window palette (`FRAMEPIC`'s own palette) as a quantizer table.
fn window_palette(frame: &BigImage) -> MapPalette {
    let mut rgb = [[0_u8; 3]; 256];

    for (index, slot) in rgb.iter_mut().enumerate() {
        *slot = frame.color(index as u8);
    }

    MapPalette::from_rgb(rgb)
}

/// The own palette of a `BigImage` as a quantizer table.
fn palette_of_big(image: &BigImage) -> MapPalette {
    let mut rgb = [[0_u8; 3]; 256];

    for (index, slot) in rgb.iter_mut().enumerate() {
        *slot = image.color(index as u8);
    }

    MapPalette::from_rgb(rgb)
}

/// xBRZ `×scale` + own-palette quantization + exact nearest coverage.
///
/// The source picture is the identity RGBA of the record; the output is the
/// `×scale` picture with every opaque texel replaced by its nearest colour of
/// `palette` (tie: lower index) and every texel that was transparent in the
/// source cut out (`A = 0`). Coverage is the exact nearest upscale, so the
/// silhouette of a button never drifts.
fn chrome_asset(
    resource: &str,
    width: u32,
    height: u32,
    rgba: &[u8],
    scale: u32,
    palette: &MapPalette,
) -> Result<Asset> {
    anyhow::ensure!(scale == 2 || scale == 4, "chrome runs at x2 or x4");
    anyhow::ensure!(
        rgba.len() == width as usize * height as usize * 4,
        "`{resource}`: {} bytes for {width}x{height}",
        rgba.len()
    );

    // xBRZ blends neighbouring RGB values; a transparent texel is `(0, 0, 0, 0)`
    // and would drag a black fringe into the edge. A cut-out has no visible
    // colour, so it is filled with the nearest opaque colour before the upscale
    // and restored from the exact source coverage afterwards.
    let filled = fill_transparent(rgba, width, height);
    let upscaled = xbrz_upscale(&filled, width, height, scale)?;
    let out = quantize_with_coverage(
        &upscaled,
        width * scale,
        height * scale,
        rgba,
        width,
        height,
        scale,
        palette,
    );

    Asset::new(
        chrome_tag(resource, scale),
        width * scale,
        height * scale,
        out,
    )
}

/// Replaces the RGB of every `A = 0` texel with the nearest opaque colour of its
/// row (left, then right) or column — a deterministic fill for the upscaler.
fn fill_transparent(rgba: &[u8], width: u32, height: u32) -> Vec<u8> {
    if rgba.chunks_exact(4).all(|texel| texel[3] != 0) {
        return rgba.to_vec();
    }

    let width = width as usize;
    let height = height as usize;
    let mut out = rgba.to_vec();

    for y in 0..height {
        for x in 0..width {
            let at = (y * width + x) * 4;

            if out[at + 3] != 0 {
                continue;
            }

            let mut replacement = None;

            for step in 1..width {
                if let Some(px) = x.checked_sub(step) {
                    let candidate = (y * width + px) * 4;

                    if out[candidate + 3] != 0 {
                        replacement = Some([
                            out[candidate],
                            out[candidate + 1],
                            out[candidate + 2],
                        ]);
                        break;
                    }
                }

                let px = x + step;

                if px < width {
                    let candidate = (y * width + px) * 4;

                    if out[candidate + 3] != 0 {
                        replacement = Some([
                            out[candidate],
                            out[candidate + 1],
                            out[candidate + 2],
                        ]);
                        break;
                    }
                }
            }

            if replacement.is_none() {
                'column: for step in 1..height {
                    for py in [
                        y.checked_sub(step),
                        (y + step < height).then_some(y + step),
                    ] {
                        let Some(py) = py else {
                            continue;
                        };
                        let candidate = (py * width + x) * 4;

                        if out[candidate + 3] != 0 {
                            replacement = Some([
                                out[candidate],
                                out[candidate + 1],
                                out[candidate + 2],
                            ]);
                            break 'column;
                        }
                    }
                }
            }

            if let Some(rgb) = replacement {
                out[at..at + 3].copy_from_slice(&rgb);
            }

            // The alpha stays zero: the fill is only for the upscaler.
        }
    }

    out
}

/// Quantizes an xBRZ picture into `palette` with the exact source coverage.
#[allow(clippy::too_many_arguments)]
fn quantize_with_coverage(
    upscaled: &[u8],
    width: u32,
    height: u32,
    source: &[u8],
    source_width: u32,
    source_height: u32,
    scale: u32,
    palette: &MapPalette,
) -> Vec<u8> {
    let mut out = vec![0_u8; (width * height * 4) as usize];
    let mut cache: HashMap<u32, [u8; 3]> = HashMap::new();

    for y in 0..height {
        for x in 0..width {
            let source_x = x / scale;
            let source_y = y / scale;
            let source_at =
                ((source_y.min(source_height - 1) * source_width + source_x.min(source_width - 1))
                    * 4) as usize;
            let at = ((y * width + x) * 4) as usize;

            if source[source_at + 3] == 0 {
                continue;
            }

            let key =
                (u32::from(upscaled[at]) << 16) | (u32::from(upscaled[at + 1]) << 8) | u32::from(upscaled[at + 2]);
            let color = *cache.entry(key).or_insert_with(|| {
                palette.color(palette.nearest([
                    upscaled[at],
                    upscaled[at + 1],
                    upscaled[at + 2],
                ]))
            });

            out[at..at + 3].copy_from_slice(&color);
            out[at + 3] = u8::MAX;
        }
    }

    out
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
