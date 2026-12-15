//! The presentation state of the window: focus and visibility, the fullscreen toggle,
//! the title and the cursor cache, and the anti-aliasing, glow and GPU-adapter settings.
//!
//! Split from `sdl_window` under HR-2.2; behaviour-neutral.

use super::*;

impl SdlWindow {
    /// Selects the centered logical sub-frame that receives mouse coordinates
    /// (`Some((640, 480))` for a native menu centered in a wide HD frame,
    /// `None` for the window's own logical frame).
    ///
    /// Presentation only: the presented frame, the simulation and the
    /// snapshot/CRC are untouched. In pixel-perfect the presented buffer
    /// already re-lays out the window, so the caller passes `None`.
    pub fn set_input_frame(&mut self, frame: Option<(u32, u32)>) {
        self.input_frame = frame;
    }

    /// The centered input sub-frame currently selected, if any.
    pub fn input_frame(&self) -> Option<(u32, u32)> {
        self.input_frame
    }

    /// Registers (or clears) the GPU frame-stats observation hook (Ar10/R8).
    ///
    /// The hook is kept on the window and forwarded to the GPU presenter when
    /// its device is created (the GPU backend is lazy: the first `aa`/glow
    /// frame claims the window) and on every later re-creation. The Canvas path
    /// has no GPU stages, so it never calls the hook; `None` — the default —
    /// means no timing code runs at all.
    #[cfg(feature = "telemetry")]
    pub fn set_frame_stats_hook(&mut self, hook: Option<FrameStatsHook>) {
        self.frame_stats_hook = hook.clone();

        if let WindowOutput::Gpu { presenter, .. } = &mut self.output {
            presenter.set_frame_stats_hook(hook);
        }
    }

    /// Requests the presentation upscale mode of the SDF sprite colour pass
    /// (`docs/graphics/pixelart-upscaling.md`). Presentation only: the frame,
    /// the simulation and the snapshot/CRC are untouched; the mode reaches the
    /// shader as the `SpriteFrame.index.z` uniform. A GPU presenter already
    /// created picks the mode up now, a later one when it is created.
    pub fn set_sprite_upscale(&mut self, upscale: SpriteUpscale) {
        self.sprite_upscale = upscale;

        if let WindowOutput::Gpu { presenter, .. } = &mut self.output {
            presenter.set_sprite_upscale(upscale);
        }
    }

    /// The user-selected filter of the final swapchain blit
    /// (`docs/graphics/widescreen-and-filter-design.md` §F2).
    pub fn presentation_filter(&self) -> PresentationFilter {
        self.presentation_filter
    }

    /// Requests the filter of the final swapchain blit at `k >= 1`
    /// (`--filter` / `display.filter`).
    ///
    /// Presentation only: the render frame is never filtered, so the frame
    /// bytes, the snapshot/CRC and the 1:1 golden do not depend on the choice.
    /// `nearest` is the historical crisp path; `linear` is the opt-in
    /// whole-frame bilinear blit (Klei `scale_quality = 1`). A downscale
    /// (`k < 1`) stays linear regardless. A running GPU presenter picks the
    /// value up on its next frame; the Canvas path reads it on every present.
    pub fn set_presentation_filter(&mut self, filter: PresentationFilter) {
        self.presentation_filter = filter;

        if let WindowOutput::Gpu { presenter, .. } = &mut self.output {
            presenter.set_presentation_filter(filter);
        }
    }

    /// Anti-aliasing of the presentation, as actually applied.
    ///
    /// This is the requested mode until a GPU failure downgrades it: a missing
    /// device, an unclaimable window or a rejected shader turns the mode into
    /// [`AaMode::Off`] (one log line), so the caller/menu reports what the
    /// window really does instead of what was asked for.
    pub fn aa(&self) -> AaMode {
        self.aa
    }

    /// Requests the anti-aliasing mode of the presentation
    /// (`docs/development/gpu-aa-design.md`).
    ///
    /// Presentation only: the frame, the simulation and the snapshot/CRC are
    /// untouched. [`AaMode::Off`] drops the GPU device when the glow is off too
    /// (the frame goes through the Canvas path and stays byte-for-byte); any
    /// active mode creates the device lazily on the next [`Self::present`].
    /// With the glow on, `Off` only skips the AA passes: the GPU path stays, the
    /// composite is what reaches the window (`bloom-design.md` §3.1).
    ///
    /// [`AaMode::Smaa`] is accepted and currently presented as FXAA (phase 2 of
    /// the plan): the mode is kept as requested, so the log and the menu name
    /// what the owner picked, while [`Self::aa`] reports the pass in use.
    pub fn set_aa(&mut self, aa: AaMode) {
        if aa == self.aa {
            return;
        }

        let canvas_before = !self.bloom().forces_gpu_path(self.aa);
        self.aa = aa;
        let canvas_after = !self.bloom().forces_gpu_path(self.aa);

        // SDL keeps one swapchain per window: the backend of the other mode is
        // released now, and the next frame builds the one this mode needs. `Off`
        // is the Canvas path (its renderer is rebuilt on the next present), any
        // other mode is the GPU path — and so is the glow on its own.
        if canvas_before != canvas_after {
            self.release_backend();
        }
    }

