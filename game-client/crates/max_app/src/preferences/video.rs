//! Video option rows and their screen rectangles.
//!
//! Split from `preferences` under HR-2.2; behaviour-neutral.

use super::*;

/// One row of the video block of the `Setup` dialog.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum VideoRow {
    /// `Resolution`: a **cyclic** cell over the nine standard targets
    /// (click/Space/Left/Right advances it, caption `WxH`).
    Resolution,
    /// `Antialiasing`: `Off` / `FXAA` / `SMAA`.
    AntiAliasing,
    /// `Glow`: `Off` / `On` — the factory-light glow switch
    /// (`bloom-design.md` §4.2).
    Bloom,
    /// `Glow intensity`: `25%` / `50%` / `75%` / `100%`.
    BloomIntensity,
    /// `Glow radius`: `1` / `2` / `3` / `4` logical pixels.
    BloomRadius,
    /// `GPU adapter`: one **cyclic** cell over `Auto` and the Vulkan adapters
    /// SDL reported (click/Space/Left/Right advances it). The adapter is not a
    /// [`VideoChoice`] field — the names are runtime data of the device probe —
    /// so the dialog keeps the selection itself and the driver applies it
    /// ([`PreferencesAction::GpuAdapter`]).
    GpuAdapter,
}

impl VideoRow {
    /// The six rows, top to bottom.
    pub const ALL: [Self; 6] = [
        Self::Resolution,
        Self::AntiAliasing,
        Self::Bloom,
        Self::BloomIntensity,
        Self::BloomRadius,
        Self::GpuAdapter,
    ];

    /// Row position in [`Self::ALL`] (the `y` step of the block).
    pub const fn index(self) -> usize {
        match self {
            Self::Resolution => 0,
            Self::AntiAliasing => 1,
            Self::Bloom => 2,
            Self::BloomIntensity => 3,
            Self::BloomRadius => 4,
            Self::GpuAdapter => 5,
        }
    }

