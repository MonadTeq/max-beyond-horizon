//! The presentation paths of the GPU presenter: the AA/glow frame, the
//! reference and offscreen bench frames, the read-back, the upload, the blit
//! and the submit.
//!
//! Split from `gpu_present` under HR-2.2; behaviour-neutral.

use super::*;

impl GpuPresenter {
    /// Presents `buffer` through the anti-aliasing chain into the `geometry`
    /// content rectangle.
    ///
    /// The blit into the swapchain is [`Filter::Nearest`] at `k >= 1` (owner
    /// decision of 2026-11-28, `docs/development/scaling-quality.md`):
    /// anti-aliasing already smoothed the frame at render resolution, so any
    /// filtering on the way to the window would only soften the result twice. A
    /// downscaled render frame (`k < 1`, the adaptive presentation) is the
    /// exception and blits with [`Filter::Linear`] — reducing a super-sampled
    /// frame with a point sample aliases the whole picture (owner decision of
    /// 2026-11-30). That is downscale super-sampling, not the excluded
    /// upscale-linear. The Canvas path keeps the mode filter
    /// (`Nearest`/`PixelArt`) at `k >= 1`.
    pub fn present(
        &mut self,
        window: &Window,
        buffer: &RgbaBuffer,
        geometry: ScreenGeometry,
    ) -> Result<(), GpuPresentError> {
        if buffer.is_empty() {
            return Ok(());
        }

        let mode = self.aa;
        let bloom = self.bloom();

        if mode.is_off() && bloom.is_off() {
            return Err(GpuPresentError::new(
                "aa",
                "aa = Off and bloom = off is the Canvas path and never reaches the GPU presenter",
            ));
        }

        if matches!(mode, AaMode::Smaa) {
            self.ensure_smaa()?;
        }

        self.present_frame(window, buffer, geometry, mode, bloom)
    }

    /// The GPU **reference** frame: the same upload and blit, no AA and no glow
    /// pass.
    ///
    /// This is the baseline of the performance bench (`gpu_aa --bench`): the AA
    /// or glow cost is the difference between a mode and this path. Production
    /// routing never calls it — `aa = Off` + `bloom = off` is the historical
    /// Canvas path.
    pub fn present_reference(
        &mut self,
        window: &Window,
        buffer: &RgbaBuffer,
        geometry: ScreenGeometry,
    ) -> Result<(), GpuPresentError> {
        if buffer.is_empty() {
            return Ok(());
        }

        self.present_frame(window, buffer, geometry, AaMode::Off, BloomSettings::off())
    }

