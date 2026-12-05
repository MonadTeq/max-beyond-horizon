#version 450

// Glow pass B4 — additive composite at the frame resolution
// (`max-brh-docs/development/bloom-design.md` §3.2).
//
// Reads the **anti-aliased** frame (`aa = Fxaa`/`Smaa` output, or the uploaded
// source at `aa = Off`) and the blurred quarter-resolution mask, and writes the
// final full-size target the blit reads:
//
//   out.rgb = clamp(frame.rgb + mask.rgb * intensity, 0, 1)
//
// `mask.rgb` is premultiplied by its coverage in the bright pass, so the halo of
// a light is attenuated by the Gaussian exactly once (see `bloom_bright.frag`);
// `mask.a` carries the coverage for diagnostics and is not multiplied again.
// `intensity` is `display.bloom_intensity` percent × the halo gain of
// `max_render::bloom` (`BLOOM_HALO_GAIN`), which compensates the blur's peak
// attenuation of a 1-logical-pixel light.
//
// The frame keeps a POINT sampler: the upscale to the window must not soften the
// pixel art (guardrail 5 of `remaster-hd.md`), and the glow is the only thing
// allowed to be soft. The mask is sampled LINEAR, which is also the upscale from
// a quarter of the frame to the whole frame: the halo is already blurred, so the
// bilinear tap only makes it continuous — no separate upsample pass exists.
//
// Both textures are RGBA8 in the same 8-bit non-linear space the game was drawn
// in (the chain does not linearise: this is a stylised retro glow, exactly like
// the anti-aliasing passes).

layout(set = 2, binding = 0) uniform sampler2D u_frame;
layout(set = 2, binding = 1) uniform sampler2D u_mask;

layout(set = 3, binding = 0) uniform BloomCompositeParams {
    // Halo strength: `display.bloom_intensity` / 100 × `BLOOM_HALO_GAIN`.
    float intensity;
} u_params;

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_color;

void main() {
    vec3 frame = texture(u_frame, v_uv).rgb;
    vec4 mask = texture(u_mask, v_uv);
    vec3 glow = mask.rgb * u_params.intensity;

    o_color = vec4(clamp(frame + glow, 0.0, 1.0), 1.0);
}
