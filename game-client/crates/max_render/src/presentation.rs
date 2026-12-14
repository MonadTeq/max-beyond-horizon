//! Presentation geometry: window points, output pixels and the logical frame.
//!
//! Task 1.4.2 (rendering on modern systems). SDL3 reports window and mouse
//! coordinates in *screen coordinates* (points), while the renderer draws into
//! *pixels*. On a display with 150% scaling a 640×480-point window has a
//! 960×720-pixel drawable, so the two spaces must not be mixed:
//!
//! * the frame is laid out and drawn in **pixels** — the integer nearest
//!   neighbour scale is computed from [`ScreenGeometry::output_pixels`], so the
//!   picture stays crisp and is not blurred by an OS bilinear stretch;
//! * a mouse point arrives in **points** and is mapped points → pixels first,
//!   then through the same [`FrameScale`] (letterbox bars reject the click).
//!
//! The logical frame stays 640×480 for every window, DPI and refresh rate:
//! scaling is a pure presentation transform and never reaches the simulation
//! (see `max_app::presentation::FixedStepClock` for the clock side of the same
//! invariant).

use crate::buffer::PixelRect;
use crate::frame_scale::{FractionalFrameScale, FrameScale, FRAME_HEIGHT, FRAME_WIDTH};
use crate::render_scale::RenderScale;

/// Window size in points, drawable size in pixels and the frame layout in pixels.
///
/// `window_points` is what SDL reports for `SDL_GetWindowSize` and what mouse
/// events carry; `output_pixels` is `SDL_GetRenderOutputSize` (the drawable).
/// On a 100% display both are equal.
///
/// `render_scale` (`remaster-hd.md` §2.2) adds one link to the chain:
/// the drawable holds a **render frame** of `640·S × 480·S` (`S = 1` in
/// [`RenderScale::PixelPerfect`]), while every public frame coordinate — the
/// camera, UI hit tests, clicks — stays in the logical 640×480 space. The
/// window fit is computed for the render frame, and
/// [`Self::window_to_frame`] divides by `S` after the reverse transform.
///
/// The fit itself is fractional (`window-resolutions.md`, owner decision of
/// 2026-11-28): the render frame is centred and scaled uniformly by a rational
/// factor ([`FractionalFrameScale`]), so a `800×600` window shows the 640×480
/// frame at `k = 1.25` and a 16:9 `1920×1080` window shows the `×2` frame as
/// `1440×1080` content with 240 px side bars. On an integer window
/// (`window = frame·S·N`) the fractional layout is identical to the historical
/// [`FrameScale`] — that invariant keeps the 640×480 golden byte-for-byte.
/// The legacy integer accessors ([`Self::scale`], [`Self::frame_scale`]) are
/// kept: diagnostics, the `--scale` window path and the tests use them.
///
/// When the render frame is larger than the drawable the same fit **reduces**
/// it (`k < 1`; owner decision of 2026-11-30, `adaptive-scale.md`): the whole
/// frame is centred and scaled down, not cropped. [`Self::downscales`] reports
/// that state — the output layer filters it linearly (super-sampling,
/// `scaling-quality.md`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ScreenGeometry {
    window_points: (u32, u32),
    output_pixels: (u32, u32),
    frame_width: u32,
    frame_height: u32,
    render_scale: RenderScale,
    /// Integer (legacy) layout of the render frame: diagnostics and the
    /// historical `--scale` path.
    frame_scale: FrameScale,
    /// Fractional layout used for drawing and hit testing.
    fractional: FractionalFrameScale,
}

impl ScreenGeometry {
    /// Geometry of a `frame_w × frame_h` frame in a window of `window_points`
    /// points with an `output_pixels` drawable.
    ///
    /// This is the pixel-perfect constructor (`S = 1`); use
    /// [`Self::fit_with_render_scale`] for an HD render target. The layout is
    /// fractional (aspect-preserving, centred) — see the type documentation.
    pub fn fit(
        window_points: (u32, u32),
        output_pixels: (u32, u32),
        frame_w: u32,
        frame_h: u32,
    ) -> Self {
        Self::fit_with_render_scale(
            window_points,
            output_pixels,
            frame_w,
            frame_h,
            RenderScale::PixelPerfect,
        )
    }

