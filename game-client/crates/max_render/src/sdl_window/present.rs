//! The presentation paths of the window: the filter policy, the Canvas upload and the
//! GPU anti-aliasing / glow chain.
//!
//! Split from `sdl_window` under HR-2.2; behaviour-neutral.

use super::*;

/// Whether a linked SDL version understands `SDL_SCALEMODE_PIXELART`.
///
/// The scale mode exists since SDL 3.4 (`SDL_surface.h`), and `sdl3-sys` 0.7.3
/// binds it unconditionally — the *compile-time* constant proves nothing about
/// the library the process actually links (system SDL3 or vcpkg can be older).
/// The check is pure, so the boundary is unit-tested; `SDL_GetVersion` is safe
/// before `SDL_Init`, so no window is needed to evaluate it.
pub(crate) fn sdl_version_has_pixel_art(version: (u8, u8)) -> bool {
    version >= (3, 4)
}

/// The linked SDL library supports the pixel-art scale mode.
pub(crate) fn sdl_supports_pixel_art() -> bool {
    let version = sdl3::version::version();

    sdl_version_has_pixel_art((version.major, version.minor))
}

/// Maps the presentation filter to SDL's texture scale mode.
///
/// Guardrail 5 of the remaster plan: one filter for the whole frame, never per
/// asset. [`FilterMode::Linear`] is the downscale (`k < 1`) super-sampling
/// filter, never an upscale one. Pure on purpose (the version guard is a
/// parameter), so the mapping is unit-tested without SDL.
pub(crate) fn scale_mode_for_filter(filter: FilterMode, pixel_art: bool) -> ScaleMode {
    match filter {
        FilterMode::Nearest => ScaleMode::Nearest,
        FilterMode::PixelArt if pixel_art => ScaleMode::PixelArt,
        // SDL < 3.4: the enum value would be rejected by SDL, so the frame keeps
        // the historical nearest filter instead of failing.
        FilterMode::PixelArt => ScaleMode::Nearest,
        FilterMode::Linear => ScaleMode::Linear,
    }
}

/// `ScaleMode` of the final frame upload, with the SDL < 3.4 fallback.
///
/// PixelPerfect maps to `Nearest` (the byte-for-byte 1:1 path), HD to
/// `PixelArt` (owner decision of 2026-11-28, `scaling-quality.md`) and a
/// downscaled render frame (`k < 1`) to `Linear` (owner decision of 2026-11-30:
/// a reduced super-sampled frame must be filtered, not point-sampled). The
/// fallback is logged **once**: a silently ignored filter is a visual
/// regression nobody would trace back to the linked library.
pub(crate) fn presentation_scale_mode(filter: FilterMode) -> ScaleMode {
    let pixel_art = sdl_supports_pixel_art();

    if matches!(filter, FilterMode::PixelArt) && !pixel_art {
        static FALLBACK_LOGGED: Once = Once::new();

        FALLBACK_LOGGED.call_once(|| {
            eprintln!(
                "SDL: фильтр PixelArt требует SDL >= 3.4 (линкуется {}), кадр выводится Nearest",
                sdl3::version::version()
            );
        });
    }

    scale_mode_for_filter(filter, pixel_art)
}