    /// The adapter class the GPU device is created on (`display.gpu_adapter`).
    ///
    /// SDL 3.5 selects the Vulkan adapter itself and exposes only its power
    /// class; [`Self::probe_gpu_adapters`] names the adapter behind each class.
    pub fn gpu_adapter(&self) -> GpuAdapterClass {
        self.gpu_adapter
    }

    /// The factory-light glow of the presentation, as actually applied.
    ///
    /// `S = 1` forces it off (the pixel-perfect frame stays byte-for-byte) and a
    /// GPU failure downgrades it to `off` together with the anti-aliasing mode;
    /// the `Setup` dialog reports what the window really runs.
    pub fn bloom(&self) -> BloomSettings {
        self.bloom.for_scale(self.render_scale)
    }

    /// Requests the factory-light glow of the presentation
    /// (`docs/development/bloom-design.md`).
    ///
    /// Presentation only: the frame bytes, the simulation and the
    /// snapshot/CRC are untouched. The glow is an **output-layer** pass like the
    /// anti-aliasing mode, so it selects the GPU backend on its own: `aa = Off`
    /// plus `bloom = on` is a legal pair, while the Canvas path stays the
    /// byte-for-byte path of `aa = Off` **and** `bloom = off`. Switching the
    /// backend in either direction releases the old one now, and the next
    /// [`Self::present`] builds the one the settings need.
    pub fn set_bloom(&mut self, bloom: BloomSettings) {
        if bloom == self.bloom {
            return;
        }

        let canvas_before = !self.bloom().forces_gpu_path(self.aa);
        self.bloom = bloom;
        let canvas_after = !self.bloom().forces_gpu_path(self.aa);

        // Only a change of the *backend* drops the swapchain: a glow setting on
        // an already-GPU path (another intensity, another radius) is applied by
        // the next frame without recreating the device.
        if canvas_before != canvas_after {
            self.release_backend();
        }
    }

    /// Requests another per-frame class gate of the glow mask
    /// (`bloom-design.md` §2.6).
    ///
    /// Presentation only: the app turns the map classes off while a UI overlay
    /// is drawn over the map and the fuel class on only while a fuel-bar dialog
    /// is open. A running GPU presenter reads the new value on the next frame;
    /// no device is recreated.
    pub fn set_bloom_regions(&mut self, regions: BloomRegions) {
        if regions == self.bloom_regions {
            return;
        }

        self.bloom_regions = regions;

        if let WindowOutput::Gpu { presenter, .. } = &mut self.output {
            presenter.set_bloom_regions(regions);
        }
    }

    /// Requests another adapter class for the GPU device.
    ///
    /// Presentation only: the current device (and with it the claimed window) is
    /// dropped now and the next [`Self::present`] creates a new one on the
    /// requested adapter. Nothing of the simulation, the frame or its golden
    /// depends on it.
    pub fn set_gpu_adapter(&mut self, adapter: GpuAdapterClass) {
        if adapter == self.gpu_adapter {
            return;
        }

        self.gpu_adapter = adapter;
        self.release_backend();
    }

    /// Name of the adapter the presentation device was really created on.
    ///
    /// `None` while no GPU backend exists (`aa = Off`, or before the first GPU
    /// frame). The string comes from SDL (`SDL_PROP_GPU_DEVICE_NAME_STRING`), so
    /// it is what the driver reports, not what was requested.
    pub fn gpu_adapter_name(&self) -> Option<&str> {
        match &self.output {
            WindowOutput::Gpu { presenter, .. } => Some(presenter.adapter_name()),
            _ => None,
        }
    }

    /// Enumerates the Vulkan adapters SDL can create the presentation device on.
    ///
    /// The probe creates one device per power class and destroys it again; the
    /// result is cached for the window's lifetime, so opening the `Setup` dialog
    /// twice pays for it once. A machine without a working Vulkan device returns
    /// [`WindowError`] and the dialog falls back to `Auto`.
    pub fn probe_gpu_adapters(&mut self) -> Result<GpuAdapters, WindowError> {
        if let Some(adapters) = &self.gpu_adapters {
            return Ok(adapters.clone());
        }

        let adapters = GpuPresenter::probe_adapters()
            .map_err(|error| WindowError::new("gpu_adapters", error))?;
        self.gpu_adapters = Some(adapters.clone());

        Ok(adapters)
    }

