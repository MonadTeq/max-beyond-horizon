//! The HD chrome bank: the HD frame, the two panel halves and the named
//! `MAX.RES` interface images, with per-asset fallback.
//!
//! Split from `hd_chrome` under HR-2.2; behaviour-neutral.

use super::*;

/// HD chrome assets of one presentation scale, with per-asset fallback.
///
/// A drawer without the `_with_fallback` suffix returns `None` for an asset
/// without an HD texture and leaves the original `MAX.RES` path to the caller.
/// The `_with_fallback` drawers ([`Self::draw_frame_with_fallback`], …) draw the
/// original palette image from a [`ChromeSource`] themselves — stretched by `S`
/// with the same mapping — so a partial remaster renders at every scale.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdChrome {
    scale: RenderScale,
    frame: Option<HdImage>,
    panel_top: Option<HdImage>,
    panel_bottom: Option<HdImage>,
    /// Additional `MAX.RES` images by resource name (buttons, menus, dialogs).
    images: BTreeMap<String, HdImage>,
}

impl HdChrome {
    /// A chrome bank with no HD assets: every drawer falls back.
    pub fn empty(scale: RenderScale) -> Self {
        Self {
            scale,
            frame: None,
            panel_top: None,
            panel_bottom: None,
            images: BTreeMap::new(),
        }
    }

    /// A chrome bank from already decoded images (tests, or callers that resolve
    /// assets themselves).
    pub fn with_images(
        scale: RenderScale,
        frame: Option<HdImage>,
        panel_top: Option<HdImage>,
        panel_bottom: Option<HdImage>,
        images: BTreeMap<String, HdImage>,
    ) -> Self {
        Self {
            scale,
            frame,
            panel_top,
            panel_bottom,
            images,
        }
    }

    /// Loads `FRAMEPIC`/`PANELTOP`/`PANELBTM` from the remaster root.
    ///
    /// For each resource the R1 cache is asked for
    /// [`chrome_image_tag(resource, scale.scale())`](chrome_image_tag). A tag the
    /// manifest does not list, a missing `.ktx2`, a transcode failure or an
    /// empty texture leaves that asset on the original `MAX.RES` image — the
    /// fallback is per asset and never aborts the load.
    ///
    /// In [`RenderScale::PixelPerfect`] nothing is loaded: `S = 1` is the
    /// byte-for-byte path and never enters the HD layer.
    pub fn load(cache: &RemasterCache, scale: RenderScale) -> Self {
        Self::load_with(cache, scale, &[])
    }

    /// The same, plus the named `MAX.RES` interface images (`names`, e.g.
    /// `["ENDTRN_U", "MNUBTN"]`) resolved with the same tag convention.
    ///
    /// Names are stored verbatim and can be drawn by [`Self::draw_image`];
    /// names that do not resolve are simply absent (per-asset fallback).
    pub fn load_with(cache: &RemasterCache, scale: RenderScale, names: &[&str]) -> Self {
        if !scale.is_hd() {
            return Self::empty(scale);
        }

        let resolve = |resource: &str| {
            cache
                .resolve(&chrome_image_tag(resource, scale.scale()))
                .as_ref()
                .and_then(HdImage::from_texture)
        };
        let images = names
            .iter()
            .filter_map(|name| resolve(name).map(|image| ((*name).to_string(), image)))
            .collect();

        Self {
            scale,
            frame: resolve(CHROME_FRAME),
            panel_top: resolve(CHROME_PANEL_TOP),
            panel_bottom: resolve(CHROME_PANEL_BOTTOM),
            images,
        }
    }

    /// Presentation scale this bank was loaded for.
    pub fn scale(&self) -> RenderScale {
        self.scale
    }

    /// `true` in the HD modes (`S > 1`), where the drawers may substitute.
    pub fn is_hd(&self) -> bool {
        self.scale.is_hd()
    }

