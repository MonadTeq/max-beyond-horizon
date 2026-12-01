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
//!
//! **Phase 5 — hybrid interface (owner decision 2026-12-01).** The class is split
//! by source area ([`crate::hybrid`]): every `BigImage` plus every `SimpleImage`
//! of at least 6400 px² (81 pictures) takes the accepted external-AI ×4 render as
//! its ×4 source and that picture decimated 2:1 by nearest as its ×2 source; the
//! remaining 455 small pictures keep the xBRZ pipeline above. `extract --ui-mode
//! hybrid` assembles both branches deterministically from the game data plus the
//! AI artifact, and `check` replays the same assembly, so the hybrid bank stays
//! reproducible.

use std::collections::HashMap;

use anyhow::Result;
use max_assets::image::{BigImage, SimpleImage};
use max_assets::interface::{UiImageData, UiImageKind};
use max_render::buffer::RgbaBuffer;
use max_render::ui::{render_ui, Button, ListBox, Rect, TextBox, UiBox, UiState, UiTheme, Widget};

use crate::background::Background;
use crate::bank::{chrome_tag, ui_tag, Asset, AssetSink};
use crate::data::GameData;
use crate::hybrid::{self, AiSource, UiMode};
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

/// One interface picture of `MAX.RES` with its identity RGBA and its palette.
///
/// The identity RGBA is the picture the game draws: opaque for a `BigImage`,
/// `A = 0` on the transparent index of a `SimpleImage`. The palette is the one
/// the picture's colours are quantized to — the picture's own palette for a
/// `BigImage`, the `FRAMEPIC` window palette for a `SimpleImage`. `kind` is the
/// record format the classifier assigned; the hybrid split of [`crate::hybrid`]
/// needs it (every `BigImage` is a large picture).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Picture {
    /// `MAX.RES` name, verbatim (the `<RES>` of the `chrome_*` tag).
    pub name: String,
    /// Record format (`SimpleImage` / `BigImage`).
    pub kind: UiImageKind,
    /// Width in the original data.
    pub width: u32,
    /// Height in the original data.
    pub height: u32,
    /// Identity RGBA8 pixels.
    pub rgba: Vec<u8>,
    /// Quantization target.
    pub palette: MapPalette,
}

/// Every interface picture of `MAX.RES`, in bank order (536 records).
///
/// The three `HdChrome` pictures come first (`FRAMEPIC`, `PANELTOP`, `PANELBTM`),
/// then every further archive picture. The order is fixed, so `extract`, the
/// external-AI preview and the quantizer see one list; the classifier is the
/// shared `max_assets::interface` one.
pub fn pictures(data: &GameData) -> Result<Vec<Picture>> {
    let frame = data.big_image(CHROME_FRAME)?;
    let panel_top = data.simple_image(CHROME_PANEL_TOP)?;
    let panel_bottom = data.simple_image(CHROME_PANEL_BOTTOM)?;
    let window = window_palette(&frame);
    let mut out = Vec::with_capacity(536);

    for (name, width, height, rgba, palette) in [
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
        out.push(Picture {
            name: name.to_string(),
            kind: if name == CHROME_FRAME {
                UiImageKind::Big
            } else {
                UiImageKind::Simple
            },
            width,
            height,
            rgba,
            palette,
        });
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

        out.push(Picture {
            name: image.name,
            kind: image.kind,
            width,
            height,
            rgba,
            palette,
        });
    }

    Ok(out)
}

