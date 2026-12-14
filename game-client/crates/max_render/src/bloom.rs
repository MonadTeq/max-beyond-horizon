//! Pure part of the presentation glow (`docs/development/bloom-design.md`).
//!
//! The glow is a **presentation** effect of the output layer: the
//! `640·S × 480·S` frame is already finished when the chain starts, so nothing
//! here is part of the simulation, of the snapshot/CRC or of the golden 1:1
//! frame. This module holds the parts that must be right without a window, a
//! device or a driver:
//!
//! * [`BloomSettings`] — the effect state (switch, the base intensity/radius,
//!   the flash intensity/radius and the fuel intensity), its parsing and its
//!   `S = 1` rule;
//! * the **emissive sets** of the three classes — the factory lights
//!   ([`BLOOM_FIRE_RGB`], [`BLOOM_TEAL_RGB`]), the explosion/muzzle flashes
//!   ([`BLOOM_FLASH_COLORS`]) and the fuel strip ([`BLOOM_FUEL_COLORS`]) — and
//!   the exact colour tests ([`BloomSettings::is_emissive`],
//!   [`BloomSettings::is_flash`], [`BloomSettings::is_fuel`]). The constants are
//!   the mirror of `shaders/bloom_bright.frag`, so a shader and Rust cannot
//!   drift apart silently (`bloom_tests` locks both);
//! * the uniform blocks [`BlurParams`] / [`BrightParams`] /
//!   [`BloomCompositeParams`] (std140 layout) and the Gaussian parameters
//!   [`BloomSettings::sigma`] / [`BloomSettings::taps`] derived from the radius
//!   and `S`.
//!
//! # Classes and their chains
//!
//! Two quarter-resolution mask chains run: the **base** chain carries the
//! factory lights and, in its alpha channel, the coverage of the fuel strip
//! (the fuel halo is tinted by [`BLOOM_FUEL_RGB`], so the class needs no own
//! colour channel); the **flash** chain carries the explosions and the muzzle
//! flashes and is blurred with its own, larger radius (a flash is a much larger
//! source than a factory light). The base and fuel classes share one Gaussian
//! because both are small, static UI/sprite lights, while the flash chain can
//! be tuned independently.
//!
//! The masks live at a quarter of the frame
//! ([`BloomSettings::mask_size`]): a factory light is one logical pixel, i.e. a
//! `2×2` (`S = 2`) or `4×4` (`S = 4`) block of render pixels, and one quarter
//! texel covers `4×4` render pixels, so the quarter grid keeps it.
//!
//! # Why these colours
//!
//! `World::InitColorCycles` (`world.cpp:542-557`) rotates eleven ranges; the
//! building lights are the palette cycles 17–20 (teal — the power-station
//! windows) and 21–24 (orange — the lamp lights). Only the **bright** phase of
//! each range is emissive: the dark phases (`(72,56,36)`, `(40,60,72)`,
//! `(12,12,12)`) and the six grey smoke shades of 25–30 are excluded by
//! construction, and so is the shot flash of slot 31 (it does not occur in the
//! building frames at all).
//!
//! The flash and fuel colours were measured on the port's own frames (the
//! golden captures) and on the original sprite palettes, not guessed:
//!
//! | Class | Colour on screen | Where measured |
//! |---|---|---|
//! | flash | (252,252,144) pale yellow | the explosion core of `combat-tb-explosion*.png` (81 px) and the tank/artillery firing frames (1 522 px / 2 335 px) |
//! | flash | (252,252,0) yellow | the artillery firing frames (1 204 px) |
//! | flash | (252,168,0) orange | the tank firing frames (763 px), `HITEXPLD` (64 px) |
//! | flash | (252,68,0) red-orange | the tank firing frames (345 px) |
//! | fuel | (108,168,12) bright green | the `BARFUEL`/`VERTFUEL` strips (815 / 292 px) |
//! | fuel | (92,156,8) green | the same strips (505 / 203 px) |
//! | fuel | (128,184,24) light green | the same strips, the highlight stripe (104 / 43 px) |
//!
//! The white explosion core (`(252,252,252)`, `(240,220,208)`) is deliberately
//! **not** in the flash set: white is also the UI/text colour and would glow all
//! over the screen. The halo of the yellow/orange core still spreads over it.
//!
//! # Regions: the colour sets alone are not enough
//!
//! The runtime expands a 6-bit palette component in more than one way: unit
//! sprites use `component * 4` (the canonical palette value), the HD chrome and
//! the FLC portraits use `component * 4 + 3`, and `.WRL` terrain stretches
//! `component * 255 / 63`. The variants of one palette value differ by up to 3 —
//! exactly [`BLOOM_EPS_BYTES`] — so a UI asset that uses an emissive palette
//! slot lands inside the colour set however the tolerance is tuned. Measured on
//! the real session frame `build/cap-ingame-real-s2.png`:
//!
//! | Class | UI colour (runtime) | Where |
//! |---|---|---|
//! | flash | (255,255,147) = (252,252,144) + 3 | map-frame highlight at x 630..634 and the zoom-slider handle |
//! | fuel | (131,187,27) = (128,184,24) + 3 | green specks of the unit portrait (`CORNER_FLIC`) |
//! | factory teal | (23,99,135) = (20,96,132) + 3 | the same portrait |
//!
//! The colour test is therefore gated by **regions** ([`BloomRegions`], the
//! mirror of the `rect` lists of `shaders/bloom_bright.frag`): factory lights and
//! flashes only inside the map content rectangle ([`crate::layout::MAIN_MAP`]),
//! and the fuel strip only in the three `BARFUEL` rows, the `VERTFUEL` cargo bar
//! and the `SMBRFUEL` X-FER bar ([`crate::layout::ALLOC_FUEL_BARS`],
//! [`crate::layout::CARGO_BAR`], [`crate::layout::XFER_FUEL_BAR`]). The factory
//! lights are gated too (although `bloom-design.md` §2.5 says "fire as is"): a
//! live building light is only ever drawn in the map, while the portrait hit is
//! a UI animation.

