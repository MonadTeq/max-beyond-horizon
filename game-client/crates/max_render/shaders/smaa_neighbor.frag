#version 450

#extension GL_GOOGLE_include_directive : require

// SMAA pass 3 of 3 — neighborhood blending (`gpu-aa-design.md`, phase 2).
//
// Reads the frame (LINEAR sampler) and the blending weights of pass 2 and mixes
// each pixel with its chosen neighbour. A pixel without weights is copied
// verbatim, so flat areas — sprite interiors, tile fills, UI chrome — stay
// byte-identical to the source frame.
//
// Algorithm: `smaa.hlsl` (SMAA 1x, preset HIGH); see `SMAA_LICENSE.txt`.

#define SMAA_GLSL_4
#define SMAA_INCLUDE_VS 1
#define SMAA_INCLUDE_PS 1
#define SMAA_PRESET_HIGH

layout(set = 2, binding = 0) uniform sampler2D u_color;
layout(set = 2, binding = 1) uniform sampler2D u_weights;

layout(set = 3, binding = 0) uniform SmaaParams {
    // (1 / width, 1 / height, width, height) of the render frame.
    vec4 metrics;
} u_params;

#define SMAA_RT_METRICS u_params.metrics

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_color;

#include "smaa.hlsl"

void main() {
    vec4 offset;

    SMAANeighborhoodBlendingVS(v_uv, offset);
    o_color = SMAANeighborhoodBlendingPS(v_uv, offset, u_color, u_weights);
    // The blit only needs the colour; the alpha of the frame is opaque anyway
    // (`RgbaBuffer` fills it with 255), but pin it so no filter can fade it.
    o_color.a = 1.0;
}
