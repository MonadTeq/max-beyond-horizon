#version 450

// Glow passes B2/B3 — separable Gaussian blur of the emissive mask
// (`max-brh-docs/development/bloom-design.md` §3.2).
//
// One shader runs both directions: the host records it twice, once with
// `direction = (1, 0)` (maskA -> maskB) and once with `(0, 1)` (maskB -> maskA).
// Both passes work on the quarter-resolution mask, which is what makes the chain
// cheap: 320×240 at `S = 2`, 640×480 at `S = 4`.
//
// Weights are computed in the shader — `w[i] = exp(-i² / (2σ²))` normalised in
// place — so the kernel follows `sigma`/`taps` without a constant table. The
// host derives them from the user's radius and the render scale
// (`BloomSettings::sigma` / `taps`): the radius is a length in logical 640×480
// pixels, `σ` is expressed in quarter texels, so the halo has one visual size at
// `S = 2` and `S = 4`.
//
// The sampler is LINEAR: the taps are fractional quarter-texel offsets and the
// blur is meant to be soft. RGB and alpha are filtered by the same kernel; the
// composite multiplies them, which is the intended weight-only-once product
// (`bloom-design.md` §3.2) — no un-premultiply is needed.

layout(set = 2, binding = 0) uniform sampler2D u_mask;

layout(set = 3, binding = 0) uniform BlurParams {
    // UV step of one quarter texel: (4 / frame_width, 4 / frame_height).
    vec2 texel;
    // Pass axis: (1, 0) horizontal, (0, 1) vertical.
    vec2 direction;
    // Gaussian sigma in quarter texels.
    float sigma;
    // Odd tap count (2·ceil(3σ)+1, at most 25).
    int taps;
} u_params;

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_mask;

void main() {
    int radius = (u_params.taps - 1) / 2;
    float inv_two_sigma_sq = 1.0 / (2.0 * u_params.sigma * u_params.sigma);
    vec2 axis = u_params.direction * u_params.texel;
    vec4 sum = vec4(0.0);
    float total = 0.0;

    for (int i = -radius; i <= radius; ++i) {
        // `i * i` as a float: the exponent must not be an integer expression.
        float weight = exp(-float(i * i) * inv_two_sigma_sq);
        sum += texture(u_mask, v_uv + axis * float(i)) * weight;
        total += weight;
    }

    // `total` is at least 1 (the centre tap), so the guard is only belt-and-braces.
    o_mask = sum / max(total, 1e-6);
}