use crate::buffer::PixelRect;
use crate::layout;
use crate::render_scale::{AaMode, RenderScale};

/// Colour of the bright phase of the orange lamp cycles 21–24.
pub const BLOOM_FIRE_RGB: [u8; 3] = [180, 100, 0];
/// Colour of the bright phase of the teal cycles 17–20 (power-station windows).
pub const BLOOM_TEAL_RGB: [u8; 3] = [20, 96, 132];

/// Pale-yellow flash of an explosion or a muzzle (measured, see the module docs).
pub const BLOOM_FLASH_YELLOW_RGB: [u8; 3] = [252, 252, 144];
/// Pure-yellow flash of the artillery/missile launcher muzzle.
pub const BLOOM_FLASH_LEMON_RGB: [u8; 3] = [252, 252, 0];
/// Orange flash of a muzzle and of the early explosion frames.
pub const BLOOM_FLASH_ORANGE_RGB: [u8; 3] = [252, 168, 0];
/// Red-orange rim of a muzzle flash.
pub const BLOOM_FLASH_RED_RGB: [u8; 3] = [252, 68, 0];

/// The flash emissive set, in the order the shader and the tests list it.
pub const BLOOM_FLASH_COLORS: [[u8; 3]; 4] = [
    BLOOM_FLASH_YELLOW_RGB,
    BLOOM_FLASH_LEMON_RGB,
    BLOOM_FLASH_ORANGE_RGB,
    BLOOM_FLASH_RED_RGB,
];

/// Representative green of the fuel strip — the tint of the fuel halo.
///
/// The strip itself is a small gradient of greens (measured above); one halo
/// colour is enough because the light source is always the same UI asset, and
/// the alternative — a whole colour channel per fuel shade — would cost
/// another mask chain for no visible difference.
pub const BLOOM_FUEL_RGB: [u8; 3] = [108, 168, 12];
/// Middle green shade of the fuel strip.
pub const BLOOM_FUEL_MID_RGB: [u8; 3] = [92, 156, 8];
/// Light-green highlight stripe of the fuel strip.
pub const BLOOM_FUEL_HIGHLIGHT_RGB: [u8; 3] = [128, 184, 24];

/// The fuel emissive set, in the order the shader and the tests list it.
pub const BLOOM_FUEL_COLORS: [[u8; 3]; 3] =
    [BLOOM_FUEL_RGB, BLOOM_FUEL_MID_RGB, BLOOM_FUEL_HIGHLIGHT_RGB];

/// Per-channel tolerance of the emissive tests, in 8-bit steps.
///
/// The mask is read from the **pre-anti-aliasing** frame, where every colour is
/// exactly the palette value (`6-bit × 4`), so the tolerance only absorbs a
/// one-step rounding difference; `3` keeps every other palette colour out of
/// the sets (the closest non-emissive pairs are tens of steps away).
pub const BLOOM_EPS_BYTES: u8 = 3;
/// [`BLOOM_EPS_BYTES`] in the normalised `0..1` space of the shader.
pub const BLOOM_EPS: f32 = BLOOM_EPS_BYTES as f32 / 255.0;

