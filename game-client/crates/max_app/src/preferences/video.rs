//! Video option rows and their screen rectangles.
//!
//! Split from `preferences` under HR-2.2; behaviour-neutral.

use super::*;

/// One row of the video block of the `Setup` dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoRow {
    /// `Resolution`: a **cyclic** button over the nine standard targets
    /// (click/Space/Left/Right advances it, caption `WxH`).
    Resolution,
    /// `Antialiasing`: `Off` / `FXAA` / `SMAA`.
    AntiAliasing,
    /// `GPU adapter`: one **cyclic** button over `Auto` and the Vulkan adapters
    /// SDL reported (click/Space/Left/Right advances it). The adapter is not a
    /// [`VideoChoice`] field — the names are runtime data of the device probe —
    /// so the dialog keeps the selection itself and the driver applies it
    /// ([`PreferencesAction::GpuAdapter`]).
    GpuAdapter,
}

impl VideoRow {
    /// The three rows, top to bottom. The glow rows of `bloom-design.md` §4.2
    /// were removed from the dialog at the owner's request (2026-12-15).
    pub const ALL: [Self; 3] = [Self::Resolution, Self::AntiAliasing, Self::GpuAdapter];

    /// Row position in [`Self::ALL`] (the `y` step of the block).
    pub const fn index(self) -> usize {
        match self {
            Self::Resolution => 0,
            Self::AntiAliasing => 1,
            Self::GpuAdapter => 2,
        }
    }

    /// Caption on the left of the row.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Resolution => "Resolution:",
            Self::AntiAliasing => "Antialiasing:",
            Self::GpuAdapter => "GPU adapter:",
        }
    }

    /// Number of options in the row (the cyclic positions / the option cells).
    ///
    /// The `GPU adapter` row is a single cyclic button like `Resolution`, so it
    /// reports `1`; [`PreferencesDialog::adapter_caption`] and
    /// [`PreferencesDialog::cycle_adapter`] own its option list (the probe data).
    pub const fn option_count(self) -> usize {
        match self {
            Self::Resolution => TargetResolution::COUNT,
            Self::AntiAliasing => VIDEO_AA_MODES.len(),
            Self::GpuAdapter => 1,
        }
    }

    /// Caption of option `index` (clamped into the row).
    pub fn option_caption(self, index: usize) -> String {
        let index = index.min(self.option_count() - 1);

        match self {
            Self::Resolution => VIDEO_RESOLUTIONS[index].label().to_string(),
            Self::AntiAliasing => VIDEO_AA_MODES[index].menu_label().to_string(),
            Self::GpuAdapter => VIDEO_ADAPTER_AUTO.to_string(),
        }
    }

    /// Caption the cyclic button shows for the running choice.
    ///
    /// The `Resolution` caption is the target itself, so a legacy `2560x1920`
    /// launch is still displayed truthfully even though it is not one of the
    /// nine positions. The adapter caption needs the probe data and lives on the
    /// dialog ([`PreferencesDialog::adapter_caption`]).
    pub fn current_caption(self, current: VideoChoice) -> String {
        match self {
            Self::Resolution => current.resolution.label().to_string(),
            Self::AntiAliasing => current.aa.menu_label().to_string(),
            Self::GpuAdapter => VIDEO_ADAPTER_AUTO.to_string(),
        }
    }

    /// Position of the running option in the row; `None` when the running value
    /// is not one of the cells (the legacy `2560x1920` target, which only the
    /// CLI/file can name).
    pub fn selected(self, current: VideoChoice) -> Option<usize> {
        match self {
            Self::Resolution => VIDEO_RESOLUTIONS
                .iter()
                .position(|target| *target == current.resolution),
            Self::AntiAliasing => VIDEO_AA_MODES.iter().position(|aa| *aa == current.aa),
            Self::GpuAdapter => Some(0),
        }
    }

    /// The choice option `index` selects, or `None` when the row cannot change
    /// the running presentation: anti-aliasing needs HD geometry, so its options
    /// are inert at `S = 1`; the GPU adapter is not part of [`VideoChoice`].
    pub fn apply(self, current: VideoChoice, index: usize) -> Option<VideoChoice> {
        let index = index.min(self.option_count() - 1);

        match self {
            Self::Resolution => Some(current.with_target(VIDEO_RESOLUTIONS[index])),
            Self::AntiAliasing => current.with_aa(VIDEO_AA_MODES[index]),
            Self::GpuAdapter => None,
        }
    }

    /// Cyclic step of the row: `delta > 0` advances (a click/Space/Right),
    /// `delta < 0` goes back (Left).
    ///
    /// A legacy target that is not a cell position starts the cycle before the
    /// first cell, so a click on it selects `640x480` and Left selects the last
    /// target (`1920x1440`). `None` when the row is inert (anti-aliasing at
    /// `S = 1`).
    pub fn cycle(self, current: VideoChoice, delta: i32) -> Option<VideoChoice> {
        if !self.is_enabled(current) {
            return None;
        }

        let count = self.option_count() as i32;
        let index = match self.selected(current) {
            Some(index) => (index as i32 + delta).rem_euclid(count) as usize,
            None if delta > 0 => 0,
            None => self.option_count() - 1,
        };

        self.apply(current, index)
    }

    /// The row can change the running presentation.
    pub fn is_enabled(self, current: VideoChoice) -> bool {
        match self {
            Self::Resolution => true,
            // `S = 1` has no HD frame to smooth: the row is drawn but inert.
            Self::AntiAliasing => current.is_hd(),
            // The adapter exists whenever a GPU device does; `Auto` is always a
            // valid choice, so the row stays usable even with no probe.
            Self::GpuAdapter => true,
        }
    }
}

