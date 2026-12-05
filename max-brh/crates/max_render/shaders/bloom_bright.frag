#version 450

// Glow pass B1 — emissive mask + quarter-resolution downsample
// (`max-brh-docs/development/bloom-design.md` §2.3, §3.2).
//
// The pass runs twice per frame, once per mask chain; the uniform `mode`
// selects the chain:
//
//   mode 0 (factory): the factory-light colours go to RGB, the fuel-strip
//                     coverage goes to alpha (the fuel halo is tinted by
//                     `BLOOM_FUEL` at composite time, so the class needs no
//                     colour channel of its own);
//   mode 1 (flash):   the explosion/muzzle colours go to RGB, alpha carries
//                     their coverage for diagnostics.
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
//   rgb = sum of the matching tap colours / 4 (premultiplied coverage),
//   a   = fuel hits / 4 (mode 0) or all hits / 4 (mode 1).
//
// Four taps on a 2×2 grid, offset by **half a source texel**: the quarter texel
// covers a 4×4 block of source pixels, its four sub-cells are 2×2 pixels each,
// and a light block is exactly one such sub-cell (2×2 at `S = 2`, 4×4 at
// `S = 4`). The taps land on pixel centres, so a 2-pixel light always covers
// exactly one tap (never a boundary, never a missed light). The mean (not the
// maximum) is deliberate: it is stable across the phases of the palette cycle
// instead of flickering between them. Dividing the sum by 4 (rather than by
// the hit count) premultiplies the coverage, so the composite adds a tap's
// share of the colour directly and the Gaussian attenuates a light exactly
// once.
//
// Resource layout is the SDL3 GPU SPIR-V convention for graphics pipelines:
// set 0/1 = vertex stage, set 2/3 = fragment stage. The emissive sets are
// compile-time constants of the shader and are mirrored in `max_render::bloom`
// (`bloom_tests` locks both sides).

layout(set = 2, binding = 0) uniform sampler2D u_source;

layout(set = 3, binding = 0) uniform BrightParams {
    // 0 = factory lights + fuel strip, 1 = explosion/muzzle flash.
    int mode;
} u_params;

layout(location = 0) in vec2 v_uv;
layout(location = 0) out vec4 o_mask;

// Emissive set of the factory lights (`bloom-design.md` §2.3): the bright phase
// of the orange lamp cycles 21-24 and of the teal cycles 17-20 (power-station
// windows). The dark phases, the six grey smoke shades of 25-30 and the
// beacons are further away than the tolerance.
const vec3 BLOOM_FIRE = vec3(180.0, 100.0, 0.0) / 255.0;
const vec3 BLOOM_TEAL = vec3(20.0, 96.0, 132.0) / 255.0;

// Flash set (bloom-design.md §2.3): the measured pale-yellow, yellow, orange
// and red-orange of the explosion/muzzle frames. The white core is excluded —
// white is also the UI text colour.
const vec3 BLOOM_FLASH[4] = vec3[4](
    vec3(252.0, 252.0, 144.0) / 255.0,
    vec3(252.0, 252.0, 0.0) / 255.0,
    vec3(252.0, 168.0, 0.0) / 255.0,
    vec3(252.0, 68.0, 0.0) / 255.0
);

// Fuel strip (bloom-design.md §2.3): the measured bright greens of
// BARFUEL/VERTFUEL. The darker shading and the green-team body colours are
// deliberately not in the set.
const vec3 BLOOM_FUEL[3] = vec3[3](
    vec3(108.0, 168.0, 12.0) / 255.0,
    vec3(92.0, 156.0, 8.0) / 255.0,
    vec3(128.0, 184.0, 24.0) / 255.0
);

// 3/255: the mask reads exact palette values, so the tolerance only absorbs
// one rounding step.
const float BLOOM_EPS = 3.0 / 255.0;
// Half a source texel: the four taps of the 2×2 grid (see the header).
const float BLOOM_TAP_STEP = 0.5;

bool near(vec3 rgb, vec3 color) {
    return all(lessThanEqual(abs(rgb - color), vec3(BLOOM_EPS)));
}

bool factory(vec3 rgb) {
    return near(rgb, BLOOM_FIRE) || near(rgb, BLOOM_TEAL);
}

bool flash(vec3 rgb) {
    for (int i = 0; i < 4; ++i) {
        if (near(rgb, BLOOM_FLASH[i])) {
            return true;
        }
    }

    return false;
}

bool fuel(vec3 rgb) {
    for (int i = 0; i < 3; ++i) {
        if (near(rgb, BLOOM_FUEL[i])) {
            return true;
        }
    }

    return false;
}

void main() {
    vec2 step_uv = BLOOM_TAP_STEP / vec2(textureSize(u_source, 0));
    vec3 sum = vec3(0.0);
    float hits = 0.0;
    float fuel_hits = 0.0;
    bool flash_chain = (u_params.mode == 1);

    // 2×2 taps around the quarter-texel centre: (-1,-1), (+1,-1), (-1,+1), (+1,+1).
    for (int i = 0; i < 4; ++i) {
        vec2 dir = vec2(float((i & 1) * 2 - 1), float(((i >> 1) & 1) * 2 - 1));
        vec3 rgb = texture(u_source, v_uv + dir * step_uv).rgb;

        if (flash_chain) {
            if (flash(rgb)) {
                sum += rgb;
                hits += 1.0;
            }
        } else if (factory(rgb)) {
            sum += rgb;
            hits += 1.0;
        } else if (fuel(rgb)) {
            fuel_hits += 1.0;
        }
    }

    float coverage = hits / 4.0;
    // Premultiplied factory/flash colour: the sum already carries the coverage.
    vec3 color = sum / 4.0;
    // Mode 0: the fuel coverage the composite tints with `BLOOM_FUEL`; mode 1:
    // the flash coverage (diagnostics only).
    float alpha = flash_chain ? coverage : fuel_hits / 4.0;

    o_mask = vec4(color, alpha);
}