/// The `display.bloom` / `--bloom` token that turns the effect off.
pub const BLOOM_OFF: &str = "off";
/// The `display.bloom` / `--bloom` token that turns the effect on.
pub const BLOOM_ON: &str = "on";

/// Lowest accepted `bloom_intensity` (percent).
pub const BLOOM_INTENSITY_MIN: u8 = 0;
/// Highest accepted `bloom_intensity` (percent).
pub const BLOOM_INTENSITY_MAX: u8 = 100;
/// `bloom_intensity` of a launch that names none.
pub const DEFAULT_BLOOM_INTENSITY: u8 = 50;
/// Launch default of `display.bloom`: the effect is off (`bloom-design.md` §7.1,
/// owner decision 2026-12-10 — the post-processing passes are a backlog item and
/// stay off until they are reviewed separately).
pub const DEFAULT_BLOOM_ENABLED: bool = false;
/// Lowest accepted `bloom_radius`, in logical `640×480` pixels.
pub const BLOOM_RADIUS_MIN: u8 = 1;
/// Highest accepted `bloom_radius`, in logical `640×480` pixels.
pub const BLOOM_RADIUS_MAX: u8 = 4;
/// `bloom_radius` of a launch that names none.
pub const DEFAULT_BLOOM_RADIUS: u8 = 2;

/// `bloom_flash_intensity` of a launch that names none — an intensive flash.
pub const DEFAULT_BLOOM_FLASH_INTENSITY: u8 = 80;
/// `bloom_flash_radius` of a launch that names none — larger than the base 2.
pub const DEFAULT_BLOOM_FLASH_RADIUS: u8 = 3;
/// `bloom_fuel_intensity` of a launch that names none — a moderate glow.
pub const DEFAULT_BLOOM_FUEL_INTENSITY: u8 = 30;

/// The `Glow intensity` choices of the interactive GPU example, in order.
pub const BLOOM_INTENSITY_CHOICES: [u8; 4] = [25, 50, 75, 100];
/// The `Glow radius` choices of the interactive GPU example, in order.
pub const BLOOM_RADIUS_CHOICES: [u8; 4] = [1, 2, 3, 4];

/// Linear step of the quarter-resolution mask: one quarter texel.
pub const BLOOM_DOWNSCALE: u32 = 4;
/// Upper bound of the Gaussian taps (`2·ceil(3σ)+1` clamped).
///
/// `radius = 4` at `S = 4` is σ = 4, i.e. exactly 25 taps, so the clamp never
/// cuts a radius the settings accept, and the shader loop stays bounded.
pub const BLOOM_MAX_TAPS: u32 = 25;
/// Render passes of the chain: two bright passes, four blur passes (two axes
/// for each of the two mask chains) and the composite.
pub const BLOOM_PASSES: u32 = 7;

/// Mask chain selector of `shaders/bloom_bright.frag`: factory lights + fuel.
pub const BLOOM_MASK_FACTORY: i32 = 0;
/// Mask chain selector of `shaders/bloom_bright.frag`: explosion/muzzle flash.
pub const BLOOM_MASK_FLASH: i32 = 1;

/// Fuel-strip rectangles the mask may glow in: the three `BARFUEL` rows of the
/// allocation dialog, the `VERTFUEL` cargo bar and the `SMBRFUEL` X-FER bar
/// (see [`BloomRegions`]).
pub const BLOOM_FUEL_REGIONS: usize = 5;

/// Allowed regions of the emissive mask, in logical `640×480` pixels.
///
/// The colour sets are gated by these rectangles so that a UI asset which uses
/// an emissive palette slot outside its target zone never seeds the chain (see
/// the module docs): factory lights and flashes live only in the map content
/// rect, the fuel strip only in the allocation/cargo bars.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BloomRegions {
    /// The map content rectangle ([`crate::layout::MAIN_MAP`]): factory lights
    /// and explosion/muzzle flashes are only there.
    pub map: PixelRect,
    /// The fuel-strip bars, in [`BLOOM_FUEL_REGIONS`] order: the three
    /// `BARFUEL` rows of the allocation dialog, the cargo `VERTFUEL` bar and
    /// the X-FER `SMBRFUEL` bar.
    pub fuel: [PixelRect; BLOOM_FUEL_REGIONS],
}

