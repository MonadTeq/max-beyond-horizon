//! Stat rows: power, life, greenhouse, factory and unit values.
//!
//! Split from `panels` under HR-2.2; behaviour-neutral.

use super::*;

/// Icon family of a label when it is unambiguous (`Hits`/`Ammo`/`Cargo`/`Speed`/
/// `Shots`); `Usage`/`Total`/`Teams`/`Power` get the family of the row from the
/// display type ([`make_row_icon`]).
pub(crate) const fn default_icon(label: StatLabel) -> StatIcon {
    match label {
        StatLabel::Hits => StatIcon::Hits,
        StatLabel::Ammo => StatIcon::Ammo,
        StatLabel::Cargo => StatIcon::Raw,
        StatLabel::CargoFuel => StatIcon::Fuel,
        StatLabel::CargoGold => StatIcon::Gold,
        StatLabel::Speed => StatIcon::Speed,
        StatLabel::Shots => StatIcon::Shots,
        StatLabel::Usage
        | StatLabel::Power
        | StatLabel::Teams
        | StatLabel::Total
        | StatLabel::Points => StatIcon::Work,
    }
}

/// C++ line: `if (base_value && factor)` — otherwise `DrawInfoDisplayRow`
/// draws nothing, and the row remains empty (`FRAMEPIC` background).
pub(crate) fn make_row(label: StatLabel, current: i32, base: i32, factor: i32) -> Option<StatRow> {
    make_row_icon(default_icon(label), label, current, base, factor)
}

/// [`make_row`] with an explicit icon family (`DrawInfoDisplayType1/2` share the
/// `Usage`/`Total` labels but use `SI_WORK` and `SI_POWER` respectively).
pub(crate) fn make_row_icon(
    icon: StatIcon,
    label: StatLabel,
    current: i32,
    base: i32,
    factor: i32,
) -> Option<StatRow> {
    if base == 0 || factor == 0 {
        return None;
    }

    Some(StatRow {
        label,
        icon,
        current: current.min(base),
        base,
        factor,
    })
}

/// Overlay of a line over the already drawn one (C++ draws over the buffer
/// `WINDOW_STAT_ROW_N`; a skipped call leaves the previous content).
pub(crate) fn assign_row(rows: &mut [Option<StatRow>; 4], index: usize, row: Option<StatRow>) {
    if let Some(row) = row {
        rows[index] = Some(row);
    }
}

/// `Cargo_GetNetProduction(unit)` in the `DrawInfoDisplayType1/2` loop: for a unit in
/// `ORDER_UPGRADE` C++ computes production by the **previous** order
/// (temporarily `SetOrder(prior)`), so we clone with `prior_orders`.
pub(crate) fn net_production_of(state: StateRef<'_>, unit: &UnitInfo) -> NetProduction {
    if unit.orders == UnitOrder::Upgrade && unit.state == UnitOrderState::ExecutingOrder {
        let mut simulated = unit.clone();

        simulated.orders = unit.prior_orders;

        state.cargo_get_net_production(&simulated, false)
    } else {
        state.cargo_get_net_production(unit, false)
    }
}

/// `GameManager_DrawInfoDisplayType2` — power: row 2 `Usage`/`Power`,
/// rows 3/4 — `Total`/`Usage` by the complex (own units only).
pub(crate) fn power_rows(
    state: StateRef<'_>,
    unit: &UnitInfo,
    player_team: TeamId,
    rows: &mut [Option<StatRow>; 4],
) {
    let power_need = cargo_power_consumption_rate(unit.unit_type);

    if power_need == 0
        || unit.team != player_team
        || cargo_life_consumption_rate(unit.unit_type) != 0
    {
        return;
    }

    let cargo = state.cargo_get_net_production(unit, false);
    let current_power_need = cargo.power;

    if power_need >= 0 {
        // `_(8d59)` «Usage»: how much power the unit consumes.
        assign_row(
            rows,
            1,
            make_row_icon(
                StatIcon::Power,
                StatLabel::Usage,
                -current_power_need,
                power_need,
                1,
            ),
        );
    } else {
        // `_(848e)` «Power»: how much power the unit produces.
        assign_row(
            rows,
            1,
            make_row_icon(
                StatIcon::Power,
                StatLabel::Power,
                current_power_need,
                -power_need,
                1,
            ),
        );
    }

    let mut power_need_total = 0;
    let mut current_power_need = 0;
    let mut current_value = 0;
    let mut base_value = 0;

    for &id in state.unit_list(UnitListKind::Stationary) {
        let Some(other) = state.unit(id) else {
            continue;
        };

        if other.complex != unit.complex || other.team != unit.team {
            continue;
        }

        let rate = cargo_power_consumption_rate(other.unit_type);

        if rate >= 0 {
            base_value += rate;
        } else {
            power_need_total -= rate;
        }

        let cargo = net_production_of(state, other);

        if cargo.power >= 0 {
            current_power_need += cargo.power;
        } else {
            current_value -= cargo.power;
        }
    }

    if cargo_power_consumption_rate(unit.unit_type) > 0 {
        assign_row(
            rows,
            2,
            make_row_icon(
                StatIcon::Power,
                StatLabel::Total,
                current_value,
                base_value,
                1,
            ),
        );
    } else {
        assign_row(
            rows,
            2,
            make_row_icon(
                StatIcon::Power,
                StatLabel::Total,
                current_power_need,
                power_need_total,
                1,
            ),
        );
        assign_row(
            rows,
            3,
            make_row_icon(
                StatIcon::Power,
                StatLabel::Usage,
                current_value,
                base_value,
                1,
            ),
        );
    }
}

