//! Scripted selection and ordering: points, units, types and paths.
//!
//! Split from `qa::unitops` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    /// `click unit NAME` — a left click on a player team unit without checking
    /// the selection (cursor modes: x-fer/repair/reload). The camera
    /// is centered, so the click always hits the unit cell.
    pub(crate) fn click_unit(&mut self, name: &str) -> Result<Flow, String> {
        let team = self.app.player_team();
        let wanted = name.trim().to_ascii_lowercase();
        let id = self
            .app
            .state_ref()
            .unit_ids_in_order()
            .into_iter()
            .rfind(|id| {
                self.app.state_ref().unit(*id).is_some_and(|unit| {
                    unit.team == team
                        && (crate::buildmenu::unit_name(unit.unit_type).to_ascii_lowercase()
                            == wanted
                            || format!("{:?}", unit.unit_type).to_ascii_lowercase() == wanted)
                })
            })
            .ok_or_else(|| format!("click unit {name}: у команды {team:?} нет такого юнита"))?;

        let grid = self
            .app
            .state_ref()
            .unit(id)
            .map(|unit| unit.grid)
            .ok_or_else(|| "click unit: юнит исчез".to_string())?;

        self.app.viewport_mut().center_on_grid(grid.x, grid.y);

        let (x, y) = hud::tile_center(&self.app.map_viewport(), grid);
        self.detail = Some(format!("клик по {name} в ({x}, {y})"));
        self.send(InputEvent::MouseClick(
            x + layout::MAIN_MAP.ulx,
            y + layout::MAIN_MAP.uly,
        ))
    }
    /// `click enemy NAME [team TEAM] [near viewport]` — a left click on a foreign
    /// unit: with an own unit selected it is an attack order (`GameManager_ClickUnit`
    /// → `GameManager_MenuClickEvent` → `hud::build_attack_order`).
    ///
    /// Without `near viewport` the camera is centered on the target, so the click
    /// always hits its cell. With `near viewport` the target must already be drawn
    /// in the current map viewport; nothing moves, and the click goes exactly to
    /// the pixel where the unit is drawn — the frame shows what was clicked.
    pub(crate) fn click_enemy(
        &mut self,
        name: &str,
        team: Option<u8>,
        near_viewport: bool,
    ) -> Result<Flow, String> {
        let player = self.app.player_team();
        let wanted = name.trim().to_ascii_lowercase();
        let anchor = self
            .app
            .hud()
            .selected
            .and_then(|id| self.app.state_ref().unit(id))
            .map(|unit| unit.grid);
        let filter = |unit: &max_core::unit::UnitInfo| {
            unit.team != player
                && unit.team != max_core::team::TeamId::ALIEN
                && team.is_none_or(|slot| unit.team.0 == slot)
                && (crate::buildmenu::unit_name(unit.unit_type).to_ascii_lowercase() == wanted
                    || format!("{:?}", unit.unit_type).to_ascii_lowercase() == wanted)
        };
        let matches: Vec<_> = self
            .app
            .state_ref()
            .unit_ids_in_order()
            .into_iter()
            .filter(|id| self.app.state_ref().unit(*id).is_some_and(&filter))
            .collect();

        let team_note = team
            .map(|slot| format!(" команды {}", hud::team_name(max_core::team::TeamId(slot))))
            .unwrap_or_default();

        if matches.is_empty() {
            return Err(format!(
                "click enemy {name}: нет чужого юнита с таким именем{team_note} (команда {player:?})"
            ));
        }

        let viewport = self.app.map_viewport();
        let (center_x, center_y) = (
            layout::MAIN_MAP.ulx + layout::MAIN_MAP.width / 2,
            layout::MAIN_MAP.uly + layout::MAIN_MAP.height / 2,
        );
        let distance = |grid: Point| {
            let (x, y) = hud::tile_center(&viewport, grid);
            let dx = x + layout::MAIN_MAP.ulx - center_x;
            let dy = y + layout::MAIN_MAP.uly - center_y;
            dx * dx + dy * dy
        };

        // The scenario may deploy several enemies of the same type (the AI lands
        // its own army), so "the last unit in list order" picked a foreign unit
        // far away and the attack order was dropped as an invalid target. The
        // nearest one to the selected unit is the scenario's QA-spawned target
        // (`spawn [at] … enemy …` places it next to the selection/anchor).
        let id = if near_viewport {
            matches
                .into_iter()
                .filter_map(|id| {
                    let grid = self.app.state_ref().unit(id)?.grid;
                    let (x, y) = hud::tile_center(&viewport, grid);
                    let inside = layout::MAIN_MAP
                        .contains(x + layout::MAIN_MAP.ulx, y + layout::MAIN_MAP.uly);

                    inside.then_some((distance(grid), id.0, id))
                })
                .min()
                .map(|(_, _, id)| id)
                .ok_or_else(|| {
                    format!(
                        "click enemy {name}: в видимой области карты нет юнита{team_note} (сначала center team/cell)"
                    )
                })?
        } else if team.is_some() {
            // Team-bound pick: the unit nearest to the current viewport center
            // (after `center team BLUE` this is a BLUE base unit, not any mine).
            matches
                .into_iter()
                .min_by_key(|id| {
                    let grid = self
                        .app
                        .state_ref()
                        .unit(*id)
                        .map(|unit| unit.grid)
                        .unwrap_or(Point::ZERO);

                    (distance(grid), id.0)
                })
                .expect("matches is not empty")
        } else {
            match anchor {
                Some(anchor) => matches
                    .into_iter()
                    .min_by_key(|id| {
                        let grid = self
                            .app
                            .state_ref()
                            .unit(*id)
                            .map(|unit| unit.grid)
                            .unwrap_or(Point::ZERO);
                        let dx = i32::from(grid.x) - i32::from(anchor.x);
                        let dy = i32::from(grid.y) - i32::from(anchor.y);
                        (dx * dx + dy * dy, id.0)
                    })
                    .expect("matches is not empty"),
                None => matches.last().copied().expect("matches is not empty"),
            }
        };

        let grid = self
            .app
            .state_ref()
            .unit(id)
            .map(|unit| unit.grid)
            .ok_or_else(|| "click enemy: юнит исчез".to_string())?;
        let team_label = self
            .app
            .state_ref()
            .unit(id)
            .map(|unit| hud::team_name(unit.team))
            .unwrap_or("?");

        if !near_viewport {
            self.app.viewport_mut().center_on_grid(grid.x, grid.y);
        }

        let (x, y) = hud::tile_center(&self.app.map_viewport(), grid);
        let (frame_x, frame_y) = (x + layout::MAIN_MAP.ulx, y + layout::MAIN_MAP.uly);

        if !layout::MAIN_MAP.contains(frame_x, frame_y) {
            return Err(format!(
                "click enemy {name}: клетка ({}, {}) вне видимой области карты",
                grid.x, grid.y
            ));
        }

        self.detail = Some(format!(
            "клик по {name} ({team_label}) в ({frame_x}, {frame_y})"
        ));
        self.send(InputEvent::MouseClick(frame_x, frame_y))
    }
    pub(crate) fn select_point(&mut self, x: i32, y: i32) -> Result<Flow, String> {
        // A repeated LMB on the already selected unit opens its command menu
        // (`GameManager_ClickUnit`, `game_manager.cpp:6265-6288`). The helper
        // means "select", so an open popup and a selection on the same unit are
        // reset first; otherwise the click would toggle the menu and a later
        // `Esc` would close the popup instead of the selection. The reset is a
        // direct UI-state operation (no extra input frame), so the QA timing
        // stays exactly on the script's `tick`/`wait` boundaries.
        self.app.close_unit_menu();

        if let Some(selected) = self.app.hud().selected {
            let viewport = self.app.map_viewport();
            let team = self.app.player_team();
            // The rotation cache of `Access_GetSelectableUnit`: the selected unit of
            // the clicked cell is the one under the cursor (see
            // [`hud::unit_at_screen_preferring_selected`]), so the repeated click
            // would open its menu and `select` must clear the focus first.
            let hit = hud::unit_at_screen_preferring_selected(
                self.app.state_ref(),
                &viewport,
                team,
                x - layout::MAIN_MAP.ulx,
                y - layout::MAIN_MAP.uly,
                self.app.hud().selected,
            );

            if hit == Some(selected) {
                self.app.hud_mut().clear_interaction();
            }
        }

        self.send(InputEvent::MouseClick(x, y))?;
        self.require_selection(&format!("select {x} {y}"))
    }
    pub(crate) fn select_unit(&mut self, index: u32) -> Result<Flow, String> {
        let team = self.app.player_team();
        let ids: Vec<_> = self
            .app
            .state_ref()
            .unit_ids_in_order()
            .into_iter()
            .filter(|id| {
                self.app
                    .state_ref()
                    .unit(*id)
                    .is_some_and(|unit| unit.team == team && hud::unit_can_move(unit))
            })
            .collect();

        let Some(id) = ids.get(index as usize).copied() else {
            return Err(format!(
                "select unit {index}: у команды {team:?} всего {} подвижных юнитов",
                ids.len()
            ));
        };

        let grid = self
            .app
            .state_ref()
            .unit(id)
            .map(|unit| unit.grid)
            .ok_or_else(|| "select unit: юнит исчез".to_string())?;

        // Camera on the unit: the click point is always inside the map area, regardless
        // of where the player moved the camera before.
        self.app.viewport_mut().center_on_grid(grid.x, grid.y);

        let (x, y) = hud::tile_center(&self.app.map_viewport(), grid);

        self.select_point(x + layout::MAIN_MAP.ulx, y + layout::MAIN_MAP.uly)
    }
    /// `select last`: the newest player unit (including a stationary one — a factory
    /// just completed). The camera is centered, the click goes to the cell.
    pub(crate) fn select_last(&mut self) -> Result<Flow, String> {
        let team = self.app.player_team();
        let id = self
            .app
            .state_ref()
            .unit_ids_in_order()
            .into_iter()
            .rfind(|id| {
                self.app
                    .state_ref()
                    .unit(*id)
                    .is_some_and(|unit| unit.team == team)
            })
            .ok_or_else(|| format!("select last: у команды {team:?} нет юнитов"))?;

        let grid = self
            .app
            .state_ref()
            .unit(id)
            .map(|unit| unit.grid)
            .ok_or_else(|| "select last: юнит исчез".to_string())?;

        self.app.viewport_mut().center_on_grid(grid.x, grid.y);

        let (x, y) = hud::tile_center(&self.app.map_viewport(), grid);

        self.select_point(x + layout::MAIN_MAP.ulx, y + layout::MAIN_MAP.uly)
    }
    /// `select type NAME`: a player unit with this name — the UFN
    /// ([`crate::buildmenu::unit_name`]) or the variant's `Debug` name, case-insensitive.
    /// The newest matching one is taken.
    pub(crate) fn select_type(&mut self, name: &str) -> Result<Flow, String> {
        let team = self.app.player_team();
        let wanted = name.trim().to_ascii_lowercase();
        let id = self
            .app
            .state_ref()
            .unit_ids_in_order()
            .into_iter()
            .rfind(|id| {
                self.app.state_ref().unit(*id).is_some_and(|unit| {
                    unit.team == team
                        && (crate::buildmenu::unit_name(unit.unit_type).to_ascii_lowercase()
                            == wanted
                            || format!("{:?}", unit.unit_type).to_ascii_lowercase() == wanted)
                })
            })
            .ok_or_else(|| format!("select type {name}: у команды {team:?} нет такого юнита"))?;

        let grid = self
            .app
            .state_ref()
            .unit(id)
            .map(|unit| unit.grid)
            .ok_or_else(|| "select type: юнит исчез".to_string())?;

        self.app.viewport_mut().center_on_grid(grid.x, grid.y);

        let (x, y) = hud::tile_center(&self.app.map_viewport(), grid);

        self.select_point(x + layout::MAIN_MAP.ulx, y + layout::MAIN_MAP.uly)
    }
    pub(crate) fn require_selection(&mut self, what: &str) -> Result<Flow, String> {
        let team = self.app.player_team();
        let selected = self.app.hud().selected;

        match selected.and_then(|id| self.app.state_ref().unit(id)) {
            Some(unit) if unit.team == team => {
                self.detail = Some(format!(
                    "{:?} в ({}, {}), подвижный: {}",
                    unit.unit_type,
                    unit.grid.x,
                    unit.grid.y,
                    hud::unit_can_move(unit)
                ));
                Ok(Flow::Continue)
            }
            Some(unit) => Err(format!(
                "{what}: выделен чужой юнит команды {:?}",
                unit.team
            )),
            None => {
                let phase = self.app.local().map(|local| local.phase);
                let blocked = self.app.local_input_blocked();
                let frame = self
                    .app
                    .hud()
                    .mouse_position
                    .map(|(x, y)| format!("{x},{y}"))
                    .unwrap_or_default();
                Err(format!(
                    "{what}: в этой точке нет юнита команды {team:?} (выделение пустое; phase={phase:?} blocked={blocked} mouse={frame})"
                ))
            }
        }
    }
    pub(crate) fn path_steps(&self) -> usize {
        self.app
            .hud()
            .preview
            .as_ref()
            .map(|preview| preview.len())
            .unwrap_or(0)
    }
    pub(crate) fn selected_orders(
        &self,
    ) -> Option<(max_core::enums::UnitOrder, max_core::enums::UnitOrderState)> {
        let id = self.app.hud().selected?;

        self.app
            .state_ref()
            .unit(id)
            .map(|unit| (unit.orders, unit.state))
    }
}
