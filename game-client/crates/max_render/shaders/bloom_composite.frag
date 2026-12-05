#version 450

// Glow pass B4 — additive composite at the frame resolution
// (`max-brh-docs/development/bloom-design.md` §3.2).
//
// Reads the **anti-aliased** frame (`aa = Fxaa`/`Smaa` output, or the uploaded
// source at `aa = Off`) and the two blurred quarter-resolution masks, and
// writes the final full-size target the blit reads:
//
//   out.rgb = clamp(frame.rgb
//                   + base.rgb * intensity
//                   + BLOOM_FUEL * base.a * fuel_intensity
//                   + flash.rgb * flash_intensity, 0, 1)
//
// `base.rgb` and `flash.rgb` are premultiplied by their coverage in the bright
// pass, so the halo of a light is attenuated by the Gaussian exactly once (see
// `bloom_bright.frag`). `base.a` is the fuel-strip coverage of the base chain:
// the fuel halo keeps the base Gaussian but gets its own strength and the
// measured green tint, which is why one RGBA mask is enough for two classes.
//
// The frame keeps a POINT sampler: the upscale to the window must not soften the
// pixel art (guardrail 5 of `remaster-hd.md`), and the glow is the only thing
// allowed to be soft. The masks are sampled LINEAR, which is also the upscale
// from a quarter of the frame to the whole frame: the halo is already blurred,
// so the bilinear tap only makes it continuous — no separate upsample pass
// exists.
//
// All textures are RGBA8 in the same 8-bit non-linear space the game was drawn
// in (the chain does not linearise: this is a stylised retro glow, exactly like
// the anti-aliasing passes).

layout(set = 2, binding = 0) uniform sampler2D u_frame;
layout(set = 2, binding = 1) uniform sampler2D u_base;
layout(set = 2, binding = 2) uniform sampler2D u_flash;

layout(set = 3, binding = 0) uniform BloomCompositeParams {
    // Base halo strength: `display.bloom_intensity` / 100 × `BLOOM_HALO_GAIN`.
    float intensity;
    // Flash halo strength: `display.bloom_flash_intensity` / 100 × the gain.
    float flash_intensity;
    // Fuel-strip halo strength: `display.bloom_fuel_intensity` / 100 × the gain.
    float fuel_intensity;
} u_params;

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_color;

// Tint of the fuel halo: the representative bright green of the measured strip
// (`BLOOM_FUEL_RGB` in `max_render::bloom`).
const vec3 BLOOM_FUEL = vec3(108.0, 168.0, 12.0) / 255.0;

void main() {
    vec3 frame = texture(u_frame, v_uv).rgb;
    vec4 base = texture(u_base, v_uv);
    vec4 flash = texture(u_flash, v_uv);
    vec3 glow = base.rgb * u_params.intensity
        + BLOOM_FUEL * base.a * u_params.fuel_intensity
        + flash.rgb * u_params.flash_intensity;

    o_color = vec4(clamp(frame + glow, 0.0, 1.0), 1.0);
}
