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
    /// `Filter`: a **cyclic** button over `nearest` and `linear` (click/Space/
    /// Left/Right advances it, caption the running filter name).
    Filter,
    /// `GPU adapter`: one **cyclic** button over `Auto` and the Vulkan adapters
    /// SDL reported (click/Space/Left/Right advances it). The adapter is not a
    /// [`VideoChoice`] field — the names are runtime data of the device probe —
    /// so the dialog keeps the selection itself and the driver applies it
    /// ([`PreferencesAction::GpuAdapter`]).
    GpuAdapter,
}

impl VideoRow {
    /// The three rows, top to bottom. The glow rows of `bloom-design.md` §4.2
    /// and the anti-aliasing row were removed from the dialog at the owner's
    /// request (2026-12-15).
    pub const ALL: [Self; 3] = [Self::Resolution, Self::Filter, Self::GpuAdapter];

    /// Row position in [`Self::ALL`] (the `y` step of the block).
    pub const fn index(self) -> usize {
        match self {
            Self::Resolution => 0,
            Self::Filter => 1,
            Self::GpuAdapter => 2,
        }
    }

    /// Caption on the left of the row.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Resolution => "Resolution:",
            Self::Filter => "Filter:",
            Self::GpuAdapter => "GPU adapter:",
        }
    }

    /// Number of options in the row (the cyclic positions).
    ///
    /// The `GPU adapter` row is a single cyclic button like `Resolution` and
    /// `Filter`, so it reports `1`; [`PreferencesDialog::adapter_caption`] and
    /// [`PreferencesDialog::cycle_adapter`] own its option list (the probe data).
    pub const fn option_count(self) -> usize {
        match self {
            Self::Resolution => TargetResolution::COUNT,
            Self::Filter => VIDEO_FILTERS.len(),
            Self::GpuAdapter => 1,
        }
    }

    /// Caption of option `index` (clamped into the row).
    pub fn option_caption(self, index: usize) -> String {
        let index = index.min(self.option_count() - 1);

        match self {
            Self::Resolution => VIDEO_RESOLUTIONS[index].label().to_string(),
            Self::Filter => VIDEO_FILTERS[index].label().to_string(),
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
            Self::Filter => current.filter.label().to_string(),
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
            Self::Filter => VIDEO_FILTERS
                .iter()
                .position(|filter| *filter == current.filter),
            Self::GpuAdapter => Some(0),
        }
    }

    /// The choice option `index` selects, or `None` when the row cannot change
    /// the running presentation: the GPU adapter is not part of [`VideoChoice`].
    pub fn apply(self, current: VideoChoice, index: usize) -> Option<VideoChoice> {
        let index = index.min(self.option_count() - 1);

        match self {
            Self::Resolution => Some(current.with_target(VIDEO_RESOLUTIONS[index])),
            Self::Filter => Some(current.with_filter(VIDEO_FILTERS[index])),
            Self::GpuAdapter => None,
        }
    }

    /// Cyclic step of the row: `delta > 0` advances (a click/Space/Right),
    /// `delta < 0` goes back (Left).
    ///
    /// A legacy target that is not a cell position starts the cycle before the
    /// first cell, so a click on it selects `640x480` and Left selects the last
    /// target (`1920x1440`).
    pub fn cycle(self, current: VideoChoice, delta: i32) -> Option<VideoChoice> {
        let count = self.option_count() as i32;
        let index = match self.selected(current) {
            Some(index) => (index as i32 + delta).rem_euclid(count) as usize,
            None if delta > 0 => 0,
            None => self.option_count() - 1,
        };

        self.apply(current, index)
    }

    /// The row can change the running presentation. All three rows are always
    /// usable: the filter applies at every scale and the adapter probe is lazy.
    pub fn is_enabled(self, _current: VideoChoice) -> bool {
        match self {
            Self::Resolution | Self::Filter | Self::GpuAdapter => true,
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

/// Local rectangle of the cyclic `Filter` button.
///
/// The same standard game button as `Resolution`, on the middle row.
pub fn video_filter_rect() -> PixelRect {
    let y = VIDEO_TOP + VideoRow::Filter.index() as i32 * VIDEO_ROW_STEP;

    PixelRect::new(VIDEO_OPTIONS_X, y, VIDEO_BUTTON_WIDTH, VIDEO_BUTTON_HEIGHT)
}

/// Local rectangle of the cyclic `GPU adapter` button.
///
/// The same standard game button as `Resolution`; the caption is `Auto` or the
/// adapter name the dialog owns, so cycling never moves the row either.
pub fn video_adapter_rect() -> PixelRect {
    let y = VIDEO_TOP + VideoRow::GpuAdapter.index() as i32 * VIDEO_ROW_STEP;

    PixelRect::new(VIDEO_OPTIONS_X, y, VIDEO_BUTTON_WIDTH, VIDEO_BUTTON_HEIGHT)
}

/// Local rectangle of a video option.
///
/// Every row is one cyclic button, so `index` is ignored.
pub fn video_option_rect(row: VideoRow, _index: usize) -> PixelRect {
    match row {
        VideoRow::Resolution => video_resolution_rect(),
        VideoRow::Filter => video_filter_rect(),
        VideoRow::GpuAdapter => video_adapter_rect(),
    }
}

/// Local rectangle of a video caption, vertically centered on its button.
pub fn video_label_rect(row: VideoRow) -> PixelRect {
    PixelRect::new(
        VIDEO_LABEL_X,
        VIDEO_TOP + row.index() as i32 * VIDEO_ROW_STEP,
        VIDEO_OPTIONS_X - VIDEO_LABEL_X - 6,
        VIDEO_BUTTON_HEIGHT,
    )
}