impl SdlWindow {
    /// Outputs the frame: uploads the texture and presents it to the window nearest-neighbour.
    ///
    /// The frame is not stretched over the whole window: [`FrameScale`] computes an integer
    /// scale and centers it, and black bars remain around it. Thus every
    /// pixel of the 640×480 frame remains a square `N×N` block on any
    /// monitor (item F), and the mouse is translated back through
    /// [`Self::window_to_frame`].
    ///
    /// The upload is skipped while the window is minimized/occluded: a hidden
    /// window is not drawn, but the caller's loop keeps running (no state reset).
    ///
    /// With [`RenderScale::Hd2`]/[`RenderScale::Hd4`] the buffer is the
    /// `640·S × 480·S` render frame, the content rectangle is `640·S × 480·S`
    /// (centred, letterboxed on the same rule) and the upload uses the
    /// [`FilterMode::PixelArt`] scale mode; the mouse transform still returns
    /// logical 640×480 coordinates. When the frame is larger than the drawable
    /// the uniform fit reduces it (`k < 1`): the whole frame is shown centred
    /// and the upload is [`FilterMode::Linear`] (super-sampling), never a crop.
    ///
    /// # Anti-aliasing
    ///
    /// [`AaMode::Off`] is the historical Canvas path — upload + `copy` + present,
    /// byte-for-byte what the renderer produced. Any other mode goes through the
    /// SDL3 GPU FXAA pass ([`GpuPresenter`]): the frame is smoothed at render
    /// resolution and the result is blitted into the same content rectangle. If
    /// the GPU path cannot be set up or fails mid-frame, the mode falls back to
    /// [`AaMode::Off`] **with a log line** and the frame is presented through
    /// the Canvas path, so a window always shows something
    /// (`gpu-aa-design.md`, the fallback gate).
    ///
    /// # Factory-light glow
    ///
    /// The glow ([`Self::set_bloom`]) is an independent output-layer pass, so it
    /// selects the GPU path by itself: `aa = Off` + `bloom = on` presents through
    /// the GPU (the AA passes are simply skipped) and `aa = Off` + `bloom = off`
    /// is the Canvas path (`bloom-design.md` §3.1). A GPU failure takes both down
    /// together, in one log line.
    pub fn present(&mut self, buffer: &RgbaBuffer) -> Result<(), WindowError> {
        if buffer.is_empty() {
            return Ok(());
        }

        if self.render_scale.is_hd() {
            // HD: the buffer is the render frame (640·S × 480·S) of the logical
            // 640×480 frame; its size does not change the geometry.
            self.refresh_layout();
            debug_assert_eq!(
                (buffer.width(), buffer.height()),
                self.render_frame_size(),
                "HD present expects the logical frame times S; another buffer size means the \
                 window was opened for a different scale (S applied twice), which crops the \
                 interface in the window and breaks mouse hit testing"
            );
        } else {
            // PixelPerfect keeps the historical behavior: the presented buffer
            // is the logical frame, so a different buffer size re-lays out it.
            let _ = self.update_frame_scale(buffer.width(), buffer.height());
        }

        if !self.should_present() {
            return Ok(());
        }

        // The effective glow of this scale: `S = 1` forces it off, so a
        // pixel-perfect window never leaves the byte-for-byte Canvas path.
        if !self.bloom().forces_gpu_path(self.aa) {
            return self.present_canvas(buffer);
        }

        match self.present_gpu(buffer) {
            Ok(()) => Ok(()),
            Err(error) => {
                eprintln!(
                    "SDL: GPU-путь презентации недоступен ({error}) — сглаживание/свечение \
                     переключено на off, кадр выводится через Canvas"
                );
                self.aa = AaMode::Off;
                self.bloom = BloomSettings::off();
                // Drops the device: a command buffer a mid-frame failure left
                // unsubmitted is destroyed with it, and the GPU path is never
                // used again for this window.
                self.release_backend();

                self.present_canvas(buffer)
            }
        }
    }

    /// Presents `buffer` through the SDL3 GPU anti-aliasing chain.
    fn present_gpu(&mut self, buffer: &RgbaBuffer) -> Result<(), GpuPresentError> {
        self.present_gpu_frame(buffer, false)
    }

