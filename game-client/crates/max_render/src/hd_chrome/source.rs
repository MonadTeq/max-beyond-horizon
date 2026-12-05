//! The original palette chrome of `MAX.RES`: the panel halves and the fallback
//! source of the HD layer.
//!
//! Split from `hd_chrome` under HR-2.2; behaviour-neutral.

use super::*;

/// One half of the left side panel (§[`CHROME_PANEL_TOP`]/[`CHROME_PANEL_BOTTOM`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ChromePanel {
    /// Upper half (`PANELTOP`, 171×239).
    Top,
    /// Lower half (`PANELBTM`, 171×241).
    Bottom,
}

impl ChromePanel {
    /// Both halves, top to bottom.
    pub const ALL: [Self; 2] = [Self::Top, Self::Bottom];

    /// `MAX.RES` resource name of the half.
    pub const fn resource(self) -> &'static str {
        match self {
            Self::Top => CHROME_PANEL_TOP,
            Self::Bottom => CHROME_PANEL_BOTTOM,
        }
    }

    /// Logical rectangle of the half inside the 640×480 window.
    pub const fn logical_rect(self) -> Rect {
        match self {
            Self::Top => PANEL_TOP_RECT,
            Self::Bottom => PANEL_BOTTOM_RECT,
        }
    }
}

/// The original palette chrome of `MAX.RES` — the fallback source of the HD
/// layer (`remaster-hd.md` §R5).
///
/// [`CHROME_FRAME`] is both the 640×480 background and the **window palette**
/// every `SimpleImage` panel/button is drawn with (the original does
/// `WindowManager_LoadBigImage(FRAMEPIC, …, palette_from_image = true)`, so
/// `FRAMEPIC`'s own palette becomes the system one). The fallback blit
/// reproduces the 1:1 renderer of `max_app::chrome`/`max_app::panels`:
/// `Rgba::rgb` from the palette color, and the `SimpleImage` transparent index
/// is skipped.
///
/// The panels are placed by the layout halves ([`PANEL_TOP_RECT`] and
/// [`PANEL_BOTTOM_RECT`]) rather than by their header origin: both `PANELTOP`
/// and `PANELBTM` headers say `(0, 0)`, and the two files stack as 239 + 241 px.
#[derive(Debug, Clone)]
pub struct ChromeSource {
    frame: BigImage,
    panel_top: Option<SimpleImage>,
    panel_bottom: Option<SimpleImage>,
    /// Further original `MAX.RES` images by resource name (buttons, menus).
    images: BTreeMap<String, SimpleImage>,
}

impl ChromeSource {
    /// A source with only the window frame (background + window palette).
    pub fn new(frame: BigImage) -> Self {
        Self {
            frame,
            panel_top: None,
            panel_bottom: None,
            images: BTreeMap::new(),
        }
    }

    /// A source with the frame and the two panel halves.
    pub fn with_panels(
        frame: BigImage,
        panel_top: Option<SimpleImage>,
        panel_bottom: Option<SimpleImage>,
    ) -> Self {
        Self {
            frame,
            panel_top,
            panel_bottom,
            images: BTreeMap::new(),
        }
    }

    /// Adds an original `SimpleImage` by `MAX.RES` name (a button, a menu
    /// background, …), drawn with the window palette.
    pub fn with_image(mut self, name: impl Into<String>, image: SimpleImage) -> Self {
        self.images.insert(name.into(), image);

        self
    }

    /// The original window background (and the window palette source).
    pub fn frame(&self) -> &BigImage {
        &self.frame
    }

    /// The original half of the left panel, if it was loaded.
    pub fn panel(&self, part: ChromePanel) -> Option<&SimpleImage> {
        match part {
            ChromePanel::Top => self.panel_top.as_ref(),
            ChromePanel::Bottom => self.panel_bottom.as_ref(),
        }
    }

    /// The original named interface image, if it was added.
    pub fn image(&self, name: &str) -> Option<&SimpleImage> {
        self.images.get(name)
    }

    /// Window palette color of an index (`FRAMEPIC` palette, 8-bit channels).
    pub fn window_color(&self, index: u8) -> Rgba {
        Rgba::from_rgb(self.frame.color(index))
    }

    /// Draws the original palette `FRAMEPIC` over the whole `×factor` frame.
    ///
    /// This is the same equal-block mapping the HD drawers use
    /// ([`HdChrome::frame_rect_at`]), so at `factor = S` every logical texel
    /// becomes an exact `S × S` block: the result is the **nearest `×S` upscale**
    /// of the 1:1 picture, byte for byte.
    ///
    /// The in-game frame uses this drawer instead of the HD `FRAMEPIC`: the
    /// window chrome carries the bevels and the palette dither of the original
    /// interface, and a filtered (xBRZ) or external-AI upscale of it requantizes
    /// every texel and brightens the edges — the halo and the light fringes the
    /// HD review of 2026-12-01 rejected (`remaster-hd.md` §R5: the interface
    /// layer enters the HD frame as the nearest `×S` upscale).
    pub fn draw_frame_at(&self, dst: &mut RgbaBuffer, factor: u32) -> u32 {
        let frame = &self.frame;

        stretch_sampled(
            dst,
            self.frame_rect_at(factor),
            frame.width as u32,
            frame.height as u32,
            |x, y| frame.rgb(x, y).map(Rgba::from_rgb),
        )
    }

    /// Render-pixel rectangle of the whole window at `factor`.
    fn frame_rect_at(&self, factor: u32) -> PixelRect {
        scaled_rect_by(
            Rect::new(0, 0, layout::WINDOW_WIDTH, layout::WINDOW_HEIGHT),
            factor,
        )
    }

    /// Color of an original `SimpleImage` texel; `None` outside or transparent.
    pub(super) fn image_color(&self, image: &SimpleImage, x: u32, y: u32) -> Option<Rgba> {
        let index = image.pixel(x, y)?;

        (index != image.transparent).then(|| Rgba::from_rgb(self.frame.color(index)))
    }
}
