//! The SMAA chain of the presenter: its three pipelines, the two LUT textures
//! and the three render passes.
//!
//! Split from `gpu_present` under HR-2.2; behaviour-neutral.

use super::*;

/// The three SMAA passes and their lookup tables, built on the first SMAA frame.
///
/// Kept apart from the FXAA pipeline so an `aa = Fxaa` run never pays for the
/// SMAA shaders, the 180 KiB of LUT uploads or the two extra full-size targets.
pub(crate) struct SmaaChain {
    edge: GraphicsPipeline,
    blend: GraphicsPipeline,
    neighbor: GraphicsPipeline,
    /// `AreaTex` (RG8) — already uploaded on the device.
    area: FrameTexture,
    /// `SearchTex` (R8) — already uploaded on the device.
    search: FrameTexture,
}

impl GpuPresenter {
    /// The three SMAA passes at render resolution (edge → weights → blend).
    pub(crate) fn smaa_passes(
        &self,
        command_buffer: &CommandBuffer,
        source: &FrameTexture,
        target: &FrameTexture,
        params: SmaaParams,
    ) -> Result<(), GpuPresentError> {
        let (Some(chain), Some(edges), Some(weights)) = (
            self.smaa.as_ref(),
            self.edges.as_ref(),
            self.weights.as_ref(),
        ) else {
            return Err(GpuPresentError::new("smaa", "the SMAA chain was not built"));
        };

        // Pass 1: luma edge detection. POINT taps compare exact texel lumas; the
        // pass discards flat fragments, so the cleared target holds 0 there.
        {
            tracy_zone!("gpu.smaa.edge");
            let edge_targets = [ColorTargetInfo::default()
                .with_texture(&edges.texture)
                .with_load_op(LoadOp::CLEAR)
                .with_store_op(StoreOp::STORE)
                .with_clear_color(Color::RGB(0, 0, 0))];
            let render_pass = self
                .device
                .begin_render_pass(command_buffer, &edge_targets, None)
                .map_err(|error| GpuPresentError::new("render_pass", error))?;
            render_pass.bind_graphics_pipeline(&chain.edge);
            render_pass.bind_fragment_samplers(
                0,
                &[TextureSamplerBinding::new()
                    .with_texture(&source.texture)
                    .with_sampler(&self.point_sampler)],
            );
            command_buffer.push_fragment_uniform_data(0, &params);
            render_pass.draw_primitives(3, 1, 0, 0);
            self.device.end_render_pass(render_pass);
        }

        // Pass 2: blending weights. The edge texture and the area LUT are read
        // with bilinear taps at fractional texel offsets; the search LUT is a
        // discrete texel lookup (point). The weights are written as 0..1 values
        // in RGBA8, the reference encoding.
        {
            tracy_zone!("gpu.smaa.blend");
            let weight_targets = [ColorTargetInfo::default()
                .with_texture(&weights.texture)
                .with_load_op(LoadOp::CLEAR)
                .with_store_op(StoreOp::STORE)
                .with_clear_color(Color::RGB(0, 0, 0))];
            let render_pass = self
                .device
                .begin_render_pass(command_buffer, &weight_targets, None)
                .map_err(|error| GpuPresentError::new("render_pass", error))?;
            render_pass.bind_graphics_pipeline(&chain.blend);
            render_pass.bind_fragment_samplers(
                0,
                &[
                    TextureSamplerBinding::new()
                        .with_texture(&edges.texture)
                        .with_sampler(&self.linear_sampler),
                    TextureSamplerBinding::new()
                        .with_texture(&chain.area.texture)
                        .with_sampler(&self.linear_sampler),
                    TextureSamplerBinding::new()
                        .with_texture(&chain.search.texture)
                        .with_sampler(&self.point_sampler),
                ],
            );
            command_buffer.push_fragment_uniform_data(0, &params);
            render_pass.draw_primitives(3, 1, 0, 0);
            self.device.end_render_pass(render_pass);
        }

        // Pass 3: neighborhood blending into the AA target the blit reads.
        {
            tracy_zone!("gpu.smaa.neighbor");
            let blend_targets = [ColorTargetInfo::default()
                .with_texture(&target.texture)
                .with_load_op(LoadOp::CLEAR)
                .with_store_op(StoreOp::STORE)
                .with_clear_color(Color::RGB(0, 0, 0))];
            let render_pass = self
                .device
                .begin_render_pass(command_buffer, &blend_targets, None)
                .map_err(|error| GpuPresentError::new("render_pass", error))?;
            render_pass.bind_graphics_pipeline(&chain.neighbor);
            render_pass.bind_fragment_samplers(
                0,
                &[
                    TextureSamplerBinding::new()
                        .with_texture(&source.texture)
                        .with_sampler(&self.linear_sampler),
                    TextureSamplerBinding::new()
                        .with_texture(&weights.texture)
                        .with_sampler(&self.linear_sampler),
                ],
            );
            command_buffer.push_fragment_uniform_data(0, &params);
            render_pass.draw_primitives(3, 1, 0, 0);
            self.device.end_render_pass(render_pass);
        }

        Ok(())
    }

    /// Builds the SMAA pipelines and uploads the two LUTs on the first SMAA frame.
    pub(crate) fn ensure_smaa(&mut self) -> Result<(), GpuPresentError> {
        if self.smaa.is_some() {
            return Ok(());
        }

        let edge = pass_pipeline(&self.device, SMAA_EDGE_SPIRV, 1)?;
        let blend = pass_pipeline(&self.device, SMAA_BLEND_SPIRV, 3)?;
        let neighbor = pass_pipeline(&self.device, SMAA_NEIGHBOR_SPIRV, 2)?;

        let area = FrameTexture::new(
            TextureUsage::SAMPLER,
            AREA_FORMAT,
            SMAA_AREA_TEX_WIDTH,
            SMAA_AREA_TEX_HEIGHT,
            &self.device,
        )?;
        let search = FrameTexture::new(
            TextureUsage::SAMPLER,
            SEARCH_FORMAT,
            SMAA_SEARCH_TEX_WIDTH,
            SMAA_SEARCH_TEX_HEIGHT,
            &self.device,
        )?;

        // The LUTs are static: one command buffer of their own uploads both
        // before the first SMAA frame is recorded.
        let command_buffer = self
            .device
            .acquire_command_buffer()
            .map_err(|error| GpuPresentError::new("command_buffer", error))?;
        self.upload_bytes(&command_buffer, SMAA_AREA_TEX, &area)?;
        self.upload_bytes(&command_buffer, SMAA_SEARCH_TEX, &search)?;
        command_buffer
            .submit()
            .map_err(|error| GpuPresentError::new("submit", error))?;

        self.smaa = Some(SmaaChain {
            edge,
            blend,
            neighbor,
            area,
            search,
        });

        Ok(())
    }
}