    /// Runs the frame through the AA and glow chains **without a swapchain** and
    /// waits for the GPU: upload → passes → submit.
    ///
    /// Performance bench only (`gpu_aa --bench`). A window present is throttled
    /// by the Windows compositor to the display refresh rate, which would hide
    /// the pass cost; this path measures the GPU work itself (with
    /// [`Self::set_wait_for_gpu`] the fence wait makes the timing the real frame
    /// cost). `reference` skips the AA and the glow passes, giving the baseline
    /// of the difference; a bloom cell is the same AA mode with the effect on
    /// and off, so the difference is the glow chain alone.
    pub fn present_offscreen(
        &mut self,
        buffer: &RgbaBuffer,
        reference: bool,
        repeats: u32,
    ) -> Result<(), GpuPresentError> {
        if buffer.is_empty() {
            return Ok(());
        }

        let (width, height) = (buffer.width(), buffer.height());
        let mode = if reference { AaMode::Off } else { self.aa };
        let bloom = if reference {
            BloomSettings::off()
        } else {
            self.bloom()
        };

        if mode.is_off() && bloom.is_off() && !reference {
            return Err(GpuPresentError::new(
                "aa",
                "aa = Off and bloom = off is the Canvas path and never reaches the GPU presenter",
            ));
        }

        if matches!(mode, AaMode::Smaa) {
            self.ensure_smaa()?;
        }

        self.ensure_textures(width, height, self.smaa.is_some())?;
        if bloom.is_on() {
            self.ensure_bloom(width, height)?;
        }

        let mut command_buffer = self
            .device
            .acquire_command_buffer()
            .map_err(|error| GpuPresentError::new("command_buffer", error))?;

        let (Some(source), Some(target)) = (&self.source, &self.target) else {
            command_buffer.cancel();

            return Err(GpuPresentError::new(
                "texture",
                "the source/target textures were not allocated",
            ));
        };

        self.upload(&command_buffer, buffer, source)?;

        // The chain is repeated to separate its cost from the upload: every
        // pass reads `source` (and the intermediates derived from it), so a
        // repeat is the same work, not a feedback loop.
        let params = SmaaParams::for_size(width, height);

        for _ in 0..repeats.max(1) {
            if bloom.is_on() {
                self.bloom_mask_passes(&command_buffer, bloom, (width, height))?;
            }

            match mode {
                AaMode::Off => {}
                AaMode::Fxaa => self.fxaa_pass(&command_buffer, source, target)?,
                AaMode::Smaa => self.smaa_passes(&command_buffer, source, target, params)?,
            }

            if bloom.is_on() {
                // The composite reads the AA output: `target` is written by the
                // AA passes, at `aa = Off` the uploaded frame is the output.
                let aa_out = if mode.is_off() { source } else { target };
                self.bloom_composite_pass(&command_buffer, bloom, aa_out)?;
            }
        }

        self.submit(command_buffer)?;
        self.last_reference = mode.is_off();
        self.frames += 1;

        Ok(())
    }