impl BloomRegions {
    /// The documented regions of the game UI (`bloom-design.md` §2.5).
    pub const fn documented() -> Self {
        Self {
            map: layout::MAIN_MAP,
            fuel: [
                layout::ALLOC_FUEL_BARS[0],
                layout::ALLOC_FUEL_BARS[1],
                layout::ALLOC_FUEL_BARS[2],
                layout::CARGO_BAR,
                layout::XFER_FUEL_BAR,
            ],
        }
    }

    /// No region accepts a pixel: every mask is empty (test/inspector grid).
    pub const fn none() -> Self {
        Self {
            map: PixelRect::new(0, 0, 0, 0),
            fuel: [PixelRect::new(0, 0, 0, 0); BLOOM_FUEL_REGIONS],
        }
    }

    /// The documented regions with the two class groups enabled or disabled for
    /// one frame (`bloom-design.md` §2.6).
    ///
    /// The map classes (factory lights and flashes) are only trusted while the
    /// map content is visible without a UI overlay, and the fuel bars only while
    /// one of their dialogs is open; `false` empties that group, so its colour
    /// test can never become a mask seed.
    pub const fn for_frame(map: bool, fuel: bool) -> Self {
        let documented = Self::documented();

        Self {
            map: if map {
                documented.map
            } else {
                PixelRect::new(0, 0, 0, 0)
            },
            fuel: if fuel {
                documented.fuel
            } else {
                [PixelRect::new(0, 0, 0, 0); BLOOM_FUEL_REGIONS]
            },
        }
    }

    /// The point is inside the map content rect.
    pub const fn contains_map(self, x: i32, y: i32) -> bool {
        self.map.contains(x, y)
    }

    /// The point is inside one of the fuel-strip bars.
    pub fn contains_fuel(self, x: i32, y: i32) -> bool {
        self.fuel.iter().any(|rect| rect.contains(x, y))
    }
}

impl Default for BloomRegions {
    fn default() -> Self {
        Self::documented()
    }
}

/// The normalised `[x0, y0, x1, y1]` rect of the bright-pass uniform: the frame
/// is always `640·S × 480·S`, so logical `640×480` coordinates divide straight
/// through and the region is the same at every scale.
fn normalized_rect(rect: PixelRect) -> [f32; 4] {
    let width = layout::WINDOW_WIDTH as f32;
    let height = layout::WINDOW_HEIGHT as f32;

    [
        rect.ulx as f32 / width,
        rect.uly as f32 / height,
        rect.lrx() as f32 / width,
        rect.lry() as f32 / height,
    ]
}

/// Size of [`BlurParams`] in the std140 layout the shader declares.
pub const BLUR_PARAMS_BYTES: usize = 32;
/// Size of [`BrightParams`] in the std140 layout: `int × 4` + `vec4 × 6`.
pub const BRIGHT_PARAMS_BYTES: usize = 112;
/// Size of [`BloomCompositeParams`] in the std140 layout.
pub const BLOOM_COMPOSITE_PARAMS_BYTES: usize = 16;

/// Brightness gain of the additive halo.
///
/// A factory light is **one logical pixel** — after the quarter-resolution
/// downscale it is a fraction of a mask texel — and the normalised separable
/// Gaussian attenuates such a point source by `1/Σw` per axis: `≈0.16` at
/// σ = 1, `≈0.04` at σ = 2. Measured on the synthetic gate, the halo of a
/// single light without this gain reached **0.6/255** at `S = 2` — invisible
/// (`bloom-design.md` §3.2 asks for a visible soft halo). The gain restores it
/// to the light's own brightness (`≈14/255` per 25 % of the documented
/// intensity), while a large emissive area — the body-duplicate false positive
/// of §2.4 — is already at full mask amplitude and saturates: that is the
/// documented, owner-decided case, not a chain artefact.
pub const BLOOM_HALO_GAIN: f32 = 4.0;

/// Why a `--bloom` / `display.bloom` value was rejected
/// ([`BloomSettings::parse_flag`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum BloomFlagError {
    /// The flag is neither `off` nor `on`.
    InvalidFlag(String),
}

impl std::fmt::Display for BloomFlagError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::InvalidFlag(value) => {
                write!(f, "glow: expected \"off\" or \"on\", got \"{value}\"")
            }
        }
    }
}

impl std::error::Error for BloomFlagError {}

