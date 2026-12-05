//! The factory-light glow chain of the presenter: its pipelines, the two
//! quarter-resolution mask chains and the composite pass.
//!
//! Split from `gpu_present` under HR-2.2; behaviour-neutral.

use super::*;

/// The seven factory-light/glow passes, built on the first bloom frame.
///
/// Kept apart from the AA pipelines for the same reason [`SmaaChain`] is: an
/// `aa = Fxaa`-only run never builds the glow shaders, and `bloom = off` never
/// creates the transient targets of [`Self`] at all
/// (`bloom-design.md` §3.4).
pub(crate) struct BloomChain {
    /// B1: the emissive classes + quarter-resolution downsample (both chains).
    bright: GraphicsPipeline,
    /// B2/B3: separable Gaussian, the axis comes from [`BlurParams::direction`].
    blur: GraphicsPipeline,
    /// B4: additive composite of the AA output and the two blurred masks.
    composite: GraphicsPipeline,
}

impl GpuPresenter {
    /// Glow passes B1–B3: emissive mask at a quarter of the frame, then the
    /// separable Gaussian (horizontal into `maskB`, vertical back into `maskA`).
    ///
    /// The mask is read from the uploaded `source`, i.e. from the frame
    /// **before** anti-aliasing: FXAA/SMAA blend the `2×2`/`4×4` block of a
    /// factory light with its background and would push it out of the exact
    /// colour test the mask is built on (`bloom-design.md` §3.1).
    ///
    /// Two chains run: the base one (factory lights in RGB, fuel-strip coverage
    /// in alpha) and the flash one (explosions and muzzle flashes), each with
    /// its own bright pass and Gaussian radius (`bloom-design.md` §2.3).
    pub(crate) fn bloom_mask_passes(
        &self,
        command_buffer: &CommandBuffer,
        bloom: BloomSettings,
        frame: (u32, u32),
    ) -> Result<(), GpuPresentError> {
        let (Some(chain), Some(base), Some(flash), Some(source)) = (
            &self.bloom_chain,
            &self.bloom_base_masks,
            &self.bloom_flash_masks,
            &self.source,
        ) else {
            return Err(GpuPresentError::new(
                "bloom",
                "the glow chain was not built",
            ));
        };

        // B1 of both chains: the emissive tests and the ¼ downsample. POINT taps:
        // the masks compare exact palette colours, so a filtered tap would mix
        // the light with its background and fall out of the tolerance.
        self.bloom_bright_pass(
            command_buffer,
            chain,
            source,
            &base[0],
            &bloom.bright_params(BLOOM_MASK_FACTORY, &self.bloom_regions),
        )?;
        self.bloom_bright_pass(
            command_buffer,
            chain,
            source,
            &flash[0],
            &bloom.bright_params(BLOOM_MASK_FLASH, &self.bloom_regions),
        )?;

        // B2/B3: one shader, one axis each. LINEAR taps: the taps are fractional
        // quarter-texel offsets and the halo is meant to be soft.
        let horizontal = bloom.blur_params(frame, self.bloom_scale.scale(), [1.0, 0.0]);
        let vertical = bloom.blur_params(frame, self.bloom_scale.scale(), [0.0, 1.0]);
        let flash_horizontal = bloom.flash_blur_params(frame, self.bloom_scale.scale(), [1.0, 0.0]);
        let flash_vertical = bloom.flash_blur_params(frame, self.bloom_scale.scale(), [0.0, 1.0]);

        {
            tracy_zone!("gpu.bloom.blur_h");
            self.bloom_blur_pass(command_buffer, chain, &base[0], &base[1], &horizontal)?;
        }
        {
            tracy_zone!("gpu.bloom.blur_v");
            self.bloom_blur_pass(command_buffer, chain, &base[1], &base[0], &vertical)?;
        }
        {
            tracy_zone!("gpu.bloom.flash_blur_h");
            self.bloom_blur_pass(
                command_buffer,
                chain,
                &flash[0],
                &flash[1],
                &flash_horizontal,
            )?;
        }
        {
            tracy_zone!("gpu.bloom.flash_blur_v");
            self.bloom_blur_pass(command_buffer, chain, &flash[1], &flash[0], &flash_vertical)?;
        }

        Ok(())
    }

