//! Window creation and re-opening, the layout refresh, the title and the mouse
//! transform of the window.
//!
//! Split from `sdl_window` under HR-2.2; behaviour-neutral.

use super::*;

/// Usable desktop bounds in points, if the primary display reports them.
fn usable_bounds(video: &sdl3::VideoSubsystem) -> Option<(u32, u32)> {
    video
        .get_primary_display()
        .ok()
        .and_then(|display| display.get_usable_bounds().ok())
        .map(|rect| (rect.width(), rect.height()))
}

/// Integer window scale that fits a `render_w × render_h` frame into `bounds`.
///
/// Without usable bounds the conservative `1` is returned (the window is at least
/// as large as the render frame); the automatic choice stays in `1..=4`, while an
/// explicit window scale is clamped to [`crate::frame_scale::MAX_SCALE`].
pub(crate) fn auto_window_scale(
    bounds: Option<(u32, u32)>,
    render_width: u32,
    render_height: u32,
) -> u32 {
    let auto = bounds
        .map(|(width, height)| (width / render_width).min(height / render_height))
        .unwrap_or(1);

    auto.clamp(1, 4)
}

/// Point size of the window for a [`WindowSize`] request.
///
/// `Scale` is the historical rule (`frame · S · scale` points, `None` fits the
/// desktop); `Exact` is the standard target — the window is exactly the target
/// size and never multiplied again.
pub(crate) fn resolve_window_size(
    bounds: Option<(u32, u32)>,
    width: u32,
    height: u32,
    render_scale: RenderScale,
    size: WindowSize,
) -> (u32, u32) {
    match size {
        WindowSize::Scale(scale) => {
            let factor = render_scale.scale().max(1);
            let render_width = width.saturating_mul(factor);
            let render_height = height.saturating_mul(factor);
            let scale = match scale {
                Some(scale) => scale.clamp(1, crate::frame_scale::MAX_SCALE),
                None => auto_window_scale(bounds, render_width, render_height),
            };

            crate::presentation::window_points_for(width, height, render_scale, scale)
        }
        WindowSize::Exact(width, height) => (width.max(1), height.max(1)),
    }
}

/// How a window size is chosen by [`SdlWindow::open`]/[`SdlWindow::reopen`].
#[derive(Debug, Clone, Copy)]
pub(crate) enum WindowSize {
    /// The logical frame times the render scale times an integer window scale
    /// (the historical `--scale` rule; `None` fits the desktop).
    Scale(Option<u32>),
    /// The exact point size of a standard window target (`--resolution`).
    Exact(u32, u32),
}

impl SdlWindow {
    /// Creates a `width Р“вЂ” height` window with the title `title`.
    pub fn new(title: &str, width: u32, height: u32) -> Result<Self, WindowError> {
        Self::new_scaled(title, width, height, Some(1))
    }

    /// Creates a `width*scale × height*scale` window (points); `scale = None` —
    /// pick an integer scale for the desktop (the default, item F).
    ///
    /// The window requests `SDL_WINDOW_HIGH_PIXEL_DENSITY`: the drawable is the
    /// real pixel buffer (at 150% DPI a 640×480-point window has 960×720 pixels),
    /// and [`Self::present`] lays the frame out in those pixels with the
    /// fractional fit of [`ScreenGeometry`]. The window is resizable.
    pub fn new_scaled(
        title: &str,
        width: u32,
        height: u32,
        scale: Option<u32>,
    ) -> Result<Self, WindowError> {
        Self::new_with_render_scale(title, width, height, RenderScale::PixelPerfect, scale)
    }

    /// Creates a window for the logical `width × height` frame presented at
    /// `render_scale` (`docs/development/remaster-hd.md` §R7).
    ///
    /// `width`/`height` are the **logical** frame size (640×480 in the client),
    /// never the render frame: the window opens at the render frame —
    /// [`crate::presentation::window_points_for`] gives `width·S × height·S`
    /// points — times the optional window `scale`, so the logical frame keeps its
    /// coordinates and [`Self::window_to_frame`] divides by `S` exactly once.
    /// `scale = None` picks an integer scale for the desktop.
    ///
    /// This is the constructor that knows the presentation scale. Feeding it a
    /// size that is already `×S` makes the geometry multiply it again
    /// (`640·S² × 480·S²`), which crops the interface to its centre in the window
    /// and shifts every click; [`Self::present`] guards the buffer against
    /// [`Self::render_frame_size`] in debug builds.
    pub fn new_with_render_scale(
        title: &str,
        width: u32,
        height: u32,
        render_scale: RenderScale,
        scale: Option<u32>,
    ) -> Result<Self, WindowError> {
        Self::open(
            title,
            width,
            height,
            render_scale,
            WindowSize::Scale(scale),
            None,
        )
    }