    /// Geometry of a `frame_w × frame_h` logical frame rendered at `render_scale`
    /// into a window of `window_points` points with an `output_pixels` drawable.
    ///
    /// The frame fit and the content rectangle are computed from the render
    /// frame (`frame_w·S × frame_h·S`) by [`FractionalFrameScale`]; the logical
    /// frame size is unchanged.
    pub fn fit_with_render_scale(
        window_points: (u32, u32),
        output_pixels: (u32, u32),
        frame_w: u32,
        frame_h: u32,
        render_scale: RenderScale,
    ) -> Self {
        let frame_width = frame_w.max(1);
        let frame_height = frame_h.max(1);
        let render_width = frame_width * render_scale.scale();
        let render_height = frame_height * render_scale.scale();

        Self {
            window_points,
            output_pixels,
            frame_width,
            frame_height,
            render_scale,
            frame_scale: FrameScale::fit(
                output_pixels.0,
                output_pixels.1,
                render_width,
                render_height,
            ),
            fractional: FractionalFrameScale::fit(
                output_pixels.0,
                output_pixels.1,
                render_width,
                render_height,
            ),
        }
    }

    /// Geometry of the 640×480 logical frame (pixel-perfect).
    pub fn native(window_points: (u32, u32), output_pixels: (u32, u32)) -> Self {
        Self::fit(window_points, output_pixels, FRAME_WIDTH, FRAME_HEIGHT)
    }

    /// Geometry of the 640×480 logical frame rendered at `render_scale`.
    pub fn native_with_render_scale(
        window_points: (u32, u32),
        output_pixels: (u32, u32),
        render_scale: RenderScale,
    ) -> Self {
        Self::fit_with_render_scale(
            window_points,
            output_pixels,
            FRAME_WIDTH,
            FRAME_HEIGHT,
            render_scale,
        )
    }

    /// Window size in points.
    pub fn window_points(&self) -> (u32, u32) {
        self.window_points
    }

    /// Drawable (renderer output) size in pixels.
    pub fn output_pixels(&self) -> (u32, u32) {
        self.output_pixels
    }

    /// Logical frame size (640×480 in the client).
    pub fn frame_size(&self) -> (u32, u32) {
        (self.frame_width, self.frame_height)
    }

    /// Render frame size in pixels (`640·S × 480·S`).
    ///
    /// This is the buffer the renderer draws into in HD mode; in
    /// [`RenderScale::PixelPerfect`] it equals [`Self::frame_size`].
    pub fn render_frame_size(&self) -> (u32, u32) {
        (
            self.frame_width * self.render_scale.scale(),
            self.frame_height * self.render_scale.scale(),
        )
    }

    /// Presentation scale of the render target.
    pub fn render_scale(&self) -> RenderScale {
        self.render_scale
    }

    /// Integer nearest-neighbour scale of the render frame in the drawable
    /// (legacy accessor).
    ///
    /// This is the window-level factor on top of [`Self::render_scale`] used by
    /// the historical integer layout and by the diagnostics: the integer part
    /// of the content size is `frame_size · S · scale()`. The drawn geometry is
    /// [`Self::fractional_frame_scale`]: on an exact integer window the two
    /// agree, on a fractional target this factor is only the floor of the fit.
    pub fn scale(&self) -> u32 {
        self.frame_scale.scale()
    }

    /// The legacy integer render-frame layout (diagnostics/tests).
    ///
    /// Drawing and hit testing use [`Self::fractional_frame_scale`].
    pub fn frame_scale(&self) -> FrameScale {
        self.frame_scale
    }

    /// The fractional render-frame layout used for drawing and hit testing.
    pub fn fractional_frame_scale(&self) -> FractionalFrameScale {
        self.fractional
    }

