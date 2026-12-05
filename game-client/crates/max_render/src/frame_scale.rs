//! Scaling of the fixed 640×480 frame to a window of any size
//! (item F of `docs/visual-1to1-status.md`).
//!
//! Plan variant 1: the application always draws a frame of [`crate::layout::WINDOW_WIDTH`]×
//! [`crate::layout::WINDOW_HEIGHT`] (640×480), and it is output to the window with an
//! **integer nearest-neighbour** upscale. At scale `N` every
//! source pixel becomes an `N×N` block, so the picture stays
//! pixel-for-pixel on a monitor with any DPI (the edges do not blur as with
//! bilinear stretching).
//!
//! If the window is not a multiple of 640×480, the frame is centered and black
//! bars remain around it (letterbox). The inverse mouse coordinate transform accounts for
//! both the scale and the bars:
//!
//! ```text
//! frame_x = (window_x - offset_x) / scale
//! ```
//!
//! The C++ port does it differently — `WindowManager_GetScale` and per-element
//! scaling (`WindowManager_ScaleWindow`, `WindowManager_RescaleSimpleImage`)
//! in `origins/max-cpp-port/src/window_manager.cpp`. Our variant was chosen because it gives
//! a strict "pixel-for-pixel" criterion: the source frame is not interpolated, and all
//! UI coordinates stay 640×480 constants.

use crate::buffer::{PixelRect, Rgba, RgbaBuffer};

/// Width of the original logical frame.
pub const FRAME_WIDTH: u32 = 640;
/// Height of the original logical frame.
pub const FRAME_HEIGHT: u32 = 480;
/// Maximum integer window scale (protection against gigantic buffers).
pub const MAX_SCALE: u32 = 8;

/// How the `frame_w × frame_h` frame is laid out in the `window_w × window_h` window.
///
/// `scale == 1` — 1:1 frame; `scale == 2` — every pixel 2×2, etc.
/// `offset_x`/`offset_y` — position of the top-left corner of the frame in the window
/// (non-negative when the window is larger than the frame, negative when it is smaller — then
/// the frame is cropped at the center).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FrameScale {
    window_width: u32,
    window_height: u32,
    frame_width: u32,
    frame_height: u32,
    scale: u32,
    offset_x: i32,
    offset_y: i32,
}

impl FrameScale {
    /// Layout of the `frame_w × frame_h` frame in the `window_w × window_h` window.
    ///
    /// Integer scale — `min(window_w / frame_w, window_h / frame_h)`,
    /// but not less than 1: a window smaller than the frame crops it rather than shrinking it
    /// (shrinking breaks "pixel-for-pixel"). The frame is centered.
    pub fn fit(window_w: u32, window_h: u32, frame_w: u32, frame_h: u32) -> Self {
        let frame_width = frame_w.max(1);
        let frame_height = frame_h.max(1);
        let scale = (window_w / frame_width)
            .min(window_h / frame_height)
            .clamp(1, MAX_SCALE);
        let content_w = frame_width as i64 * i64::from(scale);
        let content_h = frame_height as i64 * i64::from(scale);
        let offset_x = ((i64::from(window_w) - content_w) / 2) as i32;
        let offset_y = ((i64::from(window_h) - content_h) / 2) as i32;

        Self {
            window_width: window_w,
            window_height: window_h,
            frame_width,
            frame_height,
            scale,
            offset_x,
            offset_y,
        }
    }

    /// Layout of the 640×480 frame (the original window) in a window.
    pub fn for_frame(window_w: u32, window_h: u32, frame_w: u32, frame_h: u32) -> Self {
        Self::fit(window_w, window_h, frame_w, frame_h)
    }

    /// Screen 640×480 (the values [`FRAME_WIDTH`]/[`FRAME_HEIGHT`]).
    pub fn native(window_w: u32, window_h: u32) -> Self {
        Self::fit(window_w, window_h, FRAME_WIDTH, FRAME_HEIGHT)
    }

    /// Integer factor (1..=[`MAX_SCALE`]).
    pub fn scale(&self) -> u32 {
        self.scale
    }

    /// Window size.
    pub fn window_size(&self) -> (u32, u32) {
        (self.window_width, self.window_height)
    }