    /// Shared frame: upload → (glow mask) → (AA passes) → (glow composite) →
    /// blit → submit.
    fn present_frame(
        &mut self,
        window: &Window,
        buffer: &RgbaBuffer,
        geometry: ScreenGeometry,
        mode: AaMode,
        bloom: BloomSettings,
    ) -> Result<(), GpuPresentError> {
        tracy_zone!("gpu.frame");
        // Ar10/R8: the observation hook is taken before the mutable borrows of
        // the frame below; no hook means no `Instant` is taken at all.
        #[cfg(feature = "telemetry")]
        let frame_hook = self.frame_stats_hook.clone();
        #[cfg(feature = "telemetry")]
        let frame_started = frame_hook.as_ref().map(|_| Instant::now());
        #[cfg(feature = "telemetry")]
        let mut frame_stats = frame_hook
            .as_ref()
            .map(|_| GpuFrameStats::new(self.wait_for_gpu));

        let (width, height) = (buffer.width(), buffer.height());

        self.ensure_textures(width, height, self.smaa.is_some())?;
        if bloom.is_on() {
            self.ensure_bloom(width, height)?;
        }

        let mut command_buffer = self
            .device
            .acquire_command_buffer()
            .map_err(|error| GpuPresentError::new("command_buffer", error))?;

        // Nothing is visible (minimized/occluded window): skip the frame
        // entirely instead of uploading into a swapchain nobody sees.
        let swapchain = {
            tracy_zone!("gpu.swapchain");
            command_buffer
                .wait_and_acquire_swapchain_texture(window)
                .map_err(|error| GpuPresentError::new("swapchain", error))?
        };
        let Some(swapchain) = swapchain else {
            command_buffer.cancel();

            return Ok(());
        };

        let (Some(source), Some(target)) = (&self.source, &self.target) else {
            command_buffer.cancel();

            return Err(GpuPresentError::new(
                "texture",
                "the source/target textures were not allocated",
            ));
        };

        // An identical frame is already in `source` and in the AA target: the
        // upload (4.9 MiB at S = 2, ~1.6 ms of GPU time) and the passes would
        // reproduce exactly the same pixels. Only the blit + submit repeat, so
        // the swapchain and its present path behave as before.
        let same = self
            .last_upload
            .as_deref()
            .is_some_and(|uploaded| uploaded == buffer.pixels());

        if !same {
            #[cfg(feature = "telemetry")]
            let upload_started = frame_stats.as_ref().map(|_| Instant::now());
            self.upload(&command_buffer, buffer, source)?;
            #[cfg(feature = "telemetry")]
            if let (Some(stats), Some(started)) = (frame_stats.as_mut(), upload_started) {
                stats.add("upload", started.elapsed().as_secs_f64());
            }

            let params = SmaaParams::for_size(width, height);

            // The glow mask reads the pre-AA `source` (the exact palette
            // colours), so the bright and the two blur passes run before the
            // anti-aliasing chain; the composite runs after it.
            if bloom.is_on() {
                #[cfg(feature = "telemetry")]
                let bloom_started = frame_stats.as_ref().map(|_| Instant::now());
                self.bloom_mask_passes(&command_buffer, bloom, (width, height))?;
                #[cfg(feature = "telemetry")]
                if let (Some(stats), Some(started)) = (frame_stats.as_mut(), bloom_started) {
                    stats.add("bloom", started.elapsed().as_secs_f64());
                }
            }

            match mode {
                AaMode::Off => {}
                AaMode::Fxaa => {
                    #[cfg(feature = "telemetry")]
                    let aa_started = frame_stats.as_ref().map(|_| Instant::now());
                    self.fxaa_pass(&command_buffer, source, target)?;
                    #[cfg(feature = "telemetry")]
                    if let (Some(stats), Some(started)) = (frame_stats.as_mut(), aa_started) {
                        stats.add("fxaa", started.elapsed().as_secs_f64());
                    }
                }
                AaMode::Smaa => {
                    #[cfg(feature = "telemetry")]
                    let aa_started = frame_stats.as_ref().map(|_| Instant::now());
                    self.smaa_passes(&command_buffer, source, target, params)?;
                    #[cfg(feature = "telemetry")]
                    if let (Some(stats), Some(started)) = (frame_stats.as_mut(), aa_started) {
                        stats.add("smaa", started.elapsed().as_secs_f64());
                    }
                }
            }

            self.last_upload = Some(buffer.pixels().to_vec());
        }

        // The reference path writes no AA target: it blits the uploaded frame
        // itself (the AA passes are what write `target`). The glow writes its own
        // full-size composite, which becomes the single final target the blit
        // reads — whatever the AA mode (`bloom-design.md` §3.4).
        let aa_out = if mode.is_off() { source } else { target };
        let blit_source = if bloom.is_on() {
            if !same {
                #[cfg(feature = "telemetry")]
                let bloom_started = frame_stats.as_ref().map(|_| Instant::now());
                self.bloom_composite_pass(&command_buffer, bloom, aa_out)?;
                #[cfg(feature = "telemetry")]
                if let (Some(stats), Some(started)) = (frame_stats.as_mut(), bloom_started) {
                    stats.add("bloom", started.elapsed().as_secs_f64());
                }
            }

            let Some(composite) = self.bloom_composite.as_ref() else {
                command_buffer.cancel();

                return Err(GpuPresentError::new(
                    "texture",
                    "the bloom composite target was not allocated",
                ));
            };

            composite
        } else {
            aa_out
        };
        #[cfg(feature = "telemetry")]
        let blit_started = frame_stats.as_ref().map(|_| Instant::now());
        self.blit(&command_buffer, blit_source, geometry, &swapchain)?;
        #[cfg(feature = "telemetry")]
        if let (Some(stats), Some(started)) = (frame_stats.as_mut(), blit_started) {
            stats.add("blit", started.elapsed().as_secs_f64());
        }
        self.submit(command_buffer)?;
        self.last_reference = mode.is_off();
        self.frames += 1;

        // Ar10/R8: one sample per presented GPU frame, after the submit. The
        // whole `present` stage is the total CPU time of this call; the frame's
        // own stages were accumulated above. Only a registered hook pays for it.
        #[cfg(feature = "telemetry")]
        if let (Some(hook), Some(mut stats), Some(started)) =
            (frame_hook, frame_stats, frame_started)
        {
            stats.add("present", started.elapsed().as_secs_f64());
            hook(stats);
        }

        Ok(())
    }

