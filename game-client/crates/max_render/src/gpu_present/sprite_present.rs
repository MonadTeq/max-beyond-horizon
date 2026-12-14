//! The GPU sprite composite of `GpuPresenter`
//! (`docs/graphics/gpu-sprite-pass-design.md` §7): `under → sprites → over`
//! assembled on the GPU in the map area, blitted into the frame, then the
//! existing AA/glow chain and the swapchain blit.
//!
//! `present_sprites` is an **additional** entry point: [`GpuPresenter::present`]
//! stays the CPU-drawn frame path and the Canvas path stays `aa = Off` +
//! `bloom = off`. The textures the pass samples are uploaded once through
//! [`GpuPresenter::preload_sprite_textures`], so the per-frame call only binds
//! cached GPU textures and uploads the instance stream.

use std::collections::HashSet;

use super::sprite_pass::{create_vertex_buffer, upload_buffer};
use super::*;
use crate::gpu_aa::SmaaParams;
use crate::gpu_sprites::{
    instance_bytes, BatchKey, ColorSource, SdfTextureKey, SpriteDraw, SpriteDrawList,
    SpriteInstance, SpriteSource,
};

/// std140 uniform block of the sprite shaders (48 bytes: `frame`, `field`,
/// `index` as `vec4`). `index.z` carries the presentation upscale mode
/// (`UPSCALE_NONE` / `UPSCALE_SCALEFX`) of the SDF shader.
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct SpriteFrameUniform {
    frame: [f32; 4],
    field: [f32; 4],
    index: [f32; 4],
}

const _: () = assert!(std::mem::size_of::<SpriteFrameUniform>() == 48);

/// std140 uniform block of the exact shadow compute shader (64 bytes: four
/// `ivec4`s).
#[repr(C)]
#[derive(Clone, Copy, Default)]
struct ShadowUniform {
    rect: [i32; 4],
    map: [i32; 4],
    mask: [i32; 4],
    zoom: [i32; 4],
}

const _: () = assert!(std::mem::size_of::<ShadowUniform>() == 64);
/// Compute workgroup edge declared by `sprite_shadow.comp`.
const SHADOW_WORKGROUP: u32 = 8;

impl GpuPresenter {
    /// Uploads the index maps, SDF fields and palette LUTs referenced by
    /// `sprites` that are not resident yet. Called once before the frame's
    /// [`Self::present_sprites`]; a missing source asset is an error, so the
    /// caller falls back to the CPU frame.
    pub fn preload_sprite_textures(
        &mut self,
        sprites: &SpriteDrawList,
        source: &dyn SpriteSource,
    ) -> Result<(), GpuPresentError> {
        if sprites.is_empty() {
            return Ok(());
        }

        if self.sprite.is_none() {
            self.sprite = Some(SpritePass::new(&self.device)?);
        }

        let mut seen_sdf: HashSet<SdfTextureKey> = HashSet::new();

        for draw in &sprites.draws {
            let Some(key) = draw.sdf_key() else {
                continue;
            };

            if !seen_sdf.insert(key) || self.sdf.contains(&key) {
                continue;
            }

            let field = source
                .sdf_field(key)
                .ok_or_else(|| GpuPresentError::new("sprite_source", "missing SDF field"))?;
            self.sdf.ensure(&self.device, key, &field)?;
        }

        let pass = self.sprite.as_mut().expect("created above");

        for draw in &sprites.draws {
            // A silhouette SDF batch binds only the field (the SDF shader's
            // silhouette branch samples no index map or LUT).
            if matches!(draw.batch_key(), BatchKey::Silhouette { .. }) {
                continue;
            }

            let key = draw.index_key();

            if pass.index.contains(&key) {
                continue;
            }

            let map = source
                .index_map(key)
                .ok_or_else(|| GpuPresentError::new("sprite_source", "missing index map"))?;
            pass.index.ensure(&self.device, key, &map)?;
        }

        for draw in &sprites.draws {
            let ColorSource::IndexLut(state) = draw.color else {
                continue;
            };

            if pass.luts.contains(&state) {
                continue;
            }

            let lut = source
                .palette_lut(state)
                .ok_or_else(|| GpuPresentError::new("sprite_source", "missing palette LUT"))?;
            pass.luts.ensure(&self.device, state, &lut)?;
        }

        Ok(())
    }