    /// Size of the logical frame.
    pub fn frame_size(&self) -> (u32, u32) {
        (self.frame_width, self.frame_height)
    }

    /// Offset of the frame in the window.
    pub fn offset(&self) -> (i32, i32) {
        (self.offset_x, self.offset_y)
    }

    /// Frame area in window coordinates (may extend beyond the window).
    pub fn content_rect(&self) -> PixelRect {
        PixelRect::new(
            self.offset_x,
            self.offset_y,
            (self.frame_width * self.scale) as i32,
            (self.frame_height * self.scale) as i32,
        )
    }

    /// Logical frame point -> the top-left pixel of its block in the window.
    pub fn frame_to_window(&self, frame_x: i32, frame_y: i32) -> (i32, i32) {
        (
            self.offset_x + frame_x * self.scale as i32,
            self.offset_y + frame_y * self.scale as i32,
        )
    }

    /// Window point -> logical frame point; `None` — the point is in a black bar
    /// (letterbox) or outside the frame.
    pub fn window_to_frame(&self, window_x: i32, window_y: i32) -> Option<(i32, i32)> {
        if window_x < 0
            || window_y < 0
            || window_x >= self.window_width as i32
            || window_y >= self.window_height as i32
        {
            return None;
        }

        let frame_x = (window_x - self.offset_x).div_euclid(self.scale as i32);
        let frame_y = (window_y - self.offset_y).div_euclid(self.scale as i32);

        if frame_x < 0
            || frame_y < 0
            || frame_x >= self.frame_width as i32
            || frame_y >= self.frame_height as i32
        {
            return None;
        }

        Some((frame_x, frame_y))
    }

    /// Expands the frame into a buffer of the window size: `scale × scale` blocks, the bars
    /// are black (alpha 255).
    ///
    /// This is the reference implementation for tests and headless frames; the SDL layer
    /// uses the same [`FrameScale`] but leaves scaling to the GPU
    /// (`copy` into the [`Self::content_rect`] rectangle), without copying pixels on
    /// CPU.
    pub fn upscale(&self, frame: &RgbaBuffer) -> RgbaBuffer {
        let mut window = RgbaBuffer::filled(self.window_width, self.window_height, Rgba::BLACK);
        let scale = self.scale as i32;

        for frame_y in 0..frame.height() as i32 {
            for frame_x in 0..frame.width() as i32 {
                let Some(color) = frame.get(frame_x, frame_y) else {
                    continue;
                };
                let (window_x, window_y) = self.frame_to_window(frame_x, frame_y);

                for dy in 0..scale {
                    for dx in 0..scale {
                        window.set(window_x + dx, window_y + dy, color);
                    }
                }
            }
        }

        window
    }
}

/// **Fractional** fit of the frame into a window, in exact integer arithmetic
/// (`docs/development/window-resolutions.md`, owner decision of
/// 2026-11-28).
///
/// [`FrameScale`] is the historical pixel-perfect layout: an integer `N×N`
/// block per source pixel, used by the golden 1:1 path. The standard window
/// targets (`TargetResolution`) need the intermediate factors — `800×600` is
/// `k = 1.25`, `1366×768` is `k = 1.6`, `1920×1080` fits the `×2` render frame
/// at `k = 1.125` with 240 px side bars — so the frame is fitted uniformly
/// (aspect preserved) by a rational factor and the bars are centred.
///
/// The layout keeps every decision integral: the content rectangle and the
/// offsets are whole pixels, and the mapping is
///
/// ```text
/// frame_to_window(f) = offset + ceil(f · content / frame)
/// window_to_frame(w)  = floor((w - offset) · frame / content)
/// ```
///
/// so `window_to_frame(frame_to_window(f)) == f` for every frame pixel. When the
/// window is an exact multiple of the frame (`content = frame·N`) the mappings
/// and the rectangle are **identical** to [`FrameScale`] — this is the
/// invariant that keeps the 640×480 golden and the integer window path
/// byte-for-byte unchanged (unit test A2).
///
/// The fit also **downscales** (`k < 1`; owner decision of 2026-11-30,
/// `adaptive-scale.md`): a window smaller than the frame shows the whole frame
/// reduced and centred — no crop, no lost interface. Downscaling is not
/// injective along the shrinking axis, so the exact round-trip above holds for
/// `k >= 1` only. At `k < 1` it becomes
/// `window_to_frame(frame_to_window(f)) >= f` (the first output pixel at or
/// after `f`), while [`Self::window_to_frame`] still maps an output pixel to the
/// frame pixel it presents. The downscale path is filtered linearly
/// (super-sampling, [`crate::render_scale::FilterMode::Linear`]); it is not the
/// upscale-linear that was excluded from the presentation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FractionalFrameScale {
    window_width: u32,
    window_height: u32,
    frame_width: u32,
    frame_height: u32,
    content_width: u32,
    content_height: u32,
    offset_x: i32,
    offset_y: i32,
}

