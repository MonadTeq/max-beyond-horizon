#version 450
// Instanced SDF sprite vertex shader (docs/graphics/gpu-sprite-pass-design.md
// §4.1). A static 6-vertex unit quad (a_corner) plus one 64-byte SpriteInstance
// per draw. SDL3 GPU flips the Vulkan viewport, so `y = +1` is the top of the
// target (the same convention as fxaa.vert).

// Set 1 is the vertex-uniform set of the SDL3 GPU convention (set 0 is the
// vertex-sampler set); max_render pushes it with `push_vertex_uniform_data(0)`.
layout(set = 1, binding = 0) uniform SpriteFrame {
    vec4 frame;   // xy = map/frame size in pixels, zw = (0, 0)
    vec4 field;   // xy = SDF field size in source texels, zw = 0
    vec4 index;   // xy = index-map size in texels, zw = 0
} u_frame;

layout(location = 0) in vec2 a_corner;        // vertex rate: 0..1 unit quad corner
layout(location = 1) in vec4 i_rect;          // instance rate: x0, y0, x1, y1
layout(location = 2) in vec4 i_uv;            // instance rate: u0, v0, u1, v1
layout(location = 3) in vec4 i_mode;          // instance rate: color/edge/scale/k
layout(location = 4) in vec4 i_silhouette;    // instance rate: rgba

layout(location = 0) out vec2 v_uv;
layout(location = 1) out vec2 v_pixel;
layout(location = 2) out vec4 v_rect;
layout(location = 3) out flat vec4 v_mode;
layout(location = 4) out flat vec4 v_silhouette;

void main() {
    vec2 p = mix(i_rect.xy, i_rect.zw, a_corner);
    vec2 ndc = (p / u_frame.frame.xy) * 2.0 - 1.0;
    gl_Position = vec4(ndc.x, -ndc.y, 0.0, 1.0);   // viewport flip: y=+1 is the top
    v_uv = mix(i_uv.xy, i_uv.zw, a_corner);
    v_pixel = p;
    v_rect = i_rect;
    v_mode = i_mode;
    v_silhouette = i_silhouette;
}
