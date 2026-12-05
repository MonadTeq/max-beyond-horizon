//! GPU presentation: the SDL3 GPU anti-aliasing and factory-light glow passes
//! (`max-brh-docs/development/gpu-aa-design.md`,
//! `max-brh-docs/development/bloom-design.md`).
//!
//! This is the output layer of the remaster: it takes the finished
//! `640·S × 480·S` RGBA8 render frame, smooths it with an anti-aliasing chain
//! **at that resolution** and blits the result into the swapchain content
//! rectangle. The blit is [`Filter::Nearest`] while the frame is upscaled or
//! shown 1:1, and [`Filter::Linear`] when the adaptive presentation reduces it
//! (`k < 1`, super-sampling) — a downscale is the only case where filtering the
//! frame is wanted. Anti-aliasing is applied before the scale, never after it,
//! and the CPU never allocates a super-sampled buffer.
//!
//! # Frame flow (one command buffer per frame)
//!
//! ```text
//! FXAA  (AaMode::Fxaa), one render pass:
//! RgbaBuffer ──upload──▶ source ──fxaa.frag──▶ AA texture ──blit──▶ swapchain
//!
//! SMAA  (AaMode::Smaa), three render passes:
//! RgbaBuffer ──upload──▶ source ──smaa_edge.frag──▶ edges
//!                                 ──smaa_blend.frag──▶ weights (area/search LUTs)
//!                                 ──smaa_neighbor.frag──▶ AA texture ──blit──▶ swapchain
//!
//! Glow (BloomSettings::is_on), seven render passes around the AA chain:
//! source ──bloom_bright.frag (factory+fuel)──▶ baseA (frame/4)
//!        ──bloom_bright.frag (flash)────────▶ flashA (frame/4)
//! baseA ──blur (1,0)──▶ baseB ──blur (0,1)──▶ baseA
//! flashA ──blur (1,0)──▶ flashB ──blur (0,1)──▶ flashA
//! (AA output) + baseA + flashA ──bloom_composite.frag──▶ composite ──blit──▶ swapchain
//! ```
//!
//! The glow reads its mask from the **pre-anti-aliasing** `source` (the exact
//! palette colours) but is composited **after** the AA passes, so the halo is
//! smooth and the mask stays exact (`bloom-design.md` §3.1). It is an
//! independent post pass: `aa = Off` + `bloom = on` is a legal pair and selects
//! the GPU path, while `aa = Off` + `bloom = off` is the historical Canvas path.
//!
//! `aa = Off` **and** `bloom = off` never reaches this module: [`crate::SdlWindow`]
//! uploads the frame straight through the SDL renderer (Canvas), which is the
//! byte-for-byte historical path and the fallback when no GPU device or shader is
//! available. [`GpuPresenter::present_reference`] is the **performance baseline**
//! of the bench: the same upload and blit without any pass (nothing else uses it).
//!
//! # Shaders
//!
//! `shaders/fxaa.vert`, `shaders/smaa.vert`, `shaders/bloom.vert` and the `*.frag`
//! sources are kept in the repository; the compiled SPIR-V next to them is what
//! this module embeds (`include_bytes!`), because the build must not require a
//! GLSL compiler. `shaders/README.md` has the exact regeneration commands. SMAA
//! is the reference implementation (`shaders/smaa.hlsl`, SMAA 1x, preset HIGH,
//! `SMAA_LICENSE.txt`) compiled through its GLSL 4 branch; its two LUT textures
//! (`AreaTex` 160×560 RG8, `SearchTex` 64×16 R8) are embedded as raw bytes.
//!
//! # Why Vulkan only
//!
//! The device is created with [`ShaderFormat::SPIRV`] only (owner decision of
//! 2026-11-27), so SDL picks its Vulkan backend: DXIL/MSL would need a second
//! shader copy and are out of scope. SDL 3.5 selects the Vulkan *adapter* itself;
//! the only choice it exposes is the power class
//! ([`crate::gpu_adapter::GpuAdapterClass`]), which the `Setup` dialog uses.