    /// Reads the last presented frame back to the CPU (manual gate only).
    ///
    /// The `gpu_aa` example dumps the final target of each mode and compares the
    /// passes pixel by pixel; production presentation never downloads a frame.
    /// The copy is submitted with a fence and waited for, so the returned pixels
    /// are the ones the blit just showed. With the glow on that target is the
    /// composite (the halo included), which is what the window shows; without it
    /// the AA target, or the uploaded frame for the reference path.
    pub fn download_target(&self) -> Result<RgbaBuffer, GpuPresentError> {
        // The reference frame is the uploaded source (no pass wrote `target`);
        // with the glow on the last written target is the composite.
        let texture = if self.bloom().is_on() {
            self.bloom_composite.as_ref()
        } else if self.last_reference {
            self.source.as_ref()
        } else {
            self.target.as_ref()
        };
        let Some(target) = texture else {
            return Err(GpuPresentError::new(
                "download",
                "no frame was presented yet, so there is nothing to read back",
            ));
        };

        let bytes = target.width as usize * target.height as usize * 4;

        let transfer = self
            .device
            .create_transfer_buffer()
            .with_size(bytes as u32)
            .with_usage(TransferBufferUsage::DOWNLOAD)
            .build()
            .map_err(|error| GpuPresentError::new("transfer_buffer", error))?;

        let command_buffer = self
            .device
            .acquire_command_buffer()
            .map_err(|error| GpuPresentError::new("command_buffer", error))?;

        let copy_pass = self
            .device
            .begin_copy_pass(&command_buffer)
            .map_err(|error| GpuPresentError::new("copy_pass", error))?;
        copy_pass.download_from_gpu_texture(
            TextureRegion::new()
                .with_texture(&target.texture)
                .with_layer(0)
                .with_width(target.width)
                .with_height(target.height)
                .with_depth(1),
            TextureTransferInfo::new()
                .with_transfer_buffer(&transfer)
                .with_offset(0),
        );
        self.device.end_copy_pass(copy_pass);

        let fence = command_buffer
            .submit_and_acquire_fence(&self.device)
            .map_err(|error| GpuPresentError::new("submit", error))?;
        self.device
            .wait_fences(true, &[fence])
            .map_err(|error| GpuPresentError::new("fence", error))?;

        let mut frame = RgbaBuffer::new(target.width, target.height);
        {
            let mapped = transfer.map::<u8>(&self.device, false);
            let available = mapped.mem().len();

            if available < bytes {
                return Err(GpuPresentError::new(
                    "download",
                    format!("downloaded {available} bytes, expected {bytes}"),
                ));
            }

            frame.pixels_mut().copy_from_slice(&mapped.mem()[..bytes]);
            mapped.unmap();
        }

        Ok(frame)
    }

    /// The (re)allocated textures of a `width × height` frame.
    ///
    /// The SMAA intermediates (edges, weights) exist only for the SMAA chain: an
    /// FXAA run does not pay two extra full-size textures at `S = 4`.
    pub(crate) fn ensure_textures(
        &mut self,
        width: u32,
        height: u32,
        with_smaa: bool,
    ) -> Result<(), GpuPresentError> {
        let stale = match (&self.source, &self.target) {
            (Some(source), Some(target)) => {
                !source.matches(width, height) || !target.matches(width, height)
            }
            _ => true,
        } || (with_smaa && (self.edges.is_none() || self.weights.is_none()));

        if stale {
            // The source frame is also the destination of the map-area blit of
            // the GPU sprite pass (`present_sprites`), so it carries
            // COLOR_TARGET as well as SAMPLER (the AA passes only read it).
            self.source = Some(FrameTexture::new(
                TextureUsage::COLOR_TARGET | TextureUsage::SAMPLER,
                FRAME_FORMAT,
                width,
                height,
                &self.device,
            )?);
            // The AA target is blitted into the swapchain, and SDL requires the
            // *source* of a blit to carry the `SAMPLER` usage flag: a
            // `COLOR_TARGET`-only texture trips an assertion (and the blit is
            // dropped) on the Vulkan backend.
            self.target = Some(FrameTexture::new(
                TextureUsage::COLOR_TARGET | TextureUsage::SAMPLER,
                FRAME_FORMAT,
                width,
                height,
                &self.device,
            )?);
            // The SMAA intermediates follow the render frame: the edge texture
            // is 1:1 with it, the weights texture too (the reference layout).
            if with_smaa {
                self.edges = Some(FrameTexture::new(
                    TextureUsage::COLOR_TARGET | TextureUsage::SAMPLER,
                    FRAME_FORMAT,
                    width,
                    height,
                    &self.device,
                )?);
                self.weights = Some(FrameTexture::new(
                    TextureUsage::COLOR_TARGET | TextureUsage::SAMPLER,
                    FRAME_FORMAT,
                    width,
                    height,
                    &self.device,
                )?);
            }

            // Fresh textures hold no frame yet, so the next present must upload.
            self.last_upload = None;
        }

        Ok(())
    }

