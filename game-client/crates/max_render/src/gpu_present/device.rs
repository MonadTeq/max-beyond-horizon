//! The SPIR-V device of the presentation and its pipelines: the device
//! creation, the adapter probe and the fullscreen pipeline builders (the
//! embedded shader blobs themselves stay in the parent module).
//!
//! Split from `gpu_present` under HR-2.2; behaviour-neutral.

use super::*;

/// Creates the SPIR-V-only device on `adapter`.
pub(crate) fn create_device(adapter: GpuAdapterClass) -> Result<Device, GpuPresentError> {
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
pub(crate) fn probe_class(adapter: GpuAdapterClass) -> Result<Option<String>, GpuPresentError> {
    let device = create_device(adapter)?;
    let name = device_name(&device);
    drop(device);

    Ok(Some(name))
}

/// The Vulkan adapter name of a created device (`SDL_PROP_GPU_DEVICE_NAME_STRING`).
pub(crate) fn device_name(device: &Device) -> String {
    device
        .name()
        .filter(|name| !name.is_empty())
        .unwrap_or_else(|| "unknown Vulkan adapter".to_string())
}

/// The FXAA pipeline (one sampler, one uniform block).
pub(crate) fn fxaa_pipeline(device: &Device) -> Result<GraphicsPipeline, GpuPresentError> {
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
pub(crate) fn pass_pipeline(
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
pub(crate) fn bloom_pipeline(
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