    /// One bright pass of the glow chain: the emissive mask of `mode` and the
    /// quarter-resolution downsample into `to`.
    fn bloom_bright_pass(
        &self,
        command_buffer: &CommandBuffer,
        chain: &BloomChain,
        source: &FrameTexture,
        to: &FrameTexture,
        params: &crate::bloom::BrightParams,
    ) -> Result<(), GpuPresentError> {
        let targets = [ColorTargetInfo::default()
            .with_texture(&to.texture)
            .with_load_op(LoadOp::CLEAR)
            .with_store_op(StoreOp::STORE)
            .with_clear_color(Color::RGB(0, 0, 0))];
        let render_pass = self
            .device
            .begin_render_pass(command_buffer, &targets, None)
            .map_err(|error| GpuPresentError::new("render_pass", error))?;
        render_pass.bind_graphics_pipeline(&chain.bright);
        render_pass.bind_fragment_samplers(
            0,
            &[TextureSamplerBinding::new()
                .with_texture(&source.texture)
                .with_sampler(&self.point_sampler)],
        );
        command_buffer.push_fragment_uniform_data(0, params);
        render_pass.draw_primitives(3, 1, 0, 0);
        self.device.end_render_pass(render_pass);

        Ok(())
    }

    /// One direction of the separable Gaussian: `from` → `to` at quarter
    /// resolution, the axis coming from [`BlurParams::direction`].
    fn bloom_blur_pass(
        &self,
        command_buffer: &CommandBuffer,
        chain: &BloomChain,
        from: &FrameTexture,
        to: &FrameTexture,
        params: &BlurParams,
    ) -> Result<(), GpuPresentError> {
        let targets = [ColorTargetInfo::default()
            .with_texture(&to.texture)
            .with_load_op(LoadOp::CLEAR)
            .with_store_op(StoreOp::STORE)
            .with_clear_color(Color::RGB(0, 0, 0))];
        let render_pass = self
            .device
            .begin_render_pass(command_buffer, &targets, None)
            .map_err(|error| GpuPresentError::new("render_pass", error))?;
        render_pass.bind_graphics_pipeline(&chain.blur);
        render_pass.bind_fragment_samplers(
            0,
            &[TextureSamplerBinding::new()
                .with_texture(&from.texture)
                .with_sampler(&self.linear_sampler)],
        );
        command_buffer.push_fragment_uniform_data(0, params);
        render_pass.draw_primitives(3, 1, 0, 0);
        self.device.end_render_pass(render_pass);

        Ok(())
    }

    /// Glow pass B4: additive composite of the AA output and the two blurred
    /// masks into the full-size target the blit reads.
    ///
    /// The frame keeps a POINT sampler (the pixel art must not soften, guardrail
    /// 5 of `remaster-hd.md`) and the masks LINEAR ones — that tap is also the
    /// quarter-resolution → full-resolution upscale, so the chain needs no
    /// separate upsample pass (`bloom-design.md` §3.2). The base mask carries
    /// the fuel coverage in its alpha: the composite adds the fuel halo with the
    /// measured green tint and the fuel strength, so the class needs no separate
    /// chain.
    pub(crate) fn bloom_composite_pass(
        &self,
        command_buffer: &CommandBuffer,
        bloom: BloomSettings,
        aa_output: &FrameTexture,
    ) -> Result<(), GpuPresentError> {
        tracy_zone!("gpu.bloom.composite");
        let (Some(chain), Some(base), Some(flash), Some(composite)) = (
            &self.bloom_chain,
            &self.bloom_base_masks,
            &self.bloom_flash_masks,
            &self.bloom_composite,
        ) else {
            return Err(GpuPresentError::new(
                "bloom",
                "the glow chain was not built",
            ));
        };

        let targets = [ColorTargetInfo::default()
            .with_texture(&composite.texture)
            .with_load_op(LoadOp::CLEAR)
            .with_store_op(StoreOp::STORE)
            .with_clear_color(Color::RGB(0, 0, 0))];
        let render_pass = self
            .device
            .begin_render_pass(command_buffer, &targets, None)
            .map_err(|error| GpuPresentError::new("render_pass", error))?;
        render_pass.bind_graphics_pipeline(&chain.composite);
        render_pass.bind_fragment_samplers(
            0,
            &[
                TextureSamplerBinding::new()
                    .with_texture(&aa_output.texture)
                    .with_sampler(&self.point_sampler),
                TextureSamplerBinding::new()
                    .with_texture(&base[0].texture)
                    .with_sampler(&self.linear_sampler),
                TextureSamplerBinding::new()
                    .with_texture(&flash[0].texture)
                    .with_sampler(&self.linear_sampler),
            ],
        );
        command_buffer.push_fragment_uniform_data(0, &bloom.composite_params());
        render_pass.draw_primitives(3, 1, 0, 0);
        self.device.end_render_pass(render_pass);

        Ok(())
    }

