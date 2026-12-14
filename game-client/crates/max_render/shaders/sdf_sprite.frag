#version 450
// SDF sprite fragment shader (docs/graphics/sdf-pipeline-design.md G2).
// Reads a monochrome R8_UNORM signed-distance field (0.5 = contour), applies a
// hard threshold (integer zoom) or a smoothstep + fwidth band capped at one
// source texel (fractional zoom), and blends with the colour: a solid
// silhouette uniform, or a recolored colour texture (team/brightness/palette
// cycles arrive pre-recolored on the CPU). The `median()` hook below is the
// forward-compatible path for a future 3-channel MSDF field.

layout(set = 2, binding = 0) uniform sampler2D u_sdf;    // R8_UNORM distance, 0.5 = contour
layout(set = 2, binding = 1) uniform sampler2D u_color;  // recolored sprite texture (mode 1)

layout(set = 3, binding = 0) uniform SdfSpriteParams {
    vec4 silhouette;   // rgb = solid team colour; a = global alpha multiplier
    vec4 mode;         // x: colour source (0 silhouette, 1 colour texture)
                       // y: edge mode (0 hard, 1 smooth)
                       // z: edge threshold (0.5)
                       // w: spread in source pixels (8.0)
    vec4 width;        // x: max smoothing width in normalized units (0 = derive)
} u_params;

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_color;

const float COLOR_SILHOUETTE = 0.0;
const float COLOR_TEXTURE    = 1.0;
const float EDGE_HARD        = 0.0;
const float EDGE_SMOOTH      = 1.0;

// MSDF forward-compatibility: monochrome fields are the v1 contract, so this
// stays off; the future rgb8_snorm field reads `.rgb` and reconstructs the
// distance with `median()`. The uniform block already carries the shape-free
// threshold/spread/width knobs.
const bool SDF_MSDF_ENABLED = false;

// Classic MSDF median: the distance value that survives two of the three
// channels (used only when a field carries three independent channels).
float median(vec3 channels) {
    return max(min(channels.r, channels.g), min(max(channels.r, channels.g), channels.b));
}

float coverage() {
    vec3 channels = texture(u_sdf, v_uv).rgb;
    float sd = SDF_MSDF_ENABLED ? median(channels) : channels.r;   // 0.5 = contour

    if (u_params.mode.y == EDGE_HARD) {
        // Integer zoom: linear sampling at a texel centre returns the texel
        // value verbatim, so the hard threshold reproduces the binary
        // silhouette byte-for-byte.
        return step(u_params.mode.z, sd);
    }

    // Fractional zoom: a smoothstep band around the contour, at least one
    // field step wide and capped at one source texel (1 / (2 * spread) in
    // normalized units at spread 8).
    float w = max(fwidth(sd), 1.0 / 255.0);                 // >= one field step
    float cap = u_params.width.x > 0.0
        ? u_params.width.x
        : 1.0 / (2.0 * u_params.mode.w);                    // 1/16 at spread 8
    w = min(w, cap);
    return smoothstep(u_params.mode.z - 0.5 * w, u_params.mode.z + 0.5 * w, sd);
}

void main() {
    float alpha = coverage();

    if (u_params.mode.x == COLOR_TEXTURE) {
        o_color = vec4(texture(u_color, v_uv).rgb, alpha);
    } else {
        o_color = vec4(u_params.silhouette.rgb, alpha * u_params.silhouette.a);
    }
}