    /// HD window background, if loaded.
    pub fn frame(&self) -> Option<&HdImage> {
        self.frame.as_ref()
    }

    /// HD top half of the left panel, if loaded.
    pub fn panel_top(&self) -> Option<&HdImage> {
        self.panel_top.as_ref()
    }

    /// HD bottom half of the left panel, if loaded.
    pub fn panel_bottom(&self) -> Option<&HdImage> {
        self.panel_bottom.as_ref()
    }

    /// HD version of the named chrome image, if loaded.
    pub fn image(&self, name: &str) -> Option<&HdImage> {
        self.images.get(name)
    }

    /// Number of loaded HD assets (`0..=3 + named images`).
    pub fn hd_count(&self) -> usize {
        usize::from(self.frame.is_some())
            + usize::from(self.panel_top.is_some())
            + usize::from(self.panel_bottom.is_some())
            + self.images.len()
    }

    /// Resident bytes of the decoded HD chrome (RGBA8, 4 B per texel).
    ///
    /// The remaster VRAM budget (`remaster-hd.md` §R7, `r0-measurements.md`
    /// §2.1) counts every decoded texture that stays in memory for the match;
    /// the chrome is one of those classes.
    pub fn bytes(&self) -> usize {
        self.frame
            .iter()
            .chain(self.panel_top.iter())
            .chain(self.panel_bottom.iter())
            .chain(self.images.values())
            .map(|image| image.pixels().len())
            .sum()
    }

    /// The whole render frame: `640·S × 480·S` pixels.
    pub fn frame_rect(&self) -> PixelRect {
        scaled_rect(
            Rect::new(0, 0, layout::WINDOW_WIDTH, layout::WINDOW_HEIGHT),
            self.scale,
        )
    }

    /// The whole render frame at a raw render factor (`×S·aa` in the SSAA pass).
    pub fn frame_rect_at(&self, factor: u32) -> PixelRect {
        scaled_rect_by(
            Rect::new(0, 0, layout::WINDOW_WIDTH, layout::WINDOW_HEIGHT),
            factor,
        )
    }

    /// Render-pixel rectangle of a logical 640×480 rectangle at this bank's
    /// scale. This is the only place `S` changes layout.
    pub fn render_rect(&self, rect: Rect) -> PixelRect {
        scaled_rect(rect, self.scale)
    }

    /// [`Self::render_rect`] at a raw render factor (the SSAA pass).
    pub fn render_rect_at(&self, rect: Rect, factor: u32) -> PixelRect {
        scaled_rect_by(rect, factor)
    }

    /// Draws the HD `FRAMEPIC` over the whole render frame.
    ///
    /// Returns `None` when there is no HD frame (or at `S = 1`): the caller then
    /// draws the original palette `BigImage`. `Some(painted)` on success.
    pub fn draw_frame(&self, dst: &mut RgbaBuffer) -> Option<u32> {
        self.draw_frame_at(dst, self.scale.scale())
    }

    /// [`Self::draw_frame`] at a raw render factor: the `×S` HD texture is
    /// stretched over the `×S·aa` frame, i.e. every texel becomes an `aa × aa`
    /// block (the nearest `×aa` of the HD picture, SSAA pass).
    pub fn draw_frame_at(&self, dst: &mut RgbaBuffer, factor: u32) -> Option<u32> {
        if !self.is_hd() {
            return None;
        }

        let image = self.frame.as_ref()?;

        Some(stretch_into(dst, image, self.frame_rect_at(factor)))
    }

    /// Draws one HD panel half into its logical rectangle (`×S`).
    ///
    /// `None` — no HD panel: the original `SimpleImage` over the window palette
    /// is the fallback.
    pub fn draw_panel(&self, dst: &mut RgbaBuffer, part: ChromePanel) -> Option<u32> {
        self.draw_panel_at(dst, part, self.scale.scale())
    }