    /// Presents `buffer` through the GPU path; `reference` skips every pass.
    ///
    /// The GPU backend is created here on the first frame (it is the only place
    /// that can claim the window for the device), so the bench configuration —
    /// fence wait and `PresentMode::Immediate` — is applied to it right after
    /// creation, and so is the glow of the running presentation: the device is
    /// built before the AA mode is known to be on, and the glow is an
    /// independent pass (`aa = Off` + `bloom = on`).
    fn present_gpu_frame(
        &mut self,
        buffer: &RgbaBuffer,
        reference: bool,
    ) -> Result<(), GpuPresentError> {
        self.ensure_gpu_backend()?;

        let geometry = self.geometry;
        let bloom = self.bloom();
        let render_scale = self.render_scale;

        match &mut self.output {
            WindowOutput::Gpu { presenter, window } => {
                // A device that outlived a setting change (another intensity or
                // radius, another `S`) picks the new glow up here; the passes and
                // the targets are rebuilt by the presenter when they are needed.
                presenter.set_bloom(bloom, render_scale);
                presenter.set_bloom_regions(self.bloom_regions);
                presenter.set_presentation_filter(self.presentation_filter);

                if reference {
                    presenter.present_reference(window, buffer, geometry)
                } else {
                    presenter.present(window, buffer, geometry)
                }
            }
            _ => unreachable!("the GPU backend was created above"),
        }
    }

    /// Creates (or recreates on the chosen adapter) the GPU presenter and claims
    /// the window for it. A no-op while the GPU backend is already current.
    fn ensure_gpu_backend(&mut self) -> Result<(), GpuPresentError> {
        if matches!(self.output, WindowOutput::Gpu { .. }) {
            return Ok(());
        }

        let aa = self.aa;
        let bloom = self.bloom();
        let render_scale = self.render_scale;
        let adapter = self.gpu_adapter;
        let bench = self.bench;
        let window = self.take_window();

        match GpuPresenter::with_adapter(&window, aa, adapter) {
            Ok(mut presenter) => {
                // The driver's own name of the created adapter: the log and
                // the `Setup` row report what the device really runs on, not
                // what was requested (`display.gpu_adapter`).
                println!(
                    "SDL: GPU-устройство AA создано на адаптере {} (класс {})",
                    presenter.adapter_name(),
                    presenter.adapter().label()
                );

                // The glow is a separate output-layer pass: it is on even
                // when `aa = Off`, and its radius is measured in logical
                // 640×480 pixels, so it needs the running scale.
                presenter.set_bloom(bloom, render_scale);
                presenter.set_bloom_regions(self.bloom_regions);
                presenter.set_sprite_upscale(self.sprite_upscale);
                presenter.set_presentation_filter(self.presentation_filter);
                #[cfg(feature = "telemetry")]
                presenter.set_frame_stats_hook(self.frame_stats_hook.clone());

                if bench {
                    presenter.set_wait_for_gpu(true);

                    // The bench measures throughput, not the display refresh.
                    if let Err(error) =
                        presenter.set_present_mode(&window, sdl3::gpu::PresentMode::Immediate)
                    {
                        eprintln!(
                            "SDL: GPU-бенч: PresentMode::Immediate недоступен ({error}) — \
                             fps ограничен вертикальной синхронизацией"
                        );
                    }
                }

                self.output = WindowOutput::Gpu { presenter, window };

                Ok(())
            }
            Err(error) => {
                self.output = WindowOutput::Idle(window);

                Err(error)
            }
        }
    }

    /// Preloads the sprite-pass textures (index maps, SDF fields, palette LUTs)
    /// before the frame's [`Self::present_sprites`].
    ///
    /// Presentation only. A failure means the caller keeps the CPU frame; the
    /// Canvas path is not touched.
    pub fn preload_sprite_textures(
        &mut self,
        sprites: &crate::gpu_sprites::SpriteDrawList,
        source: &dyn crate::gpu_sprites::SpriteSource,
    ) -> Result<(), WindowError> {
        self.ensure_gpu_backend()
            .map_err(|error| WindowError::new("gpu_sprites", error))?;

        match &mut self.output {
            WindowOutput::Gpu { presenter, .. } => presenter
                .preload_sprite_textures(sprites, source)
                .map_err(|error| WindowError::new("gpu_sprites", error)),
            _ => Err(WindowError::new(
                "gpu_sprites",
                "the GPU backend was not created",
            )),
        }
    }

