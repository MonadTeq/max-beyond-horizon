//! Scripted movement: move commands, paths, landing and launch.
//!
//! Split from `qa::unitops` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    /// `landing …`: landing point selection via frame clicks and `Enter`/`Esc`.
    pub(crate) fn landing(&mut self, action: LandingCommand) -> Result<Flow, String> {
        match action {
            LandingCommand::Click(x, y) => self.send(InputEvent::MouseClick(x, y)),
            LandingCommand::Grid(grid_x, grid_y) => {
                // Set the point deterministically without a click: in C++ a click on
                // a valid cell immediately confirms the choice, while the scenario needs
                // to take a frame with the cursor before confirmation.
                if let Screen::PreGame(flow) = &mut self.screen {
                    if let crate::pregame::PreGameStage::Landing(landing) = &mut flow.stage {
                        landing.cursor = max_core::geo::Point::new(grid_x, grid_y);
                        // The scripted grid move is the QA form of a map click:
                        // the site marker and proximity bands become visible, and
                        // the ring expansion starts from its first step.
                        landing.site_selected = true;
                        landing.start_ring_expansion();
                        landing.status.clear();
                    }
                }

                // The C++ cursor (`Cursor_RenderToBuffer`) gets into the frame: we place
                // it in the center of the selected cell, like a real mouse.
                self.ctx.mouse = Some(max_render::ui::Point::new(
                    crate::landing::LANDING_AREA.ulx
                        + i32::from(grid_x) * crate::landing::LANDING_CELL
                        + crate::landing::LANDING_CELL / 2,
                    crate::landing::LANDING_AREA.uly
                        + i32::from(grid_y) * crate::landing::LANDING_CELL
                        + crate::landing::LANDING_CELL / 2,
                ));

                Ok(Flow::Continue)
            }
            LandingCommand::Done => self.send(InputEvent::Key(Key::Enter)),
            LandingCommand::Cancel => self.send(InputEvent::Key(Key::Escape)),
        }
    }
    /// Builds the story screen of the current mission (`menu_draw_mission_story_screen`).
    ///
    /// The descriptor is the one the registry start kept; a mission loaded through
    /// the save/load path is looked up by its V70 header (`mission_category` +
    /// 1-based `mission_index`). `None` — no such story block.
    pub(crate) fn open_mission_story(
        &mut self,
        kind: StoryKind,
        seed: usize,
    ) -> Option<StoryScreen> {
        let descriptor = self.active_mission.clone().or_else(|| {
            let category = self.app.state_ref().mission_category();
            let index = usize::from(self.app.state_ref().mission_index()).checked_sub(1)?;
            self.ctx
                .missions
                .as_deref()?
                .missions(category)
                .get(index)
                .cloned()
        });

        StoryScreen::for_mission(
            descriptor.as_ref(),
            kind,
            seed,
            self.app.assets().map(|assets| &assets.max_res),
            &self.config.data_dir,
        )
    }
    /// Resumes the action kept aside when the story screen opened.
    pub(crate) fn finish_story(&mut self) {
        match self.story_next.take() {
            Some(StoryContinuation::EnterSession) => {
                self.screen = Screen::InSession {
                    request: SessionRequest {
                        game_id: "local".to_string(),
                        password: None,
                        endpoint: None,
                    },
                };
                self.ctx.status.clear();
            }
            Some(StoryContinuation::LeaveSession) | None => {
                self.screen = Screen::MainMenu;
                self.active_mission = None;
                // `menu.cpp:518-545`: the campaign wrap-up runs when the oracle
                // returns to the main menu, i.e. after the story screen.
                self.app.leave_local_game();
                self.ctx.preferences = self.app.preferences().clone();
                self.ctx.status = "Left the session".to_string();
            }
        }
    }
    pub(crate) fn move_point(&mut self, x: i32, y: i32, what: &str) -> Result<Flow, String> {
        let Some(id) = self.app.hud().selected else {
            return Err(format!("{what}: нет выделенного юнита (сначала select)"));
        };

        let before = self.selected_orders();

        // Oracle `game_manager.cpp:6685-6745`: LMB is the order button.
        self.send(InputEvent::MouseClick(x, y))?;

        if matches!(self.screen, Screen::InSession { .. }) && self.app.hud().selected != Some(id) {
            return Err(format!(
                "{what}: левый клик снял выделение вместо приказа ({})",
                self.last_log_line()
            ));
        }

        let after = self.selected_orders();
        let preview = self.app.hud().preview.is_some();

        if before == after && !preview {
            return Err(format!(
                "{what}: приказ не принят ({})",
                self.last_log_line()
            ));
        }

        self.detail = Some(format!(
            "шагов {}, {}",
            self.path_steps(),
            after.map(|o| format!("{:?}", o.0)).unwrap_or_default()
        ));
        Ok(Flow::Continue)
    }
    pub(crate) fn move_grid(&mut self, x: i16, y: i16) -> Result<Flow, String> {
        let target = Point::new(x, y);
        let (screen_x, screen_y) = hud::tile_center(&self.app.map_viewport(), target);
        let (frame_x, frame_y) = (
            screen_x + layout::MAIN_MAP.ulx,
            screen_y + layout::MAIN_MAP.uly,
        );

        if !layout::MAIN_MAP.contains(frame_x, frame_y) {
            return Err(format!(
                "move grid {x} {y}: клетка вне видимой области карты (клик ({frame_x}, {frame_y}))"
            ));
        }

        self.move_point(frame_x, frame_y, &format!("move grid {x} {y}"))
    }
    /// `hover grid X Y` — move the pointer over the center of a map cell
    /// **without** a click. The camera centers on the cell first, so the point is
    /// always inside the map area; the panels' cursor cell and the bottom
    /// description strip then read the pick under the pointer exactly as for a
    /// live mouse (`game_manager.cpp:4215-4235`).
    pub(crate) fn hover_grid(&mut self, x: i16, y: i16) -> Result<Flow, String> {
        let target = Point::new(x, y);

        self.app.viewport_mut().center_on_grid(target.x, target.y);

        let (screen_x, screen_y) = hud::tile_center(&self.app.map_viewport(), target);
        let (frame_x, frame_y) = (
            screen_x + layout::MAIN_MAP.ulx,
            screen_y + layout::MAIN_MAP.uly,
        );

        if !layout::MAIN_MAP.contains(frame_x, frame_y) {
            return Err(format!(
                "hover grid {x} {y}: клетка вне видимой области карты (курсор ({frame_x}, {frame_y}))"
            ));
        }

        self.send(InputEvent::MouseMove(frame_x, frame_y))?;

        let cursor = self.app.hud().panels.cursor_grid;
        self.detail = Some(format!("курсор над клеткой {cursor:?}"));

        Ok(Flow::Continue)
    }
    /// `hover center` — move the pointer to the center of the map viewport
    /// without a click. After a camera command (`select …`/`click enemy …`) the
    /// center cell is the centered unit, so the description strip picks it.
    pub(crate) fn hover_center(&mut self) -> Result<Flow, String> {
        let frame_x = layout::MAIN_MAP.ulx + layout::MAIN_MAP.width / 2;
        let frame_y = layout::MAIN_MAP.uly + layout::MAIN_MAP.height / 2;

        self.send(InputEvent::MouseMove(frame_x, frame_y))?;

        let cursor = self.app.hud().panels.cursor_grid;
        self.detail = Some(format!("курсор в центре, клетка {cursor:?}"));

        Ok(Flow::Continue)
    }
    /// Order to an adjacent free cell (like a player with the mouse).
    ///
    /// Iterates the neighbors of the selected unit in a deterministic order and
    /// keeps the first one that accepted the order: this way the script does not depend on
    /// the exact coordinates of the starting position on the map.
    pub(crate) fn move_near(&mut self) -> Result<Flow, String> {
        let Some(id) = self.app.hud().selected else {
            return Err("move near: нет выделенного юнита (сначала select)".to_string());
        };

        let grid = self
            .app
            .state_ref()
            .unit(id)
            .map(|unit| unit.grid)
            .ok_or_else(|| "move near: выделенный юнит исчез".to_string())?;

        self.app.viewport_mut().center_on_grid(grid.x, grid.y);

        let mut rejections = Vec::new();

        for (dx, dy) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
        ] {
            let target = Point::new(grid.x + dx, grid.y + dy);

            if target.x < 0
                || target.y < 0
                || target.x >= max_core::geo::MAP_WIDTH
                || target.y >= max_core::geo::MAP_HEIGHT
            {
                continue;
            }
            if !self.app.state_ref().units_at(target).is_empty() {
                rejections.push(format!("({}, {}): занято", target.x, target.y));
                continue;
            }

            let before = self.selected_orders();
            let (x, y) = hud::tile_center(&self.app.map_viewport(), target);

            // Oracle `game_manager.cpp:6685-6745`: the order button is LMB.
            self.send(InputEvent::MouseClick(
                x + layout::MAIN_MAP.ulx,
                y + layout::MAIN_MAP.uly,
            ))?;

            let after = self.selected_orders();

            if before != after || self.app.hud().preview.is_some() {
                self.detail = Some(format!(
                    "приказ в ({}, {}), шагов {}",
                    target.x,
                    target.y,
                    self.path_steps()
                ));
                return Ok(Flow::Continue);
            }

            rejections.push(format!(
                "({}, {}): {}",
                target.x,
                target.y,
                self.last_log_line()
            ));
        }

        Err(format!(
            "move near: свободной соседней клетки, принявшей приказ, нет ({})",
            rejections.join("; ")
        ))
    }
    /// `move near refused` — a left click on a free adjacent cell that
    /// **must not** give an order: C++ `GameManager_GetBuilderUnitCursor`
    /// (`game_manager.cpp:5927-5931`) for a builder in `BUILD_IN_PROGRESS`
    /// returns `CURSOR_UNIT_NO_GO`, and the input creates no order.
    pub(crate) fn move_near_refused(&mut self) -> Result<Flow, String> {
        let Some(id) = self.app.hud().selected else {
            return Err("move near refused: нет выделенного юнита (сначала select)".to_string());
        };

        let grid = self
            .app
            .state_ref()
            .unit(id)
            .map(|unit| unit.grid)
            .ok_or_else(|| "move near refused: выделенный юнит исчез".to_string())?;

        self.app.viewport_mut().center_on_grid(grid.x, grid.y);

        let mut rejections = Vec::new();

        for (dx, dy) in [
            (1, 0),
            (-1, 0),
            (0, 1),
            (0, -1),
            (1, 1),
            (-1, -1),
            (1, -1),
            (-1, 1),
        ] {
            let target = Point::new(grid.x + dx, grid.y + dy);

            if target.x < 0
                || target.y < 0
                || target.x >= max_core::geo::MAP_WIDTH
                || target.y >= max_core::geo::MAP_HEIGHT
            {
                continue;
            }
            if !self.app.state_ref().units_at(target).is_empty() {
                rejections.push(format!("({}, {}): занято", target.x, target.y));
                continue;
            }

            let before = self.selected_orders();
            let (x, y) = hud::tile_center(&self.app.map_viewport(), target);

            // Oracle `game_manager.cpp:6685-6745`: the order button is LMB.
            self.send(InputEvent::MouseClick(
                x + layout::MAIN_MAP.ulx,
                y + layout::MAIN_MAP.uly,
            ))?;

            let after = self.selected_orders();

            if before != after || self.app.hud().preview.is_some() {
                return Err(format!(
                    "move near refused: клик по ({}, {}) дал приказ {after:?}, ожидался UNIT_NO_GO",
                    target.x, target.y
                ));
            }

            if self.last_log_line().contains("Cannot move while building") {
                self.detail = Some(format!(
                    "отказ в ({}, {}): {}",
                    target.x,
                    target.y,
                    self.last_log_line()
                ));
                return Ok(Flow::Continue);
            }

            rejections.push(format!(
                "({}, {}): {}",
                target.x,
                target.y,
                self.last_log_line()
            ));
        }

        Err(format!(
            "move near refused: нет свободной соседней клетки с UNIT_NO_GO ({})",
            rejections.join("; ")
        ))
    }
    /// `launch near` / `launch grid X Y` — bringing a ready unit out of a factory.
    ///
    /// Player: the ready unit is selected (`Popup_InitFactories` → `PlaceNewUnit`
    /// selects it on a repeated click on the factory), then a left click on the cell
    /// next to the factory — `CURSOR_ACTIVATE` → the `ORDER_ACTIVATE` order **to the factory**
    /// (`game_manager.cpp:6918-6926`). Check: the container received `Activate`
    /// (or the unit has already been launched).
    pub(crate) fn launch(&mut self, action: LaunchCommand) -> Result<Flow, String> {
        let Some(id) = self.app.hud().selected else {
            return Err("launch: нет выделенного юнита (сначала select)".to_string());
        };
        let Some(selected) = self.app.state_ref().unit(id).cloned() else {
            return Err("launch: выделенный юнит исчез".to_string());
        };

        // The container and the ready unit: either the factory is selected (`ORDER_BUILD`+`UNIT_READY`),
        // or the unit itself "in the hold" (`ORDER_IDLE` with a parent).
        let (container_id, client_id) = if selected.orders == max_core::enums::UnitOrder::Idle {
            let parent = selected
                .parent_unit
                .ok_or_else(|| "launch: у выделенного юнита нет контейнера".to_string())?;

            (parent, id)
        } else {
            let client = selected
                .parent_unit
                .ok_or_else(|| "launch: выделенный юнит не ждёт вывода".to_string())?;

            (id, client)
        };

        let Some(container) = self.app.state_ref().unit(container_id).cloned() else {
            return Err("launch: контейнер исчез".to_string());
        };
        let Some(client) = self.app.state_ref().unit(client_id).cloned() else {
            return Err("launch: готовый юнит исчез".to_string());
        };

        let target = match action {
            LaunchCommand::Grid(x, y) => Point::new(x, y),
            LaunchCommand::Near => self
                .app
                .state_ref()
                .factory_exit_cell(&container, &client)
                .ok_or_else(|| {
                    format!(
                        "launch near: рядом с {:?} в ({}, {}) нет проходимой клетки",
                        container.unit_type, container.grid.x, container.grid.y
                    )
                })?,
        };

        self.app
            .viewport_mut()
            .center_on_grid(container.grid.x, container.grid.y);

        let (x, y) = hud::tile_center(&self.app.map_viewport(), target);
        let (frame_x, frame_y) = (x + layout::MAIN_MAP.ulx, y + layout::MAIN_MAP.uly);

        if !layout::MAIN_MAP.contains(frame_x, frame_y) {
            return Err(format!(
                "launch: клетка ({}, {}) вне видимой области карты",
                target.x, target.y
            ));
        }

        // `CURSOR_ACTIVATE` is the LMB order (`game_manager.cpp:6918-6926`).
        self.send(InputEvent::MouseClick(frame_x, frame_y))?;

        // The order is applied locally immediately (`apply_pending_orders`): the container
        // must be in `ORDER_ACTIVATE`/`EXECUTING_ORDER`.
        let container_now = self.app.state_ref().unit(container_id);
        let activated = container_now.is_some_and(|unit| {
            unit.orders == max_core::enums::UnitOrder::Activate
                || unit.parent_unit.is_none()
                || unit.storage == 0
        });

        if !activated {
            return Err(format!(
                "launch: приказ не принят — {:?} остался в {:?}/{:?} ({})",
                container.unit_type,
                container_now.map(|unit| unit.orders),
                container_now.map(|unit| unit.state),
                self.last_log_line()
            ));
        }

        self.detail = Some(format!(
            "вывод {:?} из {:?} в ({}, {})",
            client.unit_type, container.unit_type, target.x, target.y
        ));

        Ok(Flow::Continue)
    }
    pub(crate) fn end_turn(&mut self) -> Result<Flow, String> {
        if !self.app.local_active() {
            return Err("end_turn: локальная партия не идёт".to_string());
        }

        let state = self.local_state_tuple();

        if !matches!(state.1, Some(LocalPhase::PlayerTurn)) || state.2.is_some() {
            return Err(format!(
                "end_turn: сейчас не ход человека (phase={}, notice={})",
                self.phase_label(),
                self.notice_label()
            ));
        }

        let rect = layout::END_TURN_BUTTON;
        self.send(InputEvent::MouseClick(
            rect.ulx + rect.width / 2,
            rect.uly + rect.height / 2,
        ))?;

        let closed = self.local_state_tuple();

        if closed == state {
            // The click was refused: a complex of the team has a negative balance, so
            // `GameManager_RefreshOrders` interrupted the close
            // (`game_manager.cpp:854-856`). The optimizer has already stopped the
            // factories / switched the producers on and composed the WARN; the player
            // reallocates and presses End Turn again — the repeat close passes through
            // the adjusted balance (the documented cycle of the owner's bug item 1).
            self.detail = Some("end_turn: shortage — repeat after the adjustments".to_string());
            self.send(InputEvent::MouseClick(
                rect.ulx + rect.width / 2,
                rect.uly + rect.height / 2,
            ))?;

            if self.local_state_tuple() == state {
                return Err("end_turn: кнопка End Turn не закрыла ход".to_string());
            }
        }

        let before = self.frames;
        self.wait(self.config.frame_limit)?;
        self.last_end_turn_frames = (self.frames - before) as u32;

        // Hang diagnostics: an AI turn that ran longer than usual
        // (121 `AiPlayer::CheckEndTurn` ticks + turns) prints the state.
        if self.frames - before > 2_000 {
            eprintln!(
                "qa_run: WARN end_turn занял {} кадров (turn={}, phase={:?}, counters={:?})",
                self.frames - before,
                self.app.state_ref().turn_counter(),
                self.app.local().map(|local| local.phase),
                (0..4)
                    .map(|team| self.app.state_ref().ai().players[team].end_turn_retry_counter)
                    .collect::<Vec<_>>()
            );
            for id in self.app.state_ref().unit_ids_in_order() {
                let Some(unit) = self.app.state_ref().unit(id) else {
                    continue;
                };
                if matches!(
                    unit.orders,
                    max_core::enums::UnitOrder::Await | max_core::enums::UnitOrder::Idle
                ) {
                    continue;
                }
                eprintln!(
                    "  unit {:?} team={:?} {:?}/{:?} @({}, {}) hits={} parent={:?}",
                    unit.unit_type,
                    unit.team,
                    unit.orders,
                    unit.state,
                    unit.grid.x,
                    unit.grid.y,
                    unit.hits,
                    unit.parent_unit.map(|p| p.0)
                );
            }
        }

        self.detail = Some(format!(
            "ход {} · {} кадров",
            self.app.state_ref().turn_counter(),
            self.frames - before
        ));
        Ok(Flow::Continue)
    }
}