/// `GameManager_DrawInfoDisplayType1` — workers: row 2 `Usage`/`Teams`,
/// rows 3/4 — `Total`/`Usage` by the complex (own units only).
pub(crate) fn life_rows(
    state: StateRef<'_>,
    unit: &UnitInfo,
    player_team: TeamId,
    rows: &mut [Option<StatRow>; 4],
) {
    let life_need = cargo_life_consumption_rate(unit.unit_type);

    if life_need == 0 || unit.team != player_team {
        return;
    }

    let cargo = state.cargo_get_net_production(unit, false);
    let current_life_need = cargo.life;

    if life_need >= 0 {
        assign_row(
            rows,
            1,
            make_row(StatLabel::Usage, -current_life_need, life_need, 1),
        );
    } else {
        assign_row(
            rows,
            1,
            make_row(StatLabel::Teams, current_life_need, -life_need, 1),
        );
    }

    let mut life_need_total = 0;
    let mut current_life_need = 0;
    let mut current_value = 0;
    let mut base_value = 0;

    for &id in state.unit_list(UnitListKind::Stationary) {
        let Some(other) = state.unit(id) else {
            continue;
        };

        if other.complex != unit.complex || other.team != unit.team {
            continue;
        }

        let rate = cargo_life_consumption_rate(other.unit_type);

        if rate >= 0 {
            base_value += rate;
        } else {
            life_need_total -= rate;
        }

        let cargo = net_production_of(state, other);

        if cargo.life >= 0 {
            current_life_need += cargo.life;
        } else {
            current_value -= cargo.life;
        }
    }

    if cargo_life_consumption_rate(unit.unit_type) > 0 {
        assign_row(
            rows,
            2,
            make_row(StatLabel::Total, current_value, base_value, 1),
        );
    } else {
        assign_row(
            rows,
            2,
            make_row(StatLabel::Total, current_life_need, life_need_total, 1),
        );
        assign_row(
            rows,
            3,
            make_row(StatLabel::Usage, current_value, base_value, 1),
        );
    }
}

/// `GameManager_DrawInfoDisplayType3` — the player's greenhouse: match points.
pub(crate) fn greenhouse_rows(
    state: StateRef<'_>,
    unit: &UnitInfo,
    rows: &mut [Option<StatRow>; 4],
) {
    let mut current_value = if state.victory_type() == VictoryType::Score {
        state.victory_limit()
    } else {
        let mut value = 0;

        for team in 0..PLAYER_TEAM_COUNT {
            let info = &state.teams()[team];

            if info.team_type != TeamKind::None && info.team_type != TeamKind::Eliminated {
                value = value.max(state.teams()[unit.team.0 as usize].team_points as i32);
            }
        }

        value
    };

    if current_value < 1 {
        current_value = 10;
    }

    let value_limit = (current_value + 14) / 15;
    let storage = i32::from(unit.storage);

    assign_row(
        rows,
        1,
        make_row(StatLabel::Points, storage, storage, value_limit),
    );
    assign_row(
        rows,
        2,
        make_row(
            StatLabel::Total,
            state.teams()[unit.team.0 as usize].team_points as i32,
            current_value,
            value_limit,
        ),
    );
}