    /// Presents the `under → sprites → over → frame → AA/bloom` GPU route (D7).
    ///
    /// The sprite textures must already be resident through
    /// [`Self::preload_sprite_textures`]. The frame is the full window frame;
    /// `under`/`over` and `map_rect` describe the map area. A failure is
    /// returned to the application, which falls back to the CPU frame.
    #[allow(clippy::too_many_arguments)]
    pub fn present_sprites(
        &mut self,
        frame: &RgbaBuffer,
        under: &RgbaBuffer,
        over: &RgbaBuffer,
        sprites: &crate::gpu_sprites::SpriteDrawList,
        map_rect: (i32, i32, u32, u32),
    ) -> Result<(), WindowError> {
        if frame.is_empty() {
            return Ok(());
        }

        if self.render_scale.is_hd() {
            self.refresh_layout();
        } else {
            let _ = self.update_frame_scale(frame.width(), frame.height());
        }

        if !self.should_present() {
            return Ok(());
        }

        self.ensure_gpu_backend()
            .map_err(|error| WindowError::new("gpu_sprites", error))?;

        let geometry = self.geometry;
        let bloom = self.bloom();
        let render_scale = self.render_scale;

        match &mut self.output {
            WindowOutput::Gpu { presenter, window } => {
                presenter.set_bloom(bloom, render_scale);
                presenter.set_bloom_regions(self.bloom_regions);
                presenter
                    .present_sprites(window, frame, under, over, sprites, map_rect, geometry)
                    .map_err(|error| WindowError::new("gpu_sprites", error))
            }
            _ => Err(WindowError::new(
                "gpu_sprites",
                "the GPU backend was not created",
            )),
        }
    }

    /// Resident bytes of the GPU sprite caches (diagnostics / HdStats).
    pub fn gpu_sprite_bytes(&self) -> usize {
        match &self.output {
            WindowOutput::Gpu { presenter, .. } => presenter.gpu_sprite_bytes(),
            _ => 0,
        }
    }

    /// Benchmark-only: runs the AA chain offscreen and waits for the GPU.
    ///
    /// A window present is throttled by the desktop compositor to the display
    /// refresh rate, so `gpu_aa --bench` measures the pass cost here instead: the
    /// frame is uploaded and smoothed through the same chain, but not presented.
    /// Presentation only; the game never calls it.
    pub fn present_offscreen(
        &mut self,
        buffer: &RgbaBuffer,
        reference: bool,
        repeats: u32,
    ) -> Result<(), WindowError> {
        if buffer.is_empty() {
            return Ok(());
        }

        if !self.bench {
            return Err(WindowError::new(
                "offscreen",
                "offscreen presentation is the performance bench only (set_bench_mode)",
            ));
        }

        if !matches!(self.output, WindowOutput::Gpu { .. }) {
            // Claim the window and build the device exactly like a presented
            // frame; the frame itself stays offscreen.
            self.present_gpu_frame(buffer, true)
                .map_err(|error| WindowError::new("gpu_offscreen", error))?;
        }

        match &mut self.output {
            WindowOutput::Gpu { presenter, .. } => presenter
                .present_offscreen(buffer, reference, repeats)
                .map_err(|error| WindowError::new("gpu_offscreen", error)),
            _ => unreachable!("the GPU backend was created above"),
        }
    }

    /// Puts the window into performance-bench mode (`gpu_aa --bench`).
    ///
    /// Presentation only, and only the bench uses it: the next GPU backend is
    /// created with `PresentMode::Immediate` and a fence wait per frame, so the
    /// measured frame time is the GPU pass cost. `aa = Off` frames still go
    /// through the Canvas path; the bench uses [`Self::present_reference`] for
    /// its GPU baseline.
    pub fn set_bench_mode(&mut self, bench: bool) {
        self.bench = bench;
    }

    /// Presents the frame through the **GPU reference** path: upload + blit, no
    /// anti-aliasing pass.
    ///
    /// Benchmark-only. Production `aa = Off` is the historical Canvas path, so
    /// nothing outside `gpu_aa --bench` calls this; it exists to separate the AA
    /// pass cost from the cost of getting the frame onto the screen.
    pub fn present_reference(&mut self, buffer: &RgbaBuffer) -> Result<(), WindowError> {
        if buffer.is_empty() {
            return Ok(());
        }

        if self.render_scale.is_hd() {
            self.refresh_layout();
        } else {
            let _ = self.update_frame_scale(buffer.width(), buffer.height());
        }

        if !self.should_present() {
            return Ok(());
        }

        self.present_gpu_frame(buffer, true)
            .map_err(|error| WindowError::new("gpu_reference", error))
    }

