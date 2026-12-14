//! Pipelines and persistent GPU resources of the raw-GPU sprite pass
//! (`docs/graphics/gpu-sprite-pass-design.md` §3.2/§4.1).
//!
//! Two instanced pipelines share `sdf_sprite.vert` and the static 6-vertex
//! unit quad: `sdf_sprite.frag` (SDF) and `sprite_quad.frag` (plain). The
//! shadow is an exact integer compute pass (`sprite_shadow.comp`) that applies
//! the CPU `darken`/`mix` formula in place — a modulate blend rounds to nearest
//! and cannot reproduce the CPU truncation (D5's rounding risk). The map
//! overlay composite uses the shared fullscreen vertex shader (`fxaa.vert`)
//! and `sprite_over.frag`.
//!
//! All pipelines are built lazily on the first GPU sprite frame; the CPU and
//! Canvas paths never construct them.

use super::*;

/// Vertex shader shared by the two instanced pipelines.
const SPRITE_VERTEX_SPIRV: &[u8] = include_bytes!("../../shaders/sdf_sprite.vert.spv");
/// SDF fragment shader (index + LUT, silhouette, hard/smooth).
const SDF_SPRITE_FRAGMENT_SPIRV: &[u8] = include_bytes!("../../shaders/sdf_sprite.frag.spv");
/// Exact shadow compute shader (the CPU darken/mix formula in integer math).
const SPRITE_SHADOW_COMPUTE_SPIRV: &[u8] = include_bytes!("../../shaders/sprite_shadow.comp.spv");
/// Plain textured quad fragment shader (class B / no-field fallback).
const SPRITE_QUAD_FRAGMENT_SPIRV: &[u8] = include_bytes!("../../shaders/sprite_quad.frag.spv");
/// Map overlay alpha-over fragment shader.
const SPRITE_OVER_FRAGMENT_SPIRV: &[u8] = include_bytes!("../../shaders/sprite_over.frag.spv");

// Compile-time lock (test-organization D7): a truncated or missing SPIR-V blob
// must fail the build, not the first GPU sprite frame.
const _: () = assert!(
    !SPRITE_VERTEX_SPIRV.is_empty()
        && !SDF_SPRITE_FRAGMENT_SPIRV.is_empty()
        && !SPRITE_SHADOW_COMPUTE_SPIRV.is_empty()
        && !SPRITE_QUAD_FRAGMENT_SPIRV.is_empty()
        && !SPRITE_OVER_FRAGMENT_SPIRV.is_empty()
);

/// The static 6-vertex unit quad (two triangles, no index buffer).
const QUAD_VERTICES: [[f32; 2]; 6] = [
    [0.0, 0.0],
    [1.0, 0.0],
    [1.0, 1.0],
    [0.0, 0.0],
    [1.0, 1.0],
    [0.0, 1.0],
];

/// Pipelines of the pass, one per blend/primitive family.
pub(crate) struct SpritePipelines {
    /// Exact shadow compute pass.
    pub(crate) shadow: ComputePipeline,
    /// SDF coverage + colour (`SRC_ALPHA, ONE_MINUS_SRC_ALPHA`).
    pub(crate) sdf: GraphicsPipeline,
    /// Plain textured quad (`SRC_ALPHA, ONE_MINUS_SRC_ALPHA`).
    pub(crate) quad: GraphicsPipeline,
    /// Fullscreen alpha-over of the `over` map layer.
    pub(crate) over: GraphicsPipeline,
}

/// Persistent resources and caches of the GPU sprite pass.
pub(crate) struct SpritePass {
    /// Shadow/SDF/quad/over pipelines.
    pub(crate) pipelines: SpritePipelines,
    /// The static 6-vertex unit quad.
    pub(crate) quad: Buffer,
    /// Per-frame instance buffer, grown on demand.
    pub(crate) instances: Option<Buffer>,
    /// Capacity of [`Self::instances`] in instances.
    pub(crate) instance_capacity: usize,
    /// Bounded index-map / shadow-mask cache.
    pub(crate) index: SpriteIndexCache,
    /// Bounded palette-LUT cache.
    pub(crate) luts: PaletteLutCache,
    /// The map-area render target (`under` + sprites + `over`).
    pub(crate) map: Option<FrameTexture>,
    /// Uploaded map overlay layer.
    pub(crate) over: Option<FrameTexture>,
}

impl SpritePass {
    /// Builds the pipelines, uploads the static quad and creates the caches.
    pub(crate) fn new(device: &Device) -> Result<Self, GpuPresentError> {
        let pipelines = sprite_pipelines(device)?;
        let quad = create_vertex_buffer(device, QUAD_VERTICES.len() * 8)?;
        let quad_bytes = quad_bytes();
        upload_buffer(device, &quad, &quad_bytes, false)?;

        Ok(Self {
            pipelines,
            quad,
            instances: None,
            instance_capacity: 0,
            index: SpriteIndexCache::new(),
            luts: PaletteLutCache::new(),
            map: None,
            over: None,
        })
    }
}

