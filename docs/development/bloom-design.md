# Soft glow of the lights of running factories (bloom) — design

Version 0.1 (design by the Graphics Programmer · implementation by the
Developer) · 2026-12-05. Continues `gpu-aa-design.md` (the same output layer,
the same SDL3 GPU device) and `remaster-hd.md` §R7 (presentation only). This is
the **specification for the Developer**: the implementation follows this
document, the forks are in §7.

## Summary

| Question | Decision |
|---|---|
| Effect | A soft halo around the lights/windows of **switched-on** factories, around **explosion/shot flashes** and around the **green fuel bar**. |
| Mask | **Two chains.** Base: the color mask of cycles 17–24 (fire + teal), with the fuel bar coverage in alpha. Flashes: the exact measured colors of explosions/shots. Dark phases, smoke 25–30 and the white explosion core — never (§2.3). The color mask is additionally restricted by **regions** (§2.5): fire and flashes — the map content rect only, fuel — the fuel bars only; and by **per-frame classes** (§2.6): the map — only without a UI overlay, fuel — only in dialogs. |
| Mask source | From the **pre-AA frame** (exact palette colors); the glow is added **after AA**, before the blit (§3.1). |
| Pipeline | 2× brightpass at ¼ res → 2 separable Gaussians (a pair of passes per chain) → an additive composite with three intensities → the stock blit; 7 passes in total. |
| Formats | 4 quarter-res RGBA8 masks (two chains, ping-pong) + a full-size RGBA8 composite (§3.6). |
| Settings | `display.bloom` (`"off"/"on"`), `bloom_intensity` (0–100 %), `bloom_radius` (1–4), `bloom_flash_intensity` (0–100 %), `bloom_flash_radius` (1–4), `bloom_fuel_intensity` (0–100 %) + CLI + the `Setup` rows (base ones) (§4). |
| Modes | HD only (`S = 2/4`); `S = 1` forces off (golden 1:1 byte-for-byte). The bloom works with `aa = Off` too (it enables the GPU path itself). |
| Default | **off** (owner decision 2026-12-10: the post-processing passes are a backlog item and are not enabled by default; the shipped `settings.jsonc` keeps `display.bloom: "off"`). The documented values remain base 50 %/2 px, flashes 80 %/3 px, fuel 30 %; `S = 1` — off unconditionally. |
| Budget | the chain ≤ **0.5 ms** at `S = 4`: measured 0.175 ms on the defaults, 0.189 ms in the worst case (a 2.6× margin); the measurement — `gpu_aa --bench`, `profiling.md` §"Bloom bench". |
| VRAM | +5.9 MiB (`S = 2`) / +23.4 MiB (`S = 4`) of transient GPU targets outside the `HdStats` quota (the AA texture convention, §3.6). |

## 1. Goal and boundaries

**Goal.** In the original a switched-on factory (the frame `image_base + 1`)
blinks with point lights/windows — pixels of the cyclic slots of the system
palette (`units_manager.cpp:2945-2962`, `world.cpp:542-557`; the analysis is in
`docs/analysis/glow-clan-landing.md` §1.1). In HD (`S = 2/4`) these
lights are tiny blocks of `2×2`/`4×4` render pixels; the effect adds a **soft
glow** to them in the spirit of the remaster: a halo of the same color as the
light, blinking together with the phase of the palette cycle. By the owner
decision of 2026-12-05 **explosion/shot flashes** (an intense halo of a large
radius) and the **green fuel bar** in the mine allocation and at the fuel
trucks (a moderate halo) were added to it. The effect is **off by default**
since 2026-12-10 (backlog: the shader/AA/bloom layer is reviewed separately);
`display.bloom: "on"`, `--bloom on` or the `Setup` dialog still enables it.

**Boundaries (all — as with GPU AA, `gpu-aa-design.md` §"Key decisions"):**

1. **Presentation only.** The bloom is a chain of passes of the **output
   layer** (`GpuPresenter`), with a ready RGBA8 frame `640·S × 480·S` as the
   input. The simulation (`max_core`), `snapshot_bytes`/`state_digest`/CRC and
   the 1:1 golden sets do not change by a byte: the bloom is not part of
   `render_frame`/`render_frame_hd`.
2. **The HD path only.** `RenderScale::Hd2/Hd4`; at `S = 1` (PixelPerfect)
   `settings::resolve` forcibly switches the bloom off (exactly like the AA) —
   the frame `640×480` and the golden 1:1 byte-for-byte. The HD frame with
   `bloom = off` and `aa = Off` stays byte-for-byte the current one (the gate
   `the_hd_frame_is_the_current_hd_frame` keeps passing).
3. **GPU budget.** The cost of the chain is passes on the GPU, not on the CPU
   (the CPU frame `S` is the bottleneck of the remaster, `hd_frame_bench` does
   not change). The gates: the chain ≤ 0.5 ms (the fence measurement of
   `gpu_aa --bench`), the 200 fps limit of the main loop (`FrameLimiter`) sits
   after `present` and does not touch the bloom (§5.1).
4. **Not decided here:** the raw GPU backend after R7, the per-frame HD UI,
   the «honest» emissive layer from indices (fork B, §7.4).

## 2. The emissive mask

### 2.1 Palette semantics (facts from the oracle)

`World::InitColorCycles` (`world.cpp:542-557`, the port is
`max_render::palette::
COLOR_CYCLES`) rotates 11 ranges; the following belong to the lights of
buildings:

| Slots | Rate | On-screen colors `(channel/4)·4` | Role |
|---|---|---|---|
| 17–20 | 9 fps | (20,96,132) / (40,60,72) / (12,12,12) / (40,60,72) | dark teal/slate/black — the «light» of the power station |
| 21–24 | 6 fps | (180,100,0) / (72,56,36) / (12,12,12) / (72,56,36) | orange-brown **lights** |
| 25–30 | 2 fps | (12,12,12)…(84,80,80) — gray | **smoke** |
| 31 | 6 fps | (0, 4·step, 0), `step ∈ {63,31,15,7}` → 252/124/60/28 | shot flash (absent in the building frames) |

The facts (the measurement in `glow-clan-landing.md` §1.1): the frame
`image_base` (off) contains not a single pixel of these ranges; the frame `+1`
(on) contains them as points (at `POWERSTN` — 606 pixels in 17–20, at
`LIGHTPLT` — 181 in 21–24 and 696 in 25–30). Slot 31 **does not occur** in the
building frames (the table is there too: 0 everywhere). The mine beacons (13–16)
and the light-blue glow (9–12) are **not factory lights** and do not enter the
mask.

