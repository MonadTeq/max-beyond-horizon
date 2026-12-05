#version 450

#extension GL_GOOGLE_include_directive : require

// SMAA pass 2 of 3 — blending weight calculation (`gpu-aa-design.md`, phase 2).
//
// Reads the edge texture (LINEAR sampler: the crossing taps at -0.25 texel rely
// on bilinear filtering), the area LUT (160×560 RG8, linear) and the search LUT
// (64×16 R8, point — the search length is a discrete texel lookup). Writes the
// four blending weights of the pixel: R/G = left/right (horizontal edge),
// B/A = top/bottom (vertical edge). The weights are plain 0..1 values in an
// RGBA8 target, as in the reference implementation.
//
// Algorithm and LUTs: `smaa.hlsl` (SMAA 1x, preset HIGH) and the official
// `AreaTex`/`SearchTex` data in `shaders/luts/` — see `SMAA_LICENSE.txt`.

#define SMAA_GLSL_4
#define SMAA_INCLUDE_VS 1
#define SMAA_INCLUDE_PS 1
#define SMAA_PRESET_HIGH

layout(set = 2, binding = 0) uniform sampler2D u_edges;
layout(set = 2, binding = 1) uniform sampler2D u_area;
layout(set = 2, binding = 2) uniform sampler2D u_search;

layout(set = 3, binding = 0) uniform SmaaParams {
    // (1 / width, 1 / height, width, height) of the render frame.
    vec4 metrics;
} u_params;

#define SMAA_RT_METRICS u_params.metrics

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_weights;

#include "smaa.hlsl"

void main() {
    vec2 pixcoord;
    vec4 offset[3];

    SMAABlendingWeightCalculationVS(v_uv, pixcoord, offset);
    // SMAA 1x has no temporal sub-pixel indices: the reference passes zero.
    o_weights = SMAABlendingWeightCalculationPS(
        v_uv, pixcoord, offset, u_edges, u_area, u_search, vec4(0.0));
}