use sdl3::gpu::{
    BlitInfo, ColorTargetDescription, ColorTargetInfo, CommandBuffer, CullMode, Device, Fence,
    FillMode, Filter, GraphicsPipeline, GraphicsPipelineTargetInfo, LoadOp, PresentMode,
    PrimitiveType, RasterizerState, Sampler, SamplerAddressMode, SamplerCreateInfo,
    SamplerMipmapMode, ShaderFormat, ShaderStage, StoreOp, SwapchainComposition, Texture,
    TextureCreateInfo, TextureFormat, TextureRegion, TextureSamplerBinding, TextureTransferInfo,
    TextureType, TextureUsage, TransferBufferUsage, VertexInputState,
};
use sdl3::pixels::Color;
use sdl3::video::Window;

use crate::bloom::{BloomRegions, BloomSettings, BlurParams, BLOOM_MASK_FACTORY, BLOOM_MASK_FLASH};
use crate::buffer::RgbaBuffer;
use crate::gpu_aa::{
    blit_regions, FxaaParams, SmaaParams, SMAA_AREA_TEX_BYTES, SMAA_AREA_TEX_HEIGHT,
    SMAA_AREA_TEX_WIDTH, SMAA_SEARCH_TEX_BYTES, SMAA_SEARCH_TEX_HEIGHT, SMAA_SEARCH_TEX_WIDTH,
};
use crate::gpu_adapter::{GpuAdapterClass, GpuAdapters};
use crate::presentation::ScreenGeometry;
use crate::render_scale::{AaMode, RenderScale};

// Presentation zones (`max-brh-docs/development/profiling.md`): one zone per
// recorded stage of the frame. A no-op in a build without `profile-tracy`.
//
// SDL3 GPU exposes **no GPU timestamp queries** (there is no `SDL_GPUQuery` in
// the API), so these zones time the CPU side of the pass — command recording and
// submission — not the GPU execution. The GPU cost of each pass is measured by
// the fence-waited differential of `gpu_aa --bench` and recorded in
// `profiling.md`; a `TracyVkCtxScope` is impossible here because the Vulkan
// device belongs to SDL and its queue is not exposed.
use max_core::tracy_zone;

/// Vertex shader of the fullscreen FXAA triangle (compiled from `fxaa.vert`).
const FXAA_VERTEX_SPIRV: &[u8] = include_bytes!("../shaders/fxaa.vert.spv");
/// Fragment shader with the FXAA pass (compiled from `fxaa.frag`).
const FXAA_FRAGMENT_SPIRV: &[u8] = include_bytes!("../shaders/fxaa.frag.spv");

/// Vertex shader of the three SMAA passes (compiled from `smaa.vert`).
const SMAA_VERTEX_SPIRV: &[u8] = include_bytes!("../shaders/smaa.vert.spv");
/// SMAA pass 1 of 3 — luma edge detection.
const SMAA_EDGE_SPIRV: &[u8] = include_bytes!("../shaders/smaa_edge.frag.spv");
/// SMAA pass 2 of 3 — blending weights (reads the area/search LUTs).
const SMAA_BLEND_SPIRV: &[u8] = include_bytes!("../shaders/smaa_blend.frag.spv");
/// SMAA pass 3 of 3 — neighborhood blending.
const SMAA_NEIGHBOR_SPIRV: &[u8] = include_bytes!("../shaders/smaa_neighbor.frag.spv");

/// SMAA area LUT (`AreaTex`: 160×560, two 8-bit channels per texel).
const SMAA_AREA_TEX: &[u8] = include_bytes!("../shaders/luts/area_tex.bin");
/// SMAA search LUT (`SearchTex`: 64×16, one 8-bit channel per texel).
const SMAA_SEARCH_TEX: &[u8] = include_bytes!("../shaders/luts/search_tex.bin");

/// Vertex shader of the four factory-light glow passes (compiled from
/// `bloom.vert`).
const BLOOM_VERTEX_SPIRV: &[u8] = include_bytes!("../shaders/bloom.vert.spv");
/// Glow pass B1 of 4 — emissive mask + quarter-resolution downsample
/// (compiled from `bloom_bright.frag`).
const BLOOM_BRIGHT_SPIRV: &[u8] = include_bytes!("../shaders/bloom_bright.frag.spv");
/// Glow passes B2/B3 of 4 — separable Gaussian, direction from the uniform
/// (compiled from `bloom_blur.frag`).
const BLOOM_BLUR_SPIRV: &[u8] = include_bytes!("../shaders/bloom_blur.frag.spv");
/// Glow pass B4 of 4 — additive composite at the frame resolution
/// (compiled from `bloom_composite.frag`).
const BLOOM_COMPOSITE_SPIRV: &[u8] = include_bytes!("../shaders/bloom_composite.frag.spv");