    /// Caption on the left of the row.
    pub const fn label(self) -> &'static str {
        match self {
            Self::Resolution => "Resolution:",
            Self::AntiAliasing => "Antialiasing:",
            Self::Bloom => "Glow:",
            Self::BloomIntensity => "Glow intensity:",
            Self::BloomRadius => "Glow radius:",
            Self::GpuAdapter => "GPU adapter:",
        }
    }

    /// Number of options in the row (the cyclic positions / the option cells).
    ///
    /// The `GPU adapter` row is a single cyclic cell like `Resolution`, so it
    /// reports `1`; [`PreferencesDialog::adapter_caption`] and
    /// [`PreferencesDialog::cycle_adapter`] own its option list (the probe data).
    pub const fn option_count(self) -> usize {
        match self {
            Self::Resolution => TargetResolution::COUNT,
            Self::AntiAliasing => VIDEO_AA_MODES.len(),
            Self::Bloom => VIDEO_BLOOM_LABELS.len(),
            Self::BloomIntensity => VIDEO_BLOOM_INTENSITY.len(),
            Self::BloomRadius => VIDEO_BLOOM_RADIUS.len(),
            Self::GpuAdapter => 1,
        }
    }

    /// Caption of option `index` (clamped into the row).
    pub fn option_caption(self, index: usize) -> String {
        let index = index.min(self.option_count() - 1);

        match self {
            Self::Resolution => VIDEO_RESOLUTIONS[index].label().to_string(),
            Self::AntiAliasing => VIDEO_AA_MODES[index].menu_label().to_string(),
            Self::Bloom => VIDEO_BLOOM_LABELS[index].to_string(),
            Self::BloomIntensity => format!("{}%", VIDEO_BLOOM_INTENSITY[index]),
            Self::BloomRadius => VIDEO_BLOOM_RADIUS[index].to_string(),
            Self::GpuAdapter => VIDEO_ADAPTER_AUTO.to_string(),
        }
    }

    /// Caption the cyclic cell shows for the running choice.
    ///
    /// The `Resolution` caption is the target itself, so a legacy `2560x1920`
    /// launch is still displayed truthfully even though it is not one of the
    /// nine positions. The adapter caption needs the probe data and lives on the
    /// dialog ([`PreferencesDialog::adapter_caption`]).
    pub fn current_caption(self, current: VideoChoice) -> String {
        match self {
            Self::Resolution => current.resolution.label().to_string(),
            Self::AntiAliasing => current.aa.menu_label().to_string(),
            Self::Bloom => VIDEO_BLOOM_LABELS[usize::from(current.bloom.enabled)].to_string(),
            Self::BloomIntensity => format!("{}%", current.bloom.intensity_percent),
            Self::BloomRadius => current.bloom.radius.to_string(),
            Self::GpuAdapter => VIDEO_ADAPTER_AUTO.to_string(),
        }
    }

    /// Position of the running option in the row; `None` when the running value
    /// is not one of the cells (the legacy `2560x1920` target, a glow strength or
    /// radius outside the four cells, which only the CLI/file can name).
    pub fn selected(self, current: VideoChoice) -> Option<usize> {
        match self {
            Self::Resolution => VIDEO_RESOLUTIONS
                .iter()
                .position(|target| *target == current.resolution),
            Self::AntiAliasing => VIDEO_AA_MODES.iter().position(|aa| *aa == current.aa),
            Self::Bloom => Some(usize::from(current.bloom.enabled)),
            Self::BloomIntensity => VIDEO_BLOOM_INTENSITY
                .iter()
                .position(|percent| *percent == current.bloom.intensity_percent),
            Self::BloomRadius => VIDEO_BLOOM_RADIUS
                .iter()
                .position(|radius| *radius == current.bloom.radius),
            Self::GpuAdapter => Some(0),
        }
    }

    /// The choice option `index` selects, or `None` when the row cannot change
    /// the running presentation: anti-aliasing and the glow need HD geometry, so
    /// their options are inert at `S = 1`; the GPU adapter is not part of
    /// [`VideoChoice`].
    pub fn apply(self, current: VideoChoice, index: usize) -> Option<VideoChoice> {
        let index = index.min(self.option_count() - 1);

        match self {
            Self::Resolution => Some(current.with_target(VIDEO_RESOLUTIONS[index])),
            Self::AntiAliasing => current.with_aa(VIDEO_AA_MODES[index]),
            Self::Bloom => current.with_bloom(
                current
                    .bloom
                    .with_enabled(VIDEO_BLOOM_LABELS[index].eq_ignore_ascii_case("on")),
            ),
            Self::BloomIntensity => current.with_bloom(max_render::BloomSettings {
                intensity_percent: VIDEO_BLOOM_INTENSITY[index],
                ..current.bloom
            }),
            Self::BloomRadius => current.with_bloom(max_render::BloomSettings {
                radius: VIDEO_BLOOM_RADIUS[index],
                ..current.bloom
            }),
            Self::GpuAdapter => None,
        }
    }

    /// Cyclic step of the row: `delta > 0` advances (a click/Space/Right),
    /// `delta < 0` goes back (Left).
    ///
    /// A legacy target that is not a cell position starts the cycle before the
    /// first cell, so a click on it selects `640x480` and Left selects the last
    /// target (`1920x1440`). A glow strength or radius the CLI/file named outside
    /// the four cells starts the same way. `None` when the row is inert
    /// (anti-aliasing and the glow at `S = 1`).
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
            // `S = 1` has no HD frame to smooth and nothing to glow: both groups
            // are drawn but inert (`bloom-design.md` §4.2).
            Self::AntiAliasing | Self::Bloom | Self::BloomIntensity | Self::BloomRadius => {
                current.is_hd()
            }
            // The adapter exists whenever a GPU device does; `Auto` is always a
            // valid choice, so the row stays usable even with no probe.
            Self::GpuAdapter => true,
        }
    }
}

