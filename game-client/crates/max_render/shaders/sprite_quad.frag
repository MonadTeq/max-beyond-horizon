#version 450
// Plain textured quad of the GPU sprite pass
// (docs/graphics/gpu-sprite-pass-design.md §4.3): class-B sprites and class-A
// frames without an SDF field. Samples the index map at the exact nearest
// texel, recolours it through the palette LUT and uses the coverage channel as
// alpha. A silhouette draw (mode.x == 0) uses the solid team colour instead.

layout(set = 2, binding = 0) uniform sampler2D u_index;  // RGBA8: R=index, A=coverage
layout(set = 2, binding = 1) uniform sampler2D u_lut;    // RGBA8 256x1 palette

layout(set = 3, binding = 0) uniform SpriteFrame {
    vec4 frame;
    vec4 field;
    vec4 index;   // xy = index-map size in texels
} u_frame;

layout(location = 0) in vec2 v_uv;
layout(location = 1) in vec2 v_pixel;
layout(location = 2) in vec4 v_rect;
layout(location = 3) in flat vec4 v_mode;    // x color, z index scale, w k
layout(location = 4) in flat vec4 v_silhouette;
layout(location = 0) out vec4 o_color;

const float COLOR_SILHOUETTE = 0.0;
const float COLOR_INDEX_LUT = 2.0;

vec2 nearest_index_texel() {
    // The integer formula of hd_source_texel: src = dest * 64 * scale / zoom.
    int zoom = max(int(max(v_mode.w, 1.0 / 64.0) * 64.0 + 0.5), 1);
    int scale = int(v_mode.z + 0.5);
    ivec2 local = ivec2(floor(v_pixel - v_rect.xy));
    return vec2(
        (local.x * 64 * scale) / zoom,
        (local.y * 64 * scale) / zoom
    );
}

void main() {
    vec2 src = nearest_index_texel();
    vec2 uv = (src + 0.5) / u_frame.index.xy;
    vec4 texel = texture(u_index, uv);
    float alpha = texel.a;

    if (v_mode.x == COLOR_SILHOUETTE) {
        o_color = vec4(v_silhouette.rgb, alpha * v_silhouette.a);
        return;
    }

    float idx = texel.r;
    vec3 color = texture(u_lut, vec2((idx * 255.0 + 0.5) / 256.0, 0.5)).rgb;
    o_color = vec4(color, alpha);
}