    /// Creates a window **exactly** `resolution` points wide/high, presenting the
    /// logical `width × height` frame at `resolution.render_scale()`.
    ///
    /// This is the standard-resolution constructor of
    /// `window-resolutions.md`: the window size is the target itself, never the
    /// render frame times a window scale. `800×600` opens an 800×600-point window
    /// with an `S = 1` render frame fitted at `k = 1.25`; `1920×1080` opens a
    /// 1920×1080-point window with the `S = 2` frame (1280×960) fitted at
    /// `k = 9/8`, leaving 240 px side bars. A window smaller than the render
    /// frame is reduced by the same uniform fit (`k < 1`), never cropped.
    pub fn new_with_resolution(
        title: &str,
        width: u32,
        height: u32,
        resolution: TargetResolution,
    ) -> Result<Self, WindowError> {
        Self::open(
            title,
            width,
            height,
            resolution.render_scale(),
            WindowSize::Exact(resolution.width(), resolution.height()),
            Some(resolution),
        )
    }

    /// The shared constructor of the legacy and the standard-resolution paths.
    fn open(
        title: &str,
        width: u32,
        height: u32,
        render_scale: RenderScale,
        size: WindowSize,
        resolution: Option<TargetResolution>,
    ) -> Result<Self, WindowError> {
        let width = width.max(1);
        let height = height.max(1);
        // The double-click hints must reach SDL before `SDL_Init`: the click counter
        // of every later `SDL_EVENT_MOUSE_BUTTON_DOWN` is computed with them.
        super::input::set_double_click_hints();
        let sdl = sdl3::init().map_err(|error| WindowError::new("init", error))?;
        let video = sdl
            .video()
            .map_err(|error| WindowError::new("video", error))?;
        let (window_width, window_height) =
            resolve_window_size(usable_bounds(&video), width, height, render_scale, size);
        let window = video
            .window(title, window_width, window_height)
            .resizable()
            .high_pixel_density()
            .position_centered()
            .build()
            .map_err(|error| WindowError::new("window", error))?;
        let canvas: Canvas<Window> = window.into_canvas();
        let creator = canvas.texture_creator();
        let events = sdl
            .event_pump()
            .map_err(|error| WindowError::new("event_pump", error))?;
        let window_points = canvas.window().size();
        let output_pixels = canvas
            .output_size()
            .unwrap_or_else(|_| canvas.window().size_in_pixels());
        let display_scale = canvas.window().display_scale();
        let display_refresh_rate = canvas
            .window()
            .get_display()
            .ok()
            .and_then(|display| display.get_mode().ok())
            .map(|mode| mode.refresh_rate)
            .unwrap_or(0.0);

        Ok(Self {
            output: WindowOutput::Canvas(canvas),
            creator: Some(creator),
            frame_uploads: [None, None],
            frame_slot: 0,
            uploaded_frame: None,
            events,
            title: title.to_owned(),
            base_size: (width, height),
            present_size: (width, height),
            render_scale,
            resolution,
            geometry: ScreenGeometry::fit_with_render_scale(
                window_points,
                output_pixels,
                width,
                height,
                render_scale,
            ),
            input_frame: None,
            presentation: PresentationState::new(),
            aa: AaMode::Off,
            bloom: BloomSettings::off(),
            bloom_regions: BloomRegions::default(),
            sprite_upscale: SpriteUpscale::None,
            presentation_filter: PresentationFilter::Nearest,
            gpu_adapter: GpuAdapterClass::default(),
            gpu_adapters: None,
            bench: false,
            #[cfg(feature = "telemetry")]
            frame_stats_hook: None,
            fullscreen: FullscreenToggle::new(),
            display_scale,
            display_refresh_rate,
            wheel_remainder: 0.0,
            last_click: None,
            cursors: HashMap::new(),
            active_cursor: None,
            _sdl: sdl,
        })
    }

    /// The OS window, whichever backend currently owns it.
    pub(crate) fn window(&self) -> &Window {
        match &self.output {
            WindowOutput::Canvas(canvas) => canvas.window(),
            WindowOutput::Gpu { window, .. } | WindowOutput::Idle(window) => window,
            WindowOutput::Taken => panic!("the window was taken out of the presentation"),
        }
    }

