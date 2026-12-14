//! SDF fields of class-A sprite frames and the CPU reference of the
//! `sdf_sprite` shader coverage contract
//! (`docs/graphics/sdf-pipeline-design.md` §3.2/§2).
//!
//! The field is authored at **1:1 source resolution** with the original hot
//! spot (decision D2/D5), unlike the ×S index map whose hot spot is scaled. It
//! carries no color: the palette index and its recolor stay in
//! [`HdIndexMap`]/[`HdSpriteRenderer`]. The shipped integer `×S` draw path does
//! **not** sample the field (guardrail D1); the functions here are the
//! contract the future raw-GPU pass and the golden/bench harnesses implement.

use super::*;

/// Normalized contour value of the R8 field (`128 / 255` is the nearest byte,
/// the exact mid-distance `127.5 / 255`).
pub const SDF_CONTOUR: f32 = 0.5;
/// Spread of the field in source pixels (decision D2).
pub const SDF_SPREAD: f32 = 8.0;
/// Minimum smoothing width: one R8 field step (`1 / 255`).
pub const SDF_MIN_WIDTH: f32 = 1.0 / 255.0;
/// Cap of the smoothing band: one source texel (`1 / (2 · spread)`).
pub const SDF_MAX_WIDTH: f32 = 1.0 / (2.0 * SDF_SPREAD);

/// Edge mode of the shader coverage contract.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SdfEdgeMode {
    /// Integer zoom: hard threshold at the texel centre (byte-exact silhouette).
    Hard,
    /// Fractional zoom: smoothstep-style band clamped to one source texel.
    Smooth,
}

/// An SDF frame: the R8 field (1:1 source resolution) and the source hot spot.
///
/// The hot spot is the **original** hot spot verbatim: the field is authored at
/// 1:1, unlike the HD index map whose hot spot is scaled by ×S.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdSdfFrame {
    field: SdfField,
    hotx: i16,
    hoty: i16,
}

impl HdSdfFrame {
    /// Frame from a decoded field and its source hot spot.
    pub fn new(field: SdfField, hotx: i16, hoty: i16) -> Self {
        Self { field, hotx, hoty }
    }

    /// The R8 signed-distance field.
    pub fn field(&self) -> &SdfField {
        &self.field
    }

    /// Hot spot `(x, y)` in source (1:1) pixels.
    pub fn hot_spot(&self) -> (i16, i16) {
        (self.hotx, self.hoty)
    }

    /// Width in source pixels.
    pub fn width(&self) -> u32 {
        self.field.width()
    }

    /// Height in source pixels.
    pub fn height(&self) -> u32 {
        self.field.height()
    }
}

/// Bilinear sample of the normalized field, clamped to the edge texel like the
/// linear `ClampToEdge` sampler of the shader (`0.5` = contour).
///
/// `u`/`v` are normalized texture coordinates in `[0, 1]`; a texel centre is at
/// `(x + 0.5) / width`. Sampling exactly at a texel centre returns that texel
/// verbatim, which is what makes the hard threshold byte-exact.
pub fn sdf_sample(field: &SdfField, u: f32, v: f32) -> f32 {
    let width = field.width();
    let height = field.height();
    let x = (u * width as f32 - 0.5).clamp(0.0, (width - 1) as f32);
    let y = (v * height as f32 - 0.5).clamp(0.0, (height - 1) as f32);
    let x0 = x.floor() as u32;
    let y0 = y.floor() as u32;
    let x1 = (x0 + 1).min(width - 1);
    let y1 = (y0 + 1).min(height - 1);
    let fx = x - x0 as f32;
    let fy = y - y0 as f32;
    let texel = |x: u32, y: u32| {
        f32::from(field.distance()[y as usize * width as usize + x as usize]) / 255.0
    };
    let top = texel(x0, y0) * (1.0 - fx) + texel(x1, y0) * fx;
    let bottom = texel(x0, y1) * (1.0 - fx) + texel(x1, y1) * fx;

    top * (1.0 - fy) + bottom * fy
}

/// Hard threshold of the shader (`step(0.5, sd)`): `1.0` inside, `0.0` outside.
pub fn sdf_hard_coverage(sd: f32) -> f32 {
    if sd >= SDF_CONTOUR {
        1.0
    } else {
        0.0
    }
}

/// Smooth coverage of the shader at fractional zoom.
///
/// `fwidth` is the screen-space derivative of the sampled field (in normalized
/// units, at least one R8 step); the band is capped at `max_width` (one source
/// texel, [`SDF_MAX_WIDTH`]) so the pixel silhouette stays square.
pub fn sdf_smooth_coverage(sd: f32, fwidth: f32, max_width: f32) -> f32 {
    let cap = if max_width > 0.0 {
        max_width
    } else {
        SDF_MAX_WIDTH
    };
    let width = fwidth.max(SDF_MIN_WIDTH).min(cap);

    ((sd - SDF_CONTOUR + 0.5 * width) / width).clamp(0.0, 1.0)
}

/// Coverage of the shader at a texture coordinate: hard or smooth by `mode`.
pub fn sdf_coverage(field: &SdfField, u: f32, v: f32, mode: SdfEdgeMode, fwidth: f32) -> f32 {
    let sd = sdf_sample(field, u, v);

    match mode {
        SdfEdgeMode::Hard => sdf_hard_coverage(sd),
        SdfEdgeMode::Smooth => sdf_smooth_coverage(sd, fwidth, SDF_MAX_WIDTH),
    }
}

#[cfg(test)]
#[path = "field_tests.rs"]
mod tests;