// Compile-time lock (test-organization D7): a truncated or missing SPIR-V blob
// must fail the build, not the first bloom frame.
const _: () = assert!(
    !BLOOM_VERTEX_SPIRV.is_empty()
        && !BLOOM_BRIGHT_SPIRV.is_empty()
        && !BLOOM_BLUR_SPIRV.is_empty()
        && !BLOOM_COMPOSITE_SPIRV.is_empty()
);

// Compile-time lock (test-organization D7): a regenerated or truncated LUT blob
// must fail the build, not shift every search length at run time.
const _: () = assert!(SMAA_AREA_TEX.len() == SMAA_AREA_TEX_BYTES);
const _: () = assert!(SMAA_SEARCH_TEX.len() == SMAA_SEARCH_TEX_BYTES);

/// Format of the upload texture, of the AA render targets and of the SMAA
/// intermediate targets.
///
/// RGBA8 is what [`RgbaBuffer`] holds, so the upload is a straight copy and the
/// passes work in the same 8-bit non-linear space the game was drawn in (the
/// historical frames are not linearised either). The SMAA reference uses the
/// same 8-bit targets: the blending weights are plain 0..1 values in RGBA8.
const FRAME_FORMAT: TextureFormat = TextureFormat::R8g8b8a8Unorm;

/// Format of the SMAA area LUT (RG8, exactly the reference `AreaTex` layout).
const AREA_FORMAT: TextureFormat = TextureFormat::R8g8Unorm;
/// Format of the SMAA search LUT (R8).
const SEARCH_FORMAT: TextureFormat = TextureFormat::R8Unorm;

/// A GPU anti-aliasing / presentation failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct GpuPresentError {
    stage: &'static str,
    message: String,
}

impl GpuPresentError {
    fn new(stage: &'static str, error: impl std::fmt::Display) -> Self {
        Self {
            stage,
            message: error.to_string(),
        }
    }

    /// The stage that failed (`device`, `shader`, `texture`, `blit`, …).
    pub fn stage(&self) -> &'static str {
        self.stage
    }

    /// The SDL message.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl std::fmt::Display for GpuPresentError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "SDL3 GPU ({}): {}", self.stage, self.message)
    }
}

impl std::error::Error for GpuPresentError {}

/// A texture of the presentation, cached for its size.
struct FrameTexture {
    width: u32,
    height: u32,
    texture: Texture<'static>,
}

impl FrameTexture {
    fn new(
        usage: TextureUsage,
        format: TextureFormat,
        width: u32,
        height: u32,
        device: &Device,
    ) -> Result<Self, GpuPresentError> {
        let texture = device
            .create_texture(
                TextureCreateInfo::new()
                    .with_type(TextureType::_2D)
                    .with_format(format)
                    .with_usage(usage)
                    .with_width(width)
                    .with_height(height)
                    .with_layer_count_or_depth(1)
                    .with_num_levels(1),
            )
            .map_err(|error| GpuPresentError::new("texture", error))?;

        Ok(Self {
            width,
            height,
            texture,
        })
    }

    fn matches(&self, width: u32, height: u32) -> bool {
        self.width == width && self.height == height
    }
}

/// The three SMAA passes and their lookup tables, built on the first SMAA frame.
///
/// Kept apart from the FXAA pipeline so an `aa = Fxaa` run never pays for the
/// SMAA shaders, the 180 KiB of LUT uploads or the two extra full-size targets.
struct SmaaChain {
    edge: GraphicsPipeline,
    blend: GraphicsPipeline,
    neighbor: GraphicsPipeline,
    /// `AreaTex` (RG8) — already uploaded on the device.
    area: FrameTexture,
    /// `SearchTex` (R8) — already uploaded on the device.
    search: FrameTexture,
}