/// Local rectangle of the cyclic `Resolution` button.
///
/// The standard game button (`BLANK_UP/DN`, 200×29) with the running target as
/// its caption; cycling never moves the following rows.
pub fn video_resolution_rect() -> PixelRect {
    PixelRect::new(
        VIDEO_OPTIONS_X,
        VIDEO_TOP,
        VIDEO_BUTTON_WIDTH,
        VIDEO_BUTTON_HEIGHT,
    )
}

/// Local rectangle of the cyclic `GPU adapter` button.
///
/// The same standard game button as `Resolution`; the caption is `Auto` or the
/// adapter name the dialog owns, so cycling never moves the row either.
pub fn video_adapter_rect() -> PixelRect {
    let y = VIDEO_TOP + VideoRow::GpuAdapter.index() as i32 * VIDEO_ROW_STEP;

    PixelRect::new(VIDEO_OPTIONS_X, y, VIDEO_BUTTON_WIDTH, VIDEO_BUTTON_HEIGHT)
}

/// Local rectangle of option `index` of the `Antialiasing` row (the cells follow
/// each other from [`VIDEO_OPTIONS_X`] with [`VIDEO_OPTION_GAP`] between them and
/// the chosen one is boxed).
pub(crate) fn video_cell_rect(row: VideoRow, captions: &[String], index: usize) -> PixelRect {
    let font = LABEL_FONT.font();
    let index = index.min(captions.len().saturating_sub(1));
    let y = VIDEO_TOP + row.index() as i32 * VIDEO_ROW_STEP;
    let mut x = VIDEO_OPTIONS_X;

    for (position, caption) in captions.iter().enumerate() {
        let width = font.text_width(caption) + VIDEO_CELL_PADDING * 2;

        if position == index {
            return PixelRect::new(x, y, width, VIDEO_ROW_HEIGHT);
        }

        x += width + VIDEO_OPTION_GAP;
    }

    PixelRect::new(VIDEO_OPTIONS_X, y, 1, VIDEO_ROW_HEIGHT)
}

/// The captions of a row's option cells, in dialog order.
pub(crate) fn video_row_captions(row: VideoRow) -> Vec<String> {
    (0..row.option_count())
        .map(|index| row.option_caption(index))
        .collect()
}

/// Local rectangle of anti-aliasing option `index` (three cells side by side).
pub fn video_aa_option_rect(index: usize) -> PixelRect {
    video_cell_rect(
        VideoRow::AntiAliasing,
        &video_row_captions(VideoRow::AntiAliasing),
        index,
    )
}

/// Local rectangle of a video option.
///
/// `Resolution` and `GPU adapter` are single cyclic buttons, so `index` is
/// ignored there; `Antialiasing` keeps one cell per option.
pub fn video_option_rect(row: VideoRow, index: usize) -> PixelRect {
    match row {
        VideoRow::Resolution => video_resolution_rect(),
        VideoRow::AntiAliasing => video_aa_option_rect(index),
        VideoRow::GpuAdapter => video_adapter_rect(),
    }
}

/// Local rectangle of a video caption, vertically centered on its control.
pub fn video_label_rect(row: VideoRow) -> PixelRect {
    let height = match row {
        VideoRow::Resolution | VideoRow::GpuAdapter => VIDEO_BUTTON_HEIGHT,
        VideoRow::AntiAliasing => VIDEO_ROW_HEIGHT,
    };

    PixelRect::new(
        VIDEO_LABEL_X,
        VIDEO_TOP + row.index() as i32 * VIDEO_ROW_STEP,
        VIDEO_OPTIONS_X - VIDEO_LABEL_X - 6,
        height,
    )
}
