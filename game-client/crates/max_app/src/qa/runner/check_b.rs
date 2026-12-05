//! Assertion group of the QA script runner.
//!
//! Split from `qa::runner` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    pub(crate) fn check_group_b(&mut self, assertion: Assertion) -> Result<Flow, String> {
        match assertion {
            Assertion::Hint(expected) => {
                let actual = self.app.hud().hint.clone();
                let ok = match (&expected, &actual) {
                    (None, None) => true,
                    (Some(expected), Some(actual)) => actual
                        .to_ascii_lowercase()
                        .contains(&expected.to_ascii_lowercase()),
                    _ => false,
                };

                self.expect(
                    ok,
                    match &expected {
                        Some(expected) => format!("hint={expected}"),
                        None => "hint=none".to_string(),
                    },
                    match actual {
                        Some(text) => format!("hint={}", text.replace('\n', " / ")),
                        None => "hint=none".to_string(),
                    },
                )
            }
            Assertion::UpgradeOpen(expected) => {
                let actual = self.app.upgrade_menu().is_some();

                self.expect(
                    actual == expected,
                    format!("upgrade={}", if expected { "open" } else { "closed" }),
                    format!("upgrade={}", if actual { "open" } else { "closed" }),
                )
            }
            Assertion::ResearchMenuOpen(expected) => {
                let actual = self.app.research_menu().is_some();

                self.expect(
                    actual == expected,
                    format!("research-menu={}", if expected { "open" } else { "closed" }),
                    format!("research-menu={}", if actual { "open" } else { "closed" }),
                )
            }
            Assertion::UnitMenuOpen(expected) => {
                let actual = self.app.unit_menu().is_some();

                self.expect(
                    actual == expected,
                    format!("unit-menu={}", if expected { "open" } else { "closed" }),
                    format!("unit-menu={}", if actual { "open" } else { "closed" }),
                )
            }
            Assertion::UnitStatsOpen(expected) => {
                let actual = self.app.unit_stats().is_some();

                self.expect(
                    actual == expected,
                    format!("unit-stats={}", if expected { "open" } else { "closed" }),
                    format!("unit-stats={}", if actual { "open" } else { "closed" }),
                )
            }
            Assertion::UnitMenuItem(name) => {
                let actual = self
                    .app
                    .unit_menu()
                    .and_then(|menu| crate::unitmenu::item_enabled(menu, &name));

                self.expect(
                    actual == Some(true),
                    format!("unit-menu-item={name} (включён)"),
                    match actual {
                        Some(true) => format!("{name}: включён"),
                        Some(false) => format!("{name}: отключён"),
                        None => match self.app.unit_menu() {
                            Some(menu) => format!(
                                "нет пункта {name} (есть: {})",
                                menu.items
                                    .iter()
                                    .map(|item| item.caption.as_str())
                                    .collect::<Vec<_>>()
                                    .join(", ")
                            ),
                            None => "меню не открыто".to_string(),
                        },
                    },
                )
            }
            Assertion::UnitMenuDisabled(name) => {
                let actual = self
                    .app
                    .unit_menu()
                    .and_then(|menu| crate::unitmenu::item_enabled(menu, &name));

                self.expect(
                    actual == Some(false),
                    format!("unit-menu-disabled={name}"),
                    match actual {
                        Some(false) => format!("{name}: отключён"),
                        Some(true) => format!("{name}: включён"),
                        None => "нет такого пункта".to_string(),
                    },
                )
            }
            Assertion::UnitMenuEnabled(name) => {
                let actual = self
                    .app
                    .unit_menu()
                    .and_then(|menu| crate::unitmenu::item_enabled(menu, &name));

                self.expect(
                    actual == Some(true),
                    format!("unit-menu-enabled={name}"),
                    match actual {
                        Some(true) => format!("{name}: включён"),
                        Some(false) => format!("{name}: отключён"),
                        None => "нет такого пункта".to_string(),
                    },
                )
            }
            Assertion::CursorMode(mode) => {
                let actual = self.app.hud().cursor_mode;
                let expected = match mode.as_str() {
                    "none" | "off" | "0" => 0,
                    "transfer" | "x-fer" => crate::unitmenu::CURSOR_TRANSFER,
                    "repair" => crate::unitmenu::CURSOR_REPAIR,
                    "reload" => crate::unitmenu::CURSOR_RELOAD,
                    "load" => crate::unitmenu::CURSOR_LOAD,
                    "steal" => crate::unitmenu::CURSOR_STEAL,
                    "disable" => crate::unitmenu::CURSOR_DISABLE,
                    other => {
                        return Err(format!(
                            "assert cursor: неизвестный режим «{other}» (load|steal|disable|repair|reload|transfer|none)"
                        ))
                    }
                };

                self.expect(
                    actual == expected,
                    format!("cursor={mode}"),
                    format!("cursor={actual}"),
                )
            }
            Assertion::Targeting(expected) => {
                let actual = self.app.hud().targeting_mode;

                self.expect(
                    actual == expected,
                    format!("targeting={}", if expected { "on" } else { "off" }),
                    format!("targeting={}", if actual { "on" } else { "off" }),
                )
            }
            Assertion::SelfDestructOpen(expected) => {
                let actual = self.app.self_destruct().is_some();

                self.expect(
                    actual == expected,
                    format!("self-destruct={}", if expected { "open" } else { "closed" }),
                    format!("self-destruct={}", if actual { "open" } else { "closed" }),
                )
            }
            Assertion::PauseOpen(expected) => {
                let actual = self.app.pause_dialog().is_some();

                self.expect(
                    actual == expected,
                    format!("pause={}", if expected { "open" } else { "closed" }),
                    format!("pause={}", if actual { "open" } else { "closed" }),
                )
            }
            Assertion::UnitOrder(expected) => {
                let actual = self
                    .app
                    .hud()
                    .selected
                    .and_then(|id| self.app.state_ref().unit(id))
                    .map(|unit| unit.orders);

                self.expect(
                    actual == Some(expected),
                    format!("unit-order={expected:?}"),
                    match actual {
                        Some(actual) => format!("unit-order={actual:?}"),
                        None => "выделения нет".to_string(),
                    },
                )
            }
            Assertion::EndTurnFrames(cmp, expected) => {
                let actual = self.last_end_turn_frames;
                self.expect(
                    cmp.test(i64::from(actual), i64::from(expected)),
                    format!("endturn-frames{}{expected}", cmp.as_str()),
                    format!("endturn-frames={actual}"),
                )
            }
            Assertion::ResearchAlloc(topic, cmp, expected) => {
                let actual = self
                    .app
                    .state_ref()
                    .research_allocation(self.app.player_team())[topic as usize];

                self.expect(
                    cmp.test(i64::from(actual), i64::from(expected)),
                    format!("research-alloc {topic:?} {}{expected}", cmp.as_str()),
                    format!("research-alloc {topic:?}={actual}"),
                )
            }
            Assertion::AllocOpen(expected) => {
                let actual = self.app.alloc_menu().is_some();

                self.expect(
                    actual == expected,
                    format!("alloc={}", if expected { "open" } else { "closed" }),
                    format!("alloc={}", if actual { "open" } else { "closed" }),
                )
            }
            Assertion::AllocRaw(cmp, expected) => {
                self.check_alloc_value("alloc-raw", cmp, expected, |menu| {
                    menu.production_of(max_core::alloc::MiningKind::Raw)
                })
            }
            Assertion::AllocFuel(cmp, expected) => {
                self.check_alloc_value("alloc-fuel", cmp, expected, |menu| {
                    menu.production_of(max_core::alloc::MiningKind::Fuel)
                })
            }
            Assertion::AllocGold(cmp, expected) => {
                self.check_alloc_value("alloc-gold", cmp, expected, |menu| {
                    menu.production_of(max_core::alloc::MiningKind::Gold)
                })
            }
            Assertion::AllocFree(cmp, expected) => {
                self.check_alloc_value("alloc-free", cmp, expected, |menu| menu.free_capacity())
            }
            Assertion::ComplexRaw(cmp, expected) => {
                self.check_complex_value("complex-raw", cmp, expected, |complex| {
                    i32::from(complex.raw)
                })
            }
            Assertion::ComplexFuel(cmp, expected) => {
                self.check_complex_value("complex-fuel", cmp, expected, |complex| {
                    i32::from(complex.fuel)
                })
            }
            Assertion::ComplexGold(cmp, expected) => {
                self.check_complex_value("complex-gold", cmp, expected, |complex| {
                    i32::from(complex.gold)
                })
            }
            Assertion::TransferOpen(expected) => {
                let actual = self.app.transfer_menu().is_some();

                self.expect(
                    actual == expected,
                    format!("transfer={}", if expected { "open" } else { "closed" }),
                    format!("transfer={}", if actual { "open" } else { "closed" }),
                )
            }
            Assertion::TransferAmount(cmp, expected) => {
                let actual = self.app.transfer_menu().map(|menu| menu.amount);

                self.expect(
                    actual.is_some_and(|actual| cmp.test(i64::from(actual), i64::from(expected))),
                    format!("transfer-amount{}{expected}", cmp.as_str()),
                    match actual {
                        Some(actual) => format!("transfer-amount={actual}"),
                        None => "окно X-FER не открыто".to_string(),
                    },
                )
            }
            Assertion::UnitStorage(cmp, expected) => {
                let actual = self
                    .app
                    .hud()
                    .selected
                    .and_then(|id| self.app.state_ref().unit(id))
                    .map(|unit| i32::from(unit.storage));

                self.expect(
                    actual.is_some_and(|actual| cmp.test(i64::from(actual), i64::from(expected))),
                    format!("unit-storage{}{expected}", cmp.as_str()),
                    match actual {
                        Some(actual) => format!("unit-storage={actual}"),
                        None => "юнит не выделен".to_string(),
                    },
                )
            }
            Assertion::HelpOpen(expected) => {
                let actual = self.current_help_window_section().is_some();

                self.expect(
                    actual == expected,
                    format!("help={}", if expected { "open" } else { "closed" }),
                    format!("help={}", if actual { "open" } else { "closed" }),
                )
            }
            Assertion::HelpEntry(name) => {
                let actual = self.current_help_entry();

                self.expect(
                    actual == Some(name.as_str()),
                    format!("help-entry={name}"),
                    match actual {
                        Some(actual) => format!("help-entry={actual}"),
                        None => "окно помощи не открыто".to_string(),
                    },
                )
            }
            Assertion::HelpSection(section) => {
                let actual = self.current_help_section();

                self.expect(
                    actual == Some(section),
                    format!("help-section={}", section.as_str()),
                    match actual {
                        Some(actual) => format!("help-section={}", actual.as_str()),
                        None => "окно помощи не открыто".to_string(),
                    },
                )
            }
            Assertion::HelpRow(cmp, expected) => {
                let actual = self.current_help_row();

                self.expect(
                    cmp.test(actual as i64, i64::from(expected)),
                    format!("help-row{}{expected}", cmp.as_str()),
                    format!("help-row={actual}"),
                )
            }
            Assertion::Gold(cmp, expected) => {
                let actual = self
                    .app
                    .state_ref()
                    .team_units()
                    .get(self.app.player_team().0 as usize)
                    .map(|units| units.gold)
                    .unwrap_or(0);
                let ok = match cmp {
                    crate::qa::script::Cmp::Eq => actual == expected,
                    crate::qa::script::Cmp::Ge => actual >= expected,
                    crate::qa::script::Cmp::Le => actual <= expected,
                    crate::qa::script::Cmp::Gt => actual > expected,
                    crate::qa::script::Cmp::Lt => actual < expected,
                };

                self.expect(
                    ok,
                    format!("gold {:?} {expected}", cmp),
                    format!("gold {actual}"),
                )
            }
            Assertion::ResearchLevel(topic, cmp, expected) => {
                let actual = self.app.state_ref().teams()[self.app.player_team().0 as usize]
                    .research_topics[topic as usize]
                    .research_level;
                let ok = match cmp {
                    crate::qa::script::Cmp::Eq => actual == expected,
                    crate::qa::script::Cmp::Ge => actual >= expected,
                    crate::qa::script::Cmp::Le => actual <= expected,
                    crate::qa::script::Cmp::Gt => actual > expected,
                    crate::qa::script::Cmp::Lt => actual < expected,
                };

                self.expect(
                    ok,
                    format!("research {topic:?} {:?} {expected}", cmp),
                    format!("research {topic:?} {actual}"),
                )
            }
            Assertion::UnitCount(name, cmp, expected) => {
                let wanted = name.trim().to_ascii_lowercase();
                let mut actual = 0u32;

                for id in self.app.state_ref().unit_ids_in_order() {
                    let Some(unit) = self.app.state_ref().unit(id) else {
                        continue;
                    };

                    if crate::buildmenu::unit_name(unit.unit_type).to_ascii_lowercase() == wanted
                        || format!("{:?}", unit.unit_type).to_ascii_lowercase() == wanted
                    {
                        actual += 1;
                    }
                }

                let actual = i64::from(actual);
                let expected_i = i64::from(expected);

                self.expect(
                    cmp.test(actual, expected_i),
                    format!("unit-count {name}{}{expected}", cmp.as_str()),
                    format!("unit-count {name}={actual}"),
                )
            }
            Assertion::MissileLine => {
                // `AirPath::Execute` (`airpath.cpp:219-242`): the pixel position
                // of the projectile (`unit->x/y` after `OffsetDrawZones`) must lie on
                // the line "launch cell center → target cell center".
                let found = self
                    .app
                    .state_ref()
                    .unit_ids_in_order()
                    .into_iter()
                    .find_map(|id| {
                        let unit = self.app.state_ref().unit(id)?;
                        if unit.flags & max_core::enums::unit_flags::MISSILE_UNIT == 0 {
                            return None;
                        }
                        let Some(max_core::unit::UnitPath::Air(path)) = unit.path.as_ref() else {
                            return None;
                        };

                        let start = (i32::from(path.start_x), i32::from(path.start_y));
                        let end = (
                            i32::from(path.end_x) * 64 + 32,
                            i32::from(path.end_y) * 64 + 32,
                        );
                        let point = (i32::from(unit.x), i32::from(unit.y));

                        let dx = f64::from(end.0 - start.0);
                        let dy = f64::from(end.1 - start.1);
                        let length = (dx * dx + dy * dy).sqrt();
                        if length == 0.0 {
                            return None;
                        }
                        let px = f64::from(point.0 - start.0);
                        let py = f64::from(point.1 - start.1);
                        let distance = (px * dy - py * dx).abs() / length;

                        Some((unit.unit_type, point, start, end, distance))
                    });

                match found {
                    Some((unit_type, point, start, end, distance)) => self.expect(
                        distance <= 1.5,
                        "missile-line (отклонение ≤ 1.5 px)".to_string(),
                        format!(
                            "{unit_type:?} в {point:?}: отклонение {distance:.2} px от прямой {start:?}→{end:?}"
                        ),
                    ),
                    None => self.expect(
                        false,
                        "missile-line (отклонение ≤ 1.5 px)".to_string(),
                        "в полёте нет снаряда с AirPath".to_string(),
                    ),
                }
            }
            Assertion::Firing(expected) => {
                let actual = self.firing_frame_drawn();

                self.expect(
                    actual == expected,
                    format!("firing={}", if expected { "on" } else { "off" }),
                    format!("firing={}", if actual { "on" } else { "off" }),
                )
            }
            Assertion::Building(expected) => {
                let actual = self
                    .app
                    .hud()
                    .selected
                    .and_then(|id| self.app.state_ref().unit(id))
                    .is_some_and(|unit| max_core::unit_order::active_build_site(unit).is_some());

                self.expect(
                    actual == expected,
                    format!("building={}", if expected { "on" } else { "off" }),
                    format!("building={}", if actual { "on" } else { "off" }),
                )
            }
            Assertion::Trail(expected) => {
                let actual = self
                    .app
                    .state_ref()
                    .unit_ids_in_order()
                    .into_iter()
                    .any(|id| {
                        self.app.state_ref().unit(id).is_some_and(|unit| {
                            matches!(
                                unit.unit_type,
                                max_core::enums::UnitType::RocketSmoke
                                    | max_core::enums::UnitType::TorpedoBubble
                            )
                        })
                    });

                self.expect(
                    actual == expected,
                    format!("trail={}", if expected { "on" } else { "off" }),
                    format!("trail={}", if actual { "on" } else { "off" }),
                )
            }
            _ => Err("assertion group mismatch".to_string()),
        }
    }
}