/// Port enhancement (not in the oracle): the `USAGE` row of a unit-producing factory
/// shows the raw material it **actually** spends per turn.
///
/// The original fills the `USAGE` row with the worker (`DrawInfoDisplayType1`) or
/// power (`DrawInfoDisplayType2`) need of the factory. This enhancement replaces
/// that row for the five factories with the real raw charge: the same
/// `Cargo_GetRawConsumptionRate(type, rate)` that the production manager deducts
/// from the complex every turn (`charge_units`, `cargo.cpp:140`) at the effective
/// rate `min(build_rate, BuildMenu_GetMaxPossibleBuildRate)`.
///
/// A factory that is **off** — not in `ORDER_BUILD`, waiting for the finished unit
/// to leave, or paused by the power optimizer — spends no raw, so the `USAGE` row
/// is not drawn at all (`None`). The condition is exactly the
/// `Cargo_GetNetProduction` charging condition (`cargo.cpp:88-95`): `ORDER_BUILD`,
/// not `UNIT_READY`, not `build_paused`.
///
/// Presentation only: the row is computed from the state and never written back.
pub(crate) fn factory_raw_usage_row(unit: &UnitInfo) -> Option<StatRow> {
    if !max_core::production::is_factory(unit.unit_type) {
        return None;
    }

    // `Cargo_GetNetProduction`/`ProductionManager::charge_units`: raw is charged
    // only while the construction runs — `ORDER_BUILD`, not `UNIT_READY`, not
    // paused. The predicate is shared with the simulation, so "off" means the same
    // in the panel and in the economy.
    if !max_core::production::is_construction_running(unit) {
        return None;
    }

    // The rate is capped by the remaining turns like `charge_units`
    // (`max_possible_build_rate` with the unlimited storage of a building).
    let max_rate = max_core::production::max_possible_build_rate(
        unit.unit_type,
        i32::from(unit.build_time),
        i32::from(i16::MAX),
    );
    let rate = i32::from(unit.build_rate.max(1))
        .min(max_rate.max(1))
        .max(1);
    let cost = cargo_raw_consumption_rate(unit.unit_type, rate);

    if cost <= 0 {
        return None;
    }

    // The panel always prints `current/base`; the actual per-turn charge is both.
    Some(StatRow {
        label: StatLabel::Usage,
        icon: StatIcon::Raw,
        current: cost,
        base: cost,
        factor: 1,
    })
}

/// Complex stock — `Complex::GetCargoInfo` + `Cargo_GetInventory`/
/// `Cargo_GetCargoCapacity`: the sum of `storage` and `ATTRIB_STORAGE` of stationary
/// units of the same complex with the same cargo type (the `_(d28b)` «Total» row).
///
/// The team check is mandatory: C++ compares `Complex*` pointers, while the port's
/// [`max_core::team::ComplexId`] is unique only **within a team**. Without it the
/// `Total` row of a mine also summed the capacity of every enemy complex with the
/// same numeric id — the starting bases of both teams own complex 2, so a mine with
/// Cargo `12/25` showed `Total 12/50` (manual defect "mine Cargo 25, complex Total 50").
pub(crate) fn complex_cargo(
    state: StateRef<'_>,
    unit: &UnitInfo,
    cargo_type: CargoType,
) -> (i32, i32) {
    let mut value = 0;
    let mut capacity = 0;

    for &id in state.unit_list(UnitListKind::Stationary) {
        let Some(other) = state.unit(id) else {
            continue;
        };

        if other.complex != unit.complex
            || other.team != unit.team
            || cargo_type_of(other.unit_type) != cargo_type
        {
            continue;
        }

        value += i32::from(other.storage);
        capacity += other.base_values.get_attribute(ATTRIB_STORAGE);
    }

    (value, capacity)
}

