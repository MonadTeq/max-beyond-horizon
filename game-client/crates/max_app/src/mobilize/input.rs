//! Mobilization input: mode/filter toggles, selection, buying and keys.
//!
//! Split from `mobilize` under HR-2.2; behaviour-neutral.

use super::*;

impl Mobilization {
    /// `PopulateTeamUnitsList` by the toggle (`1100`/`1101`).
    pub fn toggle_mode(&mut self) {
        self.mode = match self.mode {
            CargoMode::Buy => CargoMode::Upgrade,
            CargoMode::Upgrade => CargoMode::Buy,
        };
        self.rebuild_types();
        self.status = match self.mode {
            CargoMode::Buy => "Buy units".to_string(),
            CargoMode::Upgrade => "Upgrade units".to_string(),
        };
    }
    /// Toggles the domain filter (`1003`…`1012`); in buy mode the buttons
    /// are off (C++ `Disable`).
    pub fn toggle_filter(&mut self, index: usize) {
        if self.mode != CargoMode::Upgrade || index >= self.filters.len() {
            return;
        }
        self.filters[index] = !self.filters[index];
        let previous = self.selected_type();
        self.types = upgrade_types(&self.filters);
        self.type_selected = previous
            .and_then(|unit| self.types.iter().position(|candidate| *candidate == unit))
            .unwrap_or(0);
        self.ensure_type_visible();
        if self.selected_type() != previous {
            self.info = self.selected_type();
            self.rebuild_controls();
        }
    }
    /// `CargoMenu::Select(index)` for the "Purchased" list.
    pub fn select_loadout(&mut self, index: usize) {
        let count = self.loadout_rows().len();
        if index >= count {
            return;
        }

        self.loadout_selected = index;
        self.ensure_loadout_visible();

        if let Some(supply) = self.loadout_row(index) {
            self.info = Some(supply.unit_type);
            self.rebuild_controls();
        }
    }
    /// Selecting an "Available" list row (a click on it).
    pub fn select_type(&mut self, index: usize) {
        if index >= self.types.len() {
            return;
        }

        self.type_selected = index;
        self.active = ActiveList::Types;
        self.ensure_type_visible();
        self.info = self.selected_type();
        self.rebuild_controls();
    }
    /// Arrow/PageUp/PageDown over the active list.
    pub fn step(&mut self, delta: i32) {
        match self.active {
            ActiveList::Types => {
                if self.types.is_empty() {
                    return;
                }
                let last = self.types.len() as i32 - 1;
                self.type_selected = (self.type_selected as i32 + delta).clamp(0, last) as usize;
                self.ensure_type_visible();
                self.info = self.selected_type();
                self.rebuild_controls();
            }
            ActiveList::Loadout => {
                let count = self.loadout_rows().len();
                if count == 0 {
                    return;
                }
                let last = count as i32 - 1;
                self.loadout_selected =
                    (self.loadout_selected as i32 + delta).clamp(0, last) as usize;
                self.ensure_loadout_visible();
                if let Some(supply) = self.loadout_row(self.loadout_selected) {
                    self.info = Some(supply.unit_type);
                    self.rebuild_controls();
                }
            }
        }
    }
    /// List page (by `max_item_count` rows).
    pub fn page(&mut self, delta: i32) {
        let rows = match self.active {
            ActiveList::Types => AVAILABLE_ROWS as i32,
            ActiveList::Loadout => PURCHASED_ROWS as i32,
        };
        self.step(delta * rows);
    }
    /// List scrolling without changing the selection (the `BLDUP__`/`BLDDWN` arrows).
    pub fn scroll(&mut self, list: ActiveList, delta: i32) {
        match list {
            ActiveList::Types => {
                let rows = self.types.len().saturating_sub(AVAILABLE_ROWS);
                self.type_page = (self.type_page as i32 + delta).clamp(0, rows as i32) as usize;
            }
            ActiveList::Loadout => {
                let rows = self.loadout_rows().len().saturating_sub(PURCHASED_ROWS);
                self.loadout_page =
                    (self.loadout_page as i32 + delta).clamp(0, rows as i32) as usize;
            }
        }
    }
    /// `CargoMenu::BuyUnit`: buy the selected type.
    pub fn buy_selected(&mut self) -> bool {
        self.buy(self.type_selected)
    }
    /// Buying by the "Available" list index.
    pub fn buy(&mut self, index: usize) -> bool {
        let Some(&unit) = self.types.get(index) else {
            return false;
        };

        if !PURCHASE_UNITS.contains(&unit) {
            self.status = format!("{} is not for sale", unit_label(unit));
            return false;
        }

        let cost = self.price(unit);
        if cost > self.credits {
            self.status = format!("Not enough credits: {} costs {cost}", unit_label(unit));
            return false;
        }

        self.credits -= cost;
        self.bought.push(TeamSupply {
            unit_type: unit,
            cargo: 0,
        });
        self.loadout_selected = self.loadout_rows().len() - 1;
        self.ensure_loadout_visible();
        self.info = Some(unit);
        self.rebuild_controls();
        self.status = format!("Bought {} for {cost} credits", unit_label(unit));
        true
    }
    /// `CargoMenu::DeleteUnit`: sell the selected "Purchased" row (except
    /// the free mission loadout).
    pub fn delete_selected(&mut self) -> bool {
        if !self.can_delete() {
            self.status = if self.loadout_selected < self.free.len() {
                "The free mission loadout cannot be sold".to_string()
            } else {
                "Select a purchased unit to delete".to_string()
            };
            return false;
        }

        let index = self.loadout_selected - self.free.len();
        let supply = self.bought.remove(index);
        let refund = self.price(supply.unit_type) + u32::from(supply.cargo) / 5;

        self.credits = self.credits.saturating_add(refund);
        self.loadout_selected = self.loadout_selected.min(self.loadout_rows().len() - 1);
        self.ensure_loadout_visible();
        if let Some(supply) = self.loadout_row(self.loadout_selected) {
            self.info = Some(supply.unit_type);
        }
        self.rebuild_controls();
        self.status = format!("Sold {} for {refund} credits", unit_label(supply.unit_type));
        true
    }
    /// Click on the cargo slider (`Scrollbar::ProcessKey`, `pcode 1106`).
    pub fn click_cargo(&mut self, x: i32, y: i32) -> bool {
        if !CARGO_BAR.contains(x, y) {
            return false;
        }

        let capacity = self.cargo_capacity();
        if capacity <= 0 {
            return false;
        }

        let from_bottom = CARGO_BAR.lry() - y;
        let value = (CARGO_BAR.height / 2 + capacity * from_bottom) / CARGO_BAR.height;
        let value = value
            .max(self.cargo_take_max())
            .min(capacity)
            .min(self.cargo_give_max());
        self.set_cargo_value(value);
        true
    }
    /// Sets the slider value (`cargos[index] = value * 5`), debiting
    /// `new - old` credits (1 credit per 5 units).
    pub fn set_cargo_value(&mut self, value: i32) {
        let capacity = self.cargo_capacity();
        if capacity < 0 {
            return;
        }
        let value = value
            .max(self.cargo_take_max())
            .min(capacity)
            .min(self.cargo_give_max())
            .max(0);
        let old = self.cargo_value();
        let delta = value - old;

        if delta > 0 {
            self.credits = self.credits.saturating_sub(delta as u32);
        } else {
            self.credits = self.credits.saturating_add((-delta) as u32);
        }

        let cargo = (value * 5) as u16;
        let index = self.cargo_row();
        if index < self.free.len() {
            self.free[index].cargo = cargo;
        } else if let Some(supply) = self.bought.get_mut(index - self.free.len()) {
            supply.cargo = cargo;
        }
    }
    /// Click on the screen (the same rectangles as the C++ buttons).
    pub fn handle_click(&mut self, x: i32, y: i32) -> CargoAction {
        self.status.clear();

        if DONE_BUTTON.contains(x, y) {
            return CargoAction::Done;
        }
        if CANCEL_BUTTON.contains(x, y) {
            return CargoAction::Cancel;
        }
        if BUY_BUTTON.contains(x, y) {
            self.buy_selected();
            return CargoAction::None;
        }
        if DELETE_BUTTON.contains(x, y) {
            self.delete_selected();
            return CargoAction::None;
        }
        if HELP_BUTTON.contains(x, y) {
            return CargoAction::Help;
        }
        if DESCRIPTION_BUTTON.contains(x, y) {
            self.description = !self.description;
            return CargoAction::None;
        }
        if TOGGLE_BUTTON.contains(x, y) {
            self.toggle_mode();
            return CargoAction::None;
        }
        for (index, filter) in [
            UpgradeFilter::Ground,
            UpgradeFilter::Air,
            UpgradeFilter::Sea,
            UpgradeFilter::Building,
            UpgradeFilter::Combat,
        ]
        .into_iter()
        .enumerate()
        {
            if filter.rect().contains(x, y) {
                self.toggle_filter(index);
                return CargoAction::None;
            }
        }
        if LIST_UP.contains(x, y) {
            self.scroll(ActiveList::Types, -1);
            return CargoAction::None;
        }
        if LIST_DOWN.contains(x, y) {
            self.scroll(ActiveList::Types, 1);
            return CargoAction::None;
        }
        if PURCHASE_UP.contains(x, y) {
            self.scroll(ActiveList::Loadout, -1);
            return CargoAction::None;
        }
        if PURCHASE_DOWN.contains(x, y) {
            self.scroll(ActiveList::Loadout, 1);
            return CargoAction::None;
        }

        if let Some((row, increase)) = self.control_at(x, y) {
            self.adjust_upgrade(row, increase);
            return CargoAction::None;
        }
        if self.click_cargo(x, y) {
            return CargoAction::None;
        }

        if AVAILABLE_AREA.contains(x, y) {
            let row = ((y - AVAILABLE_AREA.uly) / LIST_ROW) as usize;
            let index = self.type_page + row;
            if index < self.types.len() {
                // A repeated click on the selected row — `Select(1)` →
                // `OnUnitTypeConfirmed` → `BuyUnit`.
                if index == self.type_selected && self.info == self.selected_type() {
                    self.buy(index);
                } else {
                    self.select_type(index);
                }
                return CargoAction::None;
            }
        }

        if PURCHASED_AREA.contains(x, y) {
            let row = ((y - PURCHASED_AREA.uly) / LIST_ROW) as usize;
            let index = self.loadout_page + row;
            if index < self.loadout_rows().len() {
                if index == self.loadout_selected
                    && self.info == self.loadout_row(index).map(|supply| supply.unit_type)
                {
                    self.delete_selected();
                } else {
                    self.select_loadout(index);
                }
                return CargoAction::None;
            }
        }

        CargoAction::None
    }
    /// Keyboard (`CargoMenu::ProcessKey`/`AbstractUpgradeMenu::ProcessKey`).
    pub fn handle_key(&mut self, key: Key) -> CargoAction {
        match key {
            Key::Escape => CargoAction::Cancel,
            Key::Enter => CargoAction::Done,
            Key::Up => {
                self.step(-1);
                CargoAction::None
            }
            Key::Down => {
                self.step(1);
                CargoAction::None
            }
            Key::PageUp => {
                self.page(-1);
                CargoAction::None
            }
            Key::PageDown => {
                self.page(1);
                CargoAction::None
            }
            Key::Char(character) => {
                match character.to_ascii_lowercase() {
                    'b' => {
                        self.buy_selected();
                    }
                    'd' => {
                        self.delete_selected();
                    }
                    'u' => self.toggle_mode(),
                    // `CargoMenu::ProcessKey`: `GNW_KB_KEY_SHIFT_DIVIDE` (`?`)
                    // and the Help button code (1001) open `CARGO_SETUP`.
                    '?' => return CargoAction::Help,
                    _ => {}
                }
                CargoAction::None
            }
            _ => CargoAction::None,
        }
    }
    /// Upgrade row under the point (`(row, increase)`).
    pub fn control_at(&self, x: i32, y: i32) -> Option<(usize, bool)> {
        for row in 0..self.controls.len() {
            let (left, right) = self.control_arrows(row)?;
            if left.contains(x, y) {
                return Some((row, false));
            }
            if right.contains(x, y) {
                return Some((row, true));
            }
        }
        None
    }
}
