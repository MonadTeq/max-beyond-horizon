#version 450
// Modulate shadow pass of the GPU sprite pass
// (docs/graphics/gpu-sprite-pass-design.md §4.3). The mask is the RGBA8
// index-map cache entry with the darkening level in R; the fragment outputs the
// darkening factor as RGB with alpha 1. The pipeline blends
// (ZERO, SRC_COLOR, Add) / (ZERO, ONE, Add), so the destination becomes
// dst *= factor — exactly `Rgba::darken(SHADOW_BRIGHTNESS_LEVEL)` mixed by the
// level. Sampling is the same nearest texel the body uses.

layout(set = 2, binding = 0) uniform sampler2D u_mask;

layout(set = 3, binding = 0) uniform SpriteFrame {
    vec4 frame;
    vec4 field;
    vec4 index;   // xy = mask size in texels
} u_frame;

layout(location = 0) in vec2 v_uv;
layout(location = 1) in vec2 v_pixel;
layout(location = 2) in vec4 v_rect;
layout(location = 3) in flat vec4 v_mode;    // z index scale, w k
layout(location = 4) in flat vec4 v_silhouette;
layout(location = 0) out vec4 o_color;

const float DARKEN = 5.0 * 32.0 / 224.0;

vec2 nearest_index_texel() {
    vec2 rel = v_pixel - v_rect.xy;
    float k = max(v_mode.w, 1.0 / 64.0);
    return floor(rel * v_mode.z / k);
}

void main() {
    vec2 src = nearest_index_texel();
    vec2 uv = (src + 0.5) / u_frame.index.xy;
    float level = texture(u_mask, uv).r;
    float factor = 1.0 - level * (1.0 - DARKEN);

    o_color = vec4(factor, factor, factor, 1.0);
}