/// The presentation glow (`bloom-design.md`).
///
/// `enabled` is the switch, `intensity_percent`/`radius` the strength and size
/// of the base halo (factory lights and the fuel strip), and the flash/fuel
/// fields the per-class overrides:
///
/// * `flash_intensity_percent` / `flash_radius` — the explosion/muzzle halo,
///   which is intensive and larger than a factory light;
/// * `fuel_intensity_percent` — the modest green halo of the fuel strip, which
///   shares the base radius.
///
/// `radius`/`flash_radius` are lengths in **logical `640×480` pixels** — the
/// halo keeps one visual size at `S = 2` and `S = 4`, because the Gaussian
/// sigma is scaled by `S` before it is expressed in quarter texels
/// ([`Self::sigma`]).
///
/// The default is [`Self::off`] with the documented values ([`Self::off`]).
/// The launch default of the game is **off** ([`DEFAULT_BLOOM_ENABLED`]); `on`
/// is the explicit halo state, and `S = 1` forces `off`.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BloomSettings {
    /// The effect is on (`display.bloom = "on"`).
    pub enabled: bool,
    /// Base halo strength, percent (`display.bloom_intensity`, `0..=100`).
    pub intensity_percent: u8,
    /// Base halo radius in logical pixels (`display.bloom_radius`, `1..=4`).
    pub radius: u8,
    /// Flash halo strength, percent (`display.bloom_flash_intensity`, `0..=100`).
    pub flash_intensity_percent: u8,
    /// Flash halo radius in logical pixels (`display.bloom_flash_radius`, `1..=4`).
    pub flash_radius: u8,
    /// Fuel-strip halo strength, percent (`display.bloom_fuel_intensity`, `0..=100`).
    pub fuel_intensity_percent: u8,
}

impl Default for BloomSettings {
    fn default() -> Self {
        Self::off()
    }
}

impl BloomSettings {
    /// The documented defaults with the effect **off**: the frame stays
    /// byte-for-byte the current one (`bloom-design.md` §1, §7.1).
    pub const fn off() -> Self {
        Self {
            enabled: false,
            intensity_percent: DEFAULT_BLOOM_INTENSITY,
            radius: DEFAULT_BLOOM_RADIUS,
            flash_intensity_percent: DEFAULT_BLOOM_FLASH_INTENSITY,
            flash_radius: DEFAULT_BLOOM_FLASH_RADIUS,
            fuel_intensity_percent: DEFAULT_BLOOM_FUEL_INTENSITY,
        }
    }

    /// The effect on with an explicit base strength and radius; the per-class
    /// values are their documented defaults. `None` when a value is outside the
    /// documented range (a visible launch error, never a silent clamp).
    pub const fn on(intensity_percent: u8, radius: u8) -> Option<Self> {
        if intensity_percent > BLOOM_INTENSITY_MAX
            || radius < BLOOM_RADIUS_MIN
            || radius > BLOOM_RADIUS_MAX
        {
            return None;
        }

        Some(Self {
            enabled: true,
            intensity_percent,
            radius,
            flash_intensity_percent: DEFAULT_BLOOM_FLASH_INTENSITY,
            flash_radius: DEFAULT_BLOOM_FLASH_RADIUS,
            fuel_intensity_percent: DEFAULT_BLOOM_FUEL_INTENSITY,
        })
    }

    /// The same settings with another flash strength/radius; `None` outside the
    /// documented ranges.
    pub const fn with_flash(self, intensity_percent: u8, radius: u8) -> Option<Self> {
        if intensity_percent > BLOOM_INTENSITY_MAX
            || radius < BLOOM_RADIUS_MIN
            || radius > BLOOM_RADIUS_MAX
        {
            return None;
        }

        Some(Self {
            flash_intensity_percent: intensity_percent,
            flash_radius: radius,
            ..self
        })
    }

    /// The same settings with another fuel-strip strength; `None` outside
    /// `0..=100`.
    pub const fn with_fuel(self, intensity_percent: u8) -> Option<Self> {
        if intensity_percent > BLOOM_INTENSITY_MAX {
            return None;
        }

        Some(Self {
            fuel_intensity_percent: intensity_percent,
            ..self
        })
    }

    /// The effect is active: at least one class has a non-zero strength.
    pub const fn is_on(self) -> bool {
        self.enabled
            && (self.intensity_percent > 0
                || self.flash_intensity_percent > 0
                || self.fuel_intensity_percent > 0)
    }

    /// The effect is off (`bloom = off`, every strength zero, or `S = 1`).
    pub const fn is_off(self) -> bool {
        !self.is_on()
    }