/// The seven factory-light/glow passes, built on the first bloom frame.
///
/// Kept apart from the AA pipelines for the same reason [`SmaaChain`] is: an
/// `aa = Fxaa`-only run never builds the glow shaders, and `bloom = off` never
/// creates the transient targets of [`Self`] at all
/// (`bloom-design.md` §3.4).
struct BloomChain {
    /// B1: the emissive classes + quarter-resolution downsample (both chains).
    bright: GraphicsPipeline,
    /// B2/B3: separable Gaussian, the axis comes from [`BlurParams::direction`].
    blur: GraphicsPipeline,
    /// B4: additive composite of the AA output and the two blurred masks.
    composite: GraphicsPipeline,
}

/// The SDL3 GPU presentation of a window: the AA chain + glow chain + blit.
///
/// Owned by [`crate::SdlWindow`] and created lazily on the first frame with
/// anti-aliasing or the glow on, so `aa = Off` and `bloom = off` (and the whole
/// pixel-perfect path) never creates a device. Dropping it releases the device
/// and the claimed window.
pub struct GpuPresenter {
    device: Device,
    /// The chain this presenter runs; [`AaMode::Off`] never creates one.
    aa: AaMode,
    /// The Vulkan adapter class SDL was asked for (`gpu-aa-design.md`, adapter
    /// choice). Kept for diagnostics and the `Setup` dialog.
    adapter: GpuAdapterClass,
    /// Name of the adapter SDL really created the device on.
    adapter_name: String,
    /// FXAA pipeline (one fullscreen triangle, one sampler, one uniform block).
    fxaa: GraphicsPipeline,
    /// SMAA chain; `None` until the first [`AaMode::Smaa`] frame.
    smaa: Option<SmaaChain>,
    /// Exact-texel sampler of the FXAA taps and of the SMAA point samples.
    point_sampler: Sampler,
    /// Linear sampler of the SMAA blends (the reference algorithm relies on
    /// bilinear taps at fractional texel offsets).
    linear_sampler: Sampler,
    /// The uploaded render frame (`SAMPLER`).
    source: Option<FrameTexture>,
    /// The AA render target (`COLOR_TARGET | SAMPLER`).
    target: Option<FrameTexture>,
    /// SMAA edge texture (`COLOR_TARGET | SAMPLER`).
    edges: Option<FrameTexture>,
    /// SMAA blending-weight texture (`COLOR_TARGET | SAMPLER`).
    weights: Option<FrameTexture>,
    /// The factory-light glow of the presentation; [`BloomSettings::off`] by
    /// default, so nothing of the chain exists until the effect is on.
    bloom: BloomSettings,
    /// Render scale `S` the glow was requested at: the radius is a logical-pixel
    /// length, so the Gaussian sigma needs `S` (`bloom-design.md` §3.2). Set
    /// together with [`Self::bloom`] by [`Self::set_bloom`].
    bloom_scale: RenderScale,
    /// Geometrical gate of the mask colours (`bloom-design.md` §2.5): factory
    /// lights and flashes only in the map, the fuel strip only in its bars.
    bloom_regions: BloomRegions,
    /// The four glow passes; `None` until the first bloom frame.
    bloom_chain: Option<BloomChain>,
    /// The two quarter-resolution masks of the base chain (factory lights in
    /// RGB, fuel-strip coverage in alpha), ping-ponged by the two blur passes.
    bloom_base_masks: Option<[FrameTexture; 2]>,
    /// The two quarter-resolution masks of the flash chain.
    bloom_flash_masks: Option<[FrameTexture; 2]>,
    /// The full-size composite target: the blit always reads one final target,
    /// whatever the AA mode (`bloom-design.md` §3.4).
    bloom_composite: Option<FrameTexture>,
    /// Submit with a fence and wait for the GPU (performance bench only).
    wait_for_gpu: bool,
    /// The bytes currently in `source` (and in the AA target): an identical
    /// frame is not uploaded or smoothed again.
    last_upload: Option<Vec<u8>>,
    /// The last presented frame was the reference path: the texture to read back
    /// is `source`, not the (never written) AA target.
    last_reference: bool,
    /// Frames presented (diagnostics).
    frames: u64,
}

