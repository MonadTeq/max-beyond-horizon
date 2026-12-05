//! Mobilization controls: upgrades, quotes and the stat rows.
//!
//! Split from `mobilize` under HR-2.2; behaviour-neutral.

use super::*;

impl Mobilization {
    /// `AbstractUpgradeMenu::DrawUnitInfo` → `AddUpgradeMilitary`,
    /// `AdjustRowStorage`, `AdjustRowConsumptions`, `AddUpgradeGeneric`,
    /// `AddUpgradeMobile`. `ATTRIB_TURNS` is not added by a control (in the C++ port
    /// `UPGRADE_CONTROL_9` is not used anywhere).
    pub fn rebuild_controls(&mut self) {
        self.controls.clear();
        let Some(unit) = self.info else {
            return;
        };
        let true_base = self.base[unit as usize];
        let actual = self.actual[unit as usize];
        let mut y = COST.uly;
        let mut rows: Vec<(u8, i32)> = Vec::new();

        let push = |rows: &mut Vec<(u8, i32)>, y: &mut i32, attribute: u8| {
            rows.push((attribute, *y));
            *y += CONTROL_ROW;
        };

        if true_base.get_attribute(ATTRIB_ATTACK) > 0 {
            push(&mut rows, &mut y, ATTRIB_ATTACK);
            if true_base.get_attribute(ATTRIB_ROUNDS) > 0 {
                push(&mut rows, &mut y, ATTRIB_ROUNDS);
            }
            if true_base.get_attribute(ATTRIB_RANGE) > 0 {
                push(&mut rows, &mut y, ATTRIB_RANGE);
            }
            if true_base.get_attribute(ATTRIB_AMMO) > 0 {
                push(&mut rows, &mut y, ATTRIB_AMMO);
            }
        }

        if actual.get_attribute(ATTRIB_STORAGE) != 0
            && matches!(
                unit,
                UnitType::MaterialStorage
                    | UnitType::FuelStorage
                    | UnitType::GoldVault
                    | UnitType::Engineer
                    | UnitType::Constructor
                    | UnitType::CargoShip
                    | UnitType::SupplyTruck
                    | UnitType::FuelTruck
                    | UnitType::GoldTruck
            )
        {
            y += CONTROL_ROW;
        }

        let raw = cargo_raw_consumption_rate(unit, 1);
        let fuel = cargo_fuel_consumption_rate(unit);
        let power = cargo_power_consumption_rate(unit);
        let life = cargo_life_consumption_rate(unit);
        if power < 0 {
            y += CONTROL_ROW;
        }
        if life < 0 {
            y += CONTROL_ROW;
        }
        if raw > 0 || fuel > 0 || power > 0 || life > 0 {
            y += CONTROL_ROW;
        }

        if true_base.get_attribute(ATTRIB_ARMOR) > 0 {
            push(&mut rows, &mut y, ATTRIB_ARMOR);
        }
        if true_base.get_attribute(ATTRIB_HITS) > 0 {
            push(&mut rows, &mut y, ATTRIB_HITS);
        }
        if true_base.get_attribute(ATTRIB_SCAN) > 0 {
            push(&mut rows, &mut y, ATTRIB_SCAN);
        }
        if true_base.get_attribute(ATTRIB_SPEED) > 0 {
            push(&mut rows, &mut y, ATTRIB_SPEED);
        }

        self.controls = rows;
    }
    /// Row control (a port of `UpgradeControl::Init`): `team_base_value` —
    /// the type base value, `control_base_value` — the value at menu entry,
    /// the research contribution before the match start is zero
    /// (`ResearchMenu_CalculateFactor` at level 0).
    pub fn quote(&self, row: usize) -> Option<UpgradeQuote> {
        let (attribute, _) = *self.controls.get(row)?;
        let unit = self.info?;
        let base_value = self.base[unit as usize].get_attribute(attribute) as u16;

        let mut quote = UpgradeQuote::new(attribute, base_value, base_value, 0);
        quote.actual = self.actual[unit as usize].get_attribute(attribute) as u16;
        Some(quote)
    }
    /// `UpgradeControl::Increase`/`Decrease`; `true` if the value changed.
    pub fn adjust_upgrade(&mut self, row: usize, increase: bool) -> bool {
        let Some(mut quote) = self.quote(row) else {
            return false;
        };
        let Some(unit) = self.info else {
            return false;
        };

        let changed = if increase {
            quote.increase(&mut self.credits)
        } else {
            quote.decrease(&mut self.credits)
        };

        if changed {
            self.actual[unit as usize].set_attribute(quote.attribute, i32::from(quote.actual));
            self.status = format!(
                "{} {} = {}",
                unit_label(unit),
                attribute_name(quote.attribute),
                quote.actual
            );
        } else {
            self.status = if increase {
                "Cannot upgrade: credits, base or limit".to_string()
            } else {
                "Already at the base value".to_string()
            };
        }

        changed
    }
    /// Arrow rectangles of row `row` (left/right).
    pub fn control_arrows(&self, row: usize) -> Option<(PixelRect, PixelRect)> {
        let (_, y) = *self.controls.get(row)?;
        Some((
            PixelRect::new(CONTROL_BUTTONS.ulx, y, 18, 17),
            PixelRect::new(CONTROL_BUTTONS.ulx + 18, y, 18, 17),
        ))
    }
    /// `Cargo` row icon resource — the `UnitStats_DrawCargo` switch.
    ///
    /// For other types C++ does not draw the row at all (`default: return
    /// buffer`), even if `ATTRIB_STORAGE` > 0 (barracks, dock, repair, …).
    pub(crate) fn storage_icon(unit: UnitType) -> Option<&'static str> {
        match unit {
            UnitType::MaterialStorage
            | UnitType::CargoShip
            | UnitType::SupplyTruck
            | UnitType::Engineer
            | UnitType::Constructor => Some("I_RAW"),
            UnitType::FuelTruck | UnitType::FuelStorage => Some("I_FUEL"),
            UnitType::GoldVault | UnitType::GoldTruck => Some("I_GOLD"),
            _ => None,
        }
    }
    /// `Cargo_GetRawConsumptionRate(Builder_GetBuilderType(team, unit), 1)` —
    /// rate of the `Cost` row (`UnitStats_DrawCost`). For mines and non-buildings
    /// `Builder_GetBuilderType` = `INVALID_ID`, rate 0 (like the C++ default).
    pub fn build_rate(&self, unit: UnitType) -> i32 {
        build_rate_for(unit)
    }
    /// `Unit::GetDescription()` of the selected type (`""` — no description).
    pub fn description(&self) -> &'static str {
        self.info.map_or("", cargo_unit_data::unit_description)
    }
    /// Whether the selected type has a portrait `P_*` (`Unit::GetPortrait()`).
    pub fn has_portrait(&self) -> bool {
        self.info.and_then(cargo_unit_data::unit_portrait).is_some()
    }
    /// How many pips icons are in the statistics table (for QA checks).
    pub fn stats_icon_count(&self) -> usize {
        self.stats_rows().iter().map(StatRow::icon_count).sum()
    }
    /// Statistics table rows — a port of the `UnitStats_DrawStats` blocks.
    ///
    /// The order is exactly as in C++: military (`Attack`/`Shots`/`Range`/`Ammo`),
    /// cargo (`Cargo`), consumption (`Prod.`/`Uses`), common (`Armor`/`Hits`/`Scan`),
    /// `Speed`, `Cost`. The display conditions — by the **base** values
    /// (`unit_values2 = team_units->GetBaseUnitValues`), the numbers — by the current ones.
    pub fn stats_rows(&self) -> Vec<StatRow> {
        let Some(unit) = self.info else {
            return Vec::new();
        };

        // `CargoMenu` overrides `interface_icon_full/empty` with `I_GOLD`/`I_GOLDE`
        // (`cargomenu.cpp:45-46`): the purchase `Cost` row is paid in credits.
        Self::stats_rows_for(&self.base, &self.actual, unit, "I_GOLD", "I_GOLDE")
    }
    /// [`Self::stats_rows`] by explicit value sets — needed by `BuildMenu`:
    /// C++ `AbstractBuildMenu::Draw` calls `UnitStats_DrawStats` with
    /// `team_units->GetCurrentUnitValues(team, unit_type)` and the same
    /// `base_values` (clan modifiers and upgrades are already inside).
    ///
    /// `cost_icon`/`cost_empty_icon` are the `UnitStats_DrawStats(..., icon_full,
    /// icon_empty)` pair for the `Cost` row: `CargoMenu` passes `I_GOLD`/`I_GOLDE`,
    /// while `AbstractBuildMenu::Draw` (`buildmenu.cpp:536`) and `UnitStats_Menu`
    /// (`unitstats.cpp:516`) pass `I_RAW`/`I_RAWE` — the production cost is paid in
    /// raw materials. The number itself is always `UnitStats_DrawCost`
    /// (`Cargo_GetRawConsumptionRate(builder, 1) * ATTRIB_TURNS`), independent of
    /// the icon pair.
    pub fn stats_rows_for(
        base_values: &[UnitValues],
        current_values: &[UnitValues],
        unit: UnitType,
        cost_icon: &'static str,
        cost_empty_icon: &'static str,
    ) -> Vec<StatRow> {
        let base = base_values[unit as usize];
        let actual = current_values[unit as usize];
        let mut rows = Vec::new();
        let mut y = STATS.uly;

        #[allow(clippy::too_many_arguments)]
        let push = |rows: &mut Vec<StatRow>,
                    y: &mut i32,
                    label: &'static str,
                    value: Option<i32>,
                    icons: Vec<StatIcon>,
                    separator: bool| {
            rows.push(StatRow {
                y: *y,
                label,
                value,
                icons,
                separator,
            });
            *y += STAT_ROW;
        };

        let base_attack = base.get_attribute(ATTRIB_ATTACK);
        let actual_attack = actual.get_attribute(ATTRIB_ATTACK);

        if base_attack > 0 {
            push(
                &mut rows,
                &mut y,
                STAT_ATTACK,
                Some(actual_attack),
                vec![StatIcon::same("I_HRDATK", base_attack, actual_attack)],
                true,
            );

            if base.get_attribute(ATTRIB_ROUNDS) > 0 {
                // The number of shots is limited by ammo (`std::min(ROUNDS, AMMO)`).
                let shots = actual
                    .get_attribute(ATTRIB_ROUNDS)
                    .min(actual.get_attribute(ATTRIB_AMMO));

                push(
                    &mut rows,
                    &mut y,
                    STAT_SHOTS,
                    Some(shots),
                    vec![StatIcon::same(
                        "I_SHOTS",
                        base.get_attribute(ATTRIB_ROUNDS),
                        shots,
                    )],
                    true,
                );
            }
            if base.get_attribute(ATTRIB_RANGE) > 0 {
                push(
                    &mut rows,
                    &mut y,
                    STAT_RANGE,
                    Some(actual.get_attribute(ATTRIB_RANGE)),
                    vec![StatIcon::same(
                        "I_RANGE",
                        base.get_attribute(ATTRIB_RANGE),
                        actual.get_attribute(ATTRIB_RANGE),
                    )],
                    true,
                );
            }
            if base.get_attribute(ATTRIB_AMMO) > 0 {
                push(
                    &mut rows,
                    &mut y,
                    STAT_AMMO,
                    Some(actual.get_attribute(ATTRIB_AMMO)),
                    vec![StatIcon::same(
                        "I_AMMO",
                        base.get_attribute(ATTRIB_AMMO),
                        actual.get_attribute(ATTRIB_AMMO),
                    )],
                    true,
                );
            }
        }

        let base_storage = base.get_attribute(ATTRIB_STORAGE);
        let actual_storage = actual.get_attribute(ATTRIB_STORAGE);

        if base_storage > 0 {
            if let Some(icon) = Self::storage_icon(unit) {
                push(
                    &mut rows,
                    &mut y,
                    STAT_CARGO,
                    Some(actual_storage),
                    vec![StatIcon::same(icon, base_storage / 10, actual_storage / 10)],
                    true,
                );
            }
        }

        let raw = cargo_raw_consumption_rate(unit, 1);
        let fuel = cargo_fuel_consumption_rate(unit);
        let power = cargo_power_consumption_rate(unit);
        let life = cargo_life_consumption_rate(unit);
        let gold = cargo_gold_consumption_rate(unit);

        if power < 0 {
            push(
                &mut rows,
                &mut y,
                STAT_PROD,
                Some(-power),
                vec![StatIcon::same("I_POWER", -power, -power)],
                true,
            );
        }
        if life < 0 {
            push(
                &mut rows,
                &mut y,
                STAT_PROD,
                Some(-life),
                vec![StatIcon::same("I_LIFE", -life, -life)],
                true,
            );
        }

        if raw > 0 || fuel > 0 || power > 0 || life > 0 {
            // `UnitStats_DrawUsage`: the number is not drawn (resource_count = 0),
            // the consumption icons go in a row one after another.
            let mut icons = Vec::new();

            for (resource, value) in [
                ("I_RAW", raw),
                ("I_FUEL", fuel),
                ("I_POWER", power),
                ("I_LIFE", life),
                ("I_GOLD", gold),
            ] {
                if value > 0 {
                    icons.push(StatIcon::same(resource, value, value));
                }
            }

            push(&mut rows, &mut y, STAT_USES, None, icons, true);
        }

        if base.get_attribute(ATTRIB_ARMOR) > 0 {
            push(
                &mut rows,
                &mut y,
                STAT_ARMOR,
                Some(actual.get_attribute(ATTRIB_ARMOR)),
                vec![StatIcon::same(
                    "I_ARMOR",
                    base.get_attribute(ATTRIB_ARMOR),
                    actual.get_attribute(ATTRIB_ARMOR),
                )],
                true,
            );
        }
        if base.get_attribute(ATTRIB_HITS) > 0 {
            push(
                &mut rows,
                &mut y,
                STAT_HITS,
                Some(actual.get_attribute(ATTRIB_HITS)),
                vec![StatIcon::same(
                    "I_HITS",
                    base.get_attribute(ATTRIB_HITS),
                    actual.get_attribute(ATTRIB_HITS),
                )],
                true,
            );
        }
        if base.get_attribute(ATTRIB_SCAN) > 0 {
            push(
                &mut rows,
                &mut y,
                STAT_SCAN,
                Some(actual.get_attribute(ATTRIB_SCAN)),
                vec![StatIcon::same(
                    "I_SCAN",
                    base.get_attribute(ATTRIB_SCAN),
                    actual.get_attribute(ATTRIB_SCAN),
                )],
                true,
            );
        }
        if base.get_attribute(ATTRIB_SPEED) > 0 {
            push(
                &mut rows,
                &mut y,
                STAT_SPEED,
                Some(actual.get_attribute(ATTRIB_SPEED)),
                vec![StatIcon::same(
                    "I_SPEED",
                    base.get_attribute(ATTRIB_SPEED),
                    actual.get_attribute(ATTRIB_SPEED),
                )],
                true,
            );
        }
        if base.get_attribute(ATTRIB_TURNS) > 0 {
            // `UnitStats_DrawCost`: level = builder rate * turns, minimum 1;
            // filled — the current turns, "empty" — the base ones (the upgrade delta).
            let rate = build_rate_for(unit);
            let base_level = (rate * base.get_attribute(ATTRIB_TURNS)).max(1);
            let actual_level = (rate * actual.get_attribute(ATTRIB_TURNS)).max(1);

            push(
                &mut rows,
                &mut y,
                STAT_COST,
                Some(actual_level),
                vec![StatIcon {
                    resource: cost_icon,
                    empty_resource: cost_empty_icon,
                    current: actual_level,
                    original: base_level,
                }],
                false,
            );
        }

        rows
    }
    /// Changed `UnitValues` (`*unitvalues_actual != *unitvalues_base`).
    pub fn changed_upgrades(&self) -> Vec<(UnitType, UnitValues)> {
        let mut changed = Vec::new();

        for index in 0..UNIT_END as usize {
            if self.actual[index] == self.base[index] {
                continue;
            }
            let Ok(unit) = UnitType::try_from(index as u16) else {
                continue;
            };
            let mut values = self.actual[index];
            values.update_version();
            values.mark_as_not_in_use();
            changed.push((unit, values));
        }

        changed
    }
    /// `units_built`/`stats_gold_spent_on_upgrades`: `(start_gold - team_gold)`
    /// minus the current prices of the purchased units and paid cargo
    /// (`CargoMenu::CommitUpgradeChanges`).
    pub fn gold_spent_on_upgrades(&self) -> u32 {
        let mut spent = self.credits_start.wrapping_sub(self.credits);

        for supply in &self.bought {
            spent = spent.wrapping_sub(self.price(supply.unit_type));
        }

        let total: u32 = self
            .loadout()
            .iter()
            .map(|supply| u32::from(supply.cargo))
            .sum();
        let free: u32 = self.free.iter().map(|supply| u32::from(supply.cargo)).sum();
        spent.wrapping_sub((total.saturating_sub(free)) / 5)
    }
}