    /// The OS window, mutably.
    pub(crate) fn window_mut(&mut self) -> &mut Window {
        match &mut self.output {
            WindowOutput::Canvas(canvas) => canvas.window_mut(),
            WindowOutput::Gpu { window, .. } | WindowOutput::Idle(window) => window,
            WindowOutput::Taken => panic!("the window was taken out of the presentation"),
        }
    }

    /// Drawable size in pixels (`SDL_GetRenderOutputSize`, or the window itself
    /// while the Canvas backend is not built).
    fn drawable_size(&self) -> (u32, u32) {
        match &self.output {
            WindowOutput::Canvas(canvas) => canvas
                .output_size()
                .unwrap_or_else(|_| canvas.window().size_in_pixels()),
            WindowOutput::Gpu { window, .. } | WindowOutput::Idle(window) => {
                window.size_in_pixels()
            }
            WindowOutput::Taken => panic!("the window was taken out of the presentation"),
        }
    }

    /// Takes the OS window out, releasing whichever backend owned it.
    ///
    /// The renderer (Canvas) or the GPU device is dropped **before** the window
    /// changes hands: both hold a swapchain for it, and SDL allows one swapchain
    /// per window.
    pub(crate) fn take_window(&mut self) -> Window {
        let output = std::mem::replace(&mut self.output, WindowOutput::Taken);

        // The frame textures belong to the renderer that is about to die: SDL
        // destroys them with the renderer, so the handles must not outlive it.
        self.frame_uploads = [None, None];
        self.frame_slot = 0;
        self.uploaded_frame = None;

        // The texture creator shares the renderer's context: it must go first or
        // the renderer survives `into_window`.
        self.creator = None;

        match output {
            WindowOutput::Canvas(canvas) => canvas.into_window(),
            WindowOutput::Gpu { presenter, window } => {
                drop(presenter);

                window
            }
            WindowOutput::Idle(window) => window,
            WindowOutput::Taken => panic!("the window was taken out twice"),
        }
    }

    /// Builds the Canvas backend (`aa = Off`) if it is not the current one.
    pub(crate) fn ensure_canvas(&mut self) -> Result<(), WindowError> {
        if matches!(self.output, WindowOutput::Canvas(_)) {
            return Ok(());
        }

        let window = self.take_window();
        let canvas: Canvas<Window> = window.into_canvas();
        self.creator = Some(canvas.texture_creator());
        self.output = WindowOutput::Canvas(canvas);

        Ok(())
    }

    /// Drops the current backend, keeping the OS window (mode switch).
    pub(crate) fn release_backend(&mut self) {
        if matches!(self.output, WindowOutput::Idle(_)) {
            return;
        }

        let window = self.take_window();
        self.output = WindowOutput::Idle(window);
    }

    /// Re-opens the window at another render scale **in place**.
    ///
    /// Presentation only: the logical [`Self::base_size`] frame, the SDL context and
    /// the single [`EventPump`] are kept; the OS window is rebuilt at the render
    /// frame of `render_scale` — [`crate::presentation::window_points_for`] gives
    /// `width·S·scale` points, the same rule as [`Self::new_with_render_scale`] —
    /// and the geometry, the letterbox and the mouse transform follow.
    ///
    /// SDL3 allows only **one** `EventPump` alive at a time, so a second
    /// [`SdlWindow`] cannot be constructed next to a live one: rebuilding the
    /// presentation through the constructor failed with "an `EventPump` instance is
    /// already alive" and the resolution chosen in the window menu silently did
    /// nothing. This method is the supported way to change the presentation scale
    /// of a running window.
    ///
    /// The new window is created first and swapped in, so a failure leaves the
    /// current window, its render scale and its buffers untouched.
    pub fn reopen_with_render_scale(
        &mut self,
        render_scale: RenderScale,
        scale: Option<u32>,
    ) -> Result<(), WindowError> {
        // The same request on a legacy window is a no-op; on a standard target
        // the legacy rule names another size, so the window is rebuilt even at
        // the same `S`.
        if render_scale == self.render_scale && self.resolution.is_none() {
            return Ok(());
        }

        self.reopen(render_scale, WindowSize::Scale(scale), None, self.base_size)
    }

    /// Re-opens the window at a standard `resolution` target **in place**.
    ///
    /// Presentation only (the `Setup` dialog's `Resolution` button): the window
    /// is rebuilt at exactly [`TargetResolution::size`] points with the render
    /// frame of [`TargetResolution::render_scale`], and the geometry, the
    /// letterbox and the mouse transform follow. A failure leaves the running
    /// window untouched. See [`Self::new_with_resolution`] for the layout.
    pub fn reopen_with_resolution(
        &mut self,
        resolution: TargetResolution,
    ) -> Result<(), WindowError> {
        let frame = self.base_size;

        self.reopen_with_resolution_frame(resolution, frame)
    }