impl GpuPresenter {
    /// Creates a SPIR-V-only device on the `adapter` class, claims `window` and
    /// builds the FXAA pipeline.
    ///
    /// Every step is fallible: a machine without a Vulkan driver, a surface that
    /// cannot be claimed or a driver that rejects the shader returns
    /// [`GpuPresentError`], and the caller falls back to the Canvas path with
    /// `aa = Off` (owner decision: the fallback is visible, never silent).
    pub fn new(window: &Window, aa: AaMode) -> Result<Self, GpuPresentError> {
        Self::with_adapter(window, aa, GpuAdapterClass::HighPerformance)
    }

    /// [`Self::new`] on an explicit adapter class (`display.gpu_adapter`).
    pub fn with_adapter(
        window: &Window,
        aa: AaMode,
        adapter: GpuAdapterClass,
    ) -> Result<Self, GpuPresentError> {
        // Debug builds enable SDL's GPU debug mode (validation messages).
        let device = create_device(adapter)?;
        let adapter_name = device_name(&device);
        let device = device
            .with_window(window)
            .map_err(|error| GpuPresentError::new("window", error))?;

        let fxaa = fxaa_pipeline(&device)?;

        // The FXAA taps are exact texels: nearest sampling keeps the pass
        // deterministic and stops the sampler from bleeding between neighbours
        // on flat areas. Clamp-to-edge keeps the border taps inside the frame.
        let point_sampler = device
            .create_sampler(
                SamplerCreateInfo::new()
                    .with_min_filter(Filter::Nearest)
                    .with_mag_filter(Filter::Nearest)
                    .with_mipmap_mode(SamplerMipmapMode::Nearest)
                    .with_address_mode_u(SamplerAddressMode::ClampToEdge)
                    .with_address_mode_v(SamplerAddressMode::ClampToEdge)
                    .with_address_mode_w(SamplerAddressMode::ClampToEdge),
            )
            .map_err(|error| GpuPresentError::new("sampler", error))?;

        // SMAA searches the edge texture and the area LUT with bilinear taps at
        // fractional texel offsets; a point sampler would quantise them.
        let linear_sampler = device
            .create_sampler(
                SamplerCreateInfo::new()
                    .with_min_filter(Filter::Linear)
                    .with_mag_filter(Filter::Linear)
                    .with_mipmap_mode(SamplerMipmapMode::Linear)
                    .with_address_mode_u(SamplerAddressMode::ClampToEdge)
                    .with_address_mode_v(SamplerAddressMode::ClampToEdge)
                    .with_address_mode_w(SamplerAddressMode::ClampToEdge),
            )
            .map_err(|error| GpuPresentError::new("sampler", error))?;

        Ok(Self {
            device,
            aa,
            adapter,
            adapter_name,
            fxaa,
            smaa: None,
            point_sampler,
            linear_sampler,
            source: None,
            target: None,
            edges: None,
            weights: None,
            bloom: BloomSettings::off(),
            bloom_scale: RenderScale::Hd2,
            bloom_regions: BloomRegions::default(),
            bloom_chain: None,
            bloom_base_masks: None,
            bloom_flash_masks: None,
            bloom_composite: None,
            wait_for_gpu: false,
            last_upload: None,
            last_reference: false,
            frames: 0,
        })
    }

    /// Enumerates the Vulkan adapters SDL 3.5 can select between, by name.
    ///
    /// SDL exposes no adapter index — only the power class
    /// (`SDL_PROP_GPU_DEVICE_CREATE_PREFERLOWPOWER_BOOLEAN`). Each class is
    /// therefore probed with a real device creation: the high-performance device
    /// (discrete GPU, the default) and the low-power one (integrated GPU). On a
    /// machine with a single adapter both probes return the same name and the
    /// list collapses to one entry. The two probe devices are destroyed before
    /// the caller's device exists, so no window swapchain is involved.
    pub fn probe_adapters() -> Result<GpuAdapters, GpuPresentError> {
        let high = probe_class(GpuAdapterClass::HighPerformance)?;
        let low = probe_class(GpuAdapterClass::LowPower)?;

        Ok(GpuAdapters::new(high, low))
    }

    /// The anti-aliasing chain this presenter runs.
    pub fn aa(&self) -> AaMode {
        self.aa
    }