impl FractionalFrameScale {
    /// Uniform (aspect-preserving) fit of the `frame_w × frame_h` frame into
    /// the `window_w × window_h` window.
    ///
    /// The content rectangle is the largest frame-aspect rectangle that fits
    /// the window — including the downscale `k < 1`, so a window smaller than
    /// the frame gets the whole picture reduced — rounded to whole pixels; the
    /// frame is centred and the remaining area is letterbox/pillarbox.
    pub fn fit(window_w: u32, window_h: u32, frame_w: u32, frame_h: u32) -> Self {
        let frame_width = frame_w.max(1);
        let frame_height = frame_h.max(1);
        let (content_width, content_height) =
            fit_content(window_w, window_h, frame_width, frame_height);
        let offset_x = ((i64::from(window_w) - i64::from(content_width)) / 2) as i32;
        let offset_y = ((i64::from(window_h) - i64::from(content_height)) / 2) as i32;

        Self {
            window_width: window_w,
            window_height: window_h,
            frame_width,
            frame_height,
            content_width,
            content_height,
            offset_x,
            offset_y,
        }
    }

    /// Fit of the 640×480 logical frame.
    pub fn native(window_w: u32, window_h: u32) -> Self {
        Self::fit(window_w, window_h, FRAME_WIDTH, FRAME_HEIGHT)
    }

    /// Window size in pixels.
    pub fn window_size(&self) -> (u32, u32) {
        (self.window_width, self.window_height)
    }

    /// Frame size in pixels.
    pub fn frame_size(&self) -> (u32, u32) {
        (self.frame_width, self.frame_height)
    }

    /// Content (frame area) size in whole window pixels.
    pub fn content_size(&self) -> (u32, u32) {
        (self.content_width, self.content_height)
    }

    /// Offset of the content rectangle in the window (non-negative: the layout
    /// is letterboxed/pillarboxed, never cropped).
    pub fn offset(&self) -> (i32, i32) {
        (self.offset_x, self.offset_y)
    }

    /// Frame area in window coordinates: the centred content rectangle, always
    /// inside the window (a downscale is shown whole, an upscale is fitted).
    pub fn content_rect(&self) -> PixelRect {
        PixelRect::new(
            self.offset_x,
            self.offset_y,
            self.content_width as i32,
            self.content_height as i32,
        )
    }

    /// The fraction is an exact integer upscale: `content = frame · N`, `N ≥ 1`.
    ///
    /// `None` for a fractional factor and for a downscale (`k < 1`), where the
    /// content is smaller than the frame.
    pub fn integer_scale(&self) -> Option<u32> {
        if !self.content_width.is_multiple_of(self.frame_width)
            || !self.content_height.is_multiple_of(self.frame_height)
        {
            return None;
        }

        let scale = self.content_width / self.frame_width;

        (scale >= 1 && self.content_height / self.frame_height == scale).then_some(scale)
    }

