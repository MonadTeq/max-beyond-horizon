//! GPU presentation: the SDL3 GPU anti-aliasing and factory-light glow passes
//! (`docs/development/gpu-aa-design.md`,
//! `docs/development/bloom-design.md`).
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

#[cfg(feature = "telemetry")]
use std::sync::Arc;
#[cfg(feature = "telemetry")]
use std::time::Instant;

use sdl3::gpu::{
    BlendFactor, BlendOp, BlitInfo, Buffer, BufferBinding, BufferRegion, BufferUsageFlags,
    ColorTargetBlendState, ColorTargetDescription, ColorTargetInfo, CommandBuffer, ComputePipeline,
    CullMode, Device, Fence, FillMode, Filter, GraphicsPipeline, GraphicsPipelineTargetInfo,
    LoadOp, PresentMode, PrimitiveType, RasterizerState, Sampler, SamplerAddressMode,
    SamplerCreateInfo, SamplerMipmapMode, ShaderFormat, ShaderStage,
    StorageTextureReadWriteBinding, StoreOp, SwapchainComposition, Texture, TextureCreateInfo,
    TextureFormat, TextureRegion, TextureSamplerBinding, TextureTransferInfo, TextureType,
    TextureUsage, TransferBufferLocation, TransferBufferUsage, VertexAttribute,
    VertexBufferDescription, VertexElementFormat, VertexInputRate, VertexInputState,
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
use crate::gpu_sprites::SpriteUpscale;
use crate::presentation::ScreenGeometry;
use crate::render_scale::{AaMode, PresentationFilter, RenderScale};

// Presentation zones (`docs/development/profiling.md`): one zone per
// recorded stage of the frame. A no-op in a build without `profile-tracy`.
//
// SDL3 GPU exposes **no GPU timestamp queries** (there is no `SDL_GPUQuery` in
// the API), so these zones time the CPU side of the pass — command recording and
// submission — not the GPU execution. The GPU cost of each pass is measured by
// the fence-waited differential of `gpu_aa --bench` and recorded in
// `profiling.md`; a `TracyVkCtxScope` is impossible here because the Vulkan
// device belongs to SDL and its queue is not exposed.
use max_core::tracy_zone;

// The `gpu_present` body is split by concern into private child modules
// (HR-2.2); their items are re-exported below, so the
// `crate::gpu_present::*` paths are unchanged.
mod device;
mod glow;
mod present;
mod sdf;
mod smaa;
mod sprite_pass;
mod sprite_present;
mod sprite_textures;

// Re-exports of the moved items keep the crate paths unchanged.
use self::device::pass_pipeline;
pub(crate) use self::device::{
    bloom_pipeline, create_device, device_name, fxaa_pipeline, probe_class,
};
pub(crate) use self::glow::BloomChain;
pub use self::sdf::{SdfTextureCache, SdfTextureKey};
pub(crate) use self::smaa::SmaaChain;
use self::sprite_pass::SpritePass;
pub use self::sprite_textures::{PaletteLutCache, SpriteIndexCache};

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
pub(crate) struct FrameTexture {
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

/// The bounded stage names of [`GpuFrameStats`] (Ar10/R8).
///
/// `present` is the whole CPU-side present call; `upload`/`fxaa`/`smaa`/`bloom`/
/// `blit` are the stages that ran in it. The set is fixed — one attribute value
/// per stage, never a per-asset value — so the exported histogram cardinality
/// stays flat.
pub const FRAME_STAGES: [&str; 7] = [
    "present", "upload", "sprites", "fxaa", "smaa", "bloom", "blit",
];

/// CPU-side durations of one presented GPU frame (Ar10/R8).
///
/// SDL3 GPU exposes no timestamp queries, so a production frame cannot be
/// timed on the GPU without a fence wait (the module note above). The hook
/// reports the CPU time of the stages the presentation already traces; only the
/// stages that ran that frame are present. Built allocation-free and handed to
/// the [`FrameStatsHook`] once per frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct GpuFrameStats {
    stages: [(&'static str, f64); FRAME_STAGES.len()],
    len: usize,
    /// The frame included a fence wait (bench path only; the exporter records
    /// `timing=fence` then, `timing=cpu` in production).
    pub fence_waited: bool,
}

impl Default for GpuFrameStats {
    fn default() -> Self {
        Self {
            stages: [("", 0.0); FRAME_STAGES.len()],
            len: 0,
            fence_waited: false,
        }
    }
}

impl GpuFrameStats {
    /// An empty sample; `fence_waited` is the presenter's bench flag.
    pub fn new(fence_waited: bool) -> Self {
        Self {
            fence_waited,
            ..Self::default()
        }
    }

    /// A sample from explicit stages (tests and the manual gate).
    pub fn with_stages(
        fence_waited: bool,
        stages: impl IntoIterator<Item = (&'static str, f64)>,
    ) -> Self {
        let mut stats = Self::new(fence_waited);

        for (stage, seconds) in stages {
            stats.add(stage, seconds);
        }

        stats
    }

    /// Adds `seconds` to `stage`, summing a stage that already ran in this frame.
    pub fn add(&mut self, stage: &'static str, seconds: f64) {
        if let Some(slot) = self.stages[..self.len]
            .iter_mut()
            .find(|(name, _)| *name == stage)
        {
            slot.1 += seconds;

            return;
        }

        if self.len < self.stages.len() {
            self.stages[self.len] = (stage, seconds);
            self.len += 1;
        }
    }

    /// The stages that ran, in recording order.
    pub fn stages(&self) -> &[(&'static str, f64)] {
        &self.stages[..self.len]
    }

    /// The duration of one stage, if it ran.
    pub fn stage(&self, name: &str) -> Option<f64> {
        self.stages()
            .iter()
            .find(|(stage, _)| *stage == name)
            .map(|(_, seconds)| *seconds)
    }
}

/// Observation hook of the GPU presentation: receives one [`GpuFrameStats`] per
/// presented GPU frame (Ar10/R8).
///
/// `None` (the default) means no timing code runs beyond the one `Option` check;
/// the default and `telemetry` builds without `--debug-trace` never register
/// one, so the presentation behaves exactly as before.
#[cfg(feature = "telemetry")]
pub type FrameStatsHook = Arc<dyn Fn(GpuFrameStats) + Send + Sync>;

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
    /// Bounded cache of uploaded R8 SDF field textures (load-once in VRAM for
    /// the raw-GPU sprite pass; the shipped paths never sample it).
    sdf: SdfTextureCache,
    /// The raw-GPU sprite pass: pipelines, quad/instance buffers, index and LUT
    /// caches, map/over targets. `None` until the first [`Self::present_sprites`]
    /// or texture preload, so the CPU and Canvas paths carry none of it.
    sprite: Option<SpritePass>,
    /// Presentation upscale mode of the SDF sprite colour pass
    /// (`docs/graphics/pixelart-upscaling.md`): a frame-wide uniform, never a
    /// per-instance flag. [`SpriteUpscale::None`] keeps the byte-exact frame.
    sprite_upscale: SpriteUpscale,
    /// User-selected filter of the final swapchain blit
    /// (`docs/graphics/widescreen-and-filter-design.md` §F2): `Nearest` (the
    /// default, historical crisp path) or `Linear` (the opt-in whole-frame
    /// bilinear blit at `k >= 1`). A downscale stays linear regardless.
    presentation_filter: PresentationFilter,
    /// The last presented frame was the reference path: the texture to read back
    /// is `source`, not the (never written) AA target.
    last_reference: bool,
    /// Frames presented (diagnostics).
    frames: u64,
    /// Frame-stats observation hook (Ar10/R8); `None` — no timing code runs.
    #[cfg(feature = "telemetry")]
    frame_stats_hook: Option<FrameStatsHook>,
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
            sdf: SdfTextureCache::new(),
            sprite: None,
            sprite_upscale: SpriteUpscale::None,
            presentation_filter: PresentationFilter::Nearest,
            last_reference: false,
            frames: 0,
            #[cfg(feature = "telemetry")]
            frame_stats_hook: None,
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

    /// The presentation upscale mode of the SDF sprite colour pass.
    pub fn sprite_upscale(&self) -> SpriteUpscale {
        self.sprite_upscale
    }

    /// Requests the presentation upscale mode of the SDF sprite colour pass
    /// (`docs/graphics/pixelart-upscaling.md`). A frame-wide uniform: the
    /// instance layout is untouched, and the next presented frame uses it.
    pub fn set_sprite_upscale(&mut self, upscale: SpriteUpscale) {
        self.sprite_upscale = upscale;
    }

    /// The user-selected filter of the final swapchain blit.
    pub fn presentation_filter(&self) -> PresentationFilter {
        self.presentation_filter
    }

    /// Requests the filter of the final swapchain blit at `k >= 1`
    /// (`--filter` / `display.filter`). Presentation only: the uploaded frame
    /// and every pass stay unfiltered; only the swapchain blit changes.
    pub fn set_presentation_filter(&mut self, filter: PresentationFilter) {
        self.presentation_filter = filter;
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

    /// Registers (or clears) the frame-stats observation hook (Ar10/R8).
    ///
    /// Observation only: `None` is the default and the only value a run without
    /// `--debug-trace` registers, so the presentation runs exactly as before. The
    /// hook receives one [`GpuFrameStats`] per presented GPU frame, after the
    /// submit — the stages that ran and their CPU-side durations.
    #[cfg(feature = "telemetry")]
    pub fn set_frame_stats_hook(&mut self, hook: Option<FrameStatsHook>) {
        self.frame_stats_hook = hook;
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
}
