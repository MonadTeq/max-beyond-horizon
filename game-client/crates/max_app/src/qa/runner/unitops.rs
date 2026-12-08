//! Scripted unit operations: menus, build, move, launch and end turn.
//!
//! Split from `qa::runner` under HR-2.2; behaviour-neutral.

use super::*;

// The `qa::unitops` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::qa::unitops::*` paths are unchanged.
mod menu;

// Re-exports of the moved items keep the crate paths unchanged.

// The `qa::unitops` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::qa::unitops::*` paths are unchanged.
mod camera;
mod movement;
mod selection;

// Re-exports of the moved items keep the crate paths unchanged.

impl QaRunner {
    /// `transfer …` — the X-FER window (C++ `TransferMenu`): the bar value,
    /// the `±1` buttons, `Done` (Enter → 08/P3 `ORDER_TRANSFER`) and `Esc`.
    pub(crate) fn transfer(&mut self, action: TransferCommand) -> Result<Flow, String> {
        if self.app.transfer_menu().is_none() {
            return Err("transfer: окно X-FER не открыто".to_string());
        }

        match action {
            TransferCommand::Amount(value) => {
                self.app.transfer_set_amount(value);
                let actual = self
                    .app
                    .transfer_menu()
                    .map(|menu| menu.amount)
                    .unwrap_or(0);
                self.detail = Some(format!("amount={actual}"));
                Ok(Flow::Continue)
            }
            TransferCommand::Right => {
                let changed = self.app.transfer_adjust(true);
                let actual = self
                    .app
                    .transfer_menu()
                    .map(|menu| menu.amount)
                    .unwrap_or(0);
                self.detail = Some(format!("+1 -> {actual} (изменение: {changed})"));
                Ok(Flow::Continue)
            }
            TransferCommand::Left => {
                let changed = self.app.transfer_adjust(false);
                let actual = self
                    .app
                    .transfer_menu()
                    .map(|menu| menu.amount)
                    .unwrap_or(0);
                self.detail = Some(format!("-1 -> {actual} (изменение: {changed})"));
                Ok(Flow::Continue)
            }
            TransferCommand::Done => {
                let amount = self
                    .app
                    .transfer_menu()
                    .map(|menu| menu.amount)
                    .unwrap_or(0);
                self.detail = Some(format!("Done: {amount}"));
                // Through input — the same path as the player's Enter (and offline the
                // order is applied immediately).
                self.send(InputEvent::Key(Key::Enter))
            }
            TransferCommand::Cancel => {
                self.detail = Some("Cancel".to_string());
                self.send(InputEvent::Key(Key::Escape))
            }
            TransferCommand::Help => {
                self.detail = Some("Help".to_string());
                self.send(InputEvent::Key(Key::Char('?')))
            }
        }
    }
    /// `build …`: the `BuildMenu` screen (P2) — the same actions as for the player
    /// (the `B` key, clicks on list rows, the Build/Delete/Done buttons).
    pub(crate) fn build(&mut self, action: BuildCommand) -> Result<Flow, String> {
        let app = &mut self.app;

        let detail = match action {
            BuildCommand::Open => {
                if !app.open_build_menu() {
                    return Err(
                        "build open: выделенный юнит не строитель (нужен CONSTRCT/ENGINEER/завод)"
                            .to_string(),
                    );
                }
                "меню открыто".to_string()
            }
            BuildCommand::Select(index) => {
                let Some(menu) = app.build_menu() else {
                    return Err("build select: меню не открыто".to_string());
                };

                if index as usize >= menu.unit_types.len() {
                    return Err(format!(
                        "build select {index}: в списке {} типов",
                        menu.unit_types.len()
                    ));
                }

                let name = crate::buildmenu::unit_name(menu.unit_types[index as usize]).to_string();
                app.build_menu_select(index as usize);
                format!("выбран {name}")
            }
            BuildCommand::Add => {
                if app.build_menu().is_none() {
                    return Err("build add: меню не открыто".to_string());
                }

                if !app.build_menu_add() {
                    return Err("build add: тип не добавлен в очередь".to_string());
                }

                format!("очередь: {}", app.build_menu_queue().len())
            }
            BuildCommand::Delete => {
                if !app.build_menu_delete() {
                    return Err("build delete: очередь пуста".to_string());
                }

                format!("очередь: {}", app.build_menu_queue().len())
            }
            BuildCommand::Rate(rate) => {
                if !app.build_menu_set_rate(rate) {
                    let status = app
                        .build_menu()
                        .map(|menu| menu.status.clone())
                        .unwrap_or_default();
                    return Err(format!("build rate {rate}: {status}"));
                }

                format!("{rate}x")
            }
            BuildCommand::Repeat => {
                if !app.build_menu_toggle_repeat() {
                    return Err("build repeat: повтор только у завода".to_string());
                }

                "repeat переключён".to_string()
            }
            BuildCommand::Step(delta) => {
                for _ in 0..delta.unsigned_abs() {
                    app.build_menu_step(delta > 0);
                }

                format!("шаг {delta}")
            }
            BuildCommand::QueueStep(delta) => {
                for _ in 0..delta.unsigned_abs() {
                    app.build_menu_queue_step(delta > 0);
                }

                format!("очередь, шаг {delta}")
            }
            BuildCommand::Done => {
                if app.build_menu().is_none() {
                    return Err("build done: меню не открыто".to_string());
                }

                let line = app.commit_build_menu(crate::SessionChannel::Local);

                if app.build_menu().is_some() {
                    return Err(format!(
                        "build done: заказ не принят ({})",
                        line.unwrap_or_default()
                    ));
                }

                line.unwrap_or_else(|| "заказ принят".to_string())
            }
            BuildCommand::Path => {
                if app.build_menu().is_none() {
                    return Err("build path: меню не открыто".to_string());
                }

                let line = app.commit_build_menu_path(crate::SessionChannel::Local);

                if app.build_menu().is_some() {
                    return Err(format!(
                        "build path: заказ не принят ({})",
                        line.unwrap_or_default()
                    ));
                }

                line.unwrap_or_else(|| "площадка выбрана".to_string())
            }
            BuildCommand::Cancel => {
                if app.build_menu().is_none() && app.build_site().is_none() {
                    return Err("build cancel: меню не открыто".to_string());
                }

                if app.build_menu().is_some() {
                    app.close_build_menu();
                    "меню закрыто".to_string()
                } else {
                    app.cancel_build_site(crate::SessionChannel::Local)
                        .unwrap_or_else(|| "выбор места отменён".to_string())
                }
            }
            BuildCommand::Place(x, y) => {
                return self.build_place(Some(Point::new(x, y)));
            }
            BuildCommand::PlaceNear => {
                return self.build_place(None);
            }
            BuildCommand::Cursor(x, y) => {
                return self.build_cursor(Point::new(x, y));
            }
        };

        self.detail = Some(detail);

        Ok(Flow::Continue)
    }
    /// `build cursor X Y` — hover the mouse over a cell without a click: the tape ghost
    /// moves (`GameManager_GetBuilderUnitCursor`); the builder is already frozen by the
    /// `SELECT_SITE` order issued in `build done`, and the site is not placed yet.
    pub(crate) fn build_cursor(&mut self, grid: Point) -> Result<Flow, String> {
        if self.app.build_site().is_none() {
            return Err("build cursor: режим выбора места не открыт".to_string());
        }

        self.app.viewport_mut().center_on_grid(grid.x, grid.y);

        let (screen_x, screen_y) = hud::tile_center(&self.app.map_viewport(), grid);
        let (frame_x, frame_y) = (
            screen_x + layout::MAIN_MAP.ulx,
            screen_y + layout::MAIN_MAP.uly,
        );

        if !layout::MAIN_MAP.contains(frame_x, frame_y) {
            return Err(format!(
                "build cursor {},{}: клетка вне видимой области карты",
                grid.x, grid.y
            ));
        }

        self.send(InputEvent::MouseMove(frame_x, frame_y))?;

        let (anchor, valid) = self
            .app
            .build_site()
            .map(|site| (site.anchor, site.valid(self.app.state_ref())))
            .ok_or_else(|| "build cursor: режим закрылся".to_string())?;

        self.detail = Some(format!(
            "призрак ({}, {}), {}",
            anchor.x,
            anchor.y,
            if valid {
                "валидно"
            } else {
                "невалидно"
            }
        ));

        Ok(Flow::Continue)
    }
    /// `build place X Y|near` — confirmation of the build site with a left click on
    /// the map (C++ `GameManager_PathBuild`).
    ///
    /// The click goes the same way as for the player: the camera is aimed at the cell, then
    /// `MouseClick` into its center, so both the click hitting the cell and
    /// the whole input path are checked.
    pub(crate) fn build_place(&mut self, target: Option<Point>) -> Result<Flow, String> {
        let app = &mut self.app;

        let Some(site) = app.build_site() else {
            return Err(
                "build place: режим выбора места не открыт (здание у мобильного строителя: build done)"
                    .to_string(),
            );
        };
        let builder = site.builder;

        let target = match target {
            Some(target) => target,
            None => app
                .state_ref()
                .unit(builder)
                .map(|unit| unit.grid)
                .ok_or_else(|| "build place near: строитель исчез".to_string())?,
        };

        app.viewport_mut().center_on_grid(target.x, target.y);

        let (screen_x, screen_y) = hud::tile_center(&app.map_viewport(), target);
        let (frame_x, frame_y) = (
            screen_x + layout::MAIN_MAP.ulx,
            screen_y + layout::MAIN_MAP.uly,
        );

        if !layout::MAIN_MAP.contains(frame_x, frame_y) {
            return Err(format!(
                "build place {},{}: клетка вне видимой области карты",
                target.x, target.y
            ));
        }

        self.send(InputEvent::MouseClick(frame_x, frame_y))?;

        if self.app.build_site().is_some() {
            return Err(format!(
                "build place {},{}: клик не подтвердил площадку",
                target.x, target.y
            ));
        }

        let tape = self
            .app
            .state_ref()
            .unit_ids_in_order()
            .into_iter()
            .filter_map(|id| self.app.state_ref().unit(id))
            .filter(|unit| {
                unit.team == self.app.state_ref().player_team()
                    && matches!(
                        unit.unit_type,
                        max_core::enums::UnitType::LargeTape | max_core::enums::UnitType::SmallTape
                    )
                    && unit.parent_unit == Some(builder)
            })
            .map(|unit| unit.grid)
            .next();

        self.detail = Some(match tape {
            Some(site) => format!("площадка ({}, {})", site.x, site.y),
            None => "площадка ещё не поставлена (тик симуляции?)".to_string(),
        });

        Ok(Flow::Continue)
    }
    /// `upgrade …`: the purchasable upgrades screen (P6).
    pub(crate) fn upgrade(&mut self, action: UpgradeCommand) -> Result<Flow, String> {
        let app = &mut self.app;

        let detail = match action {
            UpgradeCommand::Open => {
                if !app.open_upgrade_menu() {
                    return Err(
                        "upgrade open: нужен выделенный юнит своей команды (select type …)"
                            .to_string(),
                    );
                }
                let count = app
                    .upgrade_menu()
                    .map(|menu| menu.unit_types.len())
                    .unwrap_or(0);
                format!("меню открыто, типов {count}")
            }
            UpgradeCommand::Select(index) => {
                let Some(menu) = app.upgrade_menu() else {
                    return Err("upgrade select: меню не открыто".to_string());
                };
                if index as usize >= menu.unit_types.len() {
                    return Err(format!(
                        "upgrade select {index}: в списке {} типов",
                        menu.unit_types.len()
                    ));
                }
                let name = menu
                    .unit_types
                    .get(index as usize)
                    .copied()
                    .map(crate::buildmenu::unit_name)
                    .unwrap_or("unit");
                app.upgrade_menu_select(index as usize);
                format!("выбран {name}")
            }
            UpgradeCommand::Adjust { row, increase } => {
                if app.upgrade_menu().is_none() {
                    return Err("upgrade row: меню не открыто".to_string());
                }
                if !app.upgrade_menu_adjust(row as usize, increase) {
                    return Err(format!("upgrade row {row}: изменение невозможно"));
                }
                format!("строка {row} {}", if increase { "up" } else { "down" })
            }
            UpgradeCommand::Done => {
                if app.upgrade_menu().is_none() {
                    return Err("upgrade done: меню не открыто".to_string());
                }
                app.commit_upgrade_menu(crate::SessionChannel::Local)
                    .unwrap_or_else(|| "изменения зафиксированы".to_string())
            }
            UpgradeCommand::Cancel => {
                if app.upgrade_menu().is_none() {
                    return Err("upgrade cancel: меню не открыто".to_string());
                }
                app.close_upgrade_menu();
                "меню закрыто".to_string()
            }
        };

        self.detail = Some(detail);

        Ok(Flow::Continue)
    }
    /// `research …`: the research screen (P7, `ResearchMenu`).
    pub(crate) fn research(&mut self, action: ResearchCommand) -> Result<Flow, String> {
        let app = &mut self.app;

        let detail = match action {
            ResearchCommand::Open => {
                if !app.open_research_menu() {
                    return Err(
                        "research open: нужен выделенный включённый Research Centre своей команды (select type …, key O)"
                            .to_string(),
                    );
                }
                let (centers, free) = app
                    .research_menu()
                    .map(|menu| (menu.active_centers, menu.free_capacity))
                    .unwrap_or((0, 0));
                format!("меню открыто, центров {centers}, свободно {free}")
            }
            ResearchCommand::Select(index) => {
                let Some(_menu) = app.research_menu() else {
                    return Err("research select: меню не открыто".to_string());
                };
                if index as usize >= max_core::enums::RESEARCH_TOPIC_COUNT {
                    return Err(format!(
                        "research select {index}: тем всего {}",
                        max_core::enums::RESEARCH_TOPIC_COUNT
                    ));
                }
                app.research_menu_select(index as usize);
                format!(
                    "выбрана тема {}",
                    crate::researchmenu::TOPIC_LABELS[index as usize]
                )
            }
            ResearchCommand::Row { row, increase } => {
                if app.research_menu().is_none() {
                    return Err("research row: меню не открыто".to_string());
                }
                if row as usize >= max_core::enums::RESEARCH_TOPIC_COUNT {
                    return Err(format!(
                        "research row {row}: тем всего {}",
                        max_core::enums::RESEARCH_TOPIC_COUNT
                    ));
                }
                if !app.research_menu_adjust(row as usize, increase) {
                    return Err(format!(
                        "research row {row}: {} центров (свободно {}) — изменение невозможно",
                        app.research_menu()
                            .map(|menu| menu.value(row as usize))
                            .unwrap_or(0),
                        app.research_menu()
                            .map(|menu| menu.free_capacity)
                            .unwrap_or(0)
                    ));
                }
                let menu = app.research_menu().expect("menu");
                format!(
                    "{}: {} центров, свободно {}",
                    crate::researchmenu::TOPIC_LABELS[row as usize],
                    menu.value(row as usize),
                    menu.free_capacity
                )
            }
            ResearchCommand::Done => {
                if app.research_menu().is_none() {
                    return Err("research done: меню не открыто".to_string());
                }
                // QA drives an offline (demo/local) match: the packet-09 command is
                // flushed immediately, like `upgrade done`.
                app.commit_research_menu(crate::SessionChannel::Local)
                    .unwrap_or_else(|| "распределение применено".to_string())
            }
            ResearchCommand::Cancel => {
                if app.research_menu().is_none() {
                    return Err("research cancel: меню не открыто".to_string());
                }
                app.close_research_menu();
                "меню закрыто без изменений".to_string()
            }
        };

        self.detail = Some(detail);

        Ok(Flow::Continue)
    }
    pub(crate) fn mobilize(&mut self, action: MobilizeAction) -> Result<Flow, String> {
        match action {
            MobilizeAction::Buy => self.send(InputEvent::MouseClick(
                BUY_BUTTON.ulx + BUY_BUTTON.width / 2,
                BUY_BUTTON.uly + BUY_BUTTON.height / 2,
            )),
            MobilizeAction::BuyIndex(index) => {
                let index = index as usize;

                if index >= PURCHASE_UNITS.len() {
                    return Err(format!(
                        "mobilize buy {index}: в списке {} юнитов",
                        PURCHASE_UNITS.len()
                    ));
                }

                // A repeated click on the selected row in C++ — `BuyUnit`, so
                // if the row is already selected, we press `Buy` at once (otherwise we would buy
                // twice).
                if !self.type_row_selected(index) {
                    self.click_type_row(index)?;
                }

                self.send(InputEvent::MouseClick(
                    BUY_BUTTON.ulx + BUY_BUTTON.width / 2,
                    BUY_BUTTON.uly + BUY_BUTTON.height / 2,
                ))
            }
            MobilizeAction::Delete => self.send(InputEvent::MouseClick(
                DELETE_BUTTON.ulx + DELETE_BUTTON.width / 2,
                DELETE_BUTTON.uly + DELETE_BUTTON.height / 2,
            )),
            MobilizeAction::Step(delta) => {
                let key = if delta < 0 { Key::Up } else { Key::Down };

                for _ in 0..delta.unsigned_abs() {
                    self.send(InputEvent::Key(key))?;
                }

                Ok(Flow::Continue)
            }
            MobilizeAction::Mode(buy) => {
                let current = self
                    .mobilization()
                    .map(|m| m.mode == crate::mobilize::CargoMode::Buy);

                if current == Some(buy) {
                    return Ok(Flow::Continue);
                }

                self.send(InputEvent::MouseClick(
                    TOGGLE_BUTTON.ulx + TOGGLE_BUTTON.width / 2,
                    TOGGLE_BUTTON.uly + TOGGLE_BUTTON.height / 2,
                ))
            }
            MobilizeAction::Filter(name) => {
                let filter = match name {
                    script::FilterName::Ground => UpgradeFilter::Ground,
                    script::FilterName::Air => UpgradeFilter::Air,
                    script::FilterName::Sea => UpgradeFilter::Sea,
                    script::FilterName::Building => UpgradeFilter::Building,
                    script::FilterName::Combat => UpgradeFilter::Combat,
                };
                let rect = filter.rect();

                self.send(InputEvent::MouseClick(
                    rect.ulx + rect.width / 2,
                    rect.uly + rect.height / 2,
                ))
            }
            MobilizeAction::Select(index) => {
                if self.type_row_selected(index as usize) {
                    Ok(Flow::Continue)
                } else {
                    self.click_type_row(index as usize)
                }
            }
            MobilizeAction::Loadout(index) => {
                if self.loadout_row_selected(index as usize) {
                    Ok(Flow::Continue)
                } else {
                    self.click_loadout_row(index as usize)
                }
            }
            MobilizeAction::Adjust { row, increase } => {
                let point = self
                    .mobilization()
                    .and_then(|mobilization| mobilization.control_arrows(row as usize))
                    .ok_or_else(|| format!("mobilize row {row}: нет такой строки апгрейда"))?;
                let rect = if increase { point.1 } else { point.0 };

                self.send(InputEvent::MouseClick(
                    rect.ulx + rect.width / 2,
                    rect.uly + rect.height / 2,
                ))
            }
            MobilizeAction::Cargo(value) => {
                let mobilization = self
                    .mobilization()
                    .ok_or_else(|| "mobilize cargo: экрана мобилизации нет".to_string())?;
                let capacity = mobilization.cargo_capacity();
                if capacity <= 0 {
                    return Err("mobilize cargo: у выбранного юнита нет ёмкости".to_string());
                }
                let value = value as i32;
                let mut point = None;
                for y in CARGO_BAR.uly..CARGO_BAR.lry() {
                    let from_bottom = CARGO_BAR.lry() - y;
                    let slider = (CARGO_BAR.height / 2 + capacity * from_bottom) / CARGO_BAR.height;
                    if slider == value {
                        point = Some(y);
                        break;
                    }
                }
                let y = point.ok_or_else(|| {
                    format!("mobilize cargo {value}: значение вне диапазона слайдера")
                })?;

                self.send(InputEvent::MouseClick(CARGO_BAR.ulx + 2, y))
            }
            MobilizeAction::Done => self.send(InputEvent::MouseClick(
                MOBILIZE_DONE.ulx + MOBILIZE_DONE.width / 2,
                MOBILIZE_DONE.uly + MOBILIZE_DONE.height / 2,
            )),
            MobilizeAction::Cancel => self.send(InputEvent::MouseClick(
                MOBILIZE_CANCEL.ulx + MOBILIZE_CANCEL.width / 2,
                MOBILIZE_CANCEL.uly + MOBILIZE_CANCEL.height / 2,
            )),
        }
    }
    /// Click on row `index` of the type list (taking scrolling into account: if the row is not
    /// visible, the script presses the list arrows, like the player).
    pub(crate) fn click_type_row(&mut self, index: usize) -> Result<Flow, String> {
        let mut guard = 0;
        loop {
            let page = self
                .mobilization()
                .ok_or_else(|| "mobilize: экрана мобилизации нет".to_string())?
                .type_page;
            let rows = crate::mobilize::AVAILABLE_ROWS;

            if index < page {
                self.send(InputEvent::MouseClick(
                    crate::mobilize::LIST_UP.ulx + 4,
                    crate::mobilize::LIST_UP.uly + 4,
                ))?;
            } else if index >= page + rows {
                self.send(InputEvent::MouseClick(
                    crate::mobilize::LIST_DOWN.ulx + 4,
                    crate::mobilize::LIST_DOWN.uly + 4,
                ))?;
            } else {
                let row = index - page;
                return self.send(InputEvent::MouseClick(
                    AVAILABLE_AREA.ulx + 4,
                    AVAILABLE_AREA.uly + LIST_ROW * row as i32 + 4,
                ));
            }

            guard += 1;
            if guard > 64 {
                return Err(format!("mobilize select {index}: список не прокрутился"));
            }
        }
    }
    /// Click on row `index` of the "Purchased" list.
    pub(crate) fn click_loadout_row(&mut self, index: usize) -> Result<Flow, String> {
        let mut guard = 0;
        loop {
            let page = self
                .mobilization()
                .ok_or_else(|| "mobilize: экрана мобилизации нет".to_string())?
                .loadout_page;
            let rows = crate::mobilize::PURCHASED_ROWS;

            if index < page {
                self.send(InputEvent::MouseClick(
                    crate::mobilize::PURCHASE_UP.ulx + 4,
                    crate::mobilize::PURCHASE_UP.uly + 4,
                ))?;
            } else if index >= page + rows {
                self.send(InputEvent::MouseClick(
                    crate::mobilize::PURCHASE_DOWN.ulx + 4,
                    crate::mobilize::PURCHASE_DOWN.uly + 4,
                ))?;
            } else {
                let row = index - page;
                return self.send(InputEvent::MouseClick(
                    PURCHASED_AREA.ulx + 4,
                    PURCHASED_AREA.uly + LIST_ROW * row as i32 + 4,
                ));
            }

            guard += 1;
            if guard > 64 {
                return Err(format!("mobilize loadout {index}: список не прокрутился"));
            }
        }
    }
    /// Whether row `index` of the type list is selected and matches the info panel.
    pub(crate) fn type_row_selected(&self, index: usize) -> bool {
        self.mobilization().is_some_and(|mobilization| {
            mobilization.type_selected == index
                && mobilization.info == mobilization.types.get(index).copied()
        })
    }
    /// Whether row `index` of the "Purchased" list is selected.
    pub(crate) fn loadout_row_selected(&self, index: usize) -> bool {
        self.mobilization().is_some_and(|mobilization| {
            mobilization.loadout_selected == index
                && mobilization.info
                    == mobilization
                        .loadout_row(index)
                        .map(|supply| supply.unit_type)
        })
    }
}