    /// Logical frame point → the top-left window pixel of its block.
    ///
    /// At an upscale (`k >= 1`) the upper bound is taken as `ceil`, so the
    /// mapping is exactly invertible by [`Self::window_to_frame`] even at a
    /// fractional factor: the block of pixel `f` starts at the first window
    /// pixel that maps back to `f`. At a downscale (`k < 1`) several frame
    /// pixels share one output pixel; the result is clamped to the content
    /// rectangle and is the first output pixel that presents `f` or a later
    /// frame pixel (`window_to_frame(frame_to_window(f)) >= f`).
    pub fn frame_to_window(&self, frame_x: i32, frame_y: i32) -> (i32, i32) {
        let frame_w = i64::from(self.frame_width);
        let frame_h = i64::from(self.frame_height);
        let content_w = i64::from(self.content_width);
        let content_h = i64::from(self.content_height);
        let x = (i64::from(frame_x) * content_w + frame_w - 1).div_euclid(frame_w);
        let y = (i64::from(frame_y) * content_h + frame_h - 1).div_euclid(frame_h);
        // A downscale drops frame pixels: the last one would round past the
        // content rectangle without this clamp (e.g. 640 -> 320 gives 320).
        let x = x.min(content_w - 1);
        let y = y.min(content_h - 1);

        (self.offset_x + x as i32, self.offset_y + y as i32)
    }

    /// Window pixel → the logical frame pixel it presents; `None` — the point
    /// is in a bar or outside the window.
    ///
    /// At a downscale (`k < 1`) each output pixel presents exactly one frame
    /// pixel (`floor(relative · frame / content)`); the neighbouring frame
    /// pixels that fall into the same block are not hit-testable, which is the
    /// expected granularity of a reduced picture.
    pub fn window_to_frame(&self, window_x: i32, window_y: i32) -> Option<(i32, i32)> {
        if window_x < 0
            || window_y < 0
            || window_x >= self.window_width as i32
            || window_y >= self.window_height as i32
        {
            return None;
        }

        let relative_x = i64::from(window_x) - i64::from(self.offset_x);
        let relative_y = i64::from(window_y) - i64::from(self.offset_y);

        if relative_x < 0
            || relative_y < 0
            || relative_x >= i64::from(self.content_width)
            || relative_y >= i64::from(self.content_height)
        {
            return None;
        }

        let frame_x =
            (relative_x * i64::from(self.frame_width)).div_euclid(i64::from(self.content_width));
        let frame_y =
            (relative_y * i64::from(self.frame_height)).div_euclid(i64::from(self.content_height));

        Some((frame_x as i32, frame_y as i32))
    }
}

/// Content size of the uniform fit: the largest frame-aspect rectangle inside
/// the window — at any factor, including the downscale `k < 1` — rounded to
/// whole pixels.
///
/// The limiting axis is the one with the smaller `window / frame` ratio. Both
/// sides are at least one pixel, so a degenerate (zero-sized) window still
/// produces a valid `1×1` content rectangle instead of a division by zero.
fn fit_content(window_w: u32, window_h: u32, frame_w: u32, frame_h: u32) -> (u32, u32) {
    let window_w = u64::from(window_w.max(1));
    let window_h = u64::from(window_h.max(1));
    let frame_w_wide = u64::from(frame_w);
    let frame_h_wide = u64::from(frame_h);

    if window_w * frame_h_wide <= window_h * frame_w_wide {
        let height = (window_w * frame_h_wide + frame_w_wide / 2) / frame_w_wide;

        (window_w as u32, height.max(1) as u32)
    } else {
        let width = (window_h * frame_w_wide + frame_h_wide / 2) / frame_h_wide;

        (width.max(1) as u32, window_h as u32)
    }
}

/// Nearest-neighbour upscale of the whole frame to an arbitrary size (no bars).
///
/// Used when the aspect ratio already matches (e.g. 640×480 →
/// 1280×960): every source pixel lands in exactly an `N×N` block. For an
/// arbitrary aspect ratio the caller usually takes [`FrameScale`],
/// so as not to blur or distort the picture.
pub fn upscale_nearest(source: &RgbaBuffer, width: u32, height: u32) -> RgbaBuffer {
    let mut output = RgbaBuffer::new(width, height);
    let source_width = source.width().max(1);
    let source_height = source.height().max(1);

    for y in 0..height {
        let source_y = (y * source_height / height).min(source_height - 1) as i32;

        for x in 0..width {
            let source_x = (x * source_width / width).min(source_width - 1) as i32;

            if let Some(color) = source.get(source_x, source_y) {
                output.set(x as i32, y as i32, color);
            }
        }
    }

    output
}

#[cfg(test)]
#[path = "frame_scale_tests.rs"]
mod tests;
