#version 450
// SDF sprite vertex shader (docs/graphics/sdf-pipeline-design.md G2).
// A unit quad (a_corner in [0,1]^2) from a small vertex buffer; the CPU computes
// the destination rect and the field UV rect. SDL3 GPU flips the viewport, so
// `y = +1` is the top of the target (same convention as fxaa.vert).

layout(set = 0, binding = 0) uniform SpriteRect {
    vec4 frame;   // xy = frame size in pixels, zw = (0,0)
    vec4 pos;     // destination rect in frame pixels: x0,y0,x1,y1
    vec4 uv;      // field UV rect: u0,v0,u1,v1 (texel-centred by the caller)
} u_rect;

layout(location = 0) in vec2 a_corner;   // 0..1 unit quad corner
layout(location = 0) out vec2 v_uv;

void main() {
    vec2 p = mix(u_rect.pos.xy, u_rect.pos.zw, a_corner);
    vec2 ndc = (p / u_rect.frame.xy) * 2.0 - 1.0;
    gl_Position = vec4(ndc.x, 1.0 - ndc.y, 0.0, 1.0);   // viewport flip
    v_uv = mix(u_rect.uv.xy, u_rect.uv.zw, a_corner);
}