/// Four statistics lines of the selected unit — a port of `GameManager_UpdateInfoDisplay`
/// (game_manager.cpp:7667), the call order preserved:
///
/// 1. row 1 — `Hits` (`unit->hits` / `ATTRIB_HITS`, factor 4);
/// 2. row 2 — `Ammo` if `ATTRIB_ATTACK != 0` (the base `ATTRIB_AMMO` only
///    for own team), otherwise `Cargo` (`unit->storage` / `ATTRIB_STORAGE` scaled
///    by the cargo type; for a foreign unit — factor 0, the row is not drawn);
/// 3. row 3 — `Speed` (`unit->speed` / `ATTRIB_SPEED`);
/// 4. row 4 — `Shots` (`unit->shots` / `min(ROUNDS, AMMO)`).
///
/// Then over them (like C++, only for `player_team`):
/// [`power_rows`] if `ATTRIB_STORAGE == 0`, [`greenhouse_rows`] for `GREENHSE`
/// or [`life_rows`], and the complex stock row [`complex_cargo`] for own
/// stationary storages (`RAW`/`FUEL`/`GOLD`).
///
/// Port enhancement: for an own unit-producing factory the `USAGE` row is replaced
/// by [`factory_raw_usage_row`] — the actual raw per turn while the factory is on,
/// no `USAGE` row while it is off.
///
/// A row with a zero base or zero factor remains empty — exactly like
/// `GameManager_DrawInfoDisplayRow` (`if (base_value && factor)`).
pub fn rows_for(state: StateRef<'_>, unit: &UnitInfo, player_team: TeamId) -> [Option<StatRow>; 4] {
    rows_for_with_speed(state, unit, player_team, None)
}

/// [`rows_for`] with the frame-synchronized `Speed` value ([`crate::App::displayed_speed`]).
///
/// C++ draws `unit->speed`, which its pixel walk decrements as the sprite moves;
/// the port simulation paces the route itself and draws the sprite on the simulation
/// cell, so the panel passes the simulation value (plus the points of a fallback
/// frame route, if any). The `base` (and therefore the pips) stays the unit's
/// `ATTRIB_SPEED`.
pub fn rows_for_with_speed(
    state: StateRef<'_>,
    unit: &UnitInfo,
    player_team: TeamId,
    display_speed: Option<u16>,
) -> [Option<StatRow>; 4] {
    unit_rows(state, unit, player_team, display_speed, true)
}

/// The four statistics rows of a unit in the **reports** screen —
/// `ReportStats_Draw` (`reportstats.cpp:508-612`), called by
/// `ReportMenu::DrawUnits` (`reportmenu.cpp:703-708`).
///
/// The data is the same as [`rows_for`] (`GameManager_UpdateInfoDisplay` shows the
/// same four windows): `Hits`, `Ammo`/`Cargo`, `Speed`, `Shots`, then the rows of
/// the unit's category — power demand/production of a factory or generator
/// (`ReportStats_DrawCommonUnit`, `:360-418`), workers/life support
/// (`ReportStats_DrawStorageUnit`, `:420-477`), greenhouse points
/// (`ReportStats_DrawPointsUnit`, `:479-506`) and the complex stock of a mine or a
/// storage (`:564-610`).
///
/// Unlike [`rows_for`] the report keeps the oracle's `USAGE` row for a factory
/// (its power/worker demand): the port's actual-raw-spend enhancement exists for
/// the corner statistics window only.
pub fn report_rows_for(
    state: StateRef<'_>,
    unit: &UnitInfo,
    player_team: TeamId,
) -> [Option<StatRow>; 4] {
    unit_rows(state, unit, player_team, None, false)
}

