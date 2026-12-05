//! Mobilization state: the loadout, cargo values and the type filter.
//!
//! Split from `mobilize` under HR-2.2; behaviour-neutral.

use super::*;

impl Mobilization {
    /// `CargoMenu::CargoMenu(team)`: `start_gold + Clans::GetCredits(clan)`
    /// (all `SC_CLANS` clans have 0 credits), the base team values and
    /// the free mission loadout.
    pub fn new(team: TeamId, clan: TeamClan, start_gold: u32) -> Self {
        let base = team_base_values(clan);
        let free = DEFAULT_MISSION_LOADOUT.to_vec();
        let info = free.first().map(|supply| supply.unit_type);

        let mut mobilization = Self {
            team,
            clan,
            credits_start: start_gold,
            credits: start_gold,
            free,
            bought: Vec::new(),
            mode: CargoMode::Buy,
            types: PURCHASE_UNITS.to_vec(),
            type_selected: 0,
            type_page: 0,
            loadout_selected: 0,
            loadout_page: 0,
            active: ActiveList::Types,
            info,
            base,
            actual: base,
            controls: Vec::new(),
            filters: [true, true, true, true, false],
            description: true,
            status: String::new(),
        };

        mobilization.rebuild_controls();
        mobilization
    }
    /// Whether the phase is needed: in C++ `CargoMenu` does not open at a zero budget
    /// (`if (team_gold)` in `GameManager_PlayerMissionSetup`).
    pub fn needed(start_gold: u32) -> bool {
        start_gold > 0
    }
    /// Final loadout `TeamMissionSupplies::units` (free + purchased).
    pub fn loadout(&self) -> Vec<TeamSupply> {
        let mut loadout = self.free.clone();
        loadout.extend(self.bought.iter().copied());
        loadout
    }
    /// All "Purchased" list rows (`unit_types2`).
    pub fn loadout_rows(&self) -> Vec<TeamSupply> {
        self.loadout()
    }
    /// `CargoMenu::DrawUnitInfo`: the price of the current values, `3 * turns`.
    pub fn price(&self, unit: UnitType) -> u32 {
        unit_price(&self.actual, unit)
    }
    /// Type list row price (`PurchaseTypeSelector::Draw`):
    /// `STATIONARY` → `CONSTRCT` rate (2), `COMMANDO`/`INFANTRY` →
    /// `TRAINHAL` rate (1), otherwise `LANDPLT` (3); multiply by `turns`.
    pub fn list_price(&self, unit: UnitType) -> u32 {
        list_price(&self.actual, unit)
    }
    /// Price of the selected type list row (for the `Cost` label).
    pub fn selected_cost(&self) -> u32 {
        self.types
            .get(self.type_selected)
            .map(|unit| self.price(*unit))
            .unwrap_or(0)
    }
    /// Selected type of the "Available" list.
    pub fn selected_type(&self) -> Option<UnitType> {
        self.types.get(self.type_selected).copied()
    }
    /// "Purchased" row by index.
    pub fn loadout_row(&self, index: usize) -> Option<TeamSupply> {
        if index < self.free.len() {
            self.free.get(index).copied()
        } else {
            self.bought.get(index - self.free.len()).copied()
        }
    }
    /// How many cargo units are in row `index`.
    pub fn cargo(&self, index: usize) -> u16 {
        self.loadout_row(index).map_or(0, |supply| supply.cargo)
    }
    /// The row the slider can control (selected in "Purchased").
    pub(crate) fn cargo_row(&self) -> usize {
        self.loadout_selected
    }
    /// Cargo capacity in blocks of 5 (`Select`: `ATTRIB_STORAGE / 5`, for
    /// `GOLDTRCK` — 0).
    pub fn cargo_capacity(&self) -> i32 {
        let Some(supply) = self.loadout_row(self.cargo_row()) else {
            return 0;
        };
        cargo_capacity(&self.actual, supply.unit_type)
    }
    /// Slider value (`cargos[index] / 5`).
    pub fn cargo_value(&self) -> i32 {
        i32::from(self.cargo(self.cargo_row())) / 5
    }
    /// `xfer_take_max`: the free mission cargo cannot be reduced, the purchased ones —
    /// can be reduced to zero.
    pub(crate) fn cargo_take_max(&self) -> i32 {
        let index = self.cargo_row();
        if index < self.free.len() {
            i32::from(self.cargo(index)) / 5
        } else {
            0
        }
    }
    /// `xfer_give_max`: `cargos[page] / 5 + team_gold` (`DrawUnitStats`).
    pub(crate) fn cargo_give_max(&self) -> i32 {
        self.cargo_value() + self.credits as i32
    }
    /// Cargo bar material (`VERTFUEL`/`VERTGOLD`/`VERTRAW`).
    pub fn cargo_bar_kind(&self) -> CargoBarKind {
        match self
            .loadout_row(self.cargo_row())
            .map(|supply| supply.unit_type)
        {
            Some(UnitType::FuelTruck) => CargoBarKind::Fuel,
            Some(UnitType::GoldTruck) => CargoBarKind::Gold,
            _ => CargoBarKind::Raw,
        }
    }
    /// Whether `Delete` can sell the selected row (`index >= unit_count`).
    pub fn can_delete(&self) -> bool {
        self.loadout_selected >= self.free.len()
            && self.loadout_selected < self.loadout_rows().len()
    }
    /// Whether `Buy` can buy the selected type (`DrawUnitInfo`).
    pub fn can_buy(&self) -> bool {
        self.selected_type()
            .is_some_and(|unit| PURCHASE_UNITS.contains(&unit) && self.price(unit) <= self.credits)
    }
    /// `CargoMenu::PopulateTeamUnitsList`: `Buy` mode — `unit_types1`, `Upgrade`
    /// mode — the filtered full list in `IsBetterUnit` order.
    pub fn rebuild_types(&mut self) {
        let previous = self.selected_type();
        self.types = match self.mode {
            CargoMode::Buy => PURCHASE_UNITS.to_vec(),
            CargoMode::Upgrade => upgrade_types(&self.filters),
        };

        self.type_selected = previous
            .and_then(|unit| self.types.iter().position(|candidate| *candidate == unit))
            .unwrap_or(0);
        self.ensure_type_visible();

        if previous.is_some() && self.selected_type() != previous {
            // C++ `AddItems`: `if (GetLast() != unit_type) Select(0)` →
            // `DrawUnitInfo(unit_type)`.
            self.info = self.selected_type();
            self.rebuild_controls();
        }
    }
    /// `UnitTypeSelector::ScrollTo` for the type list.
    pub(crate) fn ensure_type_visible(&mut self) {
        let count = self.types.len() as i64;
        let visible = AVAILABLE_ROWS as i64;
        let mut page = self.type_page as i64;
        let selected = self.type_selected as i64;

        if selected < page {
            page = selected;
        }
        if page + visible <= selected {
            page = selected - visible + 1;
        }
        if page + visible > count {
            page = count - visible;
        }
        if page < 0 {
            page = 0;
        }

        self.type_page = page.max(0) as usize;
    }
    /// The same for the "Purchased" list.
    pub(crate) fn ensure_loadout_visible(&mut self) {
        let count = self.loadout_rows().len() as i64;
        let visible = PURCHASED_ROWS as i64;
        let mut page = self.loadout_page as i64;
        let selected = self.loadout_selected as i64;

        if selected < page {
            page = selected;
        }
        if page + visible <= selected {
            page = selected - visible + 1;
        }
        if page + visible > count {
            page = count - visible;
        }
        if page < 0 {
            page = 0;
        }

        self.loadout_page = page.max(0) as usize;
    }
}
