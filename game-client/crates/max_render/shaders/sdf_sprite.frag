#version 450
// Instanced SDF sprite fragment shader (docs/graphics/gpu-sprite-pass-design.md
// §4.2). Three colour sources: solid silhouette, the pre-recolored RGB
// compatibility mode, and the index map + 256x1 palette LUT (D3). Hard mode
// computes the exact nearest source texel with the D4 floor(rel / k) rule;
// smooth mode keeps the fwidth-bounded SDF band. The `median()` hook is the
// forward-compatible three-channel MSDF path.

layout(set = 2, binding = 0) uniform sampler2D u_sdf;    // R8_UNORM distance, 0.5 = contour
layout(set = 2, binding = 1) uniform sampler2D u_index;  // RGBA8: R=index, A=coverage
layout(set = 2, binding = 2) uniform sampler2D u_lut;    // RGBA8 256x1 palette

layout(set = 3, binding = 0) uniform SpriteFrame {
    vec4 frame;
    vec4 field;   // xy = SDF field size in source texels
    vec4 index;   // xy = index-map size in texels
} u_frame;

layout(location = 0) in vec2 v_uv;           // field UV rect (smooth path)
layout(location = 1) in vec2 v_pixel;        // destination pixel
layout(location = 2) in vec4 v_rect;         // destination rect
layout(location = 3) in flat vec4 v_mode;    // x color, y edge, z index scale, w k
layout(location = 4) in flat vec4 v_silhouette;
layout(location = 0) out vec4 o_color;

const float COLOR_SILHOUETTE = 0.0;
const float COLOR_TEXTURE = 1.0;
const float COLOR_INDEX_LUT = 2.0;
const float EDGE_HARD = 0.0;
const float EDGE_SMOOTH = 1.0;
const float CONTOUR = 0.5;
const float SPREAD = 8.0;

// MSDF forward-compatibility: monochrome fields are the v1 contract, so this
// stays off; a future rgb8_snorm field reads `.rgb` and reconstructs the
// distance with `median()`.
const bool SDF_MSDF_ENABLED = false;

// Classic MSDF median: the distance value that survives two of the three
// channels (used only when a field carries three independent channels).
float median(vec3 channels) {
    return max(min(channels.r, channels.g), min(max(channels.r, channels.g), channels.b));
}

float zoom() {
    return max(v_mode.w, 1.0 / 64.0) * 64.0;
}

// Destination pixel inside the instance rect. The fragment centre carries the
// +0.5 half-pixel; flooring it removes the half and yields the same integer
// `x` the CPU renderer uses.
ivec2 local_pixel() {
    return ivec2(floor(v_pixel - v_rect.xy));
}

// D4: the nearest source texel of a fragment, bit-identical to
// SpriteRenderer::source_coordinate: src = dest * 64 / zoom, in integer
// arithmetic (also exact at fractional zoom, where a float divide can flip a
// boundary texel).
ivec2 nearest_sdf_texel() {
    int zoom_value = int(zoom() + 0.5);
    return ivec2(
        (local_pixel().x * 64) / zoom_value,
        (local_pixel().y * 64) / zoom_value
    );
}

// Index maps are either the 1:1 source frame (scale 1) or the HD xS map
// (scale S): src = dest * 64 * scale / zoom, matching hd_source_texel.
ivec2 nearest_index_texel() {
    int zoom_value = int(zoom() + 0.5);
    int scale = int(v_mode.z + 0.5);
    return ivec2(
        (local_pixel().x * 64 * scale) / zoom_value,
        (local_pixel().y * 64 * scale) / zoom_value
    );
}

// Smooth-path field UV at this fragment: the CPU contract maps the pixel centre
// to source coordinate (pixel + 0.5) / (zoom / 64), then divides by the field
// size. `v_mode.w` is k = zoom / 64 (the same divisor D4 uses). The
// interpolated i_uv (texel-centred corners) is kept in the vertex contract but
// this exact form is what the sdfgen golden uses.
vec2 smooth_uv() {
    return (v_pixel - v_rect.xy) / (max(v_mode.w, 1.0 / 64.0) * u_frame.field.xy);
}

float sd_at(vec2 uv) {
    vec3 channels = texture(u_sdf, uv).rgb;
    return SDF_MSDF_ENABLED ? median(channels) : channels.r;   // 0.5 = contour
}

float coverage() {
    if (v_mode.y == EDGE_HARD) {
        ivec2 src = nearest_sdf_texel();
        vec2 uv = (vec2(src) + 0.5) / u_frame.field.xy;   // exact texel centre
        return step(CONTOUR, sd_at(uv));
    }

    // Fractional zoom: a smoothstep band around the contour, at least one
    // field step wide and capped at one source texel (1 / (2 * spread)).
    float sd = sd_at(smooth_uv());
    float w = max(fwidth(sd), 1.0 / 255.0);
    w = min(w, 1.0 / (2.0 * SPREAD));
    return smoothstep(CONTOUR - 0.5 * w, CONTOUR + 0.5 * w, sd);
}

vec3 color() {
    if (v_mode.x == COLOR_SILHOUETTE) {
        return v_silhouette.rgb;
    }

    ivec2 src = nearest_index_texel();
    vec2 uv = (vec2(src) + 0.5) / u_frame.index.xy;   // nearest, never filtered

    if (v_mode.x == COLOR_INDEX_LUT) {
        float idx = texture(u_index, uv).r;     // palette index
        return texture(u_lut, vec2((idx * 255.0 + 0.5) / 256.0, 0.5)).rgb;
    }

    return texture(u_index, uv).rgb;            // COLOR_TEXTURE: pre-recolored
}

void main() {
    float alpha = coverage();

    if (v_mode.x == COLOR_SILHOUETTE) {
        alpha *= v_silhouette.a;
    }

    o_color = vec4(color(), alpha);             // straight alpha over
}