### 2.2 Mask options — the choice

| Option | Pros | Cons |
|---|---|---|
| (a) a brightness threshold (general bloom) | trivial | water, the light parts of the UI and the white explosion core glow — violates the requirement of a «meaningful emissive» |
| (b) a range color mask (an exact match with colors 17–31) | exact per the requirement | without a threshold the dark phases of the lights glow and (if the tolerance is wide) so do the duplicates of colors in the hull slots |
| (c) **a combination: exact colors + a threshold inside the class** | only the bright phase of a light/window, the measured flashes and the bright fuel bars glow; smoke and the dark phases are excluded | several classes of logic for 2 masks |

**Chosen: (c).** The «inside the range» threshold is implemented as **membership
in the exact bright-phase color**: of the lights (21–24) only (180,100,0) glows,
the dark phases (72,56,36)/(12,12,12) — not; the smoke grays (25–30) do not match
a single emissive color **by construction**; of the teals (17–20) only
(20,96,132) glows (the windows of the power station), the slate (40,60,72) — not.
The glow blinks together with the cycle — exactly the semantics of the original
(«blinking lights»).

Why not a rule based on channel ratios («warm/cold/green»), but an **exact color
match**: the mask is read from the pre-AA frame (§3.1), where the colors are
exactly the palette values (6-bit ×4, deterministically). An exact comparison
with a tolerance of ±3/255 rules out accidental matches: the `GREEN_1` water
(136,84,40), the `SNOW_1` water (76,124,160), the terrain greenery, the UI
bevels — none of them falls into the set (the measurements of the `.WRL`
palettes: `GREEN_1` 117/122 = (136,84,40), `SNOW_1` 96–116 — blue; §5.3). For
the fuel bar the same logic narrowed the set down to the three brightest greens:
the dark shades of the bar coincide with the hull of the green team.

### 2.3 Emissive sets (shader constants and the Rust mirrors)

Base (factory lights):

| Class | On-screen color | luma | In the mask |
|---|---|---|---|
| fire, bright phase 21–24 | **(180,100,0)** | 112 | **yes** |
| fire, dark phase | (72,56,36) | 58 | no |
| black pause 19/23/25 | (12,12,12) | 12 | no |
| teal, bright phase 17 | **(20,96,132)** | 77 | **yes** |
| slate 18/20 | (40,60,72) | 55 | no |
| smoke 25–30 | (12,12,12)…(84,80,80) | 12–84 | **no (the whole range)** |
| slot 31 (flash) | (0,252,0)/(0,124,0) | 148/73 | **no** — not used in the factory frames |