/// Bytes of the static unit quad.
fn quad_bytes() -> Vec<u8> {
    let mut bytes = Vec::with_capacity(QUAD_VERTICES.len() * 8);

    for vertex in QUAD_VERTICES {
        for value in vertex {
            bytes.extend_from_slice(&value.to_ne_bytes());
        }
    }

    bytes
}

/// Creates a vertex buffer of `size` bytes.
pub(crate) fn create_vertex_buffer(
    device: &Device,
    size: usize,
) -> Result<Buffer, GpuPresentError> {
    device
        .create_buffer()
        .with_usage(BufferUsageFlags::VERTEX)
        .with_size(size as u32)
        .build()
        .map_err(|error| GpuPresentError::new("vertex_buffer", error))
}

/// Uploads `bytes` into a GPU buffer in one own command buffer; `cycle` lets
/// SDL rename a buffer the previous frame may still be reading.
pub(crate) fn upload_buffer(
    device: &Device,
    buffer: &Buffer,
    bytes: &[u8],
    cycle: bool,
) -> Result<(), GpuPresentError> {
    if bytes.len() > buffer.len() as usize {
        return Err(GpuPresentError::new(
            "buffer_upload",
            "the vertex payload does not fit the buffer",
        ));
    }

    let transfer = device
        .create_transfer_buffer()
        .with_size(bytes.len() as u32)
        .with_usage(TransferBufferUsage::UPLOAD)
        .build()
        .map_err(|error| GpuPresentError::new("transfer_buffer", error))?;

    {
        let mut mapped = transfer.map::<u8>(device, false);
        mapped.mem_mut().copy_from_slice(bytes);
        mapped.unmap();
    }

    let command_buffer = device
        .acquire_command_buffer()
        .map_err(|error| GpuPresentError::new("command_buffer", error))?;
    let copy_pass = device
        .begin_copy_pass(&command_buffer)
        .map_err(|error| GpuPresentError::new("copy_pass", error))?;

    copy_pass.upload_to_gpu_buffer(
        TransferBufferLocation::new()
            .with_transfer_buffer(&transfer)
            .with_offset(0),
        BufferRegion::new()
            .with_buffer(buffer)
            .with_offset(0)
            .with_size(bytes.len() as u32),
        cycle,
    );
    device.end_copy_pass(copy_pass);
    command_buffer
        .submit()
        .map_err(|error| GpuPresentError::new("submit", error))?;

    Ok(())
}

/// Straight-alpha-over blend state (body and overlay composite).
pub(crate) fn over_blend() -> ColorTargetBlendState {
    ColorTargetBlendState::new()
        .with_enable_blend(true)
        .with_src_color_blendfactor(BlendFactor::SrcAlpha)
        .with_dst_color_blendfactor(BlendFactor::OneMinusSrcAlpha)
        .with_color_blend_op(BlendOp::Add)
        .with_src_alpha_blendfactor(BlendFactor::One)
        .with_dst_alpha_blendfactor(BlendFactor::OneMinusSrcAlpha)
        .with_alpha_blend_op(BlendOp::Add)
}

/// The exact shadow compute pipeline: 8x8 threads, one mask sampler, one
/// read-write map storage texture, one uniform block.
fn shadow_pipeline(device: &Device) -> Result<ComputePipeline, GpuPresentError> {
    device
        .create_compute_pipeline()
        .with_code(ShaderFormat::SPIRV, SPRITE_SHADOW_COMPUTE_SPIRV)
        .with_entrypoint(c"main")
        .with_samplers(1)
        .with_readwrite_storage_textures(1)
        .with_uniform_buffers(1)
        .with_thread_count(8, 8, 1)
        .build()
        .map_err(|error| GpuPresentError::new("shadow_compute_pipeline", error))
}

/// Builds the four pipelines of the pass.
fn sprite_pipelines(device: &Device) -> Result<SpritePipelines, GpuPresentError> {
    let vertex = device
        .create_shader()
        .with_code(
            ShaderFormat::SPIRV,
            SPRITE_VERTEX_SPIRV,
            ShaderStage::Vertex,
        )
        .with_uniform_buffers(1)
        .with_entrypoint(c"main")
        .build()
        .map_err(|error| GpuPresentError::new("vertex_shader", error))?;

    let shadow = shadow_pipeline(device)?;
    let sdf_fragment = fragment_shader(device, SDF_SPRITE_FRAGMENT_SPIRV, 3, 1)?;
    let quad_fragment = fragment_shader(device, SPRITE_QUAD_FRAGMENT_SPIRV, 2, 1)?;
    let over_fragment = fragment_shader(device, SPRITE_OVER_FRAGMENT_SPIRV, 1, 0)?;

    let sdf = instanced_pipeline(device, &vertex, &sdf_fragment, over_blend())?;
    let quad = instanced_pipeline(device, &vertex, &quad_fragment, over_blend())?;
    let over = fullscreen_over_pipeline(device, &over_fragment)?;

    drop(vertex);
    drop(sdf_fragment);
    drop(quad_fragment);
    drop(over_fragment);

    Ok(SpritePipelines {
        shadow,
        sdf,
        quad,
        over,
    })
}

