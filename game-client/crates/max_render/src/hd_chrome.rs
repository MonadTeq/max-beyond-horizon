//! HD window chrome and UI box skins (`docs/development/remaster-hd.md`
//! §R5).
//!
//! The 1:1 window chrome and the client's menus are drawn from `MAX.RES`
//! interface images: [`CHROME_FRAME`] (`FRAMEPIC`, a 640×480 `BigImage` with its
//! own palette) plus `PANELTOP`/`PANELBTM` and the button/menu images over the
//! window palette. Chrome has no team colours, no brightness levels and no
//! palette cycles, so — like an R3 terrain tile — an HD remaster is a plain
//! **pre-baked RGBA8 texture** per image, resolved through the R1 loader with
//! the [`chrome_image_tag`] convention.
//!
//! This module is the presentation-side substitute:
//!
//! * [`HdChrome`] holds the HD frame, the two panel halves and any named
//!   button/menu image. [`HdChrome::load`] resolves `chrome_FRAMEPIC_x<S>` /
//!   `chrome_PANELTOP_x<S>` / `chrome_PANELBTM_x<S>`; [`HdChrome::load_with`]
//!   adds further `MAX.RES` images by name (buttons, menus, dialogs).
//! * [`HdChrome::draw_frame`], [`HdChrome::draw_panel`] and
//!   [`HdChrome::draw_image`] sample the HD texture into the render frame with
//!   the R3 equal-block mapping (identical to
//!   [`HdTerrainAtlas::render_tile_into`](crate::hd_terrain::HdTerrainAtlas::render_tile_into)),
//!   so a texture authored at `×S` lands 1:1 on the `640·S × 480·S` frame.
//!   Each returns `None` when that asset has no HD texture: the caller then
//!   draws the original palette image, i.e. the fallback is **per asset** — a
//!   partial remaster still renders. The `*_with_fallback` drawers do that
//!   themselves from a [`ChromeSource`] (the real `MAX.RES` `BigImage`/
//!   `SimpleImage` over the `FRAMEPIC` window palette): at `S = 1` they are the
//!   byte-for-byte 1:1 picture, in the HD modes the nearest `×S` upscale of it.
//! * [`HdUiSkin`] is the same idea for the procedural boxes of
//!   [`crate::ui::render_ui`] (buttons, fields, lists, panels, selection),
//!   resolved with [`ui_skin_tag`]; [`crate::ui::render_ui_with_skin`] draws it.
//!
//! Two invariants keep `S = 1` and input handling untouched:
//!
//! 1. **Layout is always 640×480.** [`crate::layout`] constants are logical; the
//!    only place `S` enters chrome drawing is [`HdChrome::render_rect`] /
//!    [`scaled_rect`] (`×S` at output). Hit tests and clicks keep using the
//!    logical rectangles, as in `ScreenGeometry::window_to_frame` (which divides
//!    by `S`).
//! 2. **`PixelPerfect` never touches HD.** A `PixelPerfect` [`HdChrome`] or
//!    [`HdUiSkin`] loads nothing (and any injected texture is ignored), so the
//!    byte-for-byte 1:1 path and the golden frames cannot drift.
//!
//! This is presentation only. Nothing here is imported by `max_core`.

use std::collections::BTreeMap;

use max_assets::image::{BigImage, SimpleImage};
use max_assets::remaster::{chrome_image_tag, ui_skin_tag, RemasterCache, RemasterTexture};

use crate::buffer::{PixelRect, Rgba, RgbaBuffer};
use crate::layout;
use crate::render_scale::RenderScale;
use crate::ui::{Rect, UiBox, UiBoxPainter};

/// `MAX.RES` name of the full-screen window background (`BigImage`).
pub const CHROME_FRAME: &str = "FRAMEPIC";
/// `MAX.RES` name of the top half of the left panel (`SimpleImage`).
pub const CHROME_PANEL_TOP: &str = "PANELTOP";
/// `MAX.RES` name of the bottom half of the left panel (`SimpleImage`).
pub const CHROME_PANEL_BOTTOM: &str = "PANELBTM";

/// Logical rectangle of [`CHROME_PANEL_TOP`]: the top of the left side panel.
pub const PANEL_TOP_RECT: Rect = Rect::new(
    0,
    0,
    layout::SIDE_PANEL_WIDTH,
    layout::SIDE_PANEL_TOP_HEIGHT,
);
/// Logical rectangle of [`CHROME_PANEL_BOTTOM`]: everything below the top half
/// down to the window bottom (239 + 241 = the 480 px window).
pub const PANEL_BOTTOM_RECT: Rect = Rect::new(
    0,
    layout::SIDE_PANEL_TOP_HEIGHT,
    layout::SIDE_PANEL_WIDTH,
    layout::WINDOW_HEIGHT - layout::SIDE_PANEL_TOP_HEIGHT,
);