    /// Strength of the base composite term: `percent / 100` × [`BLOOM_HALO_GAIN`].
    pub const fn intensity(self) -> f32 {
        self.intensity_percent as f32 / 100.0 * BLOOM_HALO_GAIN
    }

    /// Strength of the flash composite term.
    pub const fn flash_intensity(self) -> f32 {
        self.flash_intensity_percent as f32 / 100.0 * BLOOM_HALO_GAIN
    }

    /// Strength of the fuel-strip composite term.
    pub const fn fuel_intensity(self) -> f32 {
        self.fuel_intensity_percent as f32 / 100.0 * BLOOM_HALO_GAIN
    }

    /// Gaussian sigma of a `radius` at `scale`, in **quarter texels**.
    ///
    /// `σ = max(0.5, radius·S/4)`: the radius is a logical-pixel length, `·S`
    /// converts it to render pixels and `/4` to the quarter grid the blur runs
    /// on. A radius of 2 is σ = 1 at `S = 2` and σ = 2 at `S = 4`, i.e. the same
    /// halo in the window (`bloom-design.md` §3.2).
    pub fn sigma_of(radius: u8, scale: u32) -> f32 {
        let sigma = f32::from(radius) * scale as f32 / BLOOM_DOWNSCALE as f32;

        sigma.max(0.5)
    }

    /// Gaussian sigma of the base chain, in quarter texels.
    pub fn sigma(self, scale: u32) -> f32 {
        Self::sigma_of(self.radius, scale)
    }

    /// Gaussian sigma of the flash chain, in quarter texels.
    pub fn flash_sigma(self, scale: u32) -> f32 {
        Self::sigma_of(self.flash_radius, scale)
    }

    /// Taps of a separable Gaussian of `radius` at `scale`:
    /// `2·ceil(3σ)+1`, clamped to [`BLOOM_MAX_TAPS`].
    pub fn taps_of(radius: u8, scale: u32) -> u32 {
        let half = (3.0 * Self::sigma_of(radius, scale)).ceil().max(0.0) as u32;

        (half.saturating_mul(2).saturating_add(1)).clamp(1, BLOOM_MAX_TAPS)
    }

    /// Taps of the base chain.
    pub fn taps(self, scale: u32) -> u32 {
        Self::taps_of(self.radius, scale)
    }

    /// Taps of the flash chain.
    pub fn flash_taps(self, scale: u32) -> u32 {
        Self::taps_of(self.flash_radius, scale)
    }

    /// Number of source taps of the bright pass per quarter texel: a `2×2` grid
    /// (the emissive test of `shaders/bloom_bright.frag`).
    pub const BRIGHT_TAPS: u32 = 4;

    /// Offset of one bright-pass tap from the quarter-texel centre, in **source
    /// texels**.
    ///
    /// Half a source texel: the four taps then cover the four sub-cells of the
    /// quarter block, and a light block of `2×2` (`S = 2`) or `4×4` (`S = 4`)
    /// render pixels always covers exactly one of them. At a whole source texel
    /// the taps land on every second render pixel and half of the `S = 2` lights
    /// would fall between them.
    pub const BRIGHT_TAP_STEP: f32 = 0.5;

    /// Size of the quarter-resolution masks of a `frame` (`w/4 × h/4`).
    pub fn mask_size(frame: (u32, u32)) -> (u32, u32) {
        (
            (frame.0 / BLOOM_DOWNSCALE).max(1),
            (frame.1 / BLOOM_DOWNSCALE).max(1),
        )
    }

    /// Uniform block of a blur pass for a `frame` at `scale`, along `direction`.
    ///
    /// `direction` is `(1, 0)` for the horizontal pass and `(0, 1)` for the
    /// vertical one; `texel` is the UV step of one quarter texel.
    pub fn blur_params(self, frame: (u32, u32), scale: u32, direction: [f32; 2]) -> BlurParams {
        Self::blur_params_of(self.radius, frame, scale, direction)
    }

    /// Uniform block of a flash blur pass.
    pub fn flash_blur_params(
        self,
        frame: (u32, u32),
        scale: u32,
        direction: [f32; 2],
    ) -> BlurParams {
        Self::blur_params_of(self.flash_radius, frame, scale, direction)
    }

