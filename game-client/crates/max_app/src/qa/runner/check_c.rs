//! Assertion group of the QA script runner.
//!
//! Split from `qa::runner` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    pub(crate) fn check_group_c(&mut self, assertion: Assertion) -> Result<Flow, String> {
        match assertion {
            Assertion::UnitType(name) => {
                let team = self.app.player_team();
                let wanted = name.trim().to_ascii_lowercase();
                let found = self
                    .app
                    .state_ref()
                    .unit_ids_in_order()
                    .into_iter()
                    .any(|id| {
                        self.app.state_ref().unit(id).is_some_and(|unit| {
                            unit.team == team
                                && (crate::buildmenu::unit_name(unit.unit_type)
                                    .to_ascii_lowercase()
                                    == wanted
                                    || format!("{:?}", unit.unit_type).to_ascii_lowercase()
                                        == wanted)
                        })
                    });

                self.expect(
                    found,
                    format!("unit={name}"),
                    format!(
                        "юнита «{name}» у команды {team:?} {}",
                        if found { "есть" } else { "нет" }
                    ),
                )
            }
            Assertion::ConstructionSite(large) => {
                let team = self.app.player_team();
                let mut matching = Vec::new();
                let mut any_site = Vec::new();

                for id in self.app.state_ref().unit_ids_in_order() {
                    let Some(tape) = self.app.state_ref().unit(id) else {
                        continue;
                    };
                    let (is_large, cones_type, slab_type) = match tape.unit_type {
                        max_core::enums::UnitType::LargeTape => (
                            true,
                            max_core::enums::UnitType::LargeCones,
                            max_core::enums::UnitType::LargeSlab,
                        ),
                        max_core::enums::UnitType::SmallTape => (
                            false,
                            max_core::enums::UnitType::SmallCones,
                            max_core::enums::UnitType::SmallSlab,
                        ),
                        _ => continue,
                    };
                    if tape.team != team {
                        continue;
                    }

                    let site = tape.grid;
                    let units = self.app.state_ref().units_at(site);
                    let has_cones = units.iter().any(|other| {
                        self.app
                            .state_ref()
                            .unit(*other)
                            .is_some_and(|unit| unit.unit_type == cones_type)
                    });
                    let has_slab = units.iter().any(|other| {
                        self.app
                            .state_ref()
                            .unit(*other)
                            .is_some_and(|unit| unit.unit_type == slab_type)
                    });

                    any_site.push((site, is_large, has_cones, has_slab));

                    if large == Some(is_large) && has_cones && has_slab {
                        matching.push(site);
                    }
                }

                let ok = match large {
                    Some(_) => !matching.is_empty(),
                    None => any_site.is_empty(),
                };
                let label = match large {
                    Some(true) => "large",
                    Some(false) => "small",
                    None => "none",
                };
                let actual = if any_site.is_empty() {
                    "площадок нет".to_string()
                } else {
                    any_site
                        .iter()
                        .map(|(site, is_large, has_cones, has_slab)| {
                            format!(
                                "{} ({},{}): cones={}, slab={}",
                                if *is_large { "large" } else { "small" },
                                site.x,
                                site.y,
                                has_cones,
                                has_slab
                            )
                        })
                        .collect::<Vec<_>>()
                        .join("; ")
                };

                self.expect(ok, format!("site={label}"), actual)
            }
            Assertion::ConstructionSiteDrawn => {
                let team = self.app.player_team();
                let site_types = [
                    max_core::enums::UnitType::LargeTape,
                    max_core::enums::UnitType::LargeCones,
                    max_core::enums::UnitType::LargeSlab,
                    max_core::enums::UnitType::SmallTape,
                    max_core::enums::UnitType::SmallCones,
                    max_core::enums::UnitType::SmallSlab,
                ];
                // Only the **construction site** decals: the tape cell (`LRG/SMLTAPE`)
                // and everything in it. The permanent base foundation plates do
                // not fall under this.
                let mut decals: Vec<(max_core::unit::UnitId, max_core::enums::UnitType)> =
                    Vec::new();

                for id in self.app.state_ref().unit_ids_in_order() {
                    let Some(tape) = self.app.state_ref().unit(id) else {
                        continue;
                    };
                    if tape.team != team
                        || !matches!(
                            tape.unit_type,
                            max_core::enums::UnitType::LargeTape
                                | max_core::enums::UnitType::SmallTape
                        )
                    {
                        continue;
                    }

                    for other in self.app.state_ref().units_at(tape.grid) {
                        let Some(unit) = self.app.state_ref().unit(*other) else {
                            continue;
                        };
                        if unit.team == team && site_types.contains(&unit.unit_type) {
                            decals.push((*other, unit.unit_type));
                        }
                    }
                }

                if decals.is_empty() {
                    return self.expect(
                        false,
                        "site=drawn".to_string(),
                        "площадок нет".to_string(),
                    );
                }

                // A frame with all decals against a frame without one: if the decal
                // is actually drawn, its pixels will disappear. A decal is hidden the
                // way the oracle hides it — `UnitInfoGroup::IsRelevant`
                // (`unitinfogroup.cpp:59`) does not draw a unit in `ORDER_IDLE`. The
                // per-team visibility bit is not usable here: an **own** unit is
                // always visible (`vision::presented_visible` returns `true` for the
                // player's own team), so clearing the bit left both frames identical.
                let full = self.app.render_frame();
                let mut ok = true;
                let mut parts = Vec::new();

                for (id, unit_type) in &decals {
                    let prior = self
                        .app
                        .universe
                        .unit_mut(*id)
                        .map(|unit| (unit.orders, unit.state));

                    if let Some(unit) = self.app.universe.unit_mut(*id) {
                        unit.orders = max_core::enums::UnitOrder::Idle;
                    }
                    let hidden = self.app.render_frame();

                    if let (Some((orders, state)), Some(unit)) =
                        (prior, self.app.universe.unit_mut(*id))
                    {
                        unit.orders = orders;
                        unit.state = state;
                    }

                    let own = full
                        .pixels()
                        .chunks_exact(4)
                        .zip(hidden.pixels().chunks_exact(4))
                        .filter(|(left, right)| left != right)
                        .count();

                    if own < 40 {
                        ok = false;
                    }

                    parts.push(format!("{unit_type:?}: {own} px"));
                }

                self.expect(ok, "site=drawn".to_string(), parts.join(", "))
            }
            Assertion::PrefsOpen(open) => {
                let actual = self.prefs_dialog().is_some();
                self.expect(
                    actual == open,
                    format!("prefs={}", if open { "open" } else { "closed" }),
                    format!("prefs={}", if actual { "open" } else { "closed" }),
                )
            }
            Assertion::PrefsValue(key, cmp, expected) => {
                let dialog = self.prefs_dialog();
                let actual = dialog.and_then(|dialog| dialog.value(key));
                let ok =
                    actual.is_some_and(|actual| cmp.test(i64::from(actual), i64::from(expected)));

                self.expect(
                    ok,
                    format!("prefs-value {}={expected}", key.name()),
                    match actual {
                        Some(actual) => format!("{}={actual}", key.name()),
                        None => "диалог не открыт/контрол скрыт".to_string(),
                    },
                )
            }
            Assertion::PrefsText(key, expected) => {
                let actual = self
                    .prefs_dialog()
                    .and_then(|dialog| dialog.string_value(key));
                let ok = actual.as_deref() == Some(expected.as_str());

                self.expect(
                    ok,
                    format!("prefs-text {}={expected}", key.name()),
                    match actual {
                        Some(actual) => format!("{}={actual}", key.name()),
                        None => "диалог не открыт/контрол скрыт".to_string(),
                    },
                )
            }
            Assertion::PrefsEffects(on) => {
                // While the dialog is open, its draft applies (like
                // `settings->SetNumericValue` in C++ applies a click immediately).
                let actual = self
                    .prefs_dialog()
                    .map(|dialog| dialog.draft.effects)
                    .unwrap_or_else(|| self.app.effects_enabled());
                self.expect(
                    actual == on,
                    format!("prefs-effects={}", if on { "on" } else { "off" }),
                    format!("prefs-effects={}", if actual { "on" } else { "off" }),
                )
            }
            Assertion::PrefsSound(on) => {
                let actual = self
                    .prefs_dialog()
                    .map(|dialog| dialog.draft.sound_enabled())
                    .unwrap_or_else(|| self.app.sound_enabled());
                self.expect(
                    actual == on,
                    format!("prefs-sound={}", if on { "on" } else { "off" }),
                    format!("prefs-sound={}", if actual { "on" } else { "off" }),
                )
            }
            Assertion::PrefsAudio(on) => {
                // The `disable_fx` flag reaches the audio layer (`AudioPlayer::enabled`).
                let actual = self.ctx.audio.enabled();
                self.expect(
                    actual == on,
                    format!("prefs-audio={}", if on { "on" } else { "off" }),
                    format!("prefs-audio={}", if actual { "on" } else { "off" }),
                )
            }
            Assertion::Selected => {
                let team = self.app.player_team();
                let selected = self
                    .app
                    .hud()
                    .selected
                    .and_then(|id| self.app.state_ref().unit(id));
                let ok = selected.is_some_and(|unit| unit.team == team && hud::unit_can_move(unit));

                self.expect(
                    ok,
                    "selected".to_string(),
                    match selected {
                        Some(unit) if unit.team == team => {
                            format!(
                                "выделен {:?}, подвижный: {}",
                                unit.unit_type,
                                hud::unit_can_move(unit)
                            )
                        }
                        Some(unit) => format!("выделен чужой {:?}", unit.team),
                        None => "выделения нет".to_string(),
                    },
                )
            }
            Assertion::Preview => {
                let preview = self.app.hud().preview.as_ref();
                let steps = preview.map(|preview| preview.len()).unwrap_or(0);

                self.expect(
                    steps > 0,
                    "preview".to_string(),
                    match preview {
                        Some(preview) => format!(
                            "предпросмотр: {} шагов {:?} → {:?}",
                            preview.len(),
                            preview.from,
                            preview.to
                        ),
                        None => "предпросмотра нет".to_string(),
                    },
                )
            }
            Assertion::Log(text) => {
                let found = self
                    .app
                    .hud()
                    .log
                    .lines()
                    .iter()
                    .find(|line| line.contains(&text))
                    .cloned();
                let last = self
                    .app
                    .hud()
                    .log
                    .lines()
                    .last()
                    .cloned()
                    .unwrap_or_default();

                self.expect(
                    found.is_some(),
                    format!("log={text}"),
                    match found {
                        Some(line) => format!("найдено в журнале: «{line}»"),
                        None => format!("в журнале нет «{text}»; последняя строка: «{last}»"),
                    },
                )
            }
            Assertion::UnitPos(x, y) => {
                let selected = self
                    .app
                    .hud()
                    .selected
                    .and_then(|id| self.app.state_ref().unit(id));

                self.expect(
                    selected.is_some_and(|unit| unit.grid == max_core::geo::Point::new(x, y)),
                    format!("unit-pos={x},{y}"),
                    match selected {
                        Some(unit) => format!(
                            "выделенный {:?} в ({}, {})",
                            unit.unit_type, unit.grid.x, unit.grid.y
                        ),
                        None => "выделения нет".to_string(),
                    },
                )
            }
            Assertion::Angle(expected) => {
                let selected = self
                    .app
                    .hud()
                    .selected
                    .and_then(|id| self.app.state_ref().unit(id));
                let names = ["N", "NE", "E", "SE", "S", "SW", "W", "NW"];

                self.expect(
                    selected.is_some_and(|unit| unit.angle == expected),
                    format!(
                        "angle={expected} ({})",
                        names.get(usize::from(expected)).copied().unwrap_or("?")
                    ),
                    match selected {
                        Some(unit) => format!(
                            "angle={} ({})",
                            unit.angle,
                            names.get(usize::from(unit.angle)).copied().unwrap_or("?")
                        ),
                        None => "выделения нет".to_string(),
                    },
                )
            }
            Assertion::Digest(expected) => {
                let actual = self.app.digest().state_digest;

                self.expect(
                    actual == expected,
                    format!("digest=0x{expected:04X}"),
                    format!("digest=0x{actual:04X}"),
                )
            }
            Assertion::ResourceIcons(cmp, expected) => {
                // Frame counter: how many cells with a survey marker are drawn
                // (`Survey_RenderMarkers`) — every surveyed cell, including the
                // `*MK0` circle of an explored cell without a resource.
                let (_, stats) = self.app.render_frame_with_stats();
                let actual = i64::from(stats.resource_icon_cells);
                let expected = i64::from(expected);
                let ok = match cmp {
                    crate::qa::script::Cmp::Eq => actual == expected,
                    crate::qa::script::Cmp::Ge => actual >= expected,
                    crate::qa::script::Cmp::Le => actual <= expected,
                    crate::qa::script::Cmp::Gt => actual > expected,
                    crate::qa::script::Cmp::Lt => actual < expected,
                };

                self.expect(
                    ok,
                    format!("resource-icons {:?} {expected}", cmp),
                    format!("resource-icons {actual}"),
                )
            }
            Assertion::SurveyOverlay(expected) => {
                let actual = self.app.survey_overlay_active();

                self.expect(
                    actual == expected,
                    format!("survey-overlay={}", if expected { "yes" } else { "no" }),
                    format!("survey-overlay={}", if actual { "yes" } else { "no" }),
                )
            }
            Assertion::UnitSelector(expected) => {
                let (_, stats) = self.app.render_frame_with_stats();
                let actual = stats.selector_units > 0;

                self.expect(
                    actual == expected,
                    format!("unit-selector={}", if expected { "yes" } else { "no" }),
                    format!(
                        "unit-selector={} (селекторов: {})",
                        if actual { "yes" } else { "no" },
                        stats.selector_units
                    ),
                )
            }
            Assertion::PanelToggle(button, expected) => {
                let actual = self.app.hud().panels.get(button);
                let on_off = |value: bool| if value { "on" } else { "off" };

                self.expect(
                    actual == expected,
                    format!("panel={button:?}:{}", on_off(expected)),
                    format!("panel={button:?}:{}", on_off(actual)),
                )
            }
            _ => Err("assertion group mismatch".to_string()),
        }
    }
}