/// Local rectangle of the cyclic `Resolution` cell (the caption is drawn inside).
///
/// One cell, not one cell per target: the cell is wide enough for the widest
/// caption (including the hidden legacy alias), so cycling never moves the
/// following `Antialiasing` cells or the row's outline.
pub fn video_resolution_rect() -> PixelRect {
    let font = LABEL_FONT.font();
    let width = VIDEO_RESOLUTIONS
        .iter()
        .map(|target| target.label())
        .chain([TargetResolution::Legacy2560x1920.label()])
        .map(|label| font.text_width(label))
        .max()
        .unwrap_or(0)
        + VIDEO_CELL_PADDING * 2;

    PixelRect::new(VIDEO_OPTIONS_X, VIDEO_TOP, width, VIDEO_ROW_HEIGHT)
}

/// Local rectangle of the cyclic `GPU adapter` cell.
///
/// One cell like `Resolution`: wide enough for the widest caption (`Auto` or an
/// adapter name), so cycling the probe list never moves the row's outline. The
/// width comes from the **probe data**, which the dialog owns; the free function
/// takes the names so the layout is testable without a device.
pub fn video_adapter_rect(adapters: &[String]) -> PixelRect {
    let font = LABEL_FONT.font();
    let width = std::iter::once(VIDEO_ADAPTER_AUTO)
        .map(str::to_string)
        .chain(adapters.iter().cloned())
        .map(|label| font.text_width(&label))
        .max()
        .unwrap_or(0)
        + VIDEO_CELL_PADDING * 2;
    let y = VIDEO_TOP + VideoRow::GpuAdapter.index() as i32 * VIDEO_ROW_STEP;

    PixelRect::new(VIDEO_OPTIONS_X, y, width, VIDEO_ROW_HEIGHT)
}

/// Local rectangle of option `index` of a multi-cell row (the cells follow each
/// other from [`VIDEO_OPTIONS_X`] with [`VIDEO_OPTION_GAP`] between them).
///
/// Shared by the `Antialiasing` and the three `Glow*` rows: every one of them
/// offers its alternatives side by side, and the chosen one is boxed.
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

/// Local rectangle of `Glow:` option `index` (`Off` / `On`).
pub fn video_bloom_option_rect(index: usize) -> PixelRect {
    video_cell_rect(VideoRow::Bloom, &video_row_captions(VideoRow::Bloom), index)
}

/// Local rectangle of `Glow intensity:` option `index` (`25%` … `100%`).
pub fn video_bloom_intensity_rect(index: usize) -> PixelRect {
    video_cell_rect(
        VideoRow::BloomIntensity,
        &video_row_captions(VideoRow::BloomIntensity),
        index,
    )
}

/// Local rectangle of `Glow radius:` option `index` (`1` … `4`).
pub fn video_bloom_radius_rect(index: usize) -> PixelRect {
    video_cell_rect(
        VideoRow::BloomRadius,
        &video_row_captions(VideoRow::BloomRadius),
        index,
    )
}

/// Local rectangle of a video option cell.
///
/// The `Resolution` and `GPU adapter` rows are single cyclic cells, so `index`
/// is ignored there; the `Antialiasing` and `Glow*` rows keep one cell per
/// option. The adapter cell is laid out for the `Auto` caption only — the
/// dialog's own copy (with the probe names) is [`video_adapter_rect`].
pub fn video_option_rect(row: VideoRow, index: usize) -> PixelRect {
    match row {
        VideoRow::Resolution => video_resolution_rect(),
        VideoRow::AntiAliasing => video_aa_option_rect(index),
        VideoRow::Bloom => video_bloom_option_rect(index),
        VideoRow::BloomIntensity => video_bloom_intensity_rect(index),
        VideoRow::BloomRadius => video_bloom_radius_rect(index),
        VideoRow::GpuAdapter => video_adapter_rect(&[]),
    }
}

/// Local rectangle of a video caption.
pub fn video_label_rect(row: VideoRow) -> PixelRect {
    PixelRect::new(
        VIDEO_LABEL_X,
        VIDEO_TOP + row.index() as i32 * VIDEO_ROW_STEP,
        VIDEO_OPTIONS_X - VIDEO_LABEL_X - 6,
        VIDEO_ROW_HEIGHT,
    )
}
