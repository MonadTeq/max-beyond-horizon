#version 450
// Alpha-over composite of the map overlay layer (D7 of
// docs/graphics/gpu-sprite-pass-design.md): uploads the CPU-drawn `over` map
// layer (overlays, selection marks, modals clipped to the map area) on top of
// the under + sprite result. Uses the shared fullscreen vertex shader
// (fxaa.vert) and straight-alpha blending, so untouched pixels keep the sprite
// layer below.

layout(set = 2, binding = 0) uniform sampler2D u_over;

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_color;

void main() {
    o_color = texture(u_over, v_uv);
}
