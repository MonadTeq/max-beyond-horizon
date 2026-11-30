//! Opaque background for the external-AI preview of a sprite.
//!
//! Real-ESRGAN is a three-channel model: it does not understand an alpha channel,
//! so a straight RGBA preview with transparent texels reaches the network as a
//! black rectangle around the sprite. The model then hallucinates a dark halo,
//! paints the transparent region with made-up colours and the quantizer maps that
//! noise back to source indices — the Phase 1 experiment's "AI mush".
//!
//! The fix is compositional, not a model change: the preview is flattened onto a
//! solid colour before it leaves the tool, so the network sees a complete picture
//! on a uniform field. The color is chosen to be trivially separable from the
//! palette (magenta `255, 0, 255` is not a MAX palette entry), and the silhouette
//! is still never taken from the AI picture: [`crate::scale::quantize_rgba`] keeps
//! the exact nearest coverage of the **original** frame and skips every texel
//! outside it, so a background texel cannot become a palette index.
//!
//! The alpha is therefore not lost where it matters: the preview is opaque by
//! design and the accepted bank frame gets its `A` channel from the original
//! silhouette, not from the AI picture.

use anyhow::Result;

/// Solid background a preview is composited onto.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Background {
    /// Straight RGBA: painted texels keep their colour, the rest stays transparent
    /// (the Phase 1 export and the plain `render` default).
    None,
    /// Opaque magenta (`255, 0, 255`). The default of `preview`, because the only
    /// consumer of a preview is an external upscaler.
    #[default]
    Magenta,
}

impl Background {
    /// The magenta fill: a colour no MAX palette entry wears, so a background
    /// texel that somehow survived the mask is immediately visible.
    pub const MAGENTA: [u8; 4] = [255, 0, 255, 255];

    /// Parses the CLI/option spelling (`MAGENTA` or `NONE`, case-insensitive).
    pub fn parse(value: &str) -> Result<Self> {
        match value.to_ascii_uppercase().as_str() {
            "MAGENTA" => Ok(Self::Magenta),
            "NONE" => Ok(Self::None),
            other => anyhow::bail!("unknown background `{other}` (expected MAGENTA|NONE)"),
        }
    }

    /// Stable name (`--background`, report).
    pub const fn name(self) -> &'static str {
        match self {
            Self::None => "NONE",
            Self::Magenta => "MAGENTA",
        }
    }

    /// Fill colour, or `None` for a straight RGBA picture.
    pub const fn color(self) -> Option<[u8; 4]> {
        match self {
            Self::None => None,
            Self::Magenta => Some(Self::MAGENTA),
        }
    }

    /// Composites an RGBA buffer onto the background, in place.
    ///
    /// Only fully transparent texels (`A == 0`) are filled: a previewed index map
    /// is opaque wherever it is painted, so this never overwrites a palette colour
    /// or a coverage value. With [`Self::None`] the buffer is left untouched.
    pub fn composite(self, rgba: &mut [u8]) {
        let Some(color) = self.color() else {
            return;
        };

        for texel in rgba.chunks_exact_mut(4) {
            if texel[3] == 0 {
                texel.copy_from_slice(&color);
            }
        }
    }
}

#[cfg(test)]
#[path = "background_tests.rs"]
mod tests;