    /// Copies the frame into the `SAMPLER` texture (one copy pass).
    pub(crate) fn upload(
        &self,
        command_buffer: &CommandBuffer,
        buffer: &RgbaBuffer,
        source: &FrameTexture,
    ) -> Result<(), GpuPresentError> {
        tracy_zone!("gpu.upload");
        let expected = buffer.width() as usize * buffer.height() as usize * 4;

        if buffer.pixels().len() < expected {
            return Err(GpuPresentError::new(
                "upload",
                format!(
                    "frame is {} bytes, expected {expected}",
                    buffer.pixels().len()
                ),
            ));
        }

        let transfer = self
            .device
            .create_transfer_buffer()
            .with_size(expected as u32)
            .with_usage(TransferBufferUsage::UPLOAD)
            .build()
            .map_err(|error| GpuPresentError::new("transfer_buffer", error))?;

        {
            let mut mapped = transfer.map::<u8>(&self.device, false);
            mapped
                .mem_mut()
                .copy_from_slice(&buffer.pixels()[..expected]);
            mapped.unmap();
        }

        let copy_pass = self
            .device
            .begin_copy_pass(command_buffer)
            .map_err(|error| GpuPresentError::new("copy_pass", error))?;

        copy_pass.upload_to_gpu_texture(
            TextureTransferInfo::new()
                .with_transfer_buffer(&transfer)
                .with_offset(0),
            TextureRegion::new()
                .with_texture(&source.texture)
                .with_layer(0)
                .with_width(source.width)
                .with_height(source.height)
                .with_depth(1),
            // The previous frame may still be sampling the texture: let SDL
            // rename it instead of waiting on the GPU.
            true,
        );
        self.device.end_copy_pass(copy_pass);

        Ok(())
    }

    /// One FXAA pass: fullscreen triangle from `source` into `target` (no depth).
    pub(crate) fn fxaa_pass(
        &self,
        command_buffer: &CommandBuffer,
        source: &FrameTexture,
        target: &FrameTexture,
    ) -> Result<(), GpuPresentError> {
        tracy_zone!("gpu.fxaa");
        let color_targets = [ColorTargetInfo::default()
            .with_texture(&target.texture)
            .with_load_op(LoadOp::CLEAR)
            .with_store_op(StoreOp::STORE)
            .with_clear_color(Color::RGB(0, 0, 0))];

        let render_pass = self
            .device
            .begin_render_pass(command_buffer, &color_targets, None)
            .map_err(|error| GpuPresentError::new("render_pass", error))?;

        render_pass.bind_graphics_pipeline(&self.fxaa);
        render_pass.bind_fragment_samplers(
            0,
            &[TextureSamplerBinding::new()
                .with_texture(&source.texture)
                .with_sampler(&self.point_sampler)],
        );
        command_buffer.push_fragment_uniform_data(0, &FxaaParams::new());

        // The fullscreen triangle: three vertices, no vertex buffer.
        render_pass.draw_primitives(3, 1, 0, 0);

        self.device.end_render_pass(render_pass);

        Ok(())
    }

