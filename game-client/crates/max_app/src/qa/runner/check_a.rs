//! Assertion group of the QA script runner.
//!
//! Split from `qa::runner` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    pub(crate) fn check_group_a(&mut self, assertion: Assertion) -> Result<Flow, String> {
        match assertion {
            Assertion::Turn(cmp, expected) => {
                let actual = i64::from(self.app.state_ref().turn_counter());

                self.expect(
                    cmp.test(actual, i64::from(expected)),
                    format!("turn{}{expected}", cmp.as_str()),
                    format!("turn={actual}"),
                )
            }
            Assertion::Units(cmp, expected) => {
                let actual = i64::try_from(self.app.state_ref().unit_count()).unwrap_or(i64::MAX);

                self.expect(
                    cmp.test(actual, i64::from(expected)),
                    format!("units{}{expected}", cmp.as_str()),
                    format!("units={actual}"),
                )
            }
            Assertion::Team(expected) => {
                let actual = self.app.state_ref().active_turn_team().0;

                self.expect(
                    actual == expected,
                    format!("team={expected}"),
                    format!("team={actual} ({})", self.team_name(TeamId(actual))),
                )
            }
            Assertion::Screen(expected) => self.expect(
                self.screen_matches(expected),
                format!("screen={}", expected.as_str()),
                format!("screen={}", self.screen_label()),
            ),
            Assertion::Phase(expected) => {
                let actual = self.phase_name();

                self.expect(
                    actual == Some(expected),
                    format!("phase={}", expected.as_str()),
                    format!("phase={}", self.phase_label()),
                )
            }
            Assertion::Notice(expected) => {
                let actual = self.app.local_notice().map(|notice| notice.team.0);

                self.expect(
                    actual == expected,
                    match expected {
                        Some(team) => format!("notice={team}"),
                        None => "notice=none".to_string(),
                    },
                    format!("notice={}", self.notice_label()),
                )
            }
            Assertion::Victory | Assertion::Defeat => {
                let want_victory = assertion == Assertion::Victory;
                let outcome = self.app.local().and_then(|local| local.outcome.as_ref());

                match outcome {
                    Some(outcome) => self.expect(
                        outcome.victory == want_victory,
                        if want_victory { "victory" } else { "defeat" }.to_string(),
                        format!(
                            "исход: {} (ход {}, команда {})",
                            if outcome.victory {
                                "победа"
                            } else {
                                "поражение"
                            },
                            outcome.turn_counter,
                            outcome.team.0
                        ),
                    ),
                    None => Err(format!(
                        "{}: партия ещё не окончена (phase={}, ход {})",
                        if want_victory { "victory" } else { "defeat" },
                        self.phase_label(),
                        self.app.state_ref().turn_counter()
                    )),
                }
            }
            Assertion::BuildOpen(expected) => {
                let actual = self.app.build_menu().is_some();

                self.expect(
                    actual == expected,
                    format!("build={}", if expected { "open" } else { "closed" }),
                    format!("build={}", if actual { "open" } else { "closed" }),
                )
            }
            Assertion::BuildSiteOpen(expected) => {
                let actual = self.app.build_site().is_some();

                self.expect(
                    actual == expected,
                    format!("build-site={}", if expected { "open" } else { "closed" }),
                    match self.app.build_site() {
                        Some(site) => format!(
                            "build-site=open, призрак {} в ({}, {})",
                            crate::buildmenu::unit_name(site.unit_type),
                            site.anchor.x,
                            site.anchor.y
                        ),
                        None => "build-site=closed".to_string(),
                    },
                )
            }
            Assertion::BuildSiteValid(expected) => {
                let actual = self
                    .app
                    .build_site()
                    .map(|site| site.valid(self.app.state_ref()));

                self.expect(
                    actual == Some(expected),
                    format!("build-site={}", if expected { "valid" } else { "invalid" }),
                    match self.app.build_site() {
                        Some(site) => format!(
                            "build-site={} (якорь {},{}; курсор {},{}), статус «{}»",
                            if site.valid(self.app.state_ref()) {
                                "valid"
                            } else {
                                "invalid"
                            },
                            site.anchor.x,
                            site.anchor.y,
                            site.cursor.x,
                            site.cursor.y,
                            site.status_line(self.app.state_ref())
                        ),
                        None => "build-site=closed (режим не открыт)".to_string(),
                    },
                )
            }
            Assertion::BuildCenter(expected) => {
                let builder = self
                    .app
                    .build_site()
                    .map(|site| site.builder)
                    .or_else(|| self.app.hud().selected);
                let Some(unit) = builder.and_then(|id| self.app.state_ref().unit(id)) else {
                    return self.expect(
                        false,
                        "build-center=yes".to_string(),
                        "нет строителя".to_string(),
                    );
                };
                let offset = crate::buildsite::tape_center_offset(self.app.state_ref(), unit);
                let tape = self
                    .app
                    .state_ref()
                    .unit_ids_in_order()
                    .into_iter()
                    .filter_map(|id| self.app.state_ref().unit(id))
                    .find(|candidate| {
                        candidate.parent_unit == Some(unit.id)
                            && matches!(
                                candidate.unit_type,
                                max_core::enums::UnitType::LargeTape
                                    | max_core::enums::UnitType::SmallTape
                            )
                    });
                let centered = match tape {
                    Some(tape) => {
                        // Tape center: half of its size (2×2 — 64 px,
                        // 1×1 — 32 px) from the anchor.
                        let half = if tape.unit_type == max_core::enums::UnitType::LargeTape {
                            64
                        } else {
                            32
                        };
                        let (center_x, center_y) = (
                            i32::from(tape.grid.x) * 64 + half,
                            i32::from(tape.grid.y) * 64 + half,
                        );
                        let (anchor_x, anchor_y) = (
                            i32::from(unit.grid.x) * 64 + 32 + offset.0,
                            i32::from(unit.grid.y) * 64 + 32 + offset.1,
                        );

                        (anchor_x - center_x).abs() <= 1 && (anchor_y - center_y).abs() <= 1
                    }
                    None => false,
                };
                let actual = if centered { "centered" } else { "not centered" };

                self.expect(
                    centered == expected,
                    format!("build-center={}", if expected { "yes" } else { "no" }),
                    format!(
                        "build-center={actual} (сдвиг {},{}; клетка строителя {},{}",
                        offset.0, offset.1, unit.grid.x, unit.grid.y
                    ),
                )
            }
            Assertion::SitePos(x, y) => {
                let team = self.app.player_team();
                let tape = self
                    .app
                    .state_ref()
                    .unit_ids_in_order()
                    .into_iter()
                    .filter_map(|id| self.app.state_ref().unit(id))
                    .filter(|unit| {
                        unit.team == team
                            && matches!(
                                unit.unit_type,
                                max_core::enums::UnitType::LargeTape
                                    | max_core::enums::UnitType::SmallTape
                            )
                    })
                    .map(|unit| unit.grid)
                    .next();

                self.expect(
                    tape == Some(Point::new(x, y)),
                    format!("site-pos={x},{y}"),
                    match tape {
                        Some(site) => format!("site-pos={},{}", site.x, site.y),
                        None => "площадки нет".to_string(),
                    },
                )
            }
            Assertion::BuilderInside(inside) => {
                let team = self.app.player_team();
                let builder = self
                    .app
                    .state_ref()
                    .unit_ids_in_order()
                    .into_iter()
                    .filter_map(|id| self.app.state_ref().unit(id))
                    .rfind(|unit| {
                        unit.team == team
                            && unit.unit_type == max_core::enums::UnitType::Constructor
                    });
                let Some(builder) = builder else {
                    return self.expect(
                        false,
                        format!("builder={}", if inside { "inside" } else { "outside" }),
                        "строителя нет".to_string(),
                    );
                };
                // Building — the nearest own `BUILDING` (completed or still
                // waiting for the builder to leave: `SpawnNewUnit` has already placed it on
                // the site). The builder's parent is reset after `ActivateEngineer`,
                // so the reference is the building size.
                let building = self
                    .app
                    .state_ref()
                    .unit_ids_in_order()
                    .into_iter()
                    .filter_map(|id| self.app.state_ref().unit(id))
                    .filter(|unit| unit.team == team && unit.is_quad())
                    .min_by_key(|unit| {
                        let size: i16 = 2;
                        let dx = (unit.grid.x - builder.grid.x).abs() - (size - 1).max(0);
                        let dy = (unit.grid.y - builder.grid.y).abs() - (size - 1).max(0);
                        (dx.max(0) + dy.max(0), u16::MAX - unit.id.0)
                    });
                let Some(building) = building else {
                    return self.expect(
                        false,
                        format!("builder={}", if inside { "inside" } else { "outside" }),
                        "у команды нет зданий".to_string(),
                    );
                };
                let actual_inside =
                    max_core::production::unit_bounds_contains(building, builder.grid);

                self.expect(
                    actual_inside == inside,
                    format!("builder={}", if inside { "inside" } else { "outside" }),
                    format!(
                        "строитель в ({},{}), здание {:?} в ({},{}) 2×2 — {}",
                        builder.grid.x,
                        builder.grid.y,
                        building.id,
                        building.grid.x,
                        building.grid.y,
                        if actual_inside {
                            "внутри"
                        } else {
                            "снаружи"
                        }
                    ),
                )
            }
            Assertion::BuildReady(waiting) => {
                let team = self.app.player_team();
                let found = self
                    .app
                    .state_ref()
                    .unit_ids_in_order()
                    .into_iter()
                    .filter_map(|id| self.app.state_ref().unit(id))
                    .find(|unit| {
                        unit.team == team
                            && unit.orders == max_core::enums::UnitOrder::Idle
                            && unit.state == max_core::enums::UnitOrderState::BuildingReady
                    });

                self.expect(
                    found.is_some() == waiting,
                    format!("build-ready={}", if waiting { "yes" } else { "no" }),
                    match found {
                        Some(unit) => format!(
                            "ждущее здание {:?} в ({},{})",
                            unit.id, unit.grid.x, unit.grid.y
                        ),
                        None => "ждущих зданий нет".to_string(),
                    },
                )
            }
            Assertion::FactoryReady(waiting) => {
                // `UnitInfo::SpawnNewUnit` (`unitinfo.cpp:3489-3520`): a factory in
                // `ORDER_BUILD`/`ORDER_STATE_UNIT_READY` holds the ready unit
                // "inside" (`parent_unit` — it) and waits for the player's order.
                let found = self.app.hud().selected.and_then(|id| {
                    self.app.state_ref().unit(id).and_then(|unit| {
                        (unit.orders == max_core::enums::UnitOrder::Build
                            && unit.state == max_core::enums::UnitOrderState::UnitReady)
                            .then_some(unit)
                    })
                });

                self.expect(
                    found.is_some() == waiting,
                    format!("factory-ready={}", if waiting { "yes" } else { "no" }),
                    match found {
                        Some(unit) => format!(
                            "завод {:?} в ({},{}) ждёт вывода (storage={})",
                            unit.unit_type, unit.grid.x, unit.grid.y, unit.storage
                        ),
                        None => "выделенный юнит не ждёт вывода".to_string(),
                    },
                )
            }
            Assertion::UnitStored(name) => {
                let wanted = name.as_deref().map(|name| name.trim().to_ascii_lowercase());
                let stored = self.app.hud().selected.and_then(|id| {
                    let container = self.app.state_ref().unit(id)?;
                    let client_id = container.parent_unit?;
                    let client = self.app.state_ref().unit(client_id)?;

                    (client.orders == max_core::enums::UnitOrder::Idle
                        && client.state == max_core::enums::UnitOrderState::Store)
                        .then_some(client)
                });

                let matches = match (&wanted, stored) {
                    (None, None) => true,
                    (Some(wanted), Some(unit)) => {
                        crate::buildmenu::unit_name(unit.unit_type).to_ascii_lowercase() == *wanted
                            || format!("{:?}", unit.unit_type).to_ascii_lowercase() == *wanted
                    }
                    _ => false,
                };

                self.expect(
                    matches,
                    match &wanted {
                        Some(wanted) => format!("unit-stored={wanted}"),
                        None => "unit-stored=none".to_string(),
                    },
                    match stored {
                        Some(unit) => format!(
                            "в заводе {:?} (ORDER_IDLE/STORE) в ({},{})",
                            unit.unit_type, unit.grid.x, unit.grid.y
                        ),
                        None => "в выделенном заводе готового юнита нет".to_string(),
                    },
                )
            }
            Assertion::EndTurnPressed(pressed) => {
                // The same predicate the panel draws with (`panels::end_turn_shown_pressed`):
                // pressed on a computer/remote team's turn and while the local turn is
                // passed (packet 06) — released on the local player's turn.
                let actual = crate::panels::end_turn_shown_pressed(self.app.state_ref());
                let active = self.app.state_ref().active_turn_team();
                let kind = self
                    .app
                    .state_ref()
                    .teams()
                    .get(usize::from(active.0))
                    .map(|team| team.team_type)
                    .unwrap_or(max_core::team::TeamKind::None);

                self.expect(
                    actual == pressed,
                    format!("endturn={}", if pressed { "pressed" } else { "normal" }),
                    format!(
                        "endturn={} (команда {:?}, тип {:?})",
                        if actual { "pressed" } else { "normal" },
                        active,
                        kind
                    ),
                )
            }
            _ => Err("assertion group mismatch".to_string()),
        }
    }
}