    /// [`Self::draw_panel`] at a raw render factor (the SSAA pass).
    pub fn draw_panel_at(
        &self,
        dst: &mut RgbaBuffer,
        part: ChromePanel,
        factor: u32,
    ) -> Option<u32> {
        if !self.is_hd() {
            return None;
        }

        let image = match part {
            ChromePanel::Top => self.panel_top.as_ref()?,
            ChromePanel::Bottom => self.panel_bottom.as_ref()?,
        };

        Some(stretch_into(
            dst,
            image,
            self.render_rect_at(part.logical_rect(), factor),
        ))
    }

    /// Draws the named HD chrome image (a button, a menu background, …)
    /// stretched into the logical `rect` (`×S`).
    ///
    /// `None` — no HD image for that name: the original palette image is the
    /// fallback.
    pub fn draw_image(&self, dst: &mut RgbaBuffer, name: &str, rect: Rect) -> Option<u32> {
        self.draw_image_at(dst, name, rect, self.scale.scale())
    }

    /// [`Self::draw_image`] at a raw render factor (the SSAA pass).
    pub fn draw_image_at(
        &self,
        dst: &mut RgbaBuffer,
        name: &str,
        rect: Rect,
        factor: u32,
    ) -> Option<u32> {
        if !self.is_hd() {
            return None;
        }

        let image = self.images.get(name)?;

        Some(stretch_into(dst, image, self.render_rect_at(rect, factor)))
    }

    /// Draws the window background: the HD frame when loaded, else the original
    /// palette `BigImage` from `source` (`S = 1` is the exact 1:1 picture).
    ///
    /// Always paints (when the source frame is valid) and returns the number of
    /// written pixels — this is the per-asset fallback of the full frame.
    pub fn draw_frame_with_fallback(&self, dst: &mut RgbaBuffer, source: &ChromeSource) -> u32 {
        self.draw_frame_with_fallback_at(dst, source, self.scale.scale())
    }

    /// [`Self::draw_frame_with_fallback`] at a raw render factor: both the HD
    /// texture and the original palette fallback are stretched to `×S·aa`, so
    /// the SSAA resolve sees the same picture either way.
    pub fn draw_frame_with_fallback_at(
        &self,
        dst: &mut RgbaBuffer,
        source: &ChromeSource,
        factor: u32,
    ) -> u32 {
        if let Some(painted) = self.draw_frame_at(dst, factor) {
            return painted;
        }

        let frame = source.frame();

        stretch_sampled(
            dst,
            self.frame_rect_at(factor),
            frame.width as u32,
            frame.height as u32,
            |x, y| frame.rgb(x, y).map(Rgba::from_rgb),
        )
    }

    /// Draws one panel half: the HD texture when loaded, else the original
    /// palette `SimpleImage` from `source` (`0` when that is missing too).
    pub fn draw_panel_with_fallback(
        &self,
        dst: &mut RgbaBuffer,
        part: ChromePanel,
        source: &ChromeSource,
    ) -> u32 {
        if let Some(painted) = self.draw_panel(dst, part) {
            return painted;
        }

        let Some(image) = source.panel(part) else {
            return 0;
        };

        stretch_sampled(
            dst,
            self.render_rect(part.logical_rect()),
            image.width as u32,
            image.height as u32,
            |x, y| source.image_color(image, x, y),
        )
    }

    /// Draws the named interface image: the HD texture when loaded, else the
    /// original palette `SimpleImage` from `source` (`0` when it is absent too).
    pub fn draw_image_with_fallback(
        &self,
        dst: &mut RgbaBuffer,
        name: &str,
        rect: Rect,
        source: &ChromeSource,
    ) -> u32 {
        if let Some(painted) = self.draw_image(dst, name, rect) {
            return painted;
        }

        let Some(image) = source.image(name) else {
            return 0;
        };

        stretch_sampled(
            dst,
            self.render_rect(rect),
            image.width as u32,
            image.height as u32,
            |x, y| source.image_color(image, x, y),
        )
    }
}
