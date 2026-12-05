#version 450

// Fullscreen triangle shared by the four passes of the factory-light glow
// (`max-brh-docs/development/bloom-design.md` §3.2).
//
// Identical in geometry to `fxaa.vert`/`smaa.vert`: the triangle comes from
// `gl_VertexIndex` alone, so no vertex buffer is bound and every glow pass is
// one `draw_primitives(3, 1, 0, 0)`.
//
// SDL3 GPU flips the Vulkan viewport (`SDL_gpu_vulkan.c`:
// `viewport.height = -viewport.h`) to match D3D12/Metal, so clip-space `y = +1`
// is the TOP of the target. `v_uv` follows the uploaded frame: `v = 0` is its
// top row, which keeps every pass orientation-preserving relative to the source
// texture (including the vertical blur, whose direction is a uniform).

layout(location = 0) out vec2 v_uv;

void main() {
    vec2 uv = vec2(float((gl_VertexIndex << 1) & 2), float(gl_VertexIndex & 2));

    v_uv = uv;
    // `y = +1` is the top of the render target on SDL3 GPU (viewport flip).
    gl_Position = vec4(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, 0.0, 1.0);
}