    /// The factory-light glow this presenter runs, as it is applied: `S = 1`
    /// forces it off, exactly like the anti-aliasing mode
    /// (`bloom-design.md` §4.3).
    pub fn bloom(&self) -> BloomSettings {
        self.bloom.for_scale(self.bloom_scale)
    }

    /// Requests the factory-light glow of the presentation.
    ///
    /// `render_scale` is the scale the frame is presented at: the glow radius is
    /// a logical `640×480` length, so the Gaussian sigma is derived from `S`
    /// here and the halo keeps one visual size at `S = 2` and `S = 4`. The
    /// textures and the pipelines are created lazily on the first frame with the
    /// effect on ([`Self::ensure_bloom`]); `bloom = off` never creates them, so
    /// the frame and the path stay byte-for-byte the current ones.
    ///
    /// A **changed** setting drops the frame cache: the composite is a function
    /// of the frame *and* of the glow, so a new strength or radius must show on
    /// a static frame too (the `Setup` dialog changes it while the game sits on
    /// one screen). That costs one re-upload — a settings change, not a frame.
    pub fn set_bloom(&mut self, bloom: BloomSettings, render_scale: RenderScale) {
        if self.bloom == bloom && self.bloom_scale == render_scale {
            return;
        }

        self.bloom = bloom;
        self.bloom_scale = render_scale;
        self.last_upload = None;
    }

    /// Requests another geometrical gate of the glow mask.
    ///
    /// The default is [`BloomRegions::documented`] (the map content rect and the
    /// allocation/cargo fuel bars); another region set is only used by the
    /// manual gate of the `gpu_aa` example (`bloom-design.md` §2.5).
    pub fn set_bloom_regions(&mut self, regions: BloomRegions) {
        if self.bloom_regions == regions {
            return;
        }

        self.bloom_regions = regions;
        self.last_upload = None;
    }

    /// The adapter class SDL was asked for.
    pub fn adapter(&self) -> GpuAdapterClass {
        self.adapter
    }

    /// Name of the adapter the device was created on (Vulkan `deviceName`).
    pub fn adapter_name(&self) -> &str {
        &self.adapter_name
    }

    /// Frames presented through the AA chain (diagnostics).
    pub fn frames(&self) -> u64 {
        self.frames
    }

    /// Waits for the GPU after every submit (performance bench only).
    ///
    /// Production presentation never waits: the next frame's swapchain acquire
    /// is the only synchronisation point. The bench needs the wait to time a
    /// whole frame including its GPU passes.
    pub fn set_wait_for_gpu(&mut self, wait: bool) {
        self.wait_for_gpu = wait;
    }

    /// Requests a swapchain present mode (performance bench only).
    ///
    /// The bench runs with [`PresentMode::Immediate`] so the measured frame rate
    /// is the GPU/CPU throughput, not the display refresh. Production keeps SDL's
    /// vsync default.
    pub fn set_present_mode(
        &self,
        window: &Window,
        present_mode: PresentMode,
    ) -> Result<(), GpuPresentError> {
        self.device
            .set_swapchain_parameters(window, present_mode, SwapchainComposition::Sdr)
            .map_err(|error| GpuPresentError::new("present_mode", error))
    }