// The `hd_chrome` body is split by concern into private child modules (HR-2.2);
// their items are re-exported below, so the `crate::hd_chrome::*` paths are
// unchanged.
mod bank;
mod image;
mod source;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::bank::HdChrome;
pub(crate) use self::image::stretch_sampled;
pub use self::image::{
    scaled_pixel_rect, scaled_pixel_rect_by, scaled_rect, scaled_rect_by, stretch_into,
    stretch_into_clipped, HdImage,
};
pub use self::source::{ChromePanel, ChromeSource};

/// HD skins for the procedural UI boxes of [`crate::ui::render_ui`], one texture
/// per [`UiBox`] slot.
///
/// A slot without a texture falls back per part: the box is drawn procedurally
/// by the theme. The hover and disabled button states additionally fall back to
/// the base [`UiBox::Button`] skin, so one button texture already keeps the
/// buttons HD while the other states stay procedural (accent/border semantics
/// preserved).
///
/// Like [`HdChrome`], a `PixelPerfect` skin never paints — `S = 1` is exactly
/// [`crate::ui::render_ui`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdUiSkin {
    scale: RenderScale,
    parts: BTreeMap<UiBox, HdImage>,
}

impl HdUiSkin {
    /// A skin with no HD art: every box is procedural.
    pub fn empty(scale: RenderScale) -> Self {
        Self {
            scale,
            parts: BTreeMap::new(),
        }
    }

    /// A skin from already decoded textures (tests, or callers that resolve
    /// assets themselves).
    pub fn with_parts(
        scale: RenderScale,
        parts: impl IntoIterator<Item = (UiBox, HdImage)>,
    ) -> Self {
        Self {
            scale,
            parts: parts.into_iter().collect(),
        }
    }

    /// Loads every [`UiBox::ALL`] slot from the remaster root.
    ///
    /// The tag of a slot is [`ui_skin_tag(part.name(), scale.scale())`](ui_skin_tag);
    /// a slot that does not resolve stays procedural. In
    /// [`RenderScale::PixelPerfect`] nothing is loaded.
    pub fn load(cache: &RemasterCache, scale: RenderScale) -> Self {
        if !scale.is_hd() {
            return Self::empty(scale);
        }

        let parts = UiBox::ALL
            .into_iter()
            .filter_map(|part| {
                cache
                    .resolve(&ui_skin_tag(part.name(), scale.scale()))
                    .as_ref()
                    .and_then(HdImage::from_texture)
                    .map(|image| (part, image))
            })
            .collect();

        Self { scale, parts }
    }

    /// Presentation scale this skin was loaded for.
    pub fn scale(&self) -> RenderScale {
        self.scale
    }

    /// `true` in the HD modes (`S > 1`), where the skin may paint.
    pub fn is_hd(&self) -> bool {
        self.scale.is_hd()
    }

    /// `true` when no slot has HD art.
    pub fn is_empty(&self) -> bool {
        self.parts.is_empty()
    }

    /// Number of loaded slot textures (`0..=UiBox::ALL.len()`).
    pub fn part_count(&self) -> usize {
        self.parts.len()
    }

    /// HD texture of a slot, if loaded (no state fallback here).
    pub fn part(&self, part: UiBox) -> Option<&HdImage> {
        self.parts.get(&part)
    }

    /// Texture used to paint `part`, with the button-state fallback.
    fn image_for(&self, part: UiBox) -> Option<&HdImage> {
        self.parts.get(&part).or_else(|| match part {
            UiBox::ButtonHover | UiBox::ButtonDisabled => self.parts.get(&UiBox::Button),
            _ => None,
        })
    }
}

impl UiBoxPainter for HdUiSkin {
    fn paint_box(&self, dst: &mut RgbaBuffer, rect: Rect, part: UiBox) -> bool {
        if !self.is_hd() || rect.is_empty() {
            return false;
        }

        let Some(image) = self.image_for(part) else {
            return false;
        };

        stretch_into(dst, image, rect.into());

        true
    }
}

#[cfg(test)]
#[path = "hd_chrome_tests.rs"]
mod tests;