    /// Uploads the frame into a streaming texture and copies it into the window
    /// (the historical Canvas path: `aa = Off`).
    ///
    /// # Why the textures are kept and the upload is skipped
    ///
    /// Every `SDL_UpdateTexture` of the D3D11 renderer allocates a **staging
    /// texture** the size of the frame, maps it, and copies it into the frame
    /// texture with `CopySubresourceRegion` — a real GPU copy of the whole frame
    /// (`SDL_render_d3d11.c`, `D3D11_UpdateTextureInternal`). Measured on the
    /// reference machine that is ~1.6 ms of 3D-engine time per frame at `S = 2`
    /// (10.9 % of the engine at 60 fps), while the clear + copy + present of the
    /// whole window is ~0.2 ms; re-uploading an identical frame is pure waste.
    ///
    /// So the frame textures are kept across presents and an **identical frame is
    /// not uploaded again** ([`Self::uploaded_frame`]). Two textures are kept and
    /// alternate: an upload into the texture the previous frame's blit still
    /// reads makes the driver wait (a WAR hazard on the discard), which measured
    /// *worse* than the old create-per-frame path (18.5 % instead of 10.9 %);
    /// writing into the other texture keeps the fast path without the per-frame
    /// allocation.
    ///
    /// The clear + copy + present still run every frame, so the swapchain, the
    /// letterbox and the restored/occluded states behave exactly as before: only
    /// the redundant upload disappears. A frame of another size rebuilds the
    /// Canvas backend, which frees both textures with its renderer (`S = 4`
    /// frames are 19.7 MiB each, so nothing is kept per size).
    ///
    /// Zones: `canvas.frame` over the whole path, `canvas.upload` around the
    /// texture update (`canvas.skip` when there is none), `canvas.blit` around
    /// clear + copy and `canvas.present` around the swapchain present. The Canvas
    /// backend itself is D3D11 inside SDL, so its GPU passes cannot be zoned (no
    /// timestamp queries in `SDL_Renderer`): the zones measure the CPU side and
    /// the GPU cost of this path is measured externally (`profiling.md`, "GPU
    /// load of the presentation").
    fn present_canvas(&mut self, buffer: &RgbaBuffer) -> Result<(), WindowError> {
        tracy_zone!("canvas.frame");
        self.ensure_canvas()?;

        let (width, height) = (buffer.width(), buffer.height());
        let geometry = self.geometry;
        // Guardrail 5: one filter for the whole frame. A downscaled render
        // frame (`k < 1`, the adaptive presentation) is super-sampled
        // linearly; at `k >= 1` the mode policy (Nearest/PixelArt) applies.
        let filter = FilterMode::for_presentation(
            self.render_scale,
            geometry.downscales(),
            self.presentation_filter,
        );

        // A frame of another size needs other textures. The cached ones belong to
        // the current renderer (SDL owns them), so the backend is rebuilt instead
        // of keeping a pair per size: a resize cannot leak VRAM.
        let stale = self
            .frame_uploads
            .iter()
            .flatten()
            .any(|upload| !upload.matches(width, height));

        if stale {
            self.frame_uploads = [None, None];
            self.frame_slot = 0;
            self.uploaded_frame = None;
            self.release_backend();
            self.ensure_canvas()?;
        }

        // The slot on screen, and the slot an upload must go to. With nothing
        // presented yet the first slot is the target.
        let current = self.uploaded_frame.is_some().then_some(self.frame_slot);
        let target_slot = current.map_or(0, |slot| 1 - slot);

        if self.frame_uploads[target_slot].is_none() {
            let Some(creator) = &self.creator else {
                return Err(WindowError::new(
                    "canvas",
                    "the Canvas backend was not created",
                ));
            };

            let texture = creator
                .create_texture_streaming(PixelFormat::RGBA32, width, height)
                .map_err(|error| WindowError::new("texture", error))?;

            self.frame_uploads[target_slot] = Some(FrameUpload {
                width,
                height,
                texture,
            });
        }

        // An identical frame is already in the texture on screen.
        let same = self
            .uploaded_frame
            .as_deref()
            .is_some_and(|uploaded| uploaded == buffer.pixels());

        let mut presented_slot = current.unwrap_or(target_slot);

        if !same {
            {
                tracy_zone!("canvas.upload");
                let Some(upload) = self.frame_uploads[target_slot].as_mut() else {
                    return Err(WindowError::new(
                        "canvas",
                        "the frame texture was not allocated",
                    ));
                };
                upload
                    .texture
                    .update(None, buffer.pixels(), buffer.stride())
                    .map_err(|error| WindowError::new("texture_update", error))?;
            }

            self.uploaded_frame = Some(buffer.pixels().to_vec());
            self.frame_slot = target_slot;
            presented_slot = target_slot;
        } else {
            // No upload for this frame. In a profile, the count of `canvas.skip`
            // against `canvas.upload` is the share of identical frames.
            {
                tracy_zone!("canvas.skip");
            }
        }

        let Some(upload) = self.frame_uploads[presented_slot].as_mut() else {
            return Err(WindowError::new(
                "canvas",
                "the frame texture was not allocated",
            ));
        };

        // Guardrail 5: the filter is global per mode, never per asset. PixelArt
        // keeps the HD blocks even at a fractional window scale k; on a linked
        // SDL < 3.4 it falls back to Nearest with one log line. A downscaled
        // frame is super-sampled linearly (k < 1). The filter is a property of
        // the texture, and the window scale can change under an identical frame,
        // so it is set on every present.
        upload
            .texture
            .set_scale_mode(presentation_scale_mode(filter));

        let WindowOutput::Canvas(canvas) = &mut self.output else {
            return Err(WindowError::new(
                "canvas",
                "the Canvas backend was not created",
            ));
        };

        {
            tracy_zone!("canvas.blit");
            canvas.set_draw_color(sdl3::pixels::Color::RGBA(0, 0, 0, 255));
            canvas.clear();

            let content = geometry.content_rect();
            let destination = SdlRect::new(
                content.ulx,
                content.uly,
                content.width.max(1) as u32,
                content.height.max(1) as u32,
            );

            canvas
                .copy(&upload.texture, None, destination)
                .map_err(|error| WindowError::new("copy", error))?;
        }

        {
            tracy_zone!("canvas.present");
            let _ = canvas.present();
        }

        Ok(())
    }

    /// Reads the anti-aliased frame of the last present back to the CPU.
    ///
    /// Manual gate only (`gpu_aa --dump`): the AA passes are compared pixel by
    /// pixel, which needs the render target rather than the window. `Err` when no
    /// GPU backend has presented a frame yet (`aa = Off`, or before the first
    /// frame).
    pub fn download_presented(&self) -> Result<RgbaBuffer, WindowError> {
        match &self.output {
            WindowOutput::Gpu { presenter, .. } => presenter
                .download_target()
                .map_err(|error| WindowError::new("download", error)),
            _ => Err(WindowError::new(
                "download",
                "no GPU frame was presented, so there is nothing to read back",
            )),
        }
    }

    /// Fills the window with a color (e.g. before the first frame).
    ///
    /// Only the Canvas backend can fill the window: with the GPU pass the first
    /// presented frame clears the swapchain anyway, so this is a no-op there.
    pub fn clear(&mut self, color: crate::buffer::Rgba) {
        if let WindowOutput::Canvas(canvas) = &mut self.output {
            canvas.set_draw_color(sdl3::pixels::Color::RGBA(
                color.r, color.g, color.b, color.a,
            ));
            canvas.clear();
        }
    }
}
