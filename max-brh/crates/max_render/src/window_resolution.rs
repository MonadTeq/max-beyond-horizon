//! Standard window resolutions (`max-brh-docs/development/window-resolutions.md`).
//!
//! A [`TargetResolution`] is the size of the **window** in screen points — not
//! the render frame. The logical frame stays 640×480 forever, the render frame
//! is `640·S × 480·S`, and the frame is fitted into the window by a fractional
//! scale of the same 4:3 aspect ([`crate::frame_scale::FractionalFrameScale`]);
//! 16:9 targets get black side bars (letterbox/pillarbox).
//!
//! The presentation scale `S` of a target follows one rule: the largest
//! `S ∈ {1, 2, 4}` whose render frame still fits the window at least once
//! (`640·S ≤ width` and `480·S ≤ height`). The table of
//! `window-resolutions.md` §"Таблица" is exactly this rule — `1280×960` gives
//! `S = 2` because `1280×960` is the `×2` render frame, while `1920×1080` gives
//! `S = 2` and is then letterboxed to `1440×1080` content with 240 px sides.
//!
//! `2560×1920` is a **hidden legacy alias** (owner decision of 2026-11-28): it
//! parses and runs (`S = 4`) for old configuration files, but it is not one of
//! the nine positions of the `Setup` dialog ([`TargetResolution::ALL`]).
//!
//! The type is pure data and integer arithmetic: no SDL, no window. The SDL
//! layer only opens a window of [`TargetResolution::size`] points and asks
//! [`TargetResolution::render_scale`] for the render frame.

use crate::frame_scale::{FRAME_HEIGHT, FRAME_WIDTH};
use crate::render_scale::{RenderScale, HD_SCALE_X2, HD_SCALE_X4};

/// Why a `WxH` text was rejected as a window resolution ([`TargetResolution::parse`]).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TargetResolutionError {
    /// The raw text that was rejected (trimmed only around the value).
    value: String,
}

impl TargetResolutionError {
    /// The rejected text.
    pub fn value(&self) -> &str {
        &self.value
    }
}

impl std::fmt::Display for TargetResolutionError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(
            f,
            "window resolution \"{}\": expected WxH, one of {} (the legacy 2560x1920 alias \
             is accepted for old configurations)",
            self.value,
            TargetResolution::SUPPORTED_LABELS
        )
    }
}

impl std::error::Error for TargetResolutionError {}

/// One of the standard window sizes of the remaster.
///
/// The variants are named after the window size in points; [`Self::ALL`] is the
/// nine positions of the `Setup` dialog, [`Self::Legacy2560x1920`] is the hidden
/// alias of the retired `×4` window (`--hd-scale 4` without `--resolution` opens
/// exactly this size).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TargetResolution {
    /// 640×480 — `S = 1`, the original window, the golden 1:1 reference.
    R640x480,
    /// 800×600 — `S = 1`, fractional `k = 1.25`.
    R800x600,
    /// 1024×768 — `S = 1`, fractional `k = 1.6`.
    R1024x768,
    /// 1280×960 — `S = 2`, the `×2` render frame at `k = 1`.
    R1280x960,
    /// 1280×720 — `S = 1`, 16:9 with 160 px side bars.
    R1280x720,
    /// 1366×768 — `S = 1`, 16:9 with 171 px side bars.
    R1366x768,
    /// 1600×900 — `S = 1`, 16:9 with 200 px side bars.
    R1600x900,
    /// 1920×1080 — `S = 2`, 16:9 with 240 px side bars.
    R1920x1080,
    /// 1920×1440 — `S = 2`, the `×2` render frame at `k = 1.5`.
    R1920x1440,
    /// Hidden legacy alias 2560×1920 — `S = 4`, the `×4` render frame at `k = 1`.
    Legacy2560x1920,
}

impl TargetResolution {
    /// The nine standard targets, in dialog order (the legacy alias is not here).
    pub const ALL: [Self; 9] = [
        Self::R640x480,
        Self::R800x600,
        Self::R1024x768,
        Self::R1280x960,
        Self::R1280x720,
        Self::R1366x768,
        Self::R1600x900,
        Self::R1920x1080,
        Self::R1920x1440,
    ];

    /// Number of standard targets ([`Self::ALL`]).
    pub const COUNT: usize = Self::ALL.len();

    /// Human-readable list of the supported values (error messages, `--help`).
    pub const SUPPORTED_LABELS: &'static str =
        "640x480, 800x600, 1024x768, 1280x960, 1280x720, 1366x768, 1600x900, 1920x1080, \
         1920x1440, 2560x1920";