    /// Whether the render frame is reduced to fit the drawable (`k < 1`).
    ///
    /// This is the adaptive presentation (or a manually shrunken window): the
    /// whole frame is shown scaled down and centred, never cropped. The final
    /// blit of that path is filtered linearly — a downscale must be
    /// super-sampled, not point-sampled (`scaling-quality.md`).
    pub fn downscales(&self) -> bool {
        let (content_w, content_h) = self.fractional.content_size();
        let (render_w, render_h) = self.render_frame_size();

        content_w < render_w || content_h < render_h
    }

    /// Frame area in output pixels: the centred 4:3 content rectangle.
    pub fn content_rect(&self) -> PixelRect {
        self.fractional.content_rect()
    }

    /// Pixels per point (`1.0` at 100% DPI, `1.5` at 150%, `2.0` at 200%).
    ///
    /// Derived from the reported sizes rather than a separate DPI call: this is
    /// exactly the ratio the renderer uses, including display-scale changes
    /// while the window moves between monitors.
    pub fn pixel_ratio(&self) -> f32 {
        let point_width = self.window_points.0.max(1);
        let points = point_width as f32;

        self.output_pixels.0 as f32 / points
    }

    /// Window point (points) → drawable pixel, top-left convention.
    ///
    /// Used only to feed [`Self::window_to_frame`]; a standalone helper is kept
    /// public for tests and for cursor placement that needs pixels.
    pub fn point_to_output(&self, x: i32, y: i32) -> (i32, i32) {
        let point_width = self.window_points.0.max(1);
        let point_height = self.window_points.1.max(1);
        let pixel_x =
            (i64::from(x) * i64::from(self.output_pixels.0) / i64::from(point_width)) as i32;
        let pixel_y =
            (i64::from(y) * i64::from(self.output_pixels.1) / i64::from(point_height)) as i32;

        (pixel_x, pixel_y)
    }

    /// Window point (points) → logical frame point; `None` for a bar or outside.
    ///
    /// The chain is points → output pixels → render frame → `/ S` → logical
    /// frame. In [`RenderScale::PixelPerfect`] the last step is the identity,
    /// so the historical behavior is unchanged. The render-frame step is the
    /// fractional layout ([`Self::fractional_frame_scale`]): a click in a
    /// letterbox bar is rejected, a click in a fractional block maps to the
    /// logical pixel the block belongs to.
    pub fn window_to_frame(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        if x < 0 || y < 0 || x >= self.window_points.0 as i32 || y >= self.window_points.1 as i32 {
            return None;
        }

        let (pixel_x, pixel_y) = self.point_to_output(x, y);
        let (render_x, render_y) = self.fractional.window_to_frame(pixel_x, pixel_y)?;
        let scale = self.render_scale.scale() as i32;

        Some((render_x / scale, render_y / scale))
    }

    /// Window point (points) → logical point of a `frame_width × frame_height`
    /// sub-frame centered in this geometry's logical frame; `None` for a bar,
    /// outside the window, or outside the sub-frame.
    ///
    /// Widescreen keeps a wide logical frame while menus and dialogs stay
    /// native 640×480 screens: in HD they are centered inside the wide render
    /// frame, so their hit tests must receive the coordinates they were drawn
    /// with. This subtracts the centering offset after the normal window →
    /// wide-frame mapping and rejects the side areas. In pixel-perfect the
    /// window is already laid out for the native buffer, so the same call
    /// returns the historical mapping; without a sub-frame the result is the
    /// plain [`Self::window_to_frame`].
    pub fn window_to_centered_frame(
        &self,
        x: i32,
        y: i32,
        sub_frame_width: u32,
        sub_frame_height: u32,
    ) -> Option<(i32, i32)> {
        let (frame_x, frame_y) = self.window_to_frame(x, y)?;
        let (outer_width, outer_height) = self.frame_size();
        let offset_x = outer_width.saturating_sub(sub_frame_width) / 2;
        let offset_y = outer_height.saturating_sub(sub_frame_height) / 2;
        let inner_x = frame_x - offset_x as i32;
        let inner_y = frame_y - offset_y as i32;
        let inside = inner_x >= 0
            && inner_y >= 0
            && inner_x < sub_frame_width as i32
            && inner_y < sub_frame_height as i32;

        inside.then_some((inner_x, inner_y))
    }

