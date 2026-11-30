#version 450

// Fullscreen triangle shared by the three SMAA passes (phase 2 of
// `max-brh-docs/development/gpu-aa-design.md`).
//
// Identical in geometry to `fxaa.vert`: the triangle is derived from
// `gl_VertexIndex` only, so no vertex buffer is bound and every SMAA pass is one
// `draw_primitives(3, 1, 0, 0)`.
//
// SDL3 GPU flips the Vulkan viewport (`SDL_gpu_vulkan.c`:
// `viewport.height = -viewport.h`) to match D3D12/Metal, so clip-space `y = +1`
// is the TOP of the target. `v_uv` follows the uploaded frame: `v = 0` is its
// top row, which keeps every pass orientation-preserving relative to the source
// texture.

layout(location = 0) out vec2 v_uv;

void main() {
    vec2 uv = vec2(float((gl_VertexIndex << 1) & 2), float(gl_VertexIndex & 2));

    v_uv = uv;
    // `y = +1` is the top of the render target on SDL3 GPU (viewport flip).
    gl_Position = vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}