    /// Builds the glow pipelines and the four quarter masks + composite on the
    /// first frame with the effect on, and re-creates them when the frame size
    /// changes.
    ///
    /// `bloom = off` never reaches this method: the chain and its VRAM exist only
    /// while the effect is on (`bloom-design.md` §3.4). The targets are outside
    /// the `HdStats` quota by convention (the AA targets already are), so the
    /// size is reported as one log line instead.
    pub(crate) fn ensure_bloom(&mut self, width: u32, height: u32) -> Result<(), GpuPresentError> {
        if self.bloom_chain.is_none() {
            self.bloom_chain = Some(BloomChain {
                bright: bloom_pipeline(&self.device, BLOOM_BRIGHT_SPIRV, 1, 1)?,
                blur: bloom_pipeline(&self.device, BLOOM_BLUR_SPIRV, 1, 1)?,
                composite: bloom_pipeline(&self.device, BLOOM_COMPOSITE_SPIRV, 3, 1)?,
            });
        }

        let mask = BloomSettings::mask_size((width, height));
        let stale = match (
            &self.bloom_base_masks,
            &self.bloom_flash_masks,
            &self.bloom_composite,
        ) {
            (Some(base), Some(flash), Some(composite)) => {
                !base[0].matches(mask.0, mask.1)
                    || !base[1].matches(mask.0, mask.1)
                    || !flash[0].matches(mask.0, mask.1)
                    || !flash[1].matches(mask.0, mask.1)
                    || !composite.matches(width, height)
            }
            _ => true,
        };

        if stale {
            // The targets are read back by a sampler and written as a render
            // target, so they need both usages (the blit source of `target` has
            // the same requirement).
            let usage = TextureUsage::COLOR_TARGET | TextureUsage::SAMPLER;

            self.bloom_base_masks = Some([
                FrameTexture::new(usage, FRAME_FORMAT, mask.0, mask.1, &self.device)?,
                FrameTexture::new(usage, FRAME_FORMAT, mask.0, mask.1, &self.device)?,
            ]);
            self.bloom_flash_masks = Some([
                FrameTexture::new(usage, FRAME_FORMAT, mask.0, mask.1, &self.device)?,
                FrameTexture::new(usage, FRAME_FORMAT, mask.0, mask.1, &self.device)?,
            ]);
            self.bloom_composite = Some(FrameTexture::new(
                usage,
                FRAME_FORMAT,
                width,
                height,
                &self.device,
            )?);
            // Fresh targets hold no halo yet: the next present must run the chain.
            self.last_upload = None;

            println!(
                "SDL: bloom: targets {}x{} (two mask chains) + {}x{} (composite), {} transient",
                mask.0,
                mask.1,
                width,
                height,
                format_bytes(BloomSettings::target_bytes((width, height)))
            );
        }

        Ok(())
    }
}

/// A texture size in the unit the log line of [`GpuPresenter::ensure_bloom`]
/// uses (MiB above one megabyte, KiB above one kilobyte).
fn format_bytes(bytes: usize) -> String {
    const KIB: f64 = 1024.0;
    const MIB: f64 = KIB * 1024.0;
    let value = bytes as f64;

    if value >= MIB {
        format!("{:.2} МиБ", value / MIB)
    } else if value >= KIB {
        format!("{:.0} КиБ", value / KIB)
    } else {
        format!("{bytes} Б")
    }
}
