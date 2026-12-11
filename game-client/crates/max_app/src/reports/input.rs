//! Reports input: controls, row hit testing, clicking and keys.
//!
//! Split from `reports` under HR-2.2; behaviour-neutral.

use super::*;

impl ReportsMenu {
    /// The button under the point, if any.
    pub fn control_at(x: i32, y: i32) -> Option<ReportControl> {
        for tab in [ReportTab::Units, ReportTab::Casualties, ReportTab::Score] {
            if tab.rect().contains(x, y) {
                return Some(ReportControl::Tab(tab));
            }
        }

        for (index, rect) in CHECKBOXES.iter().enumerate() {
            if rect.contains(x, y) {
                return Some(ReportControl::Filter(index));
            }
        }

        if PAGE_UP.contains(x, y) {
            return Some(ReportControl::PageUp);
        }
        if PAGE_DOWN.contains(x, y) {
            return Some(ReportControl::PageDown);
        }
        if DONE.contains(x, y) {
            return Some(ReportControl::Done);
        }
        if HELP.contains(x, y) {
            return Some(ReportControl::Help);
        }

        None
    }
    /// The `Units` row under the point (screen slot 0..8).
    pub fn row_at(&self, _state: StateRef<'_>, x: i32, y: i32) -> Option<usize> {
        if self.tab != ReportTab::Units || !CONTENT.contains(x, y) {
            return None;
        }

        let top = CONTENT.uly + (UNIT_ROW_HEIGHT - 50) / 2;
        if y < top {
            return None;
        }

        let index = ((y - top) / UNIT_ROW_HEIGHT) as usize;
        if index >= UNIT_ROWS {
            return None;
        }

        let index = self.row_index() + index;
        (index < self.unit_rows.len()).then_some(index)
    }
    /// A click on the tab/filter/page/`Done`/`Help` buttons or on a `Units` row.
    ///
    /// `selected` — the currently selected unit (`GameManager_SelectedUnit`): a
    /// repeated click on its row closes the window (`reportmenu.cpp:1150-1152`).
    pub fn click(
        &mut self,
        state: StateRef<'_>,
        selected: Option<UnitId>,
        x: i32,
        y: i32,
    ) -> ReportAction {
        if let Some(control) = Self::control_at(x, y) {
            return self.control(state, selected, control);
        }

        if let Some(row) = self.row_at(state, x, y) {
            let id = self.unit_rows[row];
            self.set_row_index(self.row_index().min(row));

            if selected == Some(id) {
                return ReportAction::Close;
            }

            return ReportAction::SelectUnit(id);
        }

        ReportAction::None
    }
    /// Applies a GNW button.
    pub fn control(
        &mut self,
        state: StateRef<'_>,
        selected: Option<UnitId>,
        control: ReportControl,
    ) -> ReportAction {
        match control {
            ReportControl::Done => ReportAction::Close,
            ReportControl::Help => ReportAction::Help,
            ReportControl::Tab(tab) => {
                if self.tab == tab {
                    return ReportAction::None;
                }

                self.tab = tab;
                self.clamp_rows();

                // C++ selects the current unit's row when the Units tab opens
                // (`ReportMenu::UpdateStatistics` sets `row_indices[0]`).
                if tab == ReportTab::Units {
                    if let Some(selected) = selected {
                        if let Some(row) = self.unit_rows.iter().position(|id| *id == selected) {
                            if row >= self.row_count() {
                                self.set_row_index(row - self.row_count() + 1);
                            } else {
                                self.set_row_index(0);
                            }
                        }
                    }
                }

                ReportAction::None
            }
            ReportControl::Filter(index) => {
                let value = !self.filters.get(index);
                self.set_filter(index, value);
                self.rebuild(state);
                ReportAction::None
            }
            ReportControl::PageUp => {
                self.page_up();
                ReportAction::None
            }
            ReportControl::PageDown => {
                self.page_down();
                ReportAction::None
            }
        }
    }
    /// Keyboard: `Esc`/`Enter` close, `?` opens help, arrows page.
    pub fn key(&mut self, key: Key) -> ReportAction {
        match key {
            Key::Escape | Key::Enter => ReportAction::Close,
            Key::Char('?' | 'h' | 'H') => ReportAction::Help,
            Key::Up | Key::PageUp => {
                self.page_up();
                ReportAction::None
            }
            Key::Down | Key::PageDown => {
                self.page_down();
                ReportAction::None
            }
            Key::Tab
            | Key::Left
            | Key::Right
            | Key::Backspace
            | Key::Char(_)
            | Key::Alt(_)
            | Key::Other
            | Key::F1 => ReportAction::None,
        }
    }
    /// Input in the modal reports window.
    ///
    /// GNW buttons (tabs, filters, arrows, `Done`, `Help`) act on the **release**
    /// over the pressed button (`button.c:670-760`); the `Units` rows act on the
    /// press (`reportmenu.cpp:425-443`).
    pub fn input(
        &mut self,
        event: crate::ui::InputEvent,
        state: StateRef<'_>,
        selected: Option<UnitId>,
    ) -> ReportAction {
        use crate::ui::InputEvent;

        match event {
            InputEvent::Key(key) => self.key(key),
            InputEvent::MouseClick(x, y) => {
                // A GNW button press only arms the `*D` picture.
                if Self::control_at(x, y).is_some() {
                    return ReportAction::None;
                }

                self.click(state, selected, x, y)
            }
            InputEvent::MouseRelease(x, y) => match Self::control_at(x, y) {
                Some(control) if crate::press::released_in(control.rect()) => {
                    self.control(state, selected, control)
                }
                _ => ReportAction::None,
            },
            InputEvent::MouseMove(..)
            | InputEvent::RightClick(..)
            | InputEvent::MouseDoubleClick(..)
            | InputEvent::MouseWheel(..) => ReportAction::None,
        }
    }
}