    /// Re-opens the window at a standard `resolution` target and resolves a new
    /// content frame `frame`.
    ///
    /// The `Setup` resolution change also re-resolves the widescreen layout: a
    /// 4:3 launch frame must become the wide `(W, 480)` frame of the selected
    /// 16:9 target (and back). The resolved frame replaces [`Self::base_size`]
    /// in the same successful swap; a failed reopen keeps the old window and
    /// its frame. Presentation only.
    pub fn reopen_with_resolution_frame(
        &mut self,
        resolution: TargetResolution,
        frame: (u32, u32),
    ) -> Result<(), WindowError> {
        if self.resolution == Some(resolution)
            && self.size() == resolution.size()
            && self.base_size == frame
        {
            return Ok(());
        }

        self.reopen(
            resolution.render_scale(),
            WindowSize::Exact(resolution.width(), resolution.height()),
            Some(resolution),
            frame,
        )
    }

    /// Shared rebuild of the OS window for the legacy and target paths.
    fn reopen(
        &mut self,
        render_scale: RenderScale,
        size: WindowSize,
        resolution: Option<TargetResolution>,
        frame: (u32, u32),
    ) -> Result<(), WindowError> {
        let (width, height) = frame;
        let video = self
            ._sdl
            .video()
            .map_err(|error| WindowError::new("video", error))?;
        let (window_width, window_height) =
            resolve_window_size(usable_bounds(&video), width, height, render_scale, size);
        let was_fullscreen = self.fullscreen.is_fullscreen();
        let mut window = video
            .window(&self.title, window_width, window_height)
            .resizable()
            .high_pixel_density()
            .position_centered()
            .build()
            .map_err(|error| WindowError::new("window", error))?;

        if was_fullscreen {
            // `Svga_ToggleFullscreen` sizes the window to the display first; the
            // fresh window starts in the windowed state.
            if let Some(bounds) = window
                .get_display()
                .ok()
                .and_then(|display| display.get_bounds().ok())
            {
                window
                    .set_size(bounds.width(), bounds.height())
                    .map_err(|error| WindowError::new("fullscreen_size", error))?;
            }

            window
                .set_fullscreen(true)
                .map_err(|error| WindowError::new("fullscreen", error))?;
        }

        let display_scale = window.display_scale();
        let display_refresh_rate = window
            .get_display()
            .ok()
            .and_then(|display| display.get_mode().ok())
            .map(|mode| mode.refresh_rate)
            .unwrap_or(0.0);

        // The old window and its backend are destroyed only here: the new one is
        // already built, so every failure above keeps the running presentation
        // unchanged. The new window starts without a backend — the next present
        // builds the Canvas or the GPU device for it (`aa` is kept).
        let _ = self.take_window();
        self.output = WindowOutput::Idle(window);
        self.render_scale = render_scale;
        // The content frame is resolved together with the target: a wider
        // logical frame (widescreen) is part of the same successful swap.
        self.base_size = frame;
        self.present_size = frame;
        self.resolution = resolution;
        // The rebuilt window starts windowed at the requested size; when it was
        // fullscreen, that size is the one to restore on the next leave.
        self.fullscreen =
            FullscreenToggle::for_window(was_fullscreen, (window_width, window_height));
        self.display_scale = display_scale;
        self.display_refresh_rate = display_refresh_rate;
        // SDL cursors belong to the replaced window: the next frame installs the
        // cursor of the current screen again.
        self.active_cursor = None;
        self.refresh_layout();

        Ok(())
    }

    /// Window size in screen coordinates (points): what SDL mouse events carry.
    pub fn size(&self) -> (u32, u32) {
        self.window().size()
    }

    /// Drawable size in pixels (`SDL_GetRenderOutputSize`).
    pub fn output_size(&self) -> (u32, u32) {
        self.drawable_size()
    }

    /// Logical frame size.
    pub fn base_size(&self) -> (u32, u32) {
        self.base_size
    }

    /// Presentation scale of the render frame (`docs/development/remaster-hd.md` §2.2).
    pub fn render_scale(&self) -> RenderScale {
        self.render_scale
    }

    /// Standard window target the window was opened at, if any
    /// (`--resolution`/`reopen_with_resolution`).
    ///
    /// `None` means the window came from the legacy `--scale`/`--hd-scale` rule
    /// (or `set_render_scale`/a manual resize); its point size then simply no
    /// longer corresponds to a shipped target.
    pub fn resolution(&self) -> Option<TargetResolution> {
        self.resolution
    }