    /// The (re)allocated textures of a `width × height` frame.
    ///
    /// The SMAA intermediates (edges, weights) exist only for the SMAA chain: an
    /// FXAA run does not pay two extra full-size textures at `S = 4`.
    fn ensure_textures(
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
            self.source = Some(FrameTexture::new(
                TextureUsage::SAMPLER,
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

    /// Presents `buffer` through the anti-aliasing chain into the `geometry`
    /// content rectangle.
    ///
    /// The blit into the swapchain is [`Filter::Nearest`] at `k >= 1` (owner
    /// decision of 2026-11-28, `max-brh-docs/development/scaling-quality.md`):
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
            self.upload(&command_buffer, buffer, source)?;

            let params = SmaaParams::for_size(width, height);

            // The glow mask reads the pre-AA `source` (the exact palette
            // colours), so the bright and the two blur passes run before the
            // anti-aliasing chain; the composite runs after it.
            if bloom.is_on() {
                self.bloom_mask_passes(&command_buffer, bloom, (width, height))?;
            }

            match mode {
                AaMode::Off => {}
                AaMode::Fxaa => self.fxaa_pass(&command_buffer, source, target)?,
                AaMode::Smaa => self.smaa_passes(&command_buffer, source, target, params)?,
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
                self.bloom_composite_pass(&command_buffer, bloom, aa_out)?;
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
        self.blit(&command_buffer, blit_source, geometry, &swapchain)?;
        self.submit(command_buffer)?;
        self.last_reference = mode.is_off();
        self.frames += 1;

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

    /// Copies the frame into the `SAMPLER` texture (one copy pass).
    fn upload(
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
    fn fxaa_pass(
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

    /// The three SMAA passes at render resolution (edge → weights → blend).
    fn smaa_passes(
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
    fn bloom_mask_passes(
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
    fn bloom_composite_pass(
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
    fn ensure_bloom(&mut self, width: u32, height: u32) -> Result<(), GpuPresentError> {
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

    /// Blits the AA target into the swapchain content rectangle.
    fn blit(
        &self,
        command_buffer: &CommandBuffer,
        target: &FrameTexture,
        geometry: ScreenGeometry,
        swapchain: &Texture<'_>,
    ) -> Result<(), GpuPresentError> {
        tracy_zone!("gpu.blit");
        // Downscale is super-sampling: the render frame is larger than the
        // content rectangle, so a linear tap averages the extra pixels instead
        // of aliasing them. At k >= 1 the blit stays nearest.
        let blit_filter = if geometry.downscales() {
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
    fn submit(&mut self, command_buffer: CommandBuffer) -> Result<(), GpuPresentError> {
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

    /// Builds the SMAA pipelines and uploads the two LUTs on the first SMAA frame.
    fn ensure_smaa(&mut self) -> Result<(), GpuPresentError> {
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

    /// Copies raw LUT bytes into a `SAMPLER` texture (one copy pass).
    fn upload_bytes(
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
}

/// Creates the SPIR-V-only device on `adapter`.
fn create_device(adapter: GpuAdapterClass) -> Result<Device, GpuPresentError> {
    use sdl3::properties::{Properties, Setter};

    let props = Properties::new().map_err(|error| GpuPresentError::new("properties", error))?;
    props
        .set(PROP_SHADERS_SPIRV, true)
        .map_err(|error| GpuPresentError::new("properties", error))?;
    props
        .set(PROP_DEBUG_MODE, cfg!(debug_assertions))
        .map_err(|error| GpuPresentError::new("properties", error))?;
    props
        .set(PROP_PREFER_LOW_POWER, adapter.prefer_low_power())
        .map_err(|error| GpuPresentError::new("properties", error))?;

    Device::new_with_properties(props).map_err(|error| GpuPresentError::new("device", error))
}

/// `SDL_PROP_GPU_DEVICE_CREATE_SHADERS_SPIRV_BOOLEAN`: this client only ships SPIR-V.
const PROP_SHADERS_SPIRV: &str = "SDL.gpu.device.create.shaders.spirv";
/// `SDL_PROP_GPU_DEVICE_CREATE_DEBUGMODE_BOOLEAN`: SDL's GPU validation.
const PROP_DEBUG_MODE: &str = "SDL.gpu.device.create.debugmode";
/// `SDL_PROP_GPU_DEVICE_CREATE_PREFERLOWPOWER_BOOLEAN`: the adapter class.
const PROP_PREFER_LOW_POWER: &str = "SDL.gpu.device.create.preferlowpower";

/// Probes one adapter class by creating (and destroying) a device.
fn probe_class(adapter: GpuAdapterClass) -> Result<Option<String>, GpuPresentError> {
    let device = create_device(adapter)?;
    let name = device_name(&device);
    drop(device);

    Ok(Some(name))
}

/// The Vulkan adapter name of a created device (`SDL_PROP_GPU_DEVICE_NAME_STRING`).
fn device_name(device: &Device) -> String {
    device
        .name()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "unknown Vulkan adapter".to_string())
}

/// The FXAA pipeline (one sampler, one uniform block).
fn fxaa_pipeline(device: &Device) -> Result<GraphicsPipeline, GpuPresentError> {
    let vertex = device
        .create_shader()
        .with_code(ShaderFormat::SPIRV, FXAA_VERTEX_SPIRV, ShaderStage::Vertex)
        .with_entrypoint(c"main")
        .build()
        .map_err(|error| GpuPresentError::new("vertex_shader", error))?;
    // One fragment sampler (set 2) and one uniform block (set 3).
    let fragment = device
        .create_shader()
        .with_code(
            ShaderFormat::SPIRV,
            FXAA_FRAGMENT_SPIRV,
            ShaderStage::Fragment,
        )
        .with_samplers(1)
        .with_uniform_buffers(1)
        .with_entrypoint(c"main")
        .build()
        .map_err(|error| GpuPresentError::new("fragment_shader", error))?;

    let pipeline = build_pipeline(device, &vertex, &fragment)?;
    drop(vertex);
    drop(fragment);

    Ok(pipeline)
}

/// One SMAA pass pipeline (the shared fullscreen vertex shader).
fn pass_pipeline(
    device: &Device,
    fragment_spirv: &[u8],
    samplers: u32,
) -> Result<GraphicsPipeline, GpuPresentError> {
    fullscreen_pipeline(device, SMAA_VERTEX_SPIRV, fragment_spirv, samplers, 1)
}

/// One glow pass pipeline (the shared `bloom.vert` fullscreen triangle).
///
/// `samplers` and `uniform_buffers` are the counts of the fragment stage the
/// pass declares: both bright passes have one sampler and the `BrightParams`
/// block, the blur one and one, the composite three and one — declaring them
/// explicitly keeps SDL from reserving slots the SPIR-V does not use.
fn bloom_pipeline(
    device: &Device,
    fragment_spirv: &[u8],
    samplers: u32,
    uniform_buffers: u32,
) -> Result<GraphicsPipeline, GpuPresentError> {
    fullscreen_pipeline(
        device,
        BLOOM_VERTEX_SPIRV,
        fragment_spirv,
        samplers,
        uniform_buffers,
    )
}

/// A pipeline of the shared fullscreen-triangle pattern: one vertex shader, one
/// fragment shader, optional fragment samplers and uniform blocks.
fn fullscreen_pipeline(
    device: &Device,
    vertex_spirv: &[u8],
    fragment_spirv: &[u8],
    samplers: u32,
    uniform_buffers: u32,
) -> Result<GraphicsPipeline, GpuPresentError> {
    let vertex = device
        .create_shader()
        .with_code(ShaderFormat::SPIRV, vertex_spirv, ShaderStage::Vertex)
        .with_entrypoint(c"main")
        .build()
        .map_err(|error| GpuPresentError::new("vertex_shader", error))?;
    let fragment = device
        .create_shader()
        .with_code(ShaderFormat::SPIRV, fragment_spirv, ShaderStage::Fragment)
        .with_samplers(samplers)
        .with_uniform_buffers(uniform_buffers)
        .with_entrypoint(c"main")
        .build()
        .map_err(|error| GpuPresentError::new("fragment_shader", error))?;

    let pipeline = build_pipeline(device, &vertex, &fragment)?;
    drop(vertex);
    drop(fragment);

    Ok(pipeline)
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

/// The shared graphics pipeline state: fullscreen triangle, one RGBA8 target.
fn build_pipeline(
    device: &Device,
    vertex: &sdl3::gpu::Shader,
    fragment: &sdl3::gpu::Shader,
) -> Result<GraphicsPipeline, GpuPresentError> {
    device
        .create_graphics_pipeline()
        .with_primitive_type(PrimitiveType::TriangleList)
        .with_vertex_shader(vertex)
        .with_fragment_shader(fragment)
        // The fullscreen triangle comes from `gl_VertexIndex`: no vertex buffer.
        .with_vertex_input_state(VertexInputState::new())
        .with_rasterizer_state(
            RasterizerState::new()
                .with_fill_mode(FillMode::Fill)
                .with_cull_mode(CullMode::None),
        )
        .with_target_info(
            GraphicsPipelineTargetInfo::new().with_color_target_descriptions(&[
                ColorTargetDescription::new().with_format(FRAME_FORMAT),
            ]),
        )
        .build()
        .map_err(|error| GpuPresentError::new("pipeline", error))
}
