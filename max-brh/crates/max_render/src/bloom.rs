//! Pure part of the factory-light glow of the presentation layer
//! (`max-brh-docs/development/bloom-design.md`).
//!
//! The glow is a **presentation** effect of the output layer: the
//! `640·S × 480·S` frame is already finished when the chain starts, so nothing
//! here is part of the simulation, of the snapshot/CRC or of the golden 1:1
//! frame. This module holds the parts that must be right without a window, a
//! device or a driver:
//!
//! * [`BloomSettings`] — the effect state (`off`/`on`, intensity in percent,
//!   radius in logical pixels), its parsing and its `S = 1` rule;
//! * the **emissive set** ([`BLOOM_FIRE_RGB`], [`BLOOM_TEAL_RGB`]) and the exact
//!   colour test [`BloomSettings::is_emissive`] — the mirror of the constants in
//!   `shaders/bloom_bright.frag`, so a shader and Rust cannot drift apart
//!   silently (`bloom_tests` locks both);
//! * the uniform blocks [`BlurParams`] / [`BloomCompositeParams`] (std140
//!   layout) and the Gaussian parameters [`BloomSettings::sigma`] /
//!   [`BloomSettings::taps`] derived from the radius and `S`.
//!
//! The masks live at a quarter of the frame
//! ([`BloomSettings::mask_size`]): a factory light is one logical pixel, i.e. a
//! `2×2` (`S = 2`) or `4×4` (`S = 4`) block of render pixels, and one quarter
//! texel covers `4×4` render pixels, so the quarter grid keeps it.
//!
//! # Why only two colours
//!
//! `World::InitColorCycles` (`world.cpp:542-557`) rotates eleven ranges; the
//! building lights are the palette cycles 17–20 (teal — the power-station
//! windows) and 21–24 (orange — the lamp lights). Only the **bright** phase of
//! each range is emissive: the dark phases (`(72,56,36)`, `(40,60,72)`,
//! `(12,12,12)`) and the six grey smoke shades of 25–30 are excluded by
//! construction, and so is the shot flash of slot 31 (it does not occur in the
//! building frames at all). The mask therefore blinks with the palette cycle —
//! exactly the behaviour of the original lights
//! (`max-brh-docs/analysis/glow-clan-landing.md` §1.1).

use crate::render_scale::{AaMode, RenderScale};

/// Colour of the bright phase of the orange lamp cycles 21–24.
pub const BLOOM_FIRE_RGB: [u8; 3] = [180, 100, 0];
/// Colour of the bright phase of the teal cycles 17–20 (power-station windows).
pub const BLOOM_TEAL_RGB: [u8; 3] = [20, 96, 132];

/// Per-channel tolerance of the emissive test, in 8-bit steps.
///
/// The mask is read from the **pre-anti-aliasing** frame, where every colour is
/// exactly the palette value (`6-bit × 4`), so the tolerance only absorbs a
/// one-step rounding difference; `3` keeps every other palette colour out of
/// the set (the closest non-emissive pairs are tens of steps away).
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
/// Lowest accepted `bloom_radius`, in logical `640×480` pixels.
pub const BLOOM_RADIUS_MIN: u8 = 1;
/// Highest accepted `bloom_radius`, in logical `640×480` pixels.
pub const BLOOM_RADIUS_MAX: u8 = 4;
/// `bloom_radius` of a launch that names none.
pub const DEFAULT_BLOOM_RADIUS: u8 = 2;

/// The `Glow intensity` cells of the `Setup` dialog, in dialog order.
pub const BLOOM_INTENSITY_CHOICES: [u8; 4] = [25, 50, 75, 100];
/// The `Glow radius` cells of the `Setup` dialog, in dialog order.
pub const BLOOM_RADIUS_CHOICES: [u8; 4] = [1, 2, 3, 4];

/// Linear step of the quarter-resolution mask: one quarter texel.
pub const BLOOM_DOWNSCALE: u32 = 4;
/// Upper bound of the Gaussian taps (`2·ceil(3σ)+1` clamped).
///
/// `radius = 4` at `S = 4` is σ = 4, i.e. exactly 25 taps, so the clamp never
/// cuts a radius the settings accept, and the shader loop stays bounded.
pub const BLOOM_MAX_TAPS: u32 = 25;
/// Render passes of the chain (bright, blur H, blur V, composite).
pub const BLOOM_PASSES: u32 = 4;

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

/// Size of [`BlurParams`] in the std140 layout the shader declares.
pub const BLUR_PARAMS_BYTES: usize = 32;
/// Size of [`BloomCompositeParams`] in the std140 layout.
pub const BLOOM_COMPOSITE_PARAMS_BYTES: usize = 16;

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