    /// The adapter probe of the window, if [`Self::probe_gpu_adapters`] ran.
    pub fn gpu_adapters(&self) -> Option<&GpuAdapters> {
        self.gpu_adapters.as_ref()
    }

    /// Whether the window currently has the input focus.
    pub fn is_focused(&self) -> bool {
        self.presentation.is_focused()
    }

    /// Whether the window is minimized.
    pub fn is_minimized(&self) -> bool {
        self.presentation.is_minimized()
    }

    /// Whether a frame should be uploaded to the window.
    ///
    /// A hidden/occluded window still runs its simulation and its network loop;
    /// only the GPU upload is skipped (task 1.4.2, alt-tab gate).
    pub fn should_present(&self) -> bool {
        self.presentation.should_draw()
    }

    /// Whether the window is in borderless desktop fullscreen.
    pub fn is_fullscreen(&self) -> bool {
        self.fullscreen.is_fullscreen()
    }

    /// Enters or leaves borderless desktop fullscreen (`Alt+Enter`).
    ///
    /// Matches the oracle (`Svga_ToggleFullscreen`): the window is sized to the
    /// display bounds first, then switched. **Presentation only** — the render
    /// scale `S`, the standard window target and the logical 640×480 frame are
    /// untouched; only the geometry (and with it the letterbox and the mouse
    /// transform) is recomputed.
    ///
    /// The point size the window had before entering is remembered and restored
    /// on the way back, so both directions keep the selected resolution: SDL
    /// would otherwise restore the display-sized rectangle that entering sets.
    /// When the window manager toggles fullscreen itself
    /// (`EnterFullscreen`/`LeaveFullscreen`), SDL's own restore applies.
    pub fn set_fullscreen(&mut self, fullscreen: bool) -> Result<(), WindowError> {
        if fullscreen == self.fullscreen.is_fullscreen() {
            return Ok(());
        }

        if fullscreen {
            let windowed_size = self.size();
            let bounds = self
                .window()
                .get_display()
                .ok()
                .and_then(|display| display.get_bounds().ok());

            if let Some(bounds) = bounds {
                self.window_mut()
                    .set_size(bounds.width(), bounds.height())
                    .map_err(|error| WindowError::new("fullscreen_size", error))?;
            }

            self.window_mut()
                .set_fullscreen(true)
                .map_err(|error| WindowError::new("fullscreen", error))?;
            self.fullscreen.enter(windowed_size);
        } else {
            self.window_mut()
                .set_fullscreen(false)
                .map_err(|error| WindowError::new("fullscreen", error))?;

            // Both directions keep the selected resolution: the window returns
            // to the point size it had before the toggle, not to the
            // display-sized rectangle used for the fullscreen layout.
            if let Some((width, height)) = self.fullscreen.leave() {
                self.window_mut()
                    .set_size(width, height)
                    .map_err(|error| WindowError::new("fullscreen_restore", error))?;
            }
        }

        self.refresh_layout();
        eprintln!(
            "SDL: fullscreen={fullscreen}, Р С•Р С”Р Р…Р С• {}x{} РЎвЂљР С•РЎвЂЎР ВµР С” / {}x{} Р С—Р С‘Р С”РЎРѓР ВµР В»Р ВµР в„–, Р СР В°РЎРѓРЎв‚¬РЎвЂљР В°Р В± {}",
            self.size().0,
            self.size().1,
            self.output_size().0,
            self.output_size().1,
            self.geometry.scale()
        );
        Ok(())
    }

    /// Toggles fullscreen; returns the new state.
    pub fn toggle_fullscreen(&mut self) -> Result<bool, WindowError> {
        self.set_fullscreen(!self.fullscreen.is_fullscreen())?;

        Ok(self.fullscreen.is_fullscreen())
    }