    /// Copies raw LUT bytes into a `SAMPLER` texture (one copy pass).
    pub(crate) fn upload_bytes(
        &self,
        command_buffer: &CommandBuffer,
        bytes: &[u8],
        texture: &FrameTexture,
    ) -> Result<(), GpuPresentError> {
        let transfer = self
            .device
            .create_transfer_buffer()
            .with_size(bytes.len() as u32)
            .with_usage(TransferBufferUsage::UPLOAD)
            .build()
            .map_err(|error| GpuPresentError::new("transfer_buffer", error))?;

        {
            let mut mapped = transfer.map::<u8>(&self.device, false);
            mapped.mem_mut().copy_from_slice(bytes);
            mapped.unmap();
        }

        let copy_pass = self
            .device
            .begin_copy_pass(command_buffer)
            .map_err(|error| GpuPresentError::new("copy_pass", error))?;

        copy_pass.upload_to_gpu_texture(
            TextureTransferInfo::new()
                .with_transfer_buffer(&transfer)
                .with_offset(0),
            TextureRegion::new()
                .with_texture(&texture.texture)
                .with_layer(0)
                .with_width(texture.width)
                .with_height(texture.height)
                .with_depth(1),
            // The LUTs are uploaded once: no rename needed.
            false,
        );
        self.device.end_copy_pass(copy_pass);

        Ok(())
    }

    /// Blits the AA target into the swapchain content rectangle.
    pub(crate) fn blit(
        &self,
        command_buffer: &CommandBuffer,
        target: &FrameTexture,
        geometry: ScreenGeometry,
        swapchain: &Texture<'_>,
    ) -> Result<(), GpuPresentError> {
        tracy_zone!("gpu.blit");
        // Downscale is super-sampling: the render frame is larger than the
        // content rectangle, so a linear tap averages the extra pixels instead
        // of aliasing them. At k >= 1 the blit is nearest by default and
        // becomes linear only when the user asked for the opt-in presentation
        // filter (`widescreen-and-filter-design.md` §F2).
        let blit_filter = if geometry.downscales() || self.presentation_filter.is_linear() {
            Filter::Linear
        } else {
            Filter::Nearest
        };

        let Some(regions) = blit_regions(
            geometry.content_rect(),
            geometry.render_frame_size(),
            (swapchain.width(), swapchain.height()),
        ) else {
            return Ok(());
        };

        let (sx, sy, sw, sh) = regions.source;
        let (dx, dy, dw, dh) = regions.destination;

        command_buffer.blit_texture(
            BlitInfo::default()
                .with_source_texture(&target.texture)
                .with_source_region(0, sx, sy, sw, sh)
                .with_destination_texture(swapchain)
                .with_destination_region(0, dx, dy, dw, dh)
                // The letterbox bars are cleared, the frame is written into its
                // centred content rectangle. Nearest at k >= 1 (the AA pass is
                // the only filter of the upscale path), linear for the
                // downscale super-sampling.
                .with_load_op(LoadOp::CLEAR)
                .with_clear_color(Color::RGB(0, 0, 0))
                .with_filter(blit_filter),
        );

        Ok(())
    }

    /// Submit, and (bench only) wait until the GPU finished the frame.
    pub(crate) fn submit(&mut self, command_buffer: CommandBuffer) -> Result<(), GpuPresentError> {
        tracy_zone!("gpu.submit");
        if self.wait_for_gpu {
            let fence: Fence = command_buffer
                .submit_and_acquire_fence(&self.device)
                .map_err(|error| GpuPresentError::new("submit", error))?;
            self.device
                .wait_fences(true, &[fence])
                .map_err(|error| GpuPresentError::new("fence", error))?;
        } else {
            command_buffer
                .submit()
                .map_err(|error| GpuPresentError::new("submit", error))?;
        }

        Ok(())
    }
}