/// The factory-light glow of the presentation (`bloom-design.md`).
///
/// `enabled` is the switch, `intensity_percent` the strength of the halo
/// (`0..=100`) and `radius` its size in **logical `640×480` pixels** — the halo
/// keeps one visual size at `S = 2` and `S = 4`, because the Gaussian sigma is
/// scaled by `S` before it is expressed in quarter texels
/// ([`Self::sigma`]).
///
/// The default is [`Self::off`] with the documented 50 % / 2 px: the launch
/// default of the setting is `off`, so the byte-for-byte gates are unchanged
/// until the owner accepts the effect visually
/// (`bloom-design.md` §7.1).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct BloomSettings {
    /// The effect is on (`display.bloom = "on"`).
    pub enabled: bool,
    /// Halo strength, percent (`display.bloom_intensity`, `0..=100`).
    pub intensity_percent: u8,
    /// Halo radius in logical pixels (`display.bloom_radius`, `1..=4`).
    pub radius: u8,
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
        }
    }

    /// The effect on with an explicit strength and radius; `None` when either
    /// value is outside the documented range (a visible launch error, never a
    /// silent clamp).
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
        })
    }

    /// The effect is active: at least one pass of the chain runs.
    pub const fn is_on(self) -> bool {
        self.enabled && self.intensity_percent > 0
    }

    /// The effect is off (`bloom = off`, `intensity = 0`, or `S = 1`).
    pub const fn is_off(self) -> bool {
        !self.is_on()
    }

    /// Strength of the composite uniform: `percent / 100` × [`BLOOM_HALO_GAIN`].
    ///
    /// The percent is the user-facing scale of the effect (`0..=100 %`), the gain
    /// is the fixed compensation of the Gaussian's attenuation of a point light
    /// (see [`BLOOM_HALO_GAIN`]) — the mask itself is premultiplied by its
    /// coverage, so the blur attenuates the halo exactly once.
    pub const fn intensity(self) -> f32 {
        self.intensity_percent as f32 / 100.0 * BLOOM_HALO_GAIN
    }

    /// Gaussian sigma of the blur pass, in **quarter texels**.
    ///
    /// `σ = max(0.5, radius·S/4)`: the radius is a logical-pixel length, `·S`
    /// converts it to render pixels and `/4` to the quarter grid the blur runs
    /// on. A radius of 2 is σ = 1 at `S = 2` and σ = 2 at `S = 4`, i.e. the same
    /// halo in the window (`bloom-design.md` §3.2).
    pub fn sigma(self, scale: u32) -> f32 {
        let sigma = f32::from(self.radius) * scale as f32 / BLOOM_DOWNSCALE as f32;

        sigma.max(0.5)
    }

    /// Taps of the separable Gaussian: `2·ceil(3σ)+1`, clamped to
    /// [`BLOOM_MAX_TAPS`].
    ///
    /// Odd by construction, so the centre tap exists and the kernel is
    /// symmetric: `radius 2` is 7 taps at `S = 2` and 13 at `S = 4`,
    /// `radius 4` at `S = 4` is the 25-tap worst case.
    pub fn taps(self, scale: u32) -> u32 {
        let half = (3.0 * self.sigma(scale)).ceil().max(0.0) as u32;

        (half.saturating_mul(2).saturating_add(1)).clamp(1, BLOOM_MAX_TAPS)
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

    /// Uniform block of the blur pass for a `frame` at `scale`, along `direction`.
    ///
    /// `direction` is `(1, 0)` for the horizontal pass and `(0, 1)` for the
    /// vertical one; `texel` is the UV step of one quarter texel.
    pub fn blur_params(self, frame: (u32, u32), scale: u32, direction: [f32; 2]) -> BlurParams {
        let texel = [
            BLOOM_DOWNSCALE as f32 / frame.0.max(1) as f32,
            BLOOM_DOWNSCALE as f32 / frame.1.max(1) as f32,
        ];

        BlurParams {
            texel,
            direction,
            sigma: self.sigma(scale),
            taps: self.taps(scale) as i32,
            // std140 rounds the block up to its `vec4` alignment: the last eight
            // bytes are padding, which keeps the Rust size equal to the shader's.
            padding: [0.0; 2],
        }
    }

    /// Uniform block of the composite pass.
    pub fn composite_params(self) -> BloomCompositeParams {
        BloomCompositeParams {
            intensity: self.intensity(),
            padding: [0.0; 3],
        }
    }

    /// The emissive test of the bright pass, on 8-bit channels:
    /// `c ∈ {(180,100,0), (20,96,132)}` with a ±3 tolerance per channel.
    ///
    /// This is the mirror of `shaders/bloom_bright.frag`; `bloom_tests` locks
    /// both the accepted colours and the rejected ones (dark phases, the six
    /// smoke shades, the slot-31 flash, the beacons, the water palettes).
    pub fn is_emissive(rgb: [u8; 3]) -> bool {
        fn close(a: u8, b: u8) -> bool {
            a.abs_diff(b) <= BLOOM_EPS_BYTES
        }

        close(rgb[0], BLOOM_FIRE_RGB[0])
            && close(rgb[1], BLOOM_FIRE_RGB[1])
            && close(rgb[2], BLOOM_FIRE_RGB[2])
            || close(rgb[0], BLOOM_TEAL_RGB[0])
                && close(rgb[1], BLOOM_TEAL_RGB[1])
                && close(rgb[2], BLOOM_TEAL_RGB[2])
    }

    /// Transient GPU targets of the chain for a `frame`: the two quarter masks
    /// and the full-size composite.
    ///
    /// The AA targets are outside the `HdStats` quota by convention
    /// (`gpu-aa-design.md`), and so is this chain: the number is a diagnostic
    /// line (`bloom-design.md` §3.4).
    pub fn target_bytes(frame: (u32, u32)) -> usize {
        let mask = Self::mask_size(frame);

        let quarter = mask.0 as usize * mask.1 as usize * 4;
        let full = frame.0.max(1) as usize * frame.1.max(1) as usize * 4;

        quarter * 2 + full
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

    /// The same settings with another switch; the strength and the radius are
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
    /// Strength of the additive halo, `0..=1`.
    pub intensity: f32,
    /// Padding to the 16-byte std140 block size.
    pub padding: [f32; 3],
}

impl Default for BloomCompositeParams {
    fn default() -> Self {
        BloomSettings::off().composite_params()
    }
}

#[cfg(test)]
#[path = "bloom_tests.rs"]
mod tests;
