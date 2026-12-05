//! Preferences video rows: adapters, resolution, AA and bloom choices.
//!
//! Split from `preferences` under HR-2.2; behaviour-neutral.

use super::*;

impl PreferencesDialog {
    /// Seeds the video rows with the presentation the window currently runs
    /// (the driver reads it from the SDL window: `RenderScale` + `AaMode`).
    pub fn with_video(mut self, video: VideoChoice) -> Self {
        self.video = video;

        self
    }
    /// Updates the video rows to the presentation the window really runs (a
    /// refused window reopen must not leave a lie on screen).
    pub fn set_video(&mut self, video: VideoChoice) {
        self.video = video;
    }
    /// Seeds the GPU adapter row with the probe data of the driver.
    ///
    /// `adapters` — the names SDL reported, in dialog order; `adapter` — the
    /// name the running device really uses, or `None` for `Auto`. The list is
    /// empty when the probe failed (no Vulkan device): the row then shows `Auto`
    /// only, so the dialog never offers an adapter that cannot be created.
    pub fn with_adapters(mut self, adapters: Vec<String>, adapter: Option<String>) -> Self {
        self.adapters = adapters;
        self.adapter = adapter;

        self
    }
    /// Updates the adapter row (the driver re-seeds it after a device rebuild).
    pub fn set_adapters(&mut self, adapters: Vec<String>, adapter: Option<String>) {
        self.adapters = adapters;
        self.adapter = adapter;
    }
    /// GPU adapters the dialog offers (`Auto` is always the first position).
    pub fn adapters(&self) -> &[String] {
        &self.adapters
    }
    /// The adapter the row shows; `None` — `Auto`.
    pub fn adapter(&self) -> Option<&str> {
        self.adapter.as_deref()
    }
    /// Caption of the cyclic `GPU adapter` cell.
    pub fn adapter_caption(&self) -> String {
        self.adapter
            .clone()
            .unwrap_or_else(|| VIDEO_ADAPTER_AUTO.to_string())
    }
    /// Screen rectangle of the `GPU adapter` cell (for tests/QA clicks).
    pub fn adapter_option_screen_rect(&self) -> Option<PixelRect> {
        if !self.has_video_rows() {
            return None;
        }
        let rect = video_adapter_rect(&self.adapters);

        Some(PixelRect::new(
            WINDOW_ULX + rect.ulx,
            WINDOW_ULY + rect.uly,
            rect.width,
            rect.height,
        ))
    }
    /// The cyclic positions of the adapter row: `Auto` first, then the names.
    pub(crate) fn adapter_options(&self) -> Vec<Option<String>> {
        std::iter::once(None)
            .chain(self.adapters.iter().cloned().map(Some))
            .collect()
    }
    /// Cyclic step of the adapter row (`delta > 0` advances to the next option).
    ///
    /// Returns the new selection (`None` — `Auto`); `None` when the row is not
    /// part of the dialog or the selection did not change.
    pub(crate) fn cycle_adapter(&mut self, delta: i32) -> Option<Option<String>> {
        if !self.has_video_rows() {
            return None;
        }

        let options = self.adapter_options();
        let index = options
            .iter()
            .position(|option| *option == self.adapter)
            .unwrap_or(0);
        let count = options.len() as i32;
        let next = (index as i32 + delta).rem_euclid(count) as usize;
        let choice = options[next].clone();

        if choice == self.adapter {
            return None;
        }

        self.adapter = choice.clone();

        Some(choice)
    }
    /// The adapter under a local dialog point, if the row is hit.
    pub(crate) fn adapter_choice_at(&mut self, lx: i32, ly: i32) -> Option<Option<String>> {
        if !self.has_video_rows() || !video_adapter_rect(&self.adapters).contains(lx, ly) {
            return None;
        }

        // A click advances the cyclic cell, like `Resolution`.
        self.cycle_adapter(1)
    }
    /// The video rows of the dialog.
    pub const fn video(&self) -> VideoChoice {
        self.video
    }
    /// Whether the video rows are drawn: only `SETUPPIC` has the free block below
    /// `Player Name` (`PREFSPIC` fills it with the `preferences` section).
    pub const fn has_video_rows(&self) -> bool {
        matches!(self.variant, PreferencesVariant::Setup)
    }
    /// Screen rectangle of a video option (for tests/QA clicks).
    pub fn video_option_screen_rect(&self, row: VideoRow, index: usize) -> Option<PixelRect> {
        if !self.has_video_rows() {
            return None;
        }
        let rect = match row {
            VideoRow::GpuAdapter => video_adapter_rect(&self.adapters),
            _ => video_option_rect(row, index),
        };

        Some(PixelRect::new(
            WINDOW_ULX + rect.ulx,
            WINDOW_ULY + rect.uly,
            rect.width,
            rect.height,
        ))
    }
    /// The choice under a local dialog point, if a video option is hit.
    pub(crate) fn video_choice_at(&self, lx: i32, ly: i32) -> Option<VideoChoice> {
        if !self.has_video_rows() {
            return None;
        }

        if video_resolution_rect().contains(lx, ly) {
            // The cyclic cell: a click advances to the next standard target.
            return VideoRow::Resolution.cycle(self.video, 1);
        }

        // The `Antialiasing` and `Glow*` rows are inert at `S = 1`: a click on
        // them reports no choice, the options stay drawn but greyed out.
        if !VideoRow::AntiAliasing.is_enabled(self.video) {
            return None;
        }

        for row in [
            VideoRow::AntiAliasing,
            VideoRow::Bloom,
            VideoRow::BloomIntensity,
            VideoRow::BloomRadius,
        ] {
            for index in 0..row.option_count() {
                if video_option_rect(row, index).contains(lx, ly) {
                    return row.apply(self.video, index);
                }
            }
        }

        None
    }
    /// The video row that currently has keyboard focus (the video rows follow
    /// the preference rows in the `Tab` order).
    pub(crate) fn focused_video(&self) -> Option<VideoRow> {
        if !self.has_video_rows() {
            return None;
        }

        let offset = self.focus?.checked_sub(self.rows.len())?;

        VideoRow::ALL.get(offset).copied()
    }
    /// Moves the keyboard focus to a video row (the `Tab` order and tests).
    pub fn focus_video(&mut self, row: VideoRow) {
        if self.has_video_rows() {
            self.focus = Some(self.rows.len() + row.index());
        }
    }
    /// Applies a choice produced by a video row action (click/Space/Left/Right).
    pub(crate) fn apply_video_choice(&mut self, choice: Option<VideoChoice>) -> PreferencesAction {
        match choice {
            Some(choice) if choice != self.video => {
                self.video = choice;

                PreferencesAction::Video(choice)
            }
            _ => PreferencesAction::None,
        }
    }
}