    fn blur_params_of(
        radius: u8,
        frame: (u32, u32),
        scale: u32,
        direction: [f32; 2],
    ) -> BlurParams {
        let texel = [
            BLOOM_DOWNSCALE as f32 / frame.0.max(1) as f32,
            BLOOM_DOWNSCALE as f32 / frame.1.max(1) as f32,
        ];

        BlurParams {
            texel,
            direction,
            sigma: Self::sigma_of(radius, scale),
            taps: Self::taps_of(radius, scale) as i32,
            // std140 rounds the block up to its `vec4` alignment: the last eight
            // bytes are padding, which keeps the Rust size equal to the shader's.
            padding: [0.0; 2],
        }
    }

    /// Uniform block of the bright pass for one mask chain.
    ///
    /// `regions` is the geometric gate of the colour test ([`BloomRegions`]);
    /// the rectangles are normalised to the frame, so the block is the same at
    /// `S = 2` and `S = 4`.
    pub fn bright_params(self, mode: i32, regions: &BloomRegions) -> BrightParams {
        let mut fuel = [[0.0_f32; 4]; BLOOM_FUEL_REGIONS];

        for (slot, rect) in fuel.iter_mut().zip(regions.fuel.iter()) {
            *slot = normalized_rect(*rect);
        }

        BrightParams {
            mode,
            map_rects: i32::from(!regions.map.is_empty()),
            fuel_rects: BLOOM_FUEL_REGIONS as i32,
            padding: 0,
            map: [normalized_rect(regions.map)],
            fuel,
        }
    }

    /// Uniform block of the composite pass: one strength per class.
    pub const fn composite_params(self) -> BloomCompositeParams {
        BloomCompositeParams {
            intensity: self.intensity(),
            flash_intensity: self.flash_intensity(),
            fuel_intensity: self.fuel_intensity(),
            padding: 0.0,
        }
    }

    /// The factory-light emissive test of the base bright pass, on 8-bit
    /// channels: `c ∈ {(180,100,0), (20,96,132)}` with a ±3 tolerance.
    ///
    /// This is the mirror of the factory branch of `shaders/bloom_bright.frag`;
    /// `bloom_tests` locks both the accepted colours and the rejected ones.
    pub fn is_emissive(rgb: [u8; 3]) -> bool {
        Self::close_to(rgb, BLOOM_FIRE_RGB) || Self::close_to(rgb, BLOOM_TEAL_RGB)
    }

    /// The explosion/muzzle flash test of the flash bright pass.
    pub fn is_flash(rgb: [u8; 3]) -> bool {
        BLOOM_FLASH_COLORS
            .iter()
            .any(|color| Self::close_to(rgb, *color))
    }

    /// The fuel-strip test of the base bright pass (alpha coverage).
    pub fn is_fuel(rgb: [u8; 3]) -> bool {
        BLOOM_FUEL_COLORS
            .iter()
            .any(|color| Self::close_to(rgb, *color))
    }

    /// The complete mask test of one tap: the colour of `mode` **and** the
    /// allowed region of that class at the logical frame point `(x, y)`.
    ///
    /// This is the mirror of the `main` loop of `shaders/bloom_bright.frag`:
    /// the shader tests the tap's normalised UV against the same rectangles.
    /// `mode` is [`BLOOM_MASK_FACTORY`] (factory lights in the map, fuel in the
    /// bars) or [`BLOOM_MASK_FLASH`] (flashes in the map).
    pub fn is_mask_hit(mode: i32, rgb: [u8; 3], x: i32, y: i32, regions: &BloomRegions) -> bool {
        let in_map = regions.contains_map(x, y);

        if mode == BLOOM_MASK_FLASH {
            in_map && Self::is_flash(rgb)
        } else {
            (in_map && Self::is_emissive(rgb))
                || (regions.contains_fuel(x, y) && Self::is_fuel(rgb))
        }
    }

    /// The per-channel ±[`BLOOM_EPS_BYTES`] comparison shared by the tests.
    fn close_to(rgb: [u8; 3], color: [u8; 3]) -> bool {
        rgb[0].abs_diff(color[0]) <= BLOOM_EPS_BYTES
            && rgb[1].abs_diff(color[1]) <= BLOOM_EPS_BYTES
            && rgb[2].abs_diff(color[2]) <= BLOOM_EPS_BYTES
    }

    /// Transient GPU targets of the chain for a `frame`: four quarter masks
    /// (two chains, ping-ponged) and the full-size composite.
    ///
    /// The AA targets are outside the `HdStats` quota by convention
    /// (`gpu-aa-design.md`), and so is this chain: the number is a diagnostic
    /// line (`bloom-design.md` §3.4).
    pub fn target_bytes(frame: (u32, u32)) -> usize {
        let mask = Self::mask_size(frame);

        let quarter = mask.0 as usize * mask.1 as usize * 4;
        let full = frame.0.max(1) as usize * frame.1.max(1) as usize * 4;

        quarter * 4 + full
    }