    /// Whether the frame fills the drawable exactly (no letterbox bars).
    pub fn fills_output(&self) -> bool {
        self.content_rect()
            == PixelRect::new(
                0,
                0,
                self.output_pixels.0 as i32,
                self.output_pixels.1 as i32,
            )
    }
}

/// Window points of a logical `width × height` frame presented at `render_scale`.
///
/// The window is the **render frame** (`width·S × height·S`) times the integer
/// window `scale`, so the logical frame is the only size the caller passes and
/// `S` is applied exactly once: `640×480` at `S = 2` with window scale 1 opens
/// `1280×960` points (`remaster-hd.md` §R7, "the window is created at the render
/// frame size"). [`ScreenGeometry::fit_with_render_scale`] then lays the render
/// frame out in those points, and [`ScreenGeometry::window_to_frame`] divides it
/// back by `S` for the UI.
///
/// Passing an already `×S` size here (and letting the geometry multiply it
/// again) is the defect this function exists to prevent: it produced a
/// `640·S² × 480·S²` layout, which both cropped the interface to its centre in
/// the window and mapped every click to the wrong logical point.
///
/// In [`RenderScale::PixelPerfect`] it is the historical rule: the window is
/// `width·scale × height·scale` points.
pub fn window_points_for(
    width: u32,
    height: u32,
    render_scale: RenderScale,
    scale: u32,
) -> (u32, u32) {
    let factor = render_scale.scale().max(1);
    let scale = scale.clamp(1, crate::frame_scale::MAX_SCALE);

    (
        width.max(1).saturating_mul(factor).saturating_mul(scale),
        height.max(1).saturating_mul(factor).saturating_mul(scale),
    )
}

/// Presentation-only state of the window: focus, minimize, occlusion.
///
/// Every method changes drawing decisions only. No method reads or writes the
/// simulation, the pause flag or the network state — alt-tab must not reset a
/// match and must not disturb lockstep barriers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PresentationState {
    focused: bool,
    minimized: bool,
    occluded: bool,
    /// Focus/minimize transitions seen (diagnostics).
    transitions: u32,
}

impl Default for PresentationState {
    fn default() -> Self {
        Self::new()
    }
}

impl PresentationState {
    /// A focused, visible window.
    pub fn new() -> Self {
        Self {
            focused: true,
            minimized: false,
            occluded: false,
            transitions: 0,
        }
    }

    /// Window lost the input focus (alt-tab, another window).
    pub fn focus_lost(&mut self) {
        if self.focused {
            self.focused = false;
            self.transitions += 1;
        }
    }

    /// Window gained the input focus again.
    pub fn focus_gained(&mut self) {
        if !self.focused {
            self.focused = true;
            self.transitions += 1;
        }
        self.minimized = false;
    }

    /// Window minimized.
    pub fn minimized(&mut self) {
        self.minimized = true;
        self.transitions += 1;
    }

    /// Window restored from the minimized state.
    pub fn restored(&mut self) {
        self.minimized = false;
        self.transitions += 1;
    }

    /// The window is fully occluded by other windows.
    pub fn occluded(&mut self) {
        self.occluded = true;
    }

    /// The window is visible again (or a redraw was requested).
    pub fn exposed(&mut self) {
        self.occluded = false;
    }

    /// Whether the window currently has the input focus.
    pub fn is_focused(&self) -> bool {
        self.focused
    }

    /// Whether the window is minimized.
    pub fn is_minimized(&self) -> bool {
        self.minimized
    }

    /// Whether the frame should be drawn at all.
    ///
    /// A hidden window still runs its simulation and its network loop; only the
    /// GPU upload is skipped (no change of state, no barrier side effects).
    pub fn should_draw(&self) -> bool {
        !self.minimized && !self.occluded
    }

    /// Number of focus/minimize transitions seen.
    pub fn transitions(&self) -> u32 {
        self.transitions
    }
}

#[cfg(test)]
#[path = "presentation_tests.rs"]
mod tests;
