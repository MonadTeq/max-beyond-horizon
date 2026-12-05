//! Build queue and production rates: add, remove, repeat and page.
//!
//! Split from `buildmenu` under HR-2.2; behaviour-neutral.

use super::*;

impl BuildMenu {
    /// `AddSelection` — add the selected type to the queue (factory).
    pub fn add_to_queue(&mut self) -> bool {
        let Some(unit_type) = self.selected_type() else {
            return false;
        };

        if !can_build(self.builder_type, unit_type) {
            self.status = BuildError::NotBuildable.message().to_string();
            return false;
        }

        if self.factory {
            if self.queue.len() >= 16 {
                self.status = "build queue is full".to_string();
                return false;
            }

            self.queue.push(unit_type);
        } else {
            self.queue.clear();
            self.queue.push(unit_type);
        }

        self.queue_selected = self.queue.len().saturating_sub(1);
        self.scroll_queue_to_selection();
        self.status.clear();
        true
    }
    /// `RemoveSelection` — remove the selected queue element.
    pub fn remove_from_queue(&mut self) -> bool {
        if self.queue.is_empty() {
            return false;
        }

        let index = self.queue_selected.min(self.queue.len() - 1);
        self.queue.remove(index);

        if self.queue_selected >= self.queue.len() {
            self.queue_selected = self.queue.len().saturating_sub(1);
        }

        self.queue_active = !self.queue.is_empty();
        self.scroll_queue_to_selection();
        true
    }
    /// `Repeat` (factory only).
    pub fn toggle_repeat(&mut self) -> bool {
        if !self.factory {
            return false;
        }

        self.repeat = !self.repeat;
        true
    }
    /// `1101..1103` — the 1×/2×/4× buttons.
    pub fn set_rate(&mut self, state: StateRef<'_>, rate: u16) -> bool {
        let max_rate = self.max_rate(state);

        if rate > max_rate {
            // C++ `AbstractBuildMenu::Draw`: for a Training Hall the 2×/4× buttons
            // are off, and for a mobile builder the speed is limited by the storage.
            self.status = if self.builder_type == UnitType::TrainingHall {
                format!("{rate}x is not available for Training Hall")
            } else {
                format!("{rate}x needs more storage; max {max_rate}x")
            };
            return false;
        }

        self.build_rate = rate.max(1);
        self.status.clear();
        true
    }
    /// Selection of the main list row.
    pub fn select(&mut self, index: usize) {
        if index < self.unit_types.len() {
            self.selected = index;
            self.queue_active = false;
            self.status.clear();
            self.scroll_to_selection();
        }
    }
    /// Selection of the queue row.
    pub fn select_queue(&mut self, index: usize) {
        if index < self.queue.len() {
            self.queue_selected = index;
            self.queue_active = true;
            self.status.clear();
            self.scroll_queue_to_selection();
        }
    }
    /// List scrolling (`UnitTypeSelector::ScrollTo`).
    pub(crate) fn scroll_to_selection(&mut self) {
        if self.selected < self.page_min {
            self.page_min = self.selected;
        }

        if self.selected >= self.page_min + LIST_ROWS {
            self.page_min = self.selected + 1 - LIST_ROWS;
        }

        if self.page_min + LIST_ROWS > self.unit_types.len() {
            self.page_min = self.unit_types.len().saturating_sub(LIST_ROWS);
        }
    }
    /// Queue scrolling.
    pub(crate) fn scroll_queue_to_selection(&mut self) {
        if self.queue_selected < self.queue_page {
            self.queue_page = self.queue_selected;
        }

        if self.queue_selected >= self.queue_page + QUEUE_ROWS {
            self.queue_page = self.queue_selected + 1 - QUEUE_ROWS;
        }

        if self.queue_page + QUEUE_ROWS > self.queue.len() {
            self.queue_page = self.queue.len().saturating_sub(QUEUE_ROWS);
        }
    }
    /// List up/down arrow.
    pub fn page_list(&mut self, down: bool) {
        if down {
            if self.selected + 1 < self.unit_types.len() {
                self.selected += 1;
            }
        } else {
            self.selected = self.selected.saturating_sub(1);
        }

        self.scroll_to_selection();
    }
    /// Queue up/down arrow.
    pub fn page_queue(&mut self, down: bool) {
        if self.queue.is_empty() {
            return;
        }

        if down {
            if self.queue_selected + 1 < self.queue.len() {
                self.queue_selected += 1;
            }
        } else {
            self.queue_selected = self.queue_selected.saturating_sub(1);
        }

        self.scroll_queue_to_selection();
    }
    /// Mouse wheel over the list (`notches` > 0 — wheel up).
    ///
    /// C++ `UnitTypeSelector` scrolls the rows with the up/down arrows and the scroll
    /// buttons (`unittypeselector.cpp:187-210`); its `ScrollTo` (`:101-117`) keeps the
    /// selection in the visible page. The Klei port has no wheel path at all yet (the
    /// upstream roadmap still lists wheel support as a quality-of-life item), so the
    /// port maps the wheel onto that same row scroll: one row per notch, in the active
    /// selector (the factory queue when it was clicked/`Tab`-ed, otherwise the
    /// available list). Only presentation state changes — no order is issued.
    pub fn wheel(&mut self, notches: i32) -> BuildMenuAction {
        if notches == 0 {
            return BuildMenuAction::None;
        }

        let down = notches < 0;

        for _ in 0..notches.unsigned_abs() {
            if self.factory && self.queue_active {
                self.page_queue(down);
            } else {
                self.page_list(down);
            }
        }

        BuildMenuAction::None
    }
}
