#version 450

#extension GL_GOOGLE_include_directive : require

// SMAA pass 1 of 3 — luma edge detection (`gpu-aa-design.md`, phase 2).
//
// The pass reads the finished `640·S × 480·S` frame with a POINT sampler (the
// algorithm compares exact texel lumas) and writes `(horizontal_edge,
// vertical_edge)` into the R/G channels of an RGBA8 target; the fragment is
// discarded when neither axis has an edge, so the cleared target stays 0 and the
// next pass can search it with bilinear taps.
//
// The algorithm, the presets and every helper come from the reference SMAA
// implementation (`smaa.hlsl`, SMAA 1x, preset HIGH), compiled through its
// GLSL 4 branch — see `shaders/README.md` and `SMAA_LICENSE.txt`.
//
// Resource layout follows the SDL3 GPU SPIR-V convention: `set 2` fragment
// samplers, `set 3` fragment uniform blocks, filled by
// `SDL_PushGPUFragmentUniformData(0, …)`.

#define SMAA_GLSL_4
#define SMAA_INCLUDE_VS 1
#define SMAA_INCLUDE_PS 1
#define SMAA_PRESET_HIGH

layout(set = 2, binding = 0) uniform sampler2D u_color;

layout(set = 3, binding = 0) uniform SmaaParams {
    // (1 / width, 1 / height, width, height) of the render frame.
    vec4 metrics;
} u_params;

// The reference shader expects the render-target metrics as a quad: the texel
// step in the first two components and the size in the last two.
#define SMAA_RT_METRICS u_params.metrics

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_edges;

#include "smaa.hlsl"

void main() {
    vec4 offset[3];

    SMAAEdgeDetectionVS(v_uv, offset);
    vec2 edges = SMAALumaEdgeDetectionPS(v_uv, offset, u_color);

    o_edges = vec4(edges, 0.0, 1.0);
}