/// One fragment shader with the declared sampler/uniform counts of its SPIR-V.
fn fragment_shader(
    device: &Device,
    spirv: &[u8],
    samplers: u32,
    uniform_buffers: u32,
) -> Result<sdl3::gpu::Shader, GpuPresentError> {
    device
        .create_shader()
        .with_code(ShaderFormat::SPIRV, spirv, ShaderStage::Fragment)
        .with_samplers(samplers)
        .with_uniform_buffers(uniform_buffers)
        .with_entrypoint(c"main")
        .build()
        .map_err(|error| GpuPresentError::new("fragment_shader", error))
}

/// One instanced pipeline: slot 0 the unit quad, slot 1 the 64-byte instances.
fn instanced_pipeline(
    device: &Device,
    vertex: &sdl3::gpu::Shader,
    fragment: &sdl3::gpu::Shader,
    blend: ColorTargetBlendState,
) -> Result<GraphicsPipeline, GpuPresentError> {
    let buffers = [
        VertexBufferDescription::new()
            .with_slot(0)
            .with_pitch(8)
            .with_input_rate(VertexInputRate::Vertex),
        // The instance rate is the input-rate field; `instance_step_rate` is
        // reserved by SDL and must stay 0 (SDL_gpu.c rejects any other value).
        VertexBufferDescription::new()
            .with_slot(1)
            .with_pitch(crate::gpu_sprites::SPRITE_INSTANCE_BYTES)
            .with_input_rate(VertexInputRate::Instance),
    ];
    let attributes = [
        VertexAttribute::new()
            .with_location(0)
            .with_buffer_slot(0)
            .with_format(VertexElementFormat::Float2)
            .with_offset(0),
        VertexAttribute::new()
            .with_location(1)
            .with_buffer_slot(1)
            .with_format(VertexElementFormat::Float4)
            .with_offset(0),
        VertexAttribute::new()
            .with_location(2)
            .with_buffer_slot(1)
            .with_format(VertexElementFormat::Float4)
            .with_offset(16),
        VertexAttribute::new()
            .with_location(3)
            .with_buffer_slot(1)
            .with_format(VertexElementFormat::Float4)
            .with_offset(32),
        VertexAttribute::new()
            .with_location(4)
            .with_buffer_slot(1)
            .with_format(VertexElementFormat::Float4)
            .with_offset(48),
    ];
    let targets = [ColorTargetDescription::new()
        .with_format(FRAME_FORMAT)
        .with_blend_state(blend)];

    device
        .create_graphics_pipeline()
        .with_primitive_type(PrimitiveType::TriangleList)
        .with_vertex_shader(vertex)
        .with_fragment_shader(fragment)
        .with_vertex_input_state(
            VertexInputState::new()
                .with_vertex_buffer_descriptions(&buffers)
                .with_vertex_attributes(&attributes),
        )
        .with_rasterizer_state(
            RasterizerState::new()
                .with_fill_mode(FillMode::Fill)
                .with_cull_mode(CullMode::None),
        )
        .with_target_info(
            GraphicsPipelineTargetInfo::new().with_color_target_descriptions(&targets),
        )
        .build()
        .map_err(|error| GpuPresentError::new("sprite_pipeline", error))
}

/// Fullscreen alpha-over pipeline of the map overlay layer.
fn fullscreen_over_pipeline(
    device: &Device,
    fragment: &sdl3::gpu::Shader,
) -> Result<GraphicsPipeline, GpuPresentError> {
    let vertex = device
        .create_shader()
        .with_code(ShaderFormat::SPIRV, FXAA_VERTEX_SPIRV, ShaderStage::Vertex)
        .with_entrypoint(c"main")
        .build()
        .map_err(|error| GpuPresentError::new("vertex_shader", error))?;
    let targets = [ColorTargetDescription::new()
        .with_format(FRAME_FORMAT)
        .with_blend_state(over_blend())];

    let pipeline = device
        .create_graphics_pipeline()
        .with_primitive_type(PrimitiveType::TriangleList)
        .with_vertex_shader(&vertex)
        .with_fragment_shader(fragment)
        .with_vertex_input_state(VertexInputState::new())
        .with_rasterizer_state(
            RasterizerState::new()
                .with_fill_mode(FillMode::Fill)
                .with_cull_mode(CullMode::None),
        )
        .with_target_info(
            GraphicsPipelineTargetInfo::new().with_color_target_descriptions(&targets),
        )
        .build()
        .map_err(|error| GpuPresentError::new("overlay_pipeline", error))?;
    drop(vertex);

    Ok(pipeline)
}