    /// The value of `display.bloom` / `--bloom`: `off` or `on`
    /// (case-insensitive).
    pub fn parse_flag(value: &str) -> Result<bool, BloomFlagError> {
        let value = value.trim();

        if value.eq_ignore_ascii_case(BLOOM_OFF) {
            return Ok(false);
        }

        if value.eq_ignore_ascii_case(BLOOM_ON) {
            return Ok(true);
        }

        Err(BloomFlagError::InvalidFlag(value.to_string()))
    }

    /// The same settings with another switch; the strengths and radii are
    /// kept, so the `Setup` dialog can toggle the effect without losing them.
    pub const fn with_enabled(self, enabled: bool) -> Self {
        Self { enabled, ..self }
    }

    /// The settings of a render scale: `S = 1` has no HD frame to glow and is
    /// forced off, exactly like the anti-aliasing mode (`bloom-design.md` §4.3).
    pub const fn for_scale(self, scale: RenderScale) -> Self {
        if scale.is_hd() {
            self
        } else {
            Self::off()
        }
    }

    /// Name of the effect for logs/diagnostics.
    pub const fn label(self) -> &'static str {
        if self.enabled {
            BLOOM_ON
        } else {
            BLOOM_OFF
        }
    }

    /// The glow is a GPU post pass: at `aa = Off` it still selects the GPU
    /// output path (`bloom-design.md` §3.1), the Canvas path stays the
    /// byte-for-byte path of `aa = Off` **and** `bloom = off`.
    pub const fn forces_gpu_path(self, aa: AaMode) -> bool {
        aa.is_on() || self.is_on()
    }
}

/// Uniform block of `shaders/bloom_bright.frag` (std140: 112 bytes).
///
/// `mode` selects the mask chain: [`BLOOM_MASK_FACTORY`] (factory lights in
/// RGB, fuel coverage in alpha) or [`BLOOM_MASK_FLASH`] (the flash colours).
/// The `map`/`fuel` lists are the region gate of the colour test; each rect is
/// `[x0, y0, x1, y1]` normalised to the frame (see [`BloomRegions`]).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BrightParams {
    /// Chain selector ([`BLOOM_MASK_FACTORY`] / [`BLOOM_MASK_FLASH`]).
    pub mode: i32,
    /// Number of valid `map` rectangles (0 or 1).
    pub map_rects: i32,
    /// Number of valid `fuel` rectangles (0..=[`BLOOM_FUEL_REGIONS`]).
    pub fuel_rects: i32,
    /// Padding to the 16-byte alignment of the first `vec4`.
    pub padding: i32,
    /// Map content rect: factory lights and flashes.
    pub map: [[f32; 4]; 1],
    /// Fuel-strip bars: the allocation rows, the cargo bar and the X-FER bar.
    pub fuel: [[f32; 4]; BLOOM_FUEL_REGIONS],
}

/// Uniform block of `shaders/bloom_blur.frag` (std140: 32 bytes).
///
/// `texel` is the UV step of one quarter texel, `direction` the pass axis,
/// `sigma` the Gaussian width in quarter texels and `taps` the odd tap count.
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BlurParams {
    /// `(4/frame_width, 4/frame_height)` — the step of one quarter texel.
    pub texel: [f32; 2],
    /// `(1, 0)` horizontal, `(0, 1)` vertical.
    pub direction: [f32; 2],
    /// Gaussian sigma in quarter texels ([`BloomSettings::sigma`]).
    pub sigma: f32,
    /// Odd tap count ([`BloomSettings::taps`]).
    pub taps: i32,
    /// Padding to the 32-byte std140 block size (bytes 24..32).
    pub padding: [f32; 2],
}

/// Uniform block of `shaders/bloom_composite.frag` (std140: 16 bytes).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct BloomCompositeParams {
    /// Strength of the base halo, `0..=1` after the gain.
    pub intensity: f32,
    /// Strength of the flash halo.
    pub flash_intensity: f32,
    /// Strength of the fuel-strip halo.
    pub fuel_intensity: f32,
    /// Padding to the 16-byte std140 block size.
    pub padding: f32,
}

impl Default for BloomCompositeParams {
    fn default() -> Self {
        BloomSettings::off().composite_params()
    }
}

#[cfg(test)]
#[path = "bloom_tests.rs"]
mod tests;