/// Extracts every `MAX.RES` interface picture at `scale`.
///
/// The three chrome images of `HdChrome` are emitted first (in
/// [`CHROME_IMAGES`] order), then every further picture in archive order.
/// Returns the number of assets written (536 at either scale).
///
/// `ui_mode` selects the pipeline: [`UiMode::Xbrz`] is the deterministic bank
/// (every picture through xBRZ + own palette), [`UiMode::Hybrid`] takes the large
/// pictures from the accepted AI ×4 artifact (`ai`, required) and keeps xBRZ for
/// the small ones ([`crate::hybrid`]).
pub fn extract(
    data: &GameData,
    scale: u32,
    ui_mode: UiMode,
    ai: Option<&AiSource>,
    sink: &mut impl AssetSink,
) -> Result<usize> {
    if ui_mode == UiMode::Hybrid {
        anyhow::ensure!(
            ai.is_some(),
            "the hybrid UI mode needs the accepted AI x4 sources (`--in` artifact)"
        );
    }

    let mut written = 0;

    for picture in pictures(data)? {
        let asset = match (ui_mode, ai) {
            (UiMode::Hybrid, Some(ai)) if hybrid::is_large(&picture) => {
                hybrid::asset(&picture, scale, ai)?
            }
            _ => chrome_asset(&picture, scale)?,
        };

        sink.asset(asset)?;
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
fn chrome_asset(picture: &Picture, scale: u32) -> Result<Asset> {
    anyhow::ensure!(scale == 2 || scale == 4, "chrome runs at x2 or x4");
    anyhow::ensure!(
        picture.rgba.len() == picture.width as usize * picture.height as usize * 4,
        "`{}`: {} bytes for {}x{}",
        picture.name,
        picture.rgba.len(),
        picture.width,
        picture.height
    );

    // xBRZ blends neighbouring RGB values; a transparent texel is `(0, 0, 0, 0)`
    // and would drag a black fringe into the edge. A cut-out has no visible
    // colour, so it is filled with the nearest opaque colour before the upscale
    // and restored from the exact source coverage afterwards.
    let filled = fill_transparent(&picture.rgba, picture.width, picture.height);
    let upscaled = xbrz_upscale(&filled, picture.width, picture.height, scale)?;
    let out = quantize_with_coverage(
        &upscaled,
        picture.width * scale,
        picture.height * scale,
        &picture.rgba,
        picture.width,
        picture.height,
        scale,
        &picture.palette,
    );

    Asset::new(
        chrome_tag(&picture.name, scale),
        picture.width * scale,
        picture.height * scale,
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
                        replacement =
                            Some([out[candidate], out[candidate + 1], out[candidate + 2]]);
                        break;
                    }
                }

                let px = x + step;

                if px < width {
                    let candidate = (y * width + px) * 4;

                    if out[candidate + 3] != 0 {
                        replacement =
                            Some([out[candidate], out[candidate + 1], out[candidate + 2]]);
                        break;
                    }
                }
            }

            if replacement.is_none() {
                'column: for step in 1..height {
                    for py in [y.checked_sub(step), (y + step < height).then_some(y + step)] {
                        let Some(py) = py else {
                            continue;
                        };
                        let candidate = (py * width + x) * 4;

                        if out[candidate + 3] != 0 {
                            replacement =
                                Some([out[candidate], out[candidate + 1], out[candidate + 2]]);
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
            let source_at = ((source_y.min(source_height - 1) * source_width
                + source_x.min(source_width - 1))
                * 4) as usize;
            let at = ((y * width + x) * 4) as usize;

            if source[source_at + 3] == 0 {
                continue;
            }

            let key = (u32::from(upscaled[at]) << 16)
                | (u32::from(upscaled[at + 1]) << 8)
                | u32::from(upscaled[at + 2]);
            let color = *cache.entry(key).or_insert_with(|| {
                palette.color(palette.nearest([upscaled[at], upscaled[at + 1], upscaled[at + 2]]))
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

/// The identity picture flattened onto `background`, at its **source** size.
///
/// This is exactly what an external upscaler is allowed to see for an interface
/// picture: the palette-expanded RGBA, with the cut-out of a `SimpleImage` filled
/// by the opaque background (Real-ESRGAN reads a transparent field as black).
pub fn preview_rgba(picture: &Picture, background: Background) -> Vec<u8> {
    let mut rgba = picture.rgba.clone();

    background.composite(&mut rgba);

    rgba
}

/// One line of the external-AI UI quantization report.
#[derive(Debug, Clone, Default, PartialEq, Eq, serde::Serialize)]
pub struct UiQuantizeStats {
    /// `MAX.RES` name.
    pub name: String,
    /// Source width.
    pub width: u32,
    /// Source height.
    pub height: u32,
    /// Scale the AI picture was quantized at.
    pub scale: u32,
    /// Covered (opaque) source texels.
    pub covered: usize,
    /// Covered texels whose quantized colour equals the identity colour.
    pub exact: usize,
    /// Texels whose coverage differs from the exact nearest source coverage.
    pub coverage_mismatch: usize,
    /// Output texels whose colour is not a picture-palette entry (must be 0).
    pub palette_escapes: u64,
    /// Distinct palette indices the source picture uses.
    pub source_indices: usize,
    /// Distinct palette indices the quantized result uses.
    pub result_indices: usize,
    /// Largest per-channel difference from the identity colour.
    pub max_delta: u8,
    /// Sum of the per-channel differences over covered texels.
    pub sum_delta: u64,
}

impl UiQuantizeStats {
    /// Share of covered texels that kept the identity colour (`0..=1`).
    pub fn exact_ratio(&self) -> f64 {
        if self.covered == 0 {
            0.0
        } else {
            self.exact as f64 / self.covered as f64
        }
    }

    /// Mean per-channel difference from the identity colour.
    pub fn mean_delta(&self) -> f64 {
        if self.covered == 0 {
            0.0
        } else {
            self.sum_delta as f64 / (self.covered as f64 * 3.0)
        }
    }
}

/// Quantizes an external AI picture of an interface picture into its own palette.
///
/// This is the Phase 2 tile rule applied to the R5 picture class: every output
/// texel is mapped to the **nearest colour of the picture's palette** (own palette
/// for a `BigImage`, the window palette for a `SimpleImage`; equal distance goes
/// to the lower index), and the coverage is the exact nearest upscale of the
/// **source** alpha, so a cut-out stays a cut-out and the silhouette cannot drift.
/// The AI picture must be exactly `×scale` of the source: a resize would move the
/// silhouette, and coverage is taken from the original anyway.
pub fn quantize_external(
    picture: &Picture,
    scale: u32,
    rgba: &[u8],
) -> Result<(Vec<u8>, UiQuantizeStats)> {
    anyhow::ensure!(scale == 2 || scale == 4, "UI quantization runs at x2 or x4");

    let width = picture.width * scale;
    let height = picture.height * scale;

    anyhow::ensure!(
        rgba.len() == width as usize * height as usize * 4,
        "`{}`: AI picture is {} bytes, expected {}x{} RGBA",
        picture.name,
        rgba.len(),
        width,
        height
    );

    let mut out = vec![0_u8; (width * height * 4) as usize];
    let mut stats = UiQuantizeStats {
        name: picture.name.clone(),
        width: picture.width,
        height: picture.height,
        scale,
        ..UiQuantizeStats::default()
    };
    let mut cache: HashMap<u32, (u8, [u8; 3])> = HashMap::new();
    let mut source_cache: HashMap<u32, u8> = HashMap::new();
    let mut source_indices = [false; 256];
    let mut result_indices = [false; 256];

    for y in 0..height {
        for x in 0..width {
            let source_x = x / scale;
            let source_y = y / scale;
            let source_at = ((source_y * picture.width + source_x) * 4) as usize;
            let at = ((y * width + x) * 4) as usize;

            if picture.rgba[source_at + 3] == 0 {
                // A cut-out: the output stays fully transparent. The AI field is
                // skipped before it can become a palette index.
                if out[at + 3] != 0 {
                    stats.coverage_mismatch += 1;
                }

                continue;
            }

            stats.covered += 1;

            let key = (u32::from(rgba[at]) << 16)
                | (u32::from(rgba[at + 1]) << 8)
                | u32::from(rgba[at + 2]);
            let (index, color) = *cache.entry(key).or_insert_with(|| {
                let index = picture
                    .palette
                    .nearest([rgba[at], rgba[at + 1], rgba[at + 2]]);

                (index, picture.palette.color(index))
            });

            if !picture.palette.contains(color) {
                // Cannot happen by construction (`color` comes from the palette),
                // but the report must be able to see a change.
                stats.palette_escapes += 1;
            }

            out[at..at + 3].copy_from_slice(&color);
            out[at + 3] = u8::MAX;

            let source_rgb = [
                picture.rgba[source_at],
                picture.rgba[source_at + 1],
                picture.rgba[source_at + 2],
            ];
            let source_key = (u32::from(source_rgb[0]) << 16)
                | (u32::from(source_rgb[1]) << 8)
                | u32::from(source_rgb[2]);
            let source_index = *source_cache
                .entry(source_key)
                .or_insert_with(|| picture.palette.nearest(source_rgb));

            source_indices[usize::from(source_index)] = true;
            result_indices[usize::from(index)] = true;

            let delta = source_rgb
                .iter()
                .zip(color.iter())
                .map(|(source, derived)| source.abs_diff(*derived))
                .max()
                .unwrap_or(0);

            stats.max_delta = stats.max_delta.max(delta);
            stats.sum_delta += source_rgb
                .iter()
                .zip(color.iter())
                .map(|(source, derived)| u64::from(source.abs_diff(*derived)))
                .sum::<u64>();

            if color == source_rgb {
                stats.exact += 1;
            }
        }
    }

    stats.source_indices = source_indices.iter().filter(|used| **used).count();
    stats.result_indices = result_indices.iter().filter(|used| **used).count();

    Ok((out, stats))
}

#[cfg(test)]
#[path = "chrome_tests.rs"]
mod tests;