    /// Render frame size in pixels (`640·S × 480·S`).
    pub fn render_frame_size(&self) -> (u32, u32) {
        self.geometry.render_frame_size()
    }

    /// Switches between the pixel-perfect (`S = 1`) and HD (`S = 2/4`) presentation.
    ///
    /// Presentation only: the window layout is recomputed, the logical 640×480
    /// frame, the camera and the simulation are untouched. In HD mode the caller
    /// hands [`Self::present`] a render frame of [`Self::render_frame_size`] and
    /// the frame is uploaded with the `PixelArt` filter (SDL >= 3.4, else
    /// nearest — see `presentation_scale_mode`); `PixelPerfect` keeps nearest
    /// neighbour and the historical 640×480 frame.
    /// [`Self::new_with_render_scale`] opens the window for a presentation scale
    /// once; this switch keeps the window as it is, and the render frame is laid
    /// out in it by the uniform fractional fit. A scale whose frame is larger
    /// than the drawable is **downscaled** (`k < 1`, shown whole and centred,
    /// filtered linearly) — the adaptive presentation uses this to follow a
    /// resize or a fullscreen transition without recreating the window.
    pub fn set_render_scale(&mut self, render_scale: RenderScale) {
        if self.render_scale == render_scale {
            return;
        }

        self.render_scale = render_scale;
        // The content frame is the resolved logical frame again: a pixel-perfect
        // menu may have presented a native buffer in the wide window.
        self.present_size = self.base_size;
        // The window is no longer the exact point size of a standard target:
        // the layout is re-fitted in place.
        self.resolution = None;
        self.refresh_layout();
    }

    /// Current integer frame scale (in drawable pixels).
    pub fn frame_scale(&self) -> FrameScale {
        self.geometry.frame_scale()
    }

    /// Current geometry: window points, drawable pixels, frame layout.
    pub fn geometry(&self) -> ScreenGeometry {
        self.geometry
    }

    /// Pixels per point at the last layout refresh (`1.0` at 100% DPI).
    pub fn dpi_scale(&self) -> f32 {
        self.display_scale
    }

    /// Display refresh rate reported by SDL (Hz; `0.0` if unknown).
    pub fn display_refresh_rate(&self) -> f32 {
        self.display_refresh_rate
    }

    /// Recomputes the layout for the current window size and presented
    /// **logical** frame size.
    ///
    /// In pixel-perfect mode the presented buffer defines this frame (a native
    /// 640×480 menu or the wide session frame); the resolved [`Self::base_size`]
    /// is kept so a later HD layout or reopen still uses the wide frame. In HD
    /// the render frame is always the resolved content frame; the renderer must
    /// hand [`Self::present`] a buffer of [`Self::render_frame_size`].
    pub fn update_frame_scale(&mut self, frame_width: u32, frame_height: u32) -> FrameScale {
        let (window_width, window_height) = self.size();
        let output = self.output_size();
        let frame = if self.render_scale.is_hd() {
            self.base_size
        } else {
            (frame_width, frame_height)
        };

        if frame != self.present_size {
            self.present_size = frame;
        }

        if frame != self.geometry.frame_size()
            || (window_width, window_height) != self.geometry.window_points()
            || output != self.geometry.output_pixels()
        {
            self.geometry = ScreenGeometry::fit_with_render_scale(
                (window_width, window_height),
                output,
                frame.0,
                frame.1,
                self.render_scale,
            );
        }

        self.geometry.frame_scale()
    }

    /// Refreshes geometry from the current window/drawable sizes and display scale.
    pub(crate) fn refresh_layout(&mut self) {
        let (width, height) = if self.render_scale.is_hd() {
            self.base_size
        } else {
            self.present_size
        };

        self.display_scale = self.window().display_scale();
        self.geometry = ScreenGeometry::fit_with_render_scale(
            self.size(),
            self.output_size(),
            width,
            height,
            self.render_scale,
        );
    }

    /// Window point (points) → frame coordinates (for clicks at scale ≠ 1).
    ///
    /// When a native 640×480 screen is centered in a wide HD frame, the
    /// result is in that native screen's coordinates (see
    /// [`Self::set_input_frame`]); otherwise it is the window's logical frame.
    pub fn window_to_frame(&self, x: i32, y: i32) -> Option<(i32, i32)> {
        input::map_window_point(self.geometry, self.input_frame, x, y)
    }

    /// Window title.
    pub fn title(&self) -> &str {
        &self.title
    }

    /// Changes the window title.
    pub fn set_title(&mut self, title: &str) {
        self.title = title.to_owned();
        self.window_mut().set_title(title).ok();
    }
}
