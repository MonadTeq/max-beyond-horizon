//! Preferences input: controls, dragging, clicking and keys.
//!
//! Split from `preferences` under HR-2.2; behaviour-neutral.

use super::*;

impl PreferencesDialog {
    /// Handles input.
    pub fn input(&mut self, event: InputEvent) -> PreferencesAction {
        match event {
            InputEvent::Key(key) => self.key(key),
            InputEvent::MouseClick(x, y) => self.click(x, y),
            // The slider follows the pointer while the left button is held; the other
            // controls are `GNW` buttons and ignore the move (`button.c:478-503`).
            InputEvent::MouseMove(x, _) => self.drag(x),
            InputEvent::RightClick(..)
            | InputEvent::MouseDoubleClick(..)
            | InputEvent::MouseRelease(..)
            | InputEvent::MouseWheel(..) => PreferencesAction::None,
        }
    }
    /// GNW control under the frame point — the buttons and the option rows.
    ///
    /// Used by the UI input layer to run the action on the **release** over the
    /// pressed control (`button.c:478-503`, `:670-760`). `None` — the point is not
    /// a control (a field edit, the window background).
    pub fn control_at(&self, x: i32, y: i32) -> Option<usize> {
        let lx = x - WINDOW_ULX;
        let ly = y - WINDOW_ULY;

        if DONE_BUTTON.contains(lx, ly) {
            return Some(1000);
        }
        if CANCEL_BUTTON.contains(lx, ly) {
            return Some(1001);
        }
        if HELP_BUTTON.contains(lx, ly) {
            return Some(1002);
        }

        self.rows.iter().position(|row| row.rect.contains(lx, ly))
    }
    pub(crate) fn click(&mut self, x: i32, y: i32) -> PreferencesAction {
        let lx = x - WINDOW_ULX;
        let ly = y - WINDOW_ULY;

        if DONE_BUTTON.contains(lx, ly) {
            self.commit_edit();
            return PreferencesAction::Done;
        }
        if CANCEL_BUTTON.contains(lx, ly) {
            self.cancel_edit();
            return PreferencesAction::Cancel;
        }
        if HELP_BUTTON.contains(lx, ly) {
            self.commit_edit();
            return PreferencesAction::Help;
        }

        let hit = self.rows.iter().position(|row| row.rect.contains(lx, ly));

        // A click outside the active field commits its value — like
        // `ProcessTextEditKeyPress(GNW_KB_KEY_RETURN)` before processing the control.
        let mut changed = false;

        if let Some(editing) = self.editing {
            let inside = self
                .rows
                .get(editing)
                .and_then(|row| row.field)
                .is_some_and(|field| field.contains(lx, ly));

            if !inside {
                changed |= self.commit_edit();
            }
        }

        // The video rows of `SETUPPIC`: the choice applies at once (the driver
        // rebuilds the window for a resolution or switches the anti-aliasing mode
        // of the output layer). The rows are not part of the `Cancel` snapshot —
        // they are presentation, not `preferences.ini` values.
        if let Some(adapter) = self.adapter_choice_at(lx, ly) {
            return PreferencesAction::GpuAdapter(adapter);
        }

        if let Some(choice) = self.video_choice_at(lx, ly) {
            if choice == self.video {
                return if changed {
                    PreferencesAction::Changed
                } else {
                    PreferencesAction::None
                };
            }

            self.video = choice;

            return PreferencesAction::Video(choice);
        }

        let Some(index) = hit else {
            return if changed {
                PreferencesAction::Changed
            } else {
                PreferencesAction::None
            };
        };
        let Some(row) = self.rows.get(index).cloned() else {
            return PreferencesAction::None;
        };

        match row.kind {
            ControlKind::Checkbox => {
                let current = self.draft.bool_value(row.key).unwrap_or(false);
                self.draft.set_bool(row.key, !current);
                self.focus = Some(index);
                PreferencesAction::Changed
            }
            ControlKind::Slider => {
                let slider = row.slider.expect("slider rect");
                let (min, max) = row.key.range();
                let value = (lx - slider.ulx) * max / SLIDER_SLIT_WIDTH;
                self.draft.set_int(row.key, value.clamp(min, max));
                self.focus = Some(index);
                PreferencesAction::Changed
            }
            ControlKind::EditInt | ControlKind::EditStr => {
                self.begin_edit(index);
                self.focus = Some(index);
                if changed {
                    PreferencesAction::Changed
                } else {
                    PreferencesAction::None
                }
            }
            ControlKind::Label | ControlKind::Section => {
                if changed {
                    PreferencesAction::Changed
                } else {
                    PreferencesAction::None
                }
            }
        }
    }
    pub(crate) fn key(&mut self, key: Key) -> PreferencesAction {
        if let Some(index) = self.editing {
            return match key {
                Key::Escape => {
                    // C++: the first Esc while a field is active only leaves
                    // editing (`ProcessTextEditKeyPress(ESC)`).
                    if self.commit_edit() {
                        PreferencesAction::Changed
                    } else {
                        PreferencesAction::None
                    }
                }
                Key::Enter => {
                    if self.commit_edit() {
                        PreferencesAction::Changed
                    } else {
                        PreferencesAction::None
                    }
                }
                Key::Backspace => {
                    self.edit_buffer.pop();
                    PreferencesAction::None
                }
                Key::Char(character) => {
                    let numeric = self
                        .rows
                        .get(index)
                        .is_some_and(|row| row.kind == ControlKind::EditInt);

                    if (character.is_ascii_graphic() || character == ' ')
                        && (!numeric || character.is_ascii_digit())
                        && self.edit_buffer.chars().count() < 63
                    {
                        self.edit_buffer.push(character);
                    }
                    PreferencesAction::None
                }
                _ => PreferencesAction::None,
            };
        }

        match key {
            Key::Escape => PreferencesAction::Cancel,
            Key::Enter => PreferencesAction::Done,
            Key::Char('/') | Key::Char('?') => PreferencesAction::Help,
            Key::Tab | Key::Down => {
                self.step_focus(1);
                PreferencesAction::None
            }
            Key::Up => {
                self.step_focus(-1);
                PreferencesAction::None
            }
            Key::Char(' ') => {
                // Video rows are focused like any other row: Space advances the
                // cyclic Resolution/GPU adapter cells / turns on the next
                // anti-aliasing mode.
                if let Some(row) = self.focused_video() {
                    if row == VideoRow::GpuAdapter {
                        return match self.cycle_adapter(1) {
                            Some(adapter) => PreferencesAction::GpuAdapter(adapter),
                            None => PreferencesAction::None,
                        };
                    }

                    return self.apply_video_choice(row.cycle(self.video, 1));
                }

                let Some(index) = self.focus else {
                    return PreferencesAction::None;
                };
                let Some(row) = self.rows.get(index).cloned() else {
                    return PreferencesAction::None;
                };

                if row.kind == ControlKind::Checkbox {
                    let current = self.draft.bool_value(row.key).unwrap_or(false);
                    self.draft.set_bool(row.key, !current);
                    return PreferencesAction::Changed;
                }

                PreferencesAction::None
            }
            Key::Left | Key::Right => {
                if let Some(row) = self.focused_video() {
                    let delta = if key == Key::Right { 1 } else { -1 };

                    if row == VideoRow::GpuAdapter {
                        return match self.cycle_adapter(delta) {
                            Some(adapter) => PreferencesAction::GpuAdapter(adapter),
                            None => PreferencesAction::None,
                        };
                    }

                    return self.apply_video_choice(row.cycle(self.video, delta));
                }

                let Some(index) = self.focus else {
                    return PreferencesAction::None;
                };
                let Some(row) = self.rows.get(index).cloned() else {
                    return PreferencesAction::None;
                };

                if row.kind != ControlKind::Slider {
                    return PreferencesAction::None;
                }

                let (min, max) = row.key.range();
                let step = if row.key == PrefKey::QuickScroll {
                    4
                } else {
                    1
                };
                let delta = if key == Key::Right { step } else { -step };
                let current = self.draft.int_value(row.key).unwrap_or(min);

                self.draft
                    .set_int(row.key, (current + delta).clamp(min, max));
                PreferencesAction::Changed
            }
            _ => PreferencesAction::None,
        }
    }
    pub(crate) fn step_focus(&mut self, delta: i32) {
        let mut interactive: Vec<usize> = self
            .rows
            .iter()
            .enumerate()
            .filter(|(_, row)| row.kind != ControlKind::Section)
            .map(|(index, _)| index)
            .collect();

        // The video rows of `SETUPPIC` take part in the keyboard order after the
        // preference rows, so `Tab`/Up/Down reach the cyclic Resolution cell.
        if self.has_video_rows() {
            let start = self.rows.len();

            interactive.extend(start..start + VideoRow::ALL.len());
        }

        if interactive.is_empty() {
            self.focus = None;
            return;
        }

        let current = self
            .focus
            .and_then(|focus| interactive.iter().position(|index| *index == focus))
            .map(|position| position as i32)
            .unwrap_or(if delta > 0 { -1 } else { 0 });
        let position = (current + delta).rem_euclid(interactive.len() as i32) as usize;

        self.focus = Some(interactive[position]);
    }
    pub(crate) fn begin_edit(&mut self, index: usize) {
        let Some(row) = self.rows.get(index) else {
            return;
        };
        let value = self.current_string(row.key);

        self.editing = Some(index);
        self.edit_buffer = value.clone();
        self.edit_initial = value;
    }
    pub(crate) fn current_string(&self, key: PrefKey) -> String {
        if let Some(value) = self.draft.int_value(key) {
            return value.to_string();
        }
        if let Some(value) = self.draft.string_value(key) {
            return value.to_string();
        }

        String::new()
    }
    /// Commits the input field value. `true` — the value changed.
    pub(crate) fn commit_edit(&mut self) -> bool {
        let Some(index) = self.editing.take() else {
            return false;
        };
        let Some(row) = self.rows.get(index).cloned() else {
            return false;
        };
        let text = self.edit_buffer.trim().to_string();
        let mut changed = false;

        match row.kind {
            ControlKind::EditInt => {
                if let Ok(value) = text.parse::<i32>() {
                    let (min, max) = row.key.range();
                    let value = value.clamp(min, max);

                    changed = self.draft.int_value(row.key) != Some(value);
                    self.draft.set_int(row.key, value);
                }
            }
            ControlKind::EditStr => {
                changed = self.draft.string_value(row.key) != Some(text.as_str());
                self.draft.set_string(row.key, &text);
            }
            _ => {}
        }

        changed
    }
    pub(crate) fn cancel_edit(&mut self) {
        if let Some(index) = self.editing.take() {
            let value = self.edit_initial.clone();
            if let Some(row) = self.rows.get(index).cloned() {
                if row.kind == ControlKind::EditStr {
                    self.draft.set_string(row.key, &value);
                } else if let Ok(value) = value.parse::<i32>() {
                    self.draft.set_int(row.key, value);
                }
            }
        }
    }
}