Flashes (a measurement over the port's frames and sprites):

| On-screen color | Measured where | In the mask |
|---|---|---|
| **(252,252,144)** pale yellow | the explosion core `combat-tb-explosion*.png` (81 px), the tank/artillery shot frames (1 522 / 2 335 px) | **yes** |
| **(252,252,0)** yellow | the artillery shot frames (1 204 px) | **yes** |
| **(252,168,0)** orange | the tank shot frames (763 px), `HITEXPLD` (64 px) | **yes** |
| **(252,68,0)** red-orange | the tank shot frames (345 px) | **yes** |
| (252,252,252)/(240,220,208) white/cream core | the explosion core | **no** — this is the same color as text/UI; the halo from the yellow rim covers the core anyway |
| beacons 13–16, glow 9–12 | (252,252,156)/(232,48,48)… | no (not flashes; 156 ≠ 144 is outside the tolerance) |

Fuel (a measurement over `BARFUEL`/`VERTFUEL`):

| On-screen color | Measured where | In the mask |
|---|---|---|
| **(108,168,12)** bright green | `BARFUEL`/`VERTFUEL` (815 / 292 px) | **yes** (and the halo color `BLOOM_FUEL`) |
| **(92,156,8)** green | the same bars (505 / 203 px) | **yes** |
| **(128,184,24)** light-green highlight | the same bars (104 / 43 px) | **yes** |
| (76,144,4)/(64,116,4)/(84,144,56) | the same bars, but they coincide with the hull of the green team/the panels | no |
| (56,80,32)/(40,64,24) | the dark hatching of the bar | no |

The resulting emissive tests (brightpass, before the downscale):

```text
chain 0 (base+fuel):      c ∈ {(180,100,0), (20,96,132)}  → RGB += c
                          c ∈ {(108,168,12), (92,156,8), (128,184,24)} → A += 1 (fuel coverage)
chain 1 (flashes):        c ∈ {(252,252,144), (252,252,0), (252,168,0), (252,68,0)} → RGB += c
±3 tolerance per channel
```

The constants — in the shader (`BLOOM_FIRE`, `BLOOM_TEAL`, `BLOOM_FLASH[]`,
`BLOOM_FUEL[]`, `BLOOM_EPS = 3.0/255.0`) and mirrored in the pure module
`max_render::bloom` (unit tests, §6). Two chains, not one: a flash has its own
radius (it is larger than a point light), while the base and the fuel share one
Gaussian — the fuel needs only its own intensity, so its coverage travels in the
alpha of the base mask, and the composite tints it with `BLOOM_FUEL` (§3.2). The
white explosion core and the dark shades of the bar are excluded deliberately; if
the owner wants «lights only, without the teal» — remove `BLOOM_TEAL` (§7.2).

### 2.4 Known false positives (not blockers, recorded visually)

1. **Duplicates of the hull slots.** In the `FRAMEPIC` palette the cyclic colors
   have exact duplicates among the hull ones: (180,100,0) = slot 249
   (`glow-clan-landing.md` §1.1). A hull texel of exactly this color will glow
   **statically** (without blinking). The art-bank tie-break fix
   (`glow-clan-landing.md` §1.3) keeps the hull indices in their slots, but the
   on-screen color of a duplicate is indistinguishable from fire — a color mask
   fundamentally cannot separate them. A measurement at implementation time: how
   many hull texels of `LIGHTPLT`/`LANDPLT`/`AIRPLT`/`POWERSTN` are exactly
   (180,100,0)/(20,96,132); if the glow of the hull is noticeable — an owner
   decision (§7.4: fork B or a narrowing of the mask).
2. **The white explosion core.** It is not in the set (it is the same color as
   text/UI), so only the yellow-orange rim glows, while the halo itself spreads
   over the core. Visually acceptable: the white core is as bright as possible
   anyway.
3. **The green team and the panels.** The three bright greens of the fuel bar do
   not coincide with the hull greens (verified by a unit test); single texels
   (92,156,8)/(128,184,24) occur on the hull of the green team and in the
   portrait, but after §2.5 the fuel mask is restricted to the bars
   `BARFUEL`/`VERTFUEL` — the hull and the portrait no longer glow
   (measurement: 108 px of the portrait, 0 seed).
4. **Unit darkening.** The fire of a damaged factory is darkened
   (`BrightnessLut`) and stops matching the emissive color — there is no glow.
   Semantically correct (a dim fire), recorded as behavior.
5. **Animation phases.** The flash mask matches only on the bright phase of the
   explosion frame; in the dark/smoke phases there is no halo — that is intended
   (the explosion «flares up»). `EXPLOSION_FRAME_STEPS` (§frames) does not
   affect the mask: it reads the colors of the frame.

### 2.5 Mask regions — why the color sets are not enough (decision 2026-12-05)

**A measurement on a real frame** (`build/cap-ingame-real-s2.png`, S = 2, a live
session; repeated at S = 1 `cap-ingame-real-s1.png`). The runtime expands the
6-bit palette component in more than one way: unit sprites — `c·4` (the canonical
value), the HD chrome and the FLC portraits — `c·4 + 3`, the `.WRL` terrain —
`c·255/63`. The variants of one palette value diverge by up to 3 — exactly
`BLOOM_EPS` — therefore a UI asset drawn with an emissive slot falls into the
color set at any tolerance:

| Class | UI color on the frame | Where | Pixels (S=2 / S=1) |
|---|---|---|---|
| flash | (255,255,147) = (252,252,144) + 3 | the highlight of the map frame x 630..634 and the zoom slider handle y 285 | 1 336 / 334 |
| fuel | (131,187,27) = (128,184,24) + 3 | the green highlights of the unit portrait (`CORNER_FLIC`) | 108 / 27 |
| fire/teal | (23,99,135) = (20,96,132) + 3 | the same portrait | 8 / 2 |

In total **1 452 px of UI** on the real frame S = 2 fell into the masks by color —
this is exactly the «glowing text/UI elements». It is impossible to exclude these
colors from the sets: they are the same palette slots as the targets (the flash
252,252,144 — the same color; the fuel 128,184,24 — the same color), the
difference is only the `+3` of the expansion, while narrowing `BLOOM_EPS` to 2
would break the target on another expansion path and does not cover `c·255/63`.

**The solution — regions** (`rect` lists in `BrightParams`, normalized to the
frame, so they are the same at S = 2/4):

| Class | Region | Constant |
|---|---|---|
| fire + teal | the map content rect `(180,18,448,448)` | `layout::MAIN_MAP` |
| flash | the same rect | `layout::MAIN_MAP` |
| fuel | 3 `BARFUEL` bars (174, 190/227/264, 240×30) + the cargo `VERTFUEL` (421,301,20×115) + the `SMBRFUEL` X-FER (293,249,223×16) | `layout::ALLOC_FUEL_BARS`, `layout::CARGO_BAR`, `layout::XFER_FUEL_BAR` |

The tap test: the color ∈ the set **and** the UV of the tap inside the
corresponding region (`bloom_bright.frag`, `BloomSettings::is_mask_hit`). Fire is
restricted to the map as well (although §2.4 said «as is»): the live fire of a
factory is drawn only in the map, while the teal pixel found by the measurement
is the portrait, i.e. UI. The bounds are half-open `[x0,x1)`, so the last pixel
of a region passes and the next one does not. The fuel region is exactly the
places of the bars; the halo around them (a consequence of the blur) remains
visible — this is the required glow of the bars. The correspondence «UI color →
region» is pinned by the test
`bloom_tests::the_mask_regions_keep_the_ui_out_and_the_targets_in` on the
measured coordinates and colors.

**The synthetic gate** (`gpu_aa`) is extended with UI decoys of the same colors
outside the regions: a chrome highlight (632,300), the green and teal highlights
of the portrait (60,360/380) — they must have no halo.

### 2.6 Per-frame classes: the map without a UI overlay, fuel only in dialogs

The `MAIN_MAP` region alone is insufficient: modal windows and information
overlays are drawn **over** the map and fall inside the rect. A scan of 201
golden frames (`qa/golden` + `sp-full`) with the same mask showed UI
colors inside `MAIN_MAP`:

| Frame | Color/class | px | What it is |
|---|---|---|---|
| `options`/`prefs` | (255,255,147) flash | 719 / 526 | yellow text/borders of the dialog |
| `mobilize` | (255,171,0)/(255,255,0) flash | 1 828 | golden captions of `CargoMenu` |
| `allocate` | (180,100,0) fire + flash | 901 + 819 | golden rows of `AllocMenu` |
| `sp-tb-turn1` | (255,255,0) flash | 1 611 | yellow number circles above the units |
| `panel-names`/`panel-scan`/`panel-survey` | (255,255,0) flash | 1 133 / 409 / 626 | names/grid/survey over the map |
| `clan` | (180,100,0) fire + (255,71,0) flash | 447 + 220 | the clan portrait |

Therefore the mask is additionally gated **by per-frame classes** (§2.6, decision
2026-12-05): before every `present` the application reports which classes may
glow at all. The color test and the region remain, but with the class switched
off the region is empty, and not a single UI pixel becomes a seed.

| UI state | fire+teal (map) | flash (map) | fuel |
|---|---|---|---|
| a clean session (no overlays) | **on** | **on** | off |
| `AllocMenu` / `TransferMenu` | off | off | **on** |
| `CargoMenu` (PreGame Mobilize) | off | off | **on** |
| `UnitMenu`, `Reports`, the chat, any information overlay of a panel (`SURVEY`/`STATUS`/`COLORS`/`HITS`/`AMMO`/`RANGE`/`SCAN`/`GRID`/`NAMES`/`LOCK`), `Help` | off | off | off |
| the other screens (menus, Setup, landing, story, credits, game over) | off | off | off |

The implementation is presentation only: `BloomRegions::for_frame(map, fuel)` (an
empty region of a switched-off class), `SdlWindow::set_bloom_regions`, the policy
`main.rs::bloom_regions_for` (the `Screen`/`App`/`Panels` state) is called before
every `present`, the device is not recreated. The compromise is deliberate: while
an information overlay is on in the map, the glow is suspended — the effect never
seeds from the UI. A live session frame with the bloom
(`build/cap-ingame-bloom-on-s2.png`, S = 2) against the pre-bloom one
(`build/cap-ingame-real-s2.png`): outside the map — **0 changed pixels** (the
frame, the zoom slider, the portrait, the HUD), in the map — only the
animation/route. The manual gate — an A/B on the real frame (§6):
`colour hits outside regions: 1452`, `seeds: 0/0/0`, `changed: 0`.

## 3. Pipeline

### 3.1 The place in `GpuPresenter` — the mask before AA, the glow after AA

The owner's requirement «after SMAA, before the blit» holds for the **visible
glow**; the mask itself is read from the **pre-AA frame** — this is the key
refinement of the design. The reason: the lights are blocks of `2×2` (`S = 2`) /
`4×4` (`S = 4`) render pixels; FXAA/SMAA blend all their texels with the
background, and the exact palette colors (the only reliable sign, §2.2) are
blurred below the threshold. The pre-AA frame is the uploaded `source`, the
colors in it are exactly the palette ones, so the exact comparison works with a
tolerance of ±3.

**The bloom is a separate post-pass with `aa = Off` too (the decision).** The
glow is composited **after** the AA and does not depend on the mode:
`aa = Off` + `bloom = on` is a legal pair, it enables the GPU path
(`SdlWindow::present` routes to `GpuPresenter`), and the AA pass simply does
not run. The rationale: the bloom is a lighting effect on top of the
antialiasing, not part of the AA chain; double filtering is ruled out (the blur
is already soft, the AA does not touch it); with `aa = Off` the user gets the
glow without antialiasing, exactly as requested by the settings.

The order of passes in one command buffer (an extension of the scheme in
`gpu-aa-design.md` §"Implementation (how it works)"):

```text
wait_and_acquire_swapchain_texture
  copy pass:  upload RgbaBuffer → source (R8G8B8A8_UNORM, SAMPLER)
  bloom on:   render: bright base   source ──4 point samples (fire+teal, alpha=fuel)──▶ baseA           (¼-res)
              render: bright flash  source ──4 point samples (flashes)──▶ flashA                      (¼-res)
              render: blur H        baseA  ──Gaussian, dir=(1,0)──▶ baseB                              (¼-res)
              render: blur V        baseB  ──Gaussian, dir=(0,1)──▶ baseA                              (¼-res, overwrite)
              render: blur H        flashA ──Gaussian, dir=(1,0)──▶ flashB                             (¼-res)
              render: blur V        flashB ──Gaussian, dir=(0,1)──▶ flashA                             (¼-res, overwrite)
  aa = Fxaa:  render: FXAA      source ──▶ target
  aa = Smaa:  render ×3: SMAA   source ──▶ edges ──▶ weights ──▶ target
  aa = Off:   (the AA output stays source)
  bloom on:   render: composite (aa output) + baseA·base + BLOOM_FUEL·baseA.a·fuel + flashA·flash
              ──▶ composite                                                                     (full size)
  blit:        composite | aa output → swapchain, content_rect, CLEAR, filter S
  submit
```

`bloom = off` (or all three intensities = 0) **does not execute any of these
passes** and creates no textures — the frame and the path are byte-for-byte the
current ones. The «same frame» cache (`last_upload`, `gpu_present.rs:620-637`)
extends to the whole chain: it is a deterministic function of the frame, and on a
match the upload, the AA and the bloom are skipped and the last final target is
blitted.

### 3.2 Passes and shaders

| # | Pass | Input → Output | Resolution | Format | Samplers | Uniform |
|---|---|---|---|---|---|---|
| B1 | bright base | `source` → `baseA` | frame/4 | RGBA8 | point, 4 taps | `BrightParams { mode = 0 }` |
| B1f | bright flash | `source` → `flashA` | frame/4 | RGBA8 | point, 4 taps | `BrightParams { mode = 1 }` |
| B2 | blur base (H) | `baseA` → `baseB` | frame/4 | RGBA8 | linear | `BlurParams` (base radius) |
| B3 | blur base (V) | `baseB` → `baseA` | frame/4 | RGBA8 | linear | `BlurParams` (base radius) |
| B2f | blur flash (H) | `flashA` → `flashB` | frame/4 | RGBA8 | linear | `BlurParams` (flash radius) |
| B3f | blur flash (V) | `flashB` → `flashA` | frame/4 | RGBA8 | linear | `BlurParams` (flash radius) |
| B4 | composite | the AA output + `baseA` + `flashA` → `composite` | frame | RGBA8 | point (frame) + 2×linear (masks) | `BloomCompositeParams` |

The common vertex shader — a fullscreen triangle `gl_VertexIndex` (the same
pattern as `smaa.vert`). Files: `shaders/bloom.vert`, `bloom_bright.frag`,
`bloom_blur.frag`, `bloom_composite.frag` (+ `*.spv`, `include_bytes!`;
`build.rs` already watches `shaders/*`).

- **B1/B1f (bright).** ¼ resolution = 4 point taps of the source per output
  texel (a half-texel offset is not needed — point taps on a 2×2 grid).
  Every tap passes the emissive test of its chain (§2.3) **and** the region test
  (§2.5): fire/teal and flashes — only inside `MAIN_MAP`, fuel — only
  inside the bars `BARFUEL`/`VERTFUEL`/`SMBRFUEL`. The output — **the sum of
  the colors of the passed taps / 4** (premultiplied coverage) and alpha: for the
  base — `fuel_taps / 4` (a class without its own color, the composite tints
  it with `BLOOM_FUEL`), for the flash — `taps / 4` (diagnostics). The sum, not
  an average over the number of hits: the coverage is already in the RGB, and the
  Gaussian weakens the halo exactly once; at the same time a mixed texel
  (fire + fuel) gives independent RGB and alpha contributions.
- **B2/B2f (blur).** One shader for all four passes, the direction is a uniform.
  Gaussian, the weights are computed in the shader: `w[i] = exp(−i²/(2σ²))`,
  normalized in place. `σ_quarter = max(0.5, radius·S/4)`,
  `taps = 2·ceil(3σ)+1` (clamp 25).
  The radius in **logical pixels of 640×480** — a halo of the same visual size
  at `S = 2` and `S = 4` (at `S = 2`, base radius 2 → σ = 1, 7 taps; at
  `S = 4`, radius 2 → σ = 2, 13 taps). The flash has its own radius: default 3 →
  σ = 1.5/11 taps at `S = 2`, σ = 3/19 at `S = 4`. A linear sampler over RGB and
  over A (the weight is blurred by the same kernel; the composite takes
  `rgb·intensity` and `BLOOM_FUEL·a·fuel_intensity` — there is no double
  counting, un-premultiplication is not needed).
- **B4 (composite).** A full-size fullscreen triangle:
  ```text
  out.rgb = clamp(frame.rgb
                  + base.rgb  · base_intensity
                  + BLOOM_FUEL · base.a · fuel_intensity
                  + flash.rgb · flash_intensity, 0, 1)
  ```
  The frame — a point sampler (the pixel art is not softened, guardrail 5 of
  `remaster-hd.md`), the masks — linear (the ¼→1 upscale is built into the
  sampling, there is no separate upscale pass). The upscale is bilinear over the
  already blurred mask — a smooth halo without aliasing.

Formats: the `FRAME_FORMAT` convention (`gpu_present.rs:111`) — everything is
RGBA8, the work happens in the same 8-bit non-linear space in which the frame is
drawn (as with the AA; there is no linearization — a stylized glow of a retro
effect).

Uniform blocks (std140): `BlurParams { vec2 texel; vec2 direction; float sigma;
int taps; }` — 32 B; `BrightParams { int mode; int map_count; int fuel_count;
int pad; vec4 map[1]; vec4 fuel[5]; }` — **112 B** (the regions of §2.5,
`[x0,y0,x1,y1]` are normalized to the frame, hence the same at `S = 2/4`);
`BloomCompositeParams { float intensity; float flash_intensity;
float fuel_intensity; }` — 16 B. The host computes `texel = 4/w, 4/h` (the step
of a ¼-res texture), `sigma`/`taps` — from the radius and `S`; the intensities —
`percent/100 · BLOOM_HALO_GAIN`. The emissive constants of B1 — in the GLSL
source and mirrored in `max_render::bloom` (a test lock that the shader and Rust
have not drifted apart, §6); the regions — `BloomRegions` in the same module (a
mirror of the shader's `rect` lists).

### 3.3 Why the downscale is exactly ¼

The owner's range ½–¼: **¼** is chosen, fixed. A light is 1 logical pixel:
at `S = 2` that is a `2×2` block = ½ of a ¼-res texel, at `S = 4` — `4×4` =
1 texel. The ¼ grid + the coverage over 4 taps keep such a source without
dropouts; the blur runs on 320×240 (`S = 2`) / 640×480 (`S = 4`) texels —
the cost is negligible, and the halo size is controlled by the radius in the same
way at both scales (§3.2). ½ would give a twice as expensive blur with no gain in
quality (the emissive is point-like anyway).

### 3.4 Textures, targets, VRAM

| Texture | Size | Format/usage | Bytes `S=2` | Bytes `S=4` |
|---|---|---|---|---|
| `baseA`, `baseB` | 320×240 / 640×480 | RGBA8, `COLOR_TARGET\|SAMPLER` | 2×307 KiB | 2×1.23 MiB |
| `flashA`, `flashB` | the same | RGBA8, `COLOR_TARGET\|SAMPLER` | 2×307 KiB | 2×1.23 MiB |
| `composite` | 1280×960 / 2560×1920 | RGBA8, `COLOR_TARGET\|SAMPLER` | 4.92 MiB | 19.66 MiB |
| **total** | | | **5.86 MiB** | **23.44 MiB** |

- All targets are created **lazily on the first bloom frame** (like the SMAA
  chain, `ensure_smaa`) and recreated when the frame size changes (the
  `ensure_textures` pattern). `bloom = off` creates none of them.
- The pair `baseB`/`flashB` reuses the destination of `baseA`/`flashA` in B3
  (ping-pong) — two extra quarter-res targets are not needed.
- The `HdStats` quota (`max_app::hd`, 105/420 MiB) counts **HD assets only**;
  the AA targets are already not in it (`gpu-aa-design.md` §"VRAM"), the bloom
  follows the same convention and is not added to the quota. For diagnostics — a
  log line with the sum of the bloom targets at creation (following the pattern
  of `hd_frame_bench`).
- The composite target is separate deliberately: writing the composite into
  `source`/`target` would mean a different blit source target per AA mode and
  would complicate the «same frame» cache; 4.9/19.7 MiB — an acceptable price for
  the invariant «the blit reads one final target» (§7.4 — a reuse optimization,
  if VRAM becomes the bottleneck).

### 3.5 Code layers (a table for the Developer)

| Layer | Module | What it does |
|---|---|---|
| pure | `max_render::bloom` | `BloomSettings { enabled, intensity_percent, radius, flash_intensity_percent, flash_radius, fuel_intensity_percent }`, the parsing of `"off"/"on"` and of the ranges, the emissive constants of fire/teal/flashes/fuel and `EPS=3`, `BrightParams`/`BlurParams`/`BloomCompositeParams` (std140), `sigma`/`taps`/`flash_sigma`/`flash_taps` — all unit-testable without a GPU |
| pure | `max_render::render_scale` | `AaMode` is not touched; the bloom is not part of `RenderScale` (an output parameter, like `aa`) |
| SDL | `max_render::gpu_present` | `GpuPresenter` stores `BloomSettings`; `BloomChain { bright, blur, composite }` + the 4 masks and the composite of §3.4; `present_frame` — the scheme of §3.1; `aa = Off` is no longer an error if the bloom is on (the error «Off is the Canvas path» moves into the routing) |
| SDL | `max_render::sdl_window` | the `bloom` field + `set_bloom` (release_backend on a change); `present()`: Canvas only with `aa == Off && bloom == off`, otherwise GPU; the fallback log line is extended with a quoted log line (RU) «…сглаживание/свечение переключено на off» |
| application | `max_app::main::WindowPresentation` | `set_bloom`, passing `video.bloom` into the window (next to `set_aa`, `main.rs:1394`) |
| application | `max_app::settings` | the keys `display.bloom`/`bloom_intensity`/`bloom_radius`/`bloom_flash_intensity`/`bloom_flash_radius`/`bloom_fuel_intensity`, the errors `UnsupportedBloom`/`BloomIntensity`/`BloomRadius`/`BloomFlash*`/`BloomFuelIntensity`, `resolve()`: CLI > jsonc > default (`off` since 2026-12-10), `S = 1` → `enabled = false` forcibly |
| application | `max_app::preferences` | `VideoChoice::bloom: BloomSettings` (Eq-safe: the percentages are integers), the rows `Glow:`/`Glow intensity:`/`Glow radius:` (the base ones; the flash/fuel — file/CLI only), inert at `S = 1` (§4.3) |

## 4. Settings

### 4.1 `settings.jsonc` (the `display` section, the style of the existing keys)

```jsonc
// Soft glow (bloom-design.md):
//   "bloom": "off" | "on" — the effect itself (default "off", owner decision
//     2026-12-10: the post-processing layer is a backlog item; "off" — the
//     frame is byte-for-byte);
//   "bloom_intensity": 0..100 (%) — the base halo intensity (default 50);
//   "bloom_radius": 1..4 — the base halo size in logical pixels of
//     640x480 (default 2);
//   "bloom_flash_intensity": 0..100 (%) — the explosion/shot halo intensity
//     (default 80 — more intense than the base);
//   "bloom_flash_radius": 1..4 — the explosion/shot halo size
//     (default 3 — larger than the base);
//   "bloom_fuel_intensity": 0..100 (%) — the intensity of the green halo of
//     the fuel bar (default 30 — moderate).
// Presentation only: the simulation, snapshot/CRC and the 1:1 golden do not depend.
// At S = 1 forcibly off (golden 1:1 byte-for-byte).
"bloom": "on",
"bloom_intensity": 50,
"bloom_radius": 2,
"bloom_flash_intensity": 80,
"bloom_flash_radius": 3,
"bloom_fuel_intensity": 30,
```

The parsing rules — as with `display.aa`: an unknown value/out of range
(intensity outside 0–100, radius outside 1–4) — a **visible startup error**, not
a silent default. The priority **CLI > jsonc > default**: `--bloom off|on`,
`--bloom-intensity N` (0–100), `--bloom-radius N` (1–4),
`--bloom-flash-intensity N`, `--bloom-flash-radius N`,
`--bloom-fuel-intensity N`.

### 4.2 `Setup → Graphics` (the rows of the main menu dialog)

After `Antialiasing`, before `GPU adapter` three rows are added
(`VideoRow::ALL` becomes six):

| Row | Cells | Action |
|---|---|---|
| `Glow:` | `Off` / `On` (2 cells) | `VideoChoice::with_bloom(...)` |
| `Glow intensity:` | `25%` / `50%` / `75%` / `100%` (4 cells) | the base intensity, in percent |
| `Glow radius:` | `1` / `2` / `3` / `4` (4 cells) | the base radius |

- The dialog edits the **base** values; the flash intensities/radius and the
  fuel intensity are available via `settings.jsonc`/CLI (three extra rows do
  not fit into the `SETUPPIC` block even at a step of 22 px).

- Like `Antialiasing`, the rows are **inert at `S = 1`** (`apply` → `None`,
  the selected target is pixel-perfect, the bloom is forcibly off).
- The choice lasts until exit and does not rewrite the file (the AA
  convention; only the `GPU adapter` row rewrites the file).
- **Layout.** The free `SETUPPIC` block — from `Player Name` (bottom 233) to
  the `Done/Cancel/?` row (y = 383), i.e. 150 px. Six rows with a step of 26 do
  not fit (156 px). The spec: `VIDEO_ROW_STEP` 26 → **22** (the bottom of the last
  row `250 + 5·22 + 14 = 374 < 383`), the hint block (two rows) is removed —
  the content of the hints is already in the comments of `settings.jsonc`. Update
  `preferences_tests` (the positions of the row rectangles) and check visually
  (the User, a frame of the Setup dialog).

### 4.3 Conflict resolution and S = 1

`settings::resolve` is extended symmetrically to the AA: every value —
`cli.or(file)`, the default `off` with base 50/2, flash 80/3 and fuel 30; if the
resulting `S = 1` — `BloomSettings::off()`. `VideoChoice::new_target` turns the
bloom off for pixel-perfect targets; `VideoChoice::with_aa`/`with_bloom` return
`None` at `S = 1`. The gate
`settings_tests::pixel_perfect_forces_antialiasing_off` gets an analogue
`pixel_perfect_forces_bloom_off`.

## 5. Risks and measurements

### 5.1 Cost by S and the budget

An estimate by the numbers of the AA bench (`gpu-aa-design.md` §"Performance",
RTX 3080 Ti: a full-size pass 0.045 ms `S=2` / 0.054 ms `S=4`) — the final
numbers will come from a measurement (§6, the gate ≤ 0.5 ms):

The measurement (`gpu_aa --bench`, RTX 3080 Ti, release, 20 frames/cell; the
full table — `profiling.md` §"Bloom bench"):

| Cell (`S = 4`) | Chain, ms | Of the 0.5 ms budget |
|---|---|---|
| the defaults (base 2/50 %, flash 3/80 %, fuel 30 %) | 0.175 | 35.1 % |
| base, the worst case (4/100 %) | **0.189** | **37.9 %** |
| flash/fuel, the worst case (4/100 %, 100 %) | 0.182 | 36.4 % |
| the defaults, `S = 2` | 0.061 | 12.1 % |

- **The gate: ≤ 0.5 ms at `S = 4`** is met with a margin of **2.6×** (the worst
  case 0.189 ms; the defaults — 0.175 ms). The measurement — a fence differential
  of bloom on/off, `gpu_aa --bench`, `profiling.md` §"Bloom bench". The mask
  regions (§2.5) added 64 B of the uniform block (`BrightParams` 16 → 112 B):
  +0.015 ms to the previous 0.160 ms, the budget is not affected.
- **200 fps**: the limiter (`FrameLimiter`) sits after `present` and does not
  touch the bloom; at the 200 fps limit the GPU executes 200 chains/s — `S = 4`:
  0.189 ms × 200 = 3.8 % of a second on the GPU. The CPU budget of the frame does
  not change (`hd_frame_bench` does not depend on the bloom, the bloom is GPU
  passes only).
- B4 executes only when the effect is really on; with `bloom = off` — zero passes
  and zero allocations (the byte-for-byte gate, §6).

### 5.2 VRAM

+5.86 MiB (`S = 2`) / +23.44 MiB (`S = 4`) of transient targets on the device
(the table in §3.4), outside the `HdStats` quota (the AA texture convention; the
105/420 MiB quota is not revised). CPU memory: only the uniform blocks and one
log line — the bloom makes no frame copies. The composite target (4.9/19.7 MiB)
— the main item; if needed, the reuse of `source`/`target` — fork D (§7.4).

### 5.3 Artifacts and false positives

| Risk | Assessment | Measure |
|---|---|---|
| Halos on text/UI | a measurement on the real frame: 1 452 px of UI (the frame highlight `(255,255,147)`, the portrait highlights `(131,187,27)`/`(23,99,135)`) fell into the color sets — these are the same palette slots at the `+3` runtime expansion (§2.5) | **the regions** (§2.5): UI outside the target gives not a single seed; the A/B gate `gpu_aa --ab` — 0 changed px outside the zones |
| Water glow | the water palettes `GREEN_1` (136,84,40), `SNOW_1` (76,124,160)… do not match the set (an exact comparison, not class rules) | a visual gate: water without glow |
| Smoke glow | the grays 25–30 match no emissive color by construction | the mask unit tests (§6) |
| Static glow of the hull duplicates (180,100,0 = slot 249) | §2.4; the scale — a measurement at implementation | A/B + an owner decision (§7.4) |
| An explosion/preview of exactly (180,100,0) | unlikely; the halo of a blinking explosion is visually acceptable | an A/B frame with an explosion |
| The white explosion core | not in the set (the color of text/UI); the yellow-orange rim glows, the halo spreads over the core | an A/B frame with an explosion |
| The green team hull / the portrait | single (92,156,8)/(128,184,24) outside the bars no longer glow: the fuel region — `BARFUEL`/`VERTFUEL`/`SMBRFUEL` only (§2.5) | a region unit test; the portrait measurement — 0 seed |
| Blinking between the cycle phases | deliberately: only the bright phase glows (the fire blinks in the original) | a visual gate: two phases of the 6-fps cycle give a different halo |
| The dark phases of the explosion | the flash mask matches only on the bright phase of the frame; in smoke/dark frames there is no halo | deliberately (the explosion flares up), §2.4 item 5 |
| `k < 1` (the adaptive downscale) | the composite at the frame resolution, the blit downscale is linear — the halo is averaged correctly | there is no regression of the existing path (the blit does not change) |
| Fallback degradation | no device/shader → Canvas, `aa→Off` and `bloom→Off` in one log line (the AA convention) | the AA fallback gate extends to the bloom |

## 6. Gates (DoD)

The automatic ones (`cargo nextest run -p max_render -p max_app
--no-default-features`, without a GPU/window):

| Gate | Where |
|---|---|
| `S = 1` forcibly switches the bloom off | `settings_tests::pixel_perfect_forces_bloom_off` |
| `bloom = off` / `aa = Off` — the current HD frame byte-for-byte (the GPU path does not enter) | the existing `hd_presentation::the_hd_frame_is_the_current_hd_frame` does not regress |
| snapshot/CRC do not depend on the bloom | `presentation_gate::bloom_does_not_change_the_snapshot_or_digest` (following the AA gate) |
| parsing: `"off"/"on"`, intensities 0–100, radii 1–4; foreign values — an error | `settings_tests::the_settings_file_carries_bloom_*`, `settings_tests::unsupported_display_bloom_values_are_rejected`, `main_tests::bloom_flags_*` |
| the file round-trip (all the bloom keys survive the `gpu_adapter` rewrite) | `settings_tests::the_bloom_keys_survive_the_gpu_adapter_rewrite` |
| the `Glow*` rows in `Setup` (cycle, click, inert at `S = 1`) | `preferences_tests::the_bloom_rows_*` |
| the emissive tests: fire/teal — yes; flashes (4 colors) — yes, the white core/UI — no; fuel (3 greens) — yes, the green team hull/the dark hatching — no; smoke (all 6 grays), the dark phases, the beacons 9–16, the water `GREEN_1`/`SNOW_1`, the green 31 — no | `bloom_tests::the_factory_set_*`, `the_flash_set_*`, `the_fuel_set_*`, `the_emissive_constants_*` |
| the regions: the measured UI colors outside the zones (the chrome highlight `(255,255,147)`, the portrait `(131,187,27)`/`(23,99,135)`) — **no**; the targets inside the zones (fire/teal/flashes in `MAIN_MAP`, the 3 bars `BARFUEL` + `VERTFUEL` + `SMBRFUEL`) — **yes**; the bounds are half-open; `BloomRegions::none()` — an empty mask | `bloom_tests::the_mask_regions_keep_the_ui_out_and_the_targets_in` |
| the per-frame classes: `for_frame(true,true)` = the documented regions, `(false,false)` = an empty mask, `(true,false)` — the map only, `(false,true)` — the fuel only | `bloom_tests::the_per_frame_class_gate_empties_only_its_group` |
| `BlurParams` = 32 B, `BrightParams` = 112 B (4 int + 6 vec4), `BloomCompositeParams` = 16 B; `sigma/taps` (the base and the flash) per the table of §3.2; the normalized regions = the layout constants | `bloom_tests::the_uniform_blocks_*`, `the_gaussian_*`, `the_composite_carries_the_three_intensities`, `layout_tests::fuel_strip_rects_*` |
| the `*.spv` are compiled in and not empty | a const assert following the LUT pattern (`gpu_present.rs:101`) |
| the choice survives the turn boundary (a single human and hot-seat) | `max_app/tests/turn_selection.rs` |
| `F1` centers/selects a spotted enemy and reports `Tagged unit out of range.` | `max_app/tests/f1_spotted_enemy.rs` |

The manual ones (a GPU is needed; `nextest` does not run them headless) — an
extension of `crates/max_render/examples/gpu_aa.rs`:

```sh
# interactively: F — Off/FXAA/SMAA, G — bloom on/off, I/R — intensity/radius
cargo run -p max_render --features sdl-from-source --example gpu_aa -- --frames 90
# a dump of the composite target (per-pixel Off vs bloom)
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- \
    --aa smaa --bloom on --dump bloom.ppm
# the chain cost at S=2 and S=4 (a fence differential of bloom on/off) — the gate ≤0.5 ms
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- \
    --bench --bloom on
# an A/B of the mask on a synthetic frame (the targets glow, the UI decoys — not)
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- --ab --scale 2
# an A/B on a REAL game frame (PNG → P6 PPM); 0 changed px outside the zones
cargo run -p max_render --features sdl-from-source --release --example gpu_aa -- \
    --ab --scale 2 --frame .tmp/cap-ingame-real-s2.ppm
```

`--ab` — the new manual gate: it counts `mask seeds` by class, the number of
color hits outside the regions (that is the UI that used to seed the chain), then
presents the frame with `bloom = off` and `bloom = on`, downloads both targets
and requires **0** changed pixels outside the target zones extended to support
the Gaussian (`ceil(3σ)` + a bilinear upscale), and **0** darkened pixels. The
measurement of 2026-12-05, S = 2, RTX 3080 Ti: the real frame — `colour hits
outside regions: 1452`, `seeds: 0/0/0`, `changed: 0`, `outside: 0`, `darker: 0`
→ PASS; the synthetic one — `seeds: 7232/8/12`, `changed: 16347`, `outside: 0`
→ PASS.

The synthetic frame of the example is extended with a «factory» **inside**
`MAIN_MAP`: blocks of `2×2`/`4×4` exactly (180,100,0) and (20,96,132) on a gray
background, flash blocks (252,252,144) and (252,168,0), fuel bar blocks
(108,168,12)/(92,156,8)/(128,184,24) — two in `CARGO_BAR`, one in
`XFER_FUEL_BAR`, gray blocks (smoke) and a large warm block (a hull duplicate) —
it is checked: a halo only at the emissive in its zones, flat areas byte-for-byte
with `off`, smoke/hull without a halo. The UI decoys of the same colors outside
the zones (the chrome highlight and the portrait highlights) get no halo.

**The visual gate (the User/the owner, the real in-game UI** — rule No. 8 of
AGENTS.md): A/B frames in a session with `LIGHTPLT`/`AIRPLT`/`POWERSTN` switched
on: (a) a halo at the lights/windows, blinking with the cycle (two phases of
6 fps); (b) a switched-off factory, smoke, water, text, panels — without glow;
(c) the intensity 25/50/100 and the radius 1/4 are readable; (d) `S = 2` and
`S = 4` are the same in halo size; (e) an explosion/shot gives an intense halo of
a large radius on the bright phase; (f) the fuel bar in the mine allocation and
at the fuel trucks glows green moderately. The acceptance — an owner decision.

## 7. Owner forks (the decisions are recorded here)

1. **The default `bloom = off`** — the owner decision of 2026-12-10 (the
   post-processing layer — bloom/AA/shaders — is reviewed as a separate backlog
   item). The implementation stays complete and is enabled explicitly
   (`display.bloom: "on"`, `--bloom on`, the `Setup` rows); the byte-for-byte
   gates are not affected: `S = 1` forcibly off, and the HD gate
   compares the frame with an explicit `bloom = off`.
2. **The composition of the emissive set**: fire (180,100,0) + teal (20,96,132) +
   flashes (4 colors) + fuel (3 greens) — the owner decision of 2026-12-05.
   «Lights only, without the teal» — remove `BLOOM_TEAL`; «the bright green
   only» — keep one `BLOOM_FUEL_RGB` in the set.
3. **The intensity/radius in the Setup dialog**: the base three rows — the
   owner's decision; for the flash/fuel — file/CLI (they do not fit into the
   `SETUPPIC` block).
4. **Fork B (not in this phase).** If the visual acceptance finds the static
   glow of the hull duplicates unacceptable: an honest emissive layer — marking
   the lights **by indices** at the sprite recolor stage (the CPU knows the texel
   index and the rotated palette), with a sparse list of light rectangles per
   frame (GPU quads into the mask). More expensive on the CPU and more invasive
   (render → presentation); the color mask remains at zero cost. The
   optimization of reusing `source`/`target` instead of the composite target is
   also deferred here, if the VRAM limits tighten.
5. **The selection focus at the end of the turn** — the owner decision of
   2026-12-05: the selection survives the turn boundary
   (`GameManager_GuiSwitchTeam`/`UpdatePanelButtons`, `turn_selection.rs`).
   **F1** — the owner decision of 2026-12-05: centers the camera on the last
   spotted enemy and selects it while it is visible (`f1_spotted_enemy.rs`,
   [Player-Controls](https://github.com/MonadTeq/max-beyond-horizon/wiki/Player-Controls) §5).

## 8. Shader regeneration

```sh
glslangValidator -V --target-env vulkan1.0 -o bloom.vert.spv bloom.vert
glslangValidator -V --target-env vulkan1.0 -o bloom_bright.frag.spv bloom_bright.frag
glslangValidator -V --target-env vulkan1.0 -o bloom_blur.frag.spv bloom_blur.frag
glslangValidator -V --target-env vulkan1.0 -o bloom_composite.frag.spv bloom_composite.frag
```

The `.spv` are committed (the build does not need a GLSL compiler); SPIR-V 1.0
(`words[1] == 0x00010000`), the resource order — the SDL3 GPU convention:
`set 2` — fragment samplers (B1/B1f and B2/B2f — 1, B4 — 3), `set 3` — the
uniform block (B1/B1f — `BrightParams`, B2/B2f — `BlurParams`, B4 —
`BloomCompositeParams`). The list of shaders and the emissive constants — in
`shaders/README.md` (update together with the implementation).

## 9. Reference summary

`max_render/src/{gpu_present,gpu_aa,render_scale,sdl_window}.rs`;
`max_app/src/{settings,preferences,hd,main,local,hud,ui}.rs`; the tests
`max_app/tests/{presentation_gate,hd_presentation,turn_selection,f1_spotted_enemy}.rs`,
`max_render/src/{gpu_aa_tests,bloom_tests}.rs`; the oracle
`origins/max-cpp-port/src/{world,units_manager,unitinfo,gfx,game_manager}.cpp`; the
factual material —
`docs/development/{remaster-hd,gpu-aa-design,profiling,adaptive-scale,
scaling-quality}.md`, `docs/analysis/glow-clan-landing.md` §1,
`docs/analysis/tape-factory-anims.md`.
