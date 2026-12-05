//! Preferences dialog state: rows, values, edit buffer and sliders.
//!
//! Split from `preferences` under HR-2.2; behaviour-neutral.

use super::*;

impl PreferencesDialog {
    /// Creates the dialog with the `OptionsMenu::Init` layout for the variant.
    pub fn new(variant: PreferencesVariant, prefs: Preferences, info: PreferencesInfo) -> Self {
        let debug = debug_section_enabled(&prefs);
        let rows = layout(variant, debug);

        Self {
            variant,
            debug,
            draft: prefs.clone(),
            initial: prefs,
            info,
            video: VideoChoice::default(),
            adapters: Vec::new(),
            adapter: None,
            rows,
            focus: None,
            editing: None,
            edit_buffer: String::new(),
            edit_initial: String::new(),
        }
    }
    /// The debug section is part of this dialog (debug build with `settings["debug"]`).
    pub const fn has_debug_section(&self) -> bool {
        self.debug
    }
    /// Dialog variant.
    pub const fn variant(&self) -> PreferencesVariant {
        self.variant
    }
    /// Visible rows (in C++ order).
    pub fn rows(&self) -> &[Row] {
        &self.rows
    }
    /// Row by key.
    pub fn row(&self, key: PrefKey) -> Option<&Row> {
        self.rows.iter().find(|row| row.key == key)
    }
    /// Index of the row being edited (for tests/QA).
    pub fn editing(&self) -> Option<usize> {
        self.editing
    }
    /// Text in the input field (for tests).
    pub fn edit_buffer(&self) -> &str {
        &self.edit_buffer
    }
    /// Read-only label text (with the values substituted).
    pub fn label_text(&self, key: PrefKey) -> Option<String> {
        Some(match key {
            PrefKey::PlayModeLabel => self.info.play_mode_text(),
            PrefKey::OpponentLabel => self.info.opponent_text(),
            PrefKey::VictoryLabel => self.info.victory_text(),
            PrefKey::MusicVolumeLabel => "Volume:".to_string(),
            _ => return None,
        })
    }
    /// Control value as a number (checkbox — 0/1) for `assert prefs-value`.
    pub fn value(&self, key: PrefKey) -> Option<i32> {
        if let Some(value) = self.draft.bool_value(key) {
            return Some(i32::from(value));
        }
        self.draft.int_value(key)
    }
    /// String control value (for tests/logs).
    pub fn string_value(&self, key: PrefKey) -> Option<String> {
        if let Some(value) = self.draft.string_value(key) {
            return Some(value.to_string());
        }
        None
    }
    /// The input field text as `Enter` sees it
    /// (`timer`/`endturn` — a number, `player_name`/`host_address` — a string).
    pub fn edit_text(&self, key: PrefKey) -> Option<String> {
        if !key.is_edit() || !self.rows.iter().any(|row| row.key == key) {
            return None;
        }

        Some(self.current_string(key))
    }
    /// Toggles a checkbox (keyboard/QA test). `false` — the key is not a checkbox.
    pub fn toggle(&mut self, key: PrefKey) -> bool {
        let Some(row) = self.rows.iter().find(|row| row.key == key) else {
            return false;
        };
        if row.kind != ControlKind::Checkbox {
            return false;
        }
        let current = self.draft.bool_value(key).unwrap_or(false);

        self.draft.set_bool(key, !current)
    }
    /// Sets a slider (click/QA). `false` — the key is not a slider.
    pub fn set_slider(&mut self, key: PrefKey, value: i32) -> bool {
        let Some(row) = self.rows.iter().find(|row| row.key == key) else {
            return false;
        };
        if row.kind != ControlKind::Slider {
            return false;
        }

        self.draft.set_int(key, value)
    }
    /// Screen rectangle of the control (for QA clicks/tests).
    pub fn screen_rect(&self, key: PrefKey) -> Option<PixelRect> {
        let row = self.row(key)?;

        Some(PixelRect::new(
            WINDOW_ULX + row.rect.ulx,
            WINDOW_ULY + row.rect.uly,
            row.rect.width,
            row.rect.height,
        ))
    }
    /// Screen `x` of the slider for the value `value` (for QA).
    pub fn slider_screen_x(&self, key: PrefKey, value: i32) -> Option<i32> {
        let row = self.row(key)?;
        let slider = row.slider?;
        let (min, max) = key.range();
        let value = value.clamp(min, max);
        let x = slider.ulx + value * SLIDER_SLIT_WIDTH / max;

        Some(WINDOW_ULX + x)
    }
    /// The slider value that a click at the screen point `screen_x` gives
    /// (`OptionsMenu::UpdateSlider`: `((x − track)·max) / 57`).
    pub fn slider_value_at(&self, key: PrefKey, screen_x: i32) -> Option<i32> {
        let row = self.row(key)?;
        let slider = row.slider?;
        let (min, max) = key.range();
        let value = (screen_x - WINDOW_ULX - slider.ulx) * max / SLIDER_SLIT_WIDTH;

        Some(value.clamp(min, max))
    }
    /// Row of a slider under the screen point (`None` — not a slider).
    ///
    /// The press rectangle of a slider is the `Image` of the oracle's
    /// `InitSliderControl` (`optionsmenu.cpp:130-141`): the `PRFSLIT` groove plus
    /// 10 px on each side, 20 px high — a [`Row`] of kind [`ControlKind::Slider`].
    pub fn slider_at(&self, x: i32, y: i32) -> Option<usize> {
        let lx = x - WINDOW_ULX;
        let ly = y - WINDOW_ULY;

        self.rows
            .iter()
            .position(|row| row.kind == ControlKind::Slider && row.rect.contains(lx, ly))
    }
    /// The drag of a slider (`OptionsMenu::ProcessKeyPress` → `UpdateSlider`).
    ///
    /// C++ points the value at the cursor for as long as the left button is held
    /// (`optionsmenu.cpp:486-498`) — including outside the groove, where the value
    /// saturates at the range ends (`DrawSlider`, `:274-275`). The slider is the one
    /// the press started on, so the pointer may wander anywhere.
    pub(crate) fn drag(&mut self, x: i32) -> PreferencesAction {
        if !crate::press::held() {
            return PreferencesAction::None;
        }

        let Some((origin_x, origin_y)) = crate::press::origin() else {
            return PreferencesAction::None;
        };
        let Some(index) = self.slider_at(origin_x, origin_y) else {
            return PreferencesAction::None;
        };
        let Some(row) = self.rows.get(index).cloned() else {
            return PreferencesAction::None;
        };
        let Some(value) = self.slider_value_at(row.key, x) else {
            return PreferencesAction::None;
        };

        if self.draft.int_value(row.key) == Some(value) {
            return PreferencesAction::None;
        }

        self.draft.set_int(row.key, value);
        self.focus = Some(index);

        PreferencesAction::Changed
    }
}