    /// Window size in points `(width, height)`.
    pub const fn size(self) -> (u32, u32) {
        match self {
            Self::R640x480 => (640, 480),
            Self::R800x600 => (800, 600),
            Self::R1024x768 => (1024, 768),
            Self::R1280x960 => (1280, 960),
            Self::R1280x720 => (1280, 720),
            Self::R1366x768 => (1366, 768),
            Self::R1600x900 => (1600, 900),
            Self::R1920x1080 => (1920, 1080),
            Self::R1920x1440 => (1920, 1440),
            Self::Legacy2560x1920 => (2560, 1920),
        }
    }

    /// Window width in points.
    pub const fn width(self) -> u32 {
        self.size().0
    }

    /// Window height in points.
    pub const fn height(self) -> u32 {
        self.size().1
    }

    /// Presentation scale `S` of the target: the largest `S ∈ {1, 2, 4}` whose
    /// render frame `640·S × 480·S` still fits the window.
    ///
    /// This is the single rule of `window-resolutions.md` §"Таблица"; the table
    /// is a consequence of it, not a separate constant.
    pub const fn render_scale(self) -> RenderScale {
        let (width, height) = self.size();

        if width >= FRAME_WIDTH * HD_SCALE_X2 && height >= FRAME_HEIGHT * HD_SCALE_X2 {
            if width >= FRAME_WIDTH * HD_SCALE_X4 && height >= FRAME_HEIGHT * HD_SCALE_X4 {
                RenderScale::Hd4
            } else {
                RenderScale::Hd2
            }
        } else {
            RenderScale::PixelPerfect
        }
    }

    /// Render frame size in pixels (`640·S × 480·S`).
    pub const fn render_size(self) -> (u32, u32) {
        let scale = self.render_scale().scale();

        (FRAME_WIDTH * scale, FRAME_HEIGHT * scale)
    }

    /// The target is the hidden legacy alias (`2560x1920`, `S = 4`).
    pub const fn is_legacy(self) -> bool {
        matches!(self, Self::Legacy2560x1920)
    }

    /// The target is wider than 4:3, so the fitted frame gets side bars
    /// (letterbox). The four 16:9 targets of [`Self::ALL`] are the wide ones.
    pub const fn is_wide(self) -> bool {
        let (width, height) = self.size();

        width * 3 > height * 4
    }

    /// Name of the size for logs/diagnostics/`Setup` captions (`"1920x1080"`).
    pub const fn label(self) -> &'static str {
        match self {
            Self::R640x480 => "640x480",
            Self::R800x600 => "800x600",
            Self::R1024x768 => "1024x768",
            Self::R1280x960 => "1280x960",
            Self::R1280x720 => "1280x720",
            Self::R1366x768 => "1366x768",
            Self::R1600x900 => "1600x900",
            Self::R1920x1080 => "1920x1080",
            Self::R1920x1440 => "1920x1440",
            Self::Legacy2560x1920 => "2560x1920",
        }
    }

    /// The target of a raw window size, if it is one of the shipped sizes
    /// (the legacy alias included).
    pub fn from_size(width: u32, height: u32) -> Option<Self> {
        Self::ALL
            .into_iter()
            .chain([Self::Legacy2560x1920])
            .find(|target| target.size() == (width, height))
    }

    /// The target a bare render scale opens: `S = 1` → 640×480, `S = 2` →
    /// 1280×960, `S = 4` → the legacy 2560×1920.
    ///
    /// Used when a window was configured through the legacy `--hd-scale` alone
    /// (the window is then the render frame itself); a target named explicitly
    /// always wins over this mapping.
    pub const fn for_render_scale(scale: RenderScale) -> Self {
        match scale {
            RenderScale::PixelPerfect => Self::R640x480,
            RenderScale::Hd2 => Self::R1280x960,
            RenderScale::Hd4 => Self::Legacy2560x1920,
        }
    }

    /// Parses a `WxH` text (`"1920x1080"`, `" 1280X960 "`, `"1366×768"`).
    ///
    /// The value must be one of the shipped sizes; the legacy `2560x1920` alias
    /// is accepted. Leading/trailing whitespace and an uppercase or typographic
    /// `×` separator are accepted.
    pub fn parse(value: &str) -> Result<Self, TargetResolutionError> {
        let error = || TargetResolutionError {
            value: value.trim().to_string(),
        };
        let trimmed = value.trim();
        let (width, height) = trimmed.split_once(['x', 'X', '×']).ok_or_else(error)?;
        let width: u32 = width.trim().parse().map_err(|_| error())?;
        let height: u32 = height.trim().parse().map_err(|_| error())?;

        Self::from_size(width, height).ok_or_else(error)
    }
}

impl std::fmt::Display for TargetResolution {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(self.label())
    }
}

#[cfg(test)]
#[path = "window_resolution_tests.rs"]
mod tests;