    /// Resident bytes of the GPU sprite caches (index maps and palette LUTs);
    /// the decoded R8 SDF fields are already counted by `HdStats::sdf_bytes`.
    pub fn gpu_sprite_bytes(&self) -> usize {
        self.sprite_cache_bytes()
    }

    /// Resident bytes of the sprite index-map and LUT caches alone.
    pub fn sprite_cache_bytes(&self) -> usize {
        self.sprite
            .as_ref()
            .map(|pass| pass.index.resident_bytes() + pass.luts.resident_bytes())
            .unwrap_or(0)
    }

    /// The GPU map/sprite route (D7):
    /// `under → sprites → over → frame blit → AA/bloom → swapchain blit`.
    ///
    /// `frame` is the full window frame (`FRAMEPIC` + foreground UI); `under`
    /// and `over` are map-area-sized layers; `map_rect` is `(ulx, uly, width,
    /// height)` of the map area in frame pixels. The sprite textures must be
    /// resident through [`Self::preload_sprite_textures`].
    #[allow(clippy::too_many_arguments)]
    pub fn present_sprites(
        &mut self,
        window: &Window,
        frame: &RgbaBuffer,
        under: &RgbaBuffer,
        over: &RgbaBuffer,
        sprites: &SpriteDrawList,
        map_rect: (i32, i32, u32, u32),
        geometry: ScreenGeometry,
    ) -> Result<(), GpuPresentError> {
        if frame.is_empty() || under.is_empty() || over.is_empty() {
            return Ok(());
        }

        let mode = self.aa;
        let bloom = self.bloom();

        if matches!(mode, AaMode::Smaa) {
            self.ensure_smaa()?;
        }

        let (width, height) = (frame.width(), frame.height());
        let (map_w, map_h) = (under.width(), under.height());

        if over.width() != map_w || over.height() != map_h {
            return Err(GpuPresentError::new(
                "sprites",
                "the over layer does not match the under layer size",
            ));
        }

        self.ensure_textures(width, height, self.smaa.is_some())?;
        if bloom.is_on() {
            self.ensure_bloom(width, height)?;
        }
        self.ensure_sprite_pass(map_w, map_h)?;
        self.upload_instances(sprites)?;

        let mut command_buffer = self
            .device
            .acquire_command_buffer()
            .map_err(|error| GpuPresentError::new("command_buffer", error))?;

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

        {
            let (Some(source), Some(target)) = (&self.source, &self.target) else {
                command_buffer.cancel();

                return Err(GpuPresentError::new(
                    "texture",
                    "the source/target textures were not allocated",
                ));
            };
            let Some(pass) = self.sprite.as_ref() else {
                command_buffer.cancel();

                return Err(GpuPresentError::new(
                    "sprites",
                    "the sprite pass was not built",
                ));
            };
            let (Some(map_tex), Some(over_tex)) = (&pass.map, &pass.over) else {
                command_buffer.cancel();

                return Err(GpuPresentError::new(
                    "sprites",
                    "the map/over targets were not allocated",
                ));
            };

            // Upload the three layers: the full frame background, the under
            // layer into the map target and the overlay layer.
            #[cfg(feature = "telemetry")]
            let upload_started = Instant::now();
            self.upload(&command_buffer, frame, source)?;
            self.upload(&command_buffer, under, map_tex)?;
            self.upload(&command_buffer, over, over_tex)?;
            #[cfg(feature = "telemetry")]
            let upload_elapsed = upload_started.elapsed().as_secs_f64();

            // under + Z-ordered sprites + over, in the map target.
            #[cfg(feature = "telemetry")]
            let sprites_started = Instant::now();
            self.sprite_passes(&command_buffer, sprites, map_tex)?;
            self.overlay_pass(&command_buffer, over_tex, map_tex)?;
            #[cfg(feature = "telemetry")]
            let sprites_elapsed = sprites_started.elapsed().as_secs_f64();

            // Blit the finished map into the frame at the map rect (nearest).
            let (map_x, map_y, map_rect_w, map_rect_h) = map_rect;
            command_buffer.blit_texture(
                BlitInfo::default()
                    .with_source_texture(&map_tex.texture)
                    .with_source_region(0, 0, 0, map_w, map_h)
                    .with_destination_texture(&source.texture)
                    .with_destination_region(
                        0,
                        map_x.max(0) as u32,
                        map_y.max(0) as u32,
                        map_rect_w.min(width),
                        map_rect_h.min(height),
                    )
                    .with_load_op(LoadOp::LOAD)
                    .with_filter(Filter::Nearest),
            );

            let params = SmaaParams::for_size(width, height);

            if bloom.is_on() {
                self.bloom_mask_passes(&command_buffer, bloom, (width, height))?;
            }

            match mode {
                AaMode::Off => {}
                AaMode::Fxaa => self.fxaa_pass(&command_buffer, source, target)?,
                AaMode::Smaa => self.smaa_passes(&command_buffer, source, target, params)?,
            }

            let aa_out = if mode.is_off() { source } else { target };
            let blit_source = if bloom.is_on() {
                self.bloom_composite_pass(&command_buffer, bloom, aa_out)?;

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

            self.blit(&command_buffer, blit_source, geometry, &swapchain)?;

            #[cfg(feature = "telemetry")]
            {
                let hook = self.frame_stats_hook.clone();
                let started = hook.as_ref().map(|_| Instant::now());

                if let (Some(hook), Some(started)) = (hook, started) {
                    let stats = GpuFrameStats::with_stages(
                        self.wait_for_gpu,
                        [
                            ("present", started.elapsed().as_secs_f64()),
                            ("upload", upload_elapsed),
                            ("sprites", sprites_elapsed),
                            ("blit", 0.0),
                        ],
                    );
                    hook(stats);
                }
            }
        }

        self.submit(command_buffer)?;
        self.last_upload = None;
        self.last_reference = mode.is_off();
        self.frames += 1;

        Ok(())
    }

    /// Builds (lazily) the sprite pass and its map-area targets.
    fn ensure_sprite_pass(&mut self, map_w: u32, map_h: u32) -> Result<(), GpuPresentError> {
        if self.sprite.is_none() {
            self.sprite = Some(SpritePass::new(&self.device)?);
        }

        let stale = self.sprite.as_ref().is_some_and(|pass| {
            pass.map
                .as_ref()
                .is_none_or(|texture| !texture.matches(map_w, map_h))
                || pass
                    .over
                    .as_ref()
                    .is_none_or(|texture| !texture.matches(map_w, map_h))
        });

        if stale {
            let pass = self.sprite.as_mut().expect("created above");
            // The exact shadow pass reads and writes the map in a compute
            // pass, so the map needs the simultaneous read-write storage usage
            // on top of the render-target and sampler usages.
            pass.map = Some(FrameTexture::new(
                TextureUsage::COLOR_TARGET
                    | TextureUsage::SAMPLER
                    | TextureUsage::COMPUTE_STORAGE_SIMULTANEOUS_READ_WRITE,
                FRAME_FORMAT,
                map_w,
                map_h,
                &self.device,
            )?);
            pass.over = Some(FrameTexture::new(
                TextureUsage::SAMPLER,
                FRAME_FORMAT,
                map_w,
                map_h,
                &self.device,
            )?);
        }

        Ok(())
    }

    /// Uploads the per-frame instance stream into the persistent vertex buffer,
    /// growing it when the frame has more draws than before.
    fn upload_instances(&mut self, sprites: &SpriteDrawList) -> Result<(), GpuPresentError> {
        let instances = sprites.instances();

        if instances.is_empty() {
            return Ok(());
        }

        if self.sprite.is_none() {
            self.sprite = Some(SpritePass::new(&self.device)?);
        }

        let pass = self.sprite.as_mut().expect("created above");

        if pass.instance_capacity < instances.len() {
            pass.instances = Some(create_vertex_buffer(
                &self.device,
                instances.len() * crate::gpu_sprites::SPRITE_INSTANCE_BYTES as usize,
            )?);
            pass.instance_capacity = instances.len();
        }

        let bytes = instance_bytes(&instances);
        let buffer = pass.instances.as_ref().expect("created above");

        upload_buffer(&self.device, buffer, &bytes, true)
    }

    /// Records the Z-ordered sprite draws into `map_tex`.
    ///
    /// Every draw is executed at its exact Z position: a body run opens a
    /// render pass (LOAD/STORE), a shadow draw runs the exact integer compute
    /// pass on the map, then the next body run reopens the render pass. The
    /// alternating passes preserve the CPU draw order, which is what keeps
    /// overlapping shadows and sprites byte-identical.
    fn sprite_passes(
        &self,
        command_buffer: &CommandBuffer,
        sprites: &SpriteDrawList,
        map_tex: &FrameTexture,
    ) -> Result<(), GpuPresentError> {
        if sprites.is_empty() {
            return Ok(());
        }

        let Some(pass) = self.sprite.as_ref() else {
            return Err(GpuPresentError::new(
                "sprites",
                "the sprite pass was not built",
            ));
        };
        let Some(instances) = pass.instances.as_ref() else {
            return Err(GpuPresentError::new(
                "sprites",
                "the instance buffer was not uploaded",
            ));
        };

        let vertex_uniform = SpriteFrameUniform {
            frame: [map_tex.width as f32, map_tex.height as f32, 0.0, 0.0],
            ..SpriteFrameUniform::default()
        };

        for run in sprites.batch_runs() {
            if matches!(run.key, BatchKey::Shadow { .. }) {
                for offset in 0..run.count {
                    let draw = &sprites.draws[run.start + offset];

                    self.shadow_pass(command_buffer, pass, draw, map_tex)?;
                }

                continue;
            }

            let color_targets = [ColorTargetInfo::default()
                .with_texture(&map_tex.texture)
                .with_load_op(LoadOp::LOAD)
                .with_store_op(StoreOp::STORE)];
            let render_pass = self
                .device
                .begin_render_pass(command_buffer, &color_targets, None)
                .map_err(|error| GpuPresentError::new("render_pass", error))?;

            command_buffer.push_vertex_uniform_data(0, &vertex_uniform);
            render_pass.bind_vertex_buffers(
                0,
                &[
                    BufferBinding::new().with_buffer(&pass.quad),
                    BufferBinding::new().with_buffer(instances),
                ],
            );

            let mut uniform = SpriteFrameUniform::default();

            match run.key {
                // Handled before the render pass above.
                BatchKey::Shadow { .. } => unreachable!("shadow runs are compute passes"),
                BatchKey::Sdf { sdf, index, lut } => {
                    let (Some(sdf_tex), Some(index_tex), Some(lut_tex)) = (
                        self.sdf.get(&sdf),
                        pass.index.get(&index),
                        pass.luts.get(&lut),
                    ) else {
                        self.device.end_render_pass(render_pass);

                        return Err(GpuPresentError::new(
                            "sprites",
                            "missing SDF, index or LUT texture",
                        ));
                    };
                    let (index_w, index_h) = pass.index.size(&index).unwrap_or((0, 0));
                    uniform.field = [sdf_tex.width() as f32, sdf_tex.height() as f32, 0.0, 0.0];
                    uniform.index = [
                        index_w as f32,
                        index_h as f32,
                        self.sprite_upscale.shader_value(),
                        0.0,
                    ];

                    render_pass.bind_graphics_pipeline(&pass.pipelines.sdf);
                    render_pass.bind_fragment_samplers(
                        0,
                        &[
                            TextureSamplerBinding::new()
                                .with_texture(sdf_tex)
                                .with_sampler(&self.linear_sampler),
                            TextureSamplerBinding::new()
                                .with_texture(index_tex)
                                .with_sampler(&self.point_sampler),
                            TextureSamplerBinding::new()
                                .with_texture(lut_tex)
                                .with_sampler(&self.point_sampler),
                        ],
                    );
                }
                BatchKey::Quad { index, lut } => {
                    let (Some(index_tex), Some(lut_tex)) =
                        (pass.index.get(&index), pass.luts.get(&lut))
                    else {
                        self.device.end_render_pass(render_pass);

                        return Err(GpuPresentError::new(
                            "sprites",
                            "missing index or LUT texture",
                        ));
                    };
                    let (index_w, index_h) = pass.index.size(&index).unwrap_or((0, 0));
                    uniform.index = [index_w as f32, index_h as f32, 0.0, 0.0];

                    render_pass.bind_graphics_pipeline(&pass.pipelines.quad);
                    render_pass.bind_fragment_samplers(
                        0,
                        &[
                            TextureSamplerBinding::new()
                                .with_texture(index_tex)
                                .with_sampler(&self.point_sampler),
                            TextureSamplerBinding::new()
                                .with_texture(lut_tex)
                                .with_sampler(&self.point_sampler),
                        ],
                    );
                }
                BatchKey::Silhouette { sdf } => {
                    let Some(sdf_tex) = self.sdf.get(&sdf) else {
                        self.device.end_render_pass(render_pass);

                        return Err(GpuPresentError::new("sprites", "missing SDF field"));
                    };
                    uniform.field = [sdf_tex.width() as f32, sdf_tex.height() as f32, 0.0, 0.0];

                    render_pass.bind_graphics_pipeline(&pass.pipelines.sdf);
                    // The SDF shader declares three samplers; the silhouette
                    // branch samples only u_sdf, so the field fills all three
                    // validly.
                    render_pass.bind_fragment_samplers(
                        0,
                        &[
                            TextureSamplerBinding::new()
                                .with_texture(sdf_tex)
                                .with_sampler(&self.linear_sampler),
                            TextureSamplerBinding::new()
                                .with_texture(sdf_tex)
                                .with_sampler(&self.point_sampler),
                            TextureSamplerBinding::new()
                                .with_texture(sdf_tex)
                                .with_sampler(&self.point_sampler),
                        ],
                    );
                }
            }

            command_buffer.push_fragment_uniform_data(0, &uniform);
            render_pass.draw_primitives(6, run.count, 0, run.start);
            self.device.end_render_pass(render_pass);
        }

        Ok(())
    }

    /// Applies one shadow draw with the exact CPU `darken`/`mix` integer
    /// formula in a compute pass over the shadow destination rect.
    fn shadow_pass(
        &self,
        command_buffer: &CommandBuffer,
        pass: &SpritePass,
        draw: &SpriteDraw,
        map_tex: &FrameTexture,
    ) -> Result<(), GpuPresentError> {
        let key = draw.index_key();
        let Some(mask_tex) = pass.index.get(&key) else {
            return Err(GpuPresentError::new("sprites", "missing shadow mask"));
        };
        let (mask_w, mask_h) = pass.index.size(&key).unwrap_or((0, 0));
        let (rect_x, rect_y, rect_x1, rect_y1) = draw.rect;
        let (rect_w, rect_h) = (rect_x1 - rect_x, rect_y1 - rect_y);

        if rect_w <= 0 || rect_h <= 0 {
            return Ok(());
        }

        let uniform = ShadowUniform {
            rect: [rect_x, rect_y, rect_w, rect_h],
            map: [map_tex.width as i32, map_tex.height as i32, 0, 0],
            mask: [mask_w as i32, mask_h as i32, 0, 0],
            zoom: [
                draw.zoom.max(1) as i32,
                draw.index_scale.max(1) as i32,
                0,
                0,
            ],
        };

        let bindings = [StorageTextureReadWriteBinding::new().with_texture(&map_tex.texture)];
        let compute_pass = self
            .device
            .begin_compute_pass(command_buffer, &bindings, &[])
            .map_err(|error| GpuPresentError::new("compute_pass", error))?;

        compute_pass.bind_compute_pipeline(&pass.pipelines.shadow);
        compute_pass.bind_compute_samplers(
            0,
            &[TextureSamplerBinding::new()
                .with_texture(mask_tex)
                .with_sampler(&self.point_sampler)],
        );
        command_buffer.push_compute_uniform_data(0, &uniform);
        compute_pass.dispatch(
            (rect_w as u32).div_ceil(SHADOW_WORKGROUP),
            (rect_h as u32).div_ceil(SHADOW_WORKGROUP),
            1,
        );
        self.device.end_compute_pass(compute_pass);

        Ok(())
    }

    /// Alpha-over composite of the uploaded `over` layer into the map target.
    fn overlay_pass(
        &self,
        command_buffer: &CommandBuffer,
        over_tex: &FrameTexture,
        map_tex: &FrameTexture,
    ) -> Result<(), GpuPresentError> {
        let Some(pass) = self.sprite.as_ref() else {
            return Err(GpuPresentError::new(
                "sprites",
                "the sprite pass was not built",
            ));
        };

        let color_targets = [ColorTargetInfo::default()
            .with_texture(&map_tex.texture)
            .with_load_op(LoadOp::LOAD)
            .with_store_op(StoreOp::STORE)];
        let render_pass = self
            .device
            .begin_render_pass(command_buffer, &color_targets, None)
            .map_err(|error| GpuPresentError::new("render_pass", error))?;

        render_pass.bind_graphics_pipeline(&pass.pipelines.over);
        render_pass.bind_fragment_samplers(
            0,
            &[TextureSamplerBinding::new()
                .with_texture(&over_tex.texture)
                .with_sampler(&self.point_sampler)],
        );
        render_pass.draw_primitives(3, 1, 0, 0);

        self.device.end_render_pass(render_pass);

        Ok(())
    }
}

/// The 64-byte instance record type is re-exported here for the tests of the
/// renderer crate; the vertex layout asserts its pitch.
const _: () = assert!(std::mem::size_of::<SpriteInstance>() == 64);
