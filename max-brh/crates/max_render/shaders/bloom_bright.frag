#version 450

// Glow pass B1 — emissive mask + quarter-resolution downsample
// (`max-brh-docs/development/bloom-design.md` §2.3, §3.2).
//
// The mask is read from the **pre-anti-aliasing** frame: the uploaded source
// holds the exact palette colours (6-bit × 4), while FXAA/SMAA blend the 2×2
// (`S = 2`) / 4×4 (`S = 4`) block of a factory light with its background and
// push it out of any exact-colour test. The glow itself is composited after the
// anti-aliasing pass, so the visible halo is smooth and the mask stays exact.
//
// The pass runs at a quarter of the frame in both axes and writes four values
// per output texel:
//
//   rgb = mean colour of the emissive taps,
//   a   = hits / 4 (0..1, the "how much light is here" weight).
//
// Four taps on a 2×2 grid, offset by **half a source texel**: the quarter texel
// covers a 4×4 block of source pixels, its four sub-cells are 2×2 pixels each,
// and a light block is exactly one such sub-cell (2×2 at `S = 2`, 4×4 at
// `S = 4`). The taps land on pixel centres, so a 2-pixel light always covers
// exactly one tap (never a boundary, never a missed light). The mean (not the
// maximum) is deliberate: it is stable across the phases of the palette cycle
// instead of flickering between them.
//
// The output is **premultiplied**: `rgb = mean · coverage`, `a = coverage` with
// `coverage = hits / 4`. The composite adds `rgb` directly, so the Gaussian
// attenuates a light exactly once — multiplying a blurred `rgb` by a blurred
// `a` would attenuate it twice (measured: a 1-logical-pixel light reached
// 0.6/255 at `S = 2` instead of the visible halo of §3.2).
//
// Resource layout is the SDL3 GPU SPIR-V convention for graphics pipelines:
// set 0/1 = vertex stage, set 2/3 = fragment stage. This pass is a
// fragment-only threshold with no uniform block: the emissive set is a
// compile-time constant of the shader and is mirrored in `max_render::bloom`
// (`bloom_tests` locks both sides).

layout(set = 2, binding = 0) uniform sampler2D u_source;

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_mask;

// Emissive set of the factory lights (`bloom-design.md` §2.3): the bright phase
// of the orange lamp cycles 21-24 and of the teal cycles 17-20 (power-station
// windows). `BLOOM_EPS` is 3/255 — the mask reads exact palette values, so the
// tolerance only absorbs one rounding step; the dark phases, the six grey smoke
// shades of 25-30, the shot flash of slot 31 and the beacons are all further
// away than that.
const vec3 BLOOM_FIRE = vec3(180.0, 100.0, 0.0) / 255.0;
const vec3 BLOOM_TEAL = vec3(20.0, 96.0, 132.0) / 255.0;
const float BLOOM_EPS = 3.0 / 255.0;
// Half a source texel: the four taps of the 2×2 grid (see the header).
const float BLOOM_TAP_STEP = 0.5;

bool emissive(vec3 rgb) {
    return all(lessThanEqual(abs(rgb - BLOOM_FIRE), vec3(BLOOM_EPS)))
        || all(lessThanEqual(abs(rgb - BLOOM_TEAL), vec3(BLOOM_EPS)));
}

void main() {
    vec2 step_uv = BLOOM_TAP_STEP / vec2(textureSize(u_source, 0));
    vec3 sum = vec3(0.0);
    float hits = 0.0;

    // 2×2 taps around the quarter-texel centre: (-1,-1), (+1,-1), (-1,+1), (+1,+1).
    for (int i = 0; i < 4; ++i) {
        vec2 dir = vec2(float((i & 1) * 2 - 1), float(((i >> 1) & 1) * 2 - 1));
        vec3 rgb = texture(u_source, v_uv + dir * step_uv).rgb;

        if (emissive(rgb)) {
            sum += rgb;
            hits += 1.0;
        }
    }

    // Premultiplied colour (the coverage applied here, so the blur attenuates it
    // once) and the hit share in alpha.
    o_mask = vec4(hits > 0.0 ? (sum / hits) * (hits / 4.0) : vec3(0.0), hits / 4.0);
}