/// [`rows_for_with_speed`] with the port enhancement of a factory `USAGE` row
/// switchable — [`report_rows_for`] keeps the oracle rows.
pub(crate) fn unit_rows(
    state: StateRef<'_>,
    unit: &UnitInfo,
    player_team: TeamId,
    display_speed: Option<u16>,
    factory_usage: bool,
) -> [Option<StatRow>; 4] {
    let values = &unit.base_values;
    let own = unit.team == player_team;
    let mut rows: [Option<StatRow>; 4] = [None; 4];

    // Row 1: `Hits` — with a non-zero base (factor 4).
    rows[0] = make_row(
        StatLabel::Hits,
        i32::from(unit.hits),
        values.get_attribute(ATTRIB_HITS),
        4,
    );

    // Row 2: `Ammo` for armed units / `Cargo` for the others.
    let storage_value = values.get_attribute(ATTRIB_STORAGE);
    let cargo_type = cargo_type_of(unit.unit_type);
    let mut scaling_factor = 0;

    if values.get_attribute(ATTRIB_ATTACK) != 0 {
        // We do not show ammo to the enemy (`ammo = 0` in C++).
        let ammo = if own {
            values.get_attribute(ATTRIB_AMMO)
        } else {
            0
        };

        rows[1] = make_row(StatLabel::Ammo, i32::from(unit.ammo), ammo, 1);
    } else {
        scaling_factor = if storage_value <= 4 {
            1
        } else if storage_value <= 8 {
            2
        } else {
            3
        };

        if (cargo_type as u8) < (CargoType::Land as u8) {
            scaling_factor = 10;
        }

        if !own {
            scaling_factor = 0;
        }

        // `ReportStats_CargoIcons[cargo_type * 2]`: a land transport (the Personnel
        // Carrier) uses `SI_LAND`, not the raw-material pips (`game_manager.cpp:7722`).
        let cargo_label = match cargo_type {
            CargoType::Fuel => StatLabel::CargoFuel,
            CargoType::Gold => StatLabel::CargoGold,
            _ => StatLabel::Cargo,
        };

        rows[1] = make_row_icon(
            cargo_stat_icon(cargo_type),
            cargo_label,
            i32::from(unit.storage),
            storage_value,
            scaling_factor,
        );
    }

    // Row 3: `Speed`, row 4: `Shots` (`min(ROUNDS, AMMO)`).
    rows[2] = make_row(
        StatLabel::Speed,
        i32::from(unit.speed),
        values.get_attribute(ATTRIB_SPEED),
        1,
    );
    rows[3] = make_row(
        StatLabel::Shots,
        i32::from(unit.shots),
        values
            .get_attribute(ATTRIB_ROUNDS)
            .min(values.get_attribute(ATTRIB_AMMO)),
        1,
    );

    // `GameManager_DrawInfoDisplayType2` — only if `ATTRIB_STORAGE == 0`.
    if storage_value == 0 {
        power_rows(state, unit, player_team, &mut rows);
    }

    // The player's greenhouse — Type3 instead of Type1.
    if unit.unit_type == UnitType::EcoSphere && own {
        greenhouse_rows(state, unit, &mut rows);
    } else {
        life_rows(state, unit, player_team, &mut rows);
    }

    // Port enhancement: the `USAGE` row of a unit-producing factory is the actual
    // raw per turn; a factory that is off shows no `USAGE` row. Overrides the
    // worker/power `Usage` line written by `life_rows`/`power_rows` above. The
    // reports screen keeps the oracle row (`report_rows_for`).
    if factory_usage && own && max_core::production::is_factory(unit.unit_type) {
        rows[1] = factory_raw_usage_row(unit);
    }

    // Complex stock — `_(d28b)` over row 3.
    if own
        && storage_value > 0
        && !unit.is_mobile()
        && (cargo_type as u8) >= (CargoType::Raw as u8)
        && (cargo_type as u8) <= (CargoType::Gold as u8)
    {
        let (value, capacity) = complex_cargo(state, unit, cargo_type);

        // The icon family of this row is the **cargo** family, not the worker one:
        // `GameManager_UpdateInfoDisplay` (`game_manager.cpp:7772-7775`) draws
        // `_(d28b)` with `ReportStats_CargoIcons[cargo_type * 2]` — `SI_RAW` for a
        // mine (the manual defect "a mine's TOTAL is indicated by worker icons").
        assign_row(
            &mut rows,
            2,
            make_row_icon(
                cargo_stat_icon(cargo_type),
                StatLabel::Total,
                value,
                capacity,
                scaling_factor,
            ),
        );
    }

    // Row 3 is `Speed`; the visual value replaces the simulation one so the
    // number and the sprite reach zero together (`App::displayed_speed`).
    if let (Some(speed), Some(row)) = (display_speed, rows[2].as_mut()) {
        if row.label == StatLabel::Speed {
            row.current = i32::from(speed).min(row.base);
        }
    }

    rows
}

/// The `(full, empty)` icon family of a cargo row — `ReportStats_CargoIcons`
/// (`reportstats.cpp:56-59`): `CARGO_TYPE_RAW/FUEL/GOLD` → `SI_RAW`/`SI_FUEL`/
/// `SI_GOLD`, anything else (transport cargo) keeps the worker pips.
pub(crate) fn cargo_stat_icon(cargo_type: CargoType) -> StatIcon {
    match cargo_type {
        CargoType::Raw => StatIcon::Raw,
        CargoType::Fuel => StatIcon::Fuel,
        CargoType::Gold => StatIcon::Gold,
        CargoType::Land => StatIcon::Land,
        CargoType::Sea => StatIcon::Sea,
        CargoType::Air => StatIcon::Air,
        CargoType::None => StatIcon::Work,
    }
}