    /// Sets the cursor from an RGBA8 frame with a hotspot (`SDL_CreateColorCursor`).
    ///
    /// `key` is the frame identifier (`CursorId | frame << 8 | bar << 16`): SDL
    /// cursors are cached, so a repeated call with the same key and scale does
    /// nothing. Thus the animated `PTR_PATH` (10 frames) does not recreate the
    /// cursor every tick. Transparent pixels (`alpha == 0`) remain transparent.
    ///
    /// The frame is scaled to the presentation (`Cursor_ComputeScale` /
    /// `Cursor_CreateScaledSurface`, `cursor.cpp:83-144, 360-384`): on a
    /// `640×480` frame shown in a `1280×960` window the hardware cursor is
    /// twice the logical size, exactly like the frame it points at.
    #[allow(clippy::too_many_arguments)]
    pub fn set_cursor_rgba(
        &mut self,
        key: u32,
        rgba: &[u8],
        width: u32,
        height: u32,
        hot_x: i32,
        hot_y: i32,
    ) -> Result<(), WindowError> {
        let scale = cursor_presentation_scale(self.base_size, self.output_size());
        let scale_key = (scale * 100.0).round() as u32;
        let cache_key = (key, scale_key);

        if self.active_cursor == Some(cache_key) {
            return Ok(());
        }

        if let std::collections::hash_map::Entry::Vacant(e) = self.cursors.entry(cache_key) {
            if width == 0 || height == 0 {
                return Err(WindowError::new("cursor", "Р Р…РЎС“Р В»Р ВµР Р†Р С•Р в„– РЎР‚Р В°Р В·Р СР ВµРЎР‚ Р С”РЎС“РЎР‚РЎРѓР С•РЎР‚Р В°"));
            }

            let expected = width as usize * height as usize * 4;

            if rgba.len() < expected {
                return Err(WindowError::new(
                    "cursor",
                    format!("Р С”Р В°Р Т‘РЎР‚ Р С”РЎС“РЎР‚РЎРѓР С•РЎР‚Р В° Р С”Р С•РЎР‚Р С•РЎвЂЎР Вµ: {} < {expected}", rgba.len()),
                ));
            }

            let (scaled, scaled_width, scaled_height) =
                scale_cursor_rgba(rgba, width, height, scale);
            let scaled_hot_x = scale_cursor_coordinate(hot_x, scale);
            let scaled_hot_y = scale_cursor_coordinate(hot_y, scale);

            let mut surface = Surface::new(scaled_width, scaled_height, PixelFormat::RGBA32)
                .map_err(|error| WindowError::new("cursor_surface", error))?;
            let pitch = surface.pitch() as usize;
            let row_bytes = scaled_width as usize * 4;

            surface.with_lock_mut(|pixels: &mut [u8]| {
                for y in 0..scaled_height as usize {
                    let source = &scaled[y * row_bytes..(y + 1) * row_bytes];
                    let start = y * pitch;

                    if start + row_bytes <= pixels.len() {
                        pixels[start..start + row_bytes].copy_from_slice(source);
                    }
                }
            });

            let cursor = Cursor::from_surface(surface, scaled_hot_x, scaled_hot_y)
                .map_err(|error| WindowError::new("cursor_create", error))?;

            e.insert(cursor);
        }

        if let Some(cursor) = self.cursors.get(&cache_key) {
            cursor.set();
            self.active_cursor = Some(cache_key);
        }

        Ok(())
    }
}

/// Scale of the hardware cursor: drawable pixels per logical game pixel, the
/// smaller of the two axes (letterbox fit) — `Cursor_ComputeScale`
/// (`cursor.cpp:360-384`).
///
/// A zero or missing logical/drawable size falls back to `1.0`, the same
/// conservative default as the oracle.
pub(super) fn cursor_presentation_scale(base: (u32, u32), output: (u32, u32)) -> f32 {
    if base.0 == 0 || base.1 == 0 || output.0 == 0 || output.1 == 0 {
        return 1.0;
    }

    let scale_x = output.0 as f32 / base.0 as f32;
    let scale_y = output.1 as f32 / base.1 as f32;

    scale_x.min(scale_y)
}

/// Nearest-neighbour scaled copy of an RGBA cursor
/// (`Cursor_CreateScaledSurface`, `cursor.cpp:83-144`).
///
/// Returns `(scaled_pixels, width, height)`; the caller already validated the
/// source length and the non-zero size.
pub(super) fn scale_cursor_rgba(
    rgba: &[u8],
    width: u32,
    height: u32,
    scale: f32,
) -> (Vec<u8>, u32, u32) {
    if width == 0 || height == 0 {
        return (Vec::new(), 0, 0);
    }

    let scale = if scale.is_finite() && scale > 0.0 {
        scale
    } else {
        1.0
    };
    let scaled_width = (((width as f32 * scale) + 0.5) as u32).max(1);
    let scaled_height = (((height as f32 * scale) + 0.5) as u32).max(1);
    let mut scaled = vec![0u8; scaled_width as usize * scaled_height as usize * 4];

    for y in 0..scaled_height {
        let source_y = ((y as f32 / scale) as u32).min(height - 1);

        for x in 0..scaled_width {
            let source_x = ((x as f32 / scale) as u32).min(width - 1);
            let source = (source_y as usize * width as usize + source_x as usize) * 4;
            let target = (y as usize * scaled_width as usize + x as usize) * 4;

            if source + 4 <= rgba.len() {
                scaled[target..target + 4].copy_from_slice(&rgba[source..source + 4]);
            }
        }
    }

    (scaled, scaled_width, scaled_height)
}

/// Scales a cursor hotspot like `Cursor_CreateHardwareCursor`
/// (`cursor.cpp:166-167`): `static_cast<int32_t>(value * scale + 0.5f)`.
pub(super) fn scale_cursor_coordinate(value: i32, scale: f32) -> i32 {
    ((value as f32) * scale + 0.5f32) as i32
}
