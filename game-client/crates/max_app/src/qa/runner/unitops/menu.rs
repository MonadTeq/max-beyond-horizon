//! The unit-menu command of the QA script.
//!
//! Split from `qa::unitops` under HR-2.2; behaviour-neutral.

use super::*;

impl QaRunner {
    /// `unit-menu …` — the command menu of the selected unit (C++
    /// `GameManager_PopupButtons`): opening through the menu API, choosing an item
    /// by clicking its button or a hotkey, closing with `Esc`.
    ///
    /// The map double click is no longer the trigger for the popup: for a
    /// builder/factory, a repair shop or a mine it opens the type's screen
    /// directly (`App::open_double_click_menu`, QoL 2026-12-11), so the QA
    /// command calls [`crate::App::open_unit_menu`] — the same items the oracle
    /// builds in `GameManager_InitPopupButtons`.
    pub(crate) fn unit_menu(&mut self, action: UnitMenuCommand) -> Result<Flow, String> {
        match action {
            UnitMenuCommand::Open => {
                let Some(id) = self.app.hud().selected else {
                    return Err("unit-menu open: сначала выделите своего юнита".to_string());
                };
                let grid = self
                    .app
                    .state_ref()
                    .unit(id)
                    .map(|unit| unit.grid)
                    .ok_or_else(|| "unit-menu open: юнит исчез".to_string())?;

                self.app.viewport_mut().center_on_grid(grid.x, grid.y);
                self.app.open_unit_menu();
                let Some(menu) = self.app.unit_menu() else {
                    // `UnitsManager_Popup_InitFactories` (`units_manager.cpp:869-872`):
                    // for a factory in `ORDER_STATE_UNIT_READY` the menu does not open —
                    // `Popup_PlaceNewUnit` selects the ready unit, and the next
                    // click on the adjacent cell brings it out (`ORDER_ACTIVATE`).
                    let now_selected = self.app.hud().selected;
                    let released = now_selected != Some(id)
                        && self.app.state_ref().unit(id).is_some_and(|unit| {
                            unit.orders == max_core::enums::UnitOrder::Build
                                && unit.state == max_core::enums::UnitOrderState::UnitReady
                        })
                        && now_selected
                            .and_then(|client| self.app.state_ref().unit(client))
                            .is_some_and(|client| client.parent_unit == Some(id));

                    if released {
                        let client = now_selected
                            .and_then(|client| self.app.state_ref().unit(client))
                            .map(|client| client.unit_type);

                        self.detail = Some(format!(
                            "готовый {:?} выбран (PlaceNewUnit): клик по клетке рядом выведет его",
                            client
                        ));

                        return Ok(Flow::Continue);
                    }

                    let unit = self.app.state_ref().unit(id);
                    return Err(format!(
                        "unit-menu open: меню не открылось (юнит {:?} в ({}, {}), orders={:?}/{:?})",
                        unit.map(|unit| unit.unit_type),
                        grid.x,
                        grid.y,
                        unit.map(|unit| unit.orders),
                        unit.map(|unit| unit.state)
                    ));
                };

                self.detail = Some(format!(
                    "пунктов: {} — {}",
                    menu.items.len(),
                    menu.items
                        .iter()
                        .map(|item| item.caption.as_str())
                        .collect::<Vec<_>>()
                        .join(", ")
                ));
                Ok(Flow::Continue)
            }
            UnitMenuCommand::Item(name) => {
                let Some(menu) = self.app.unit_menu() else {
                    return Err(format!("unit-menu item {name}: меню не открыто"));
                };

                let index = menu.index_by_text(&name).ok_or_else(|| {
                    format!(
                        "unit-menu item {name}: нет такого пункта (есть: {})",
                        menu.items
                            .iter()
                            .map(|item| item.caption.as_str())
                            .collect::<Vec<_>>()
                            .join(", ")
                    )
                })?;
                let item = menu.items[index].clone();

                if !item.enabled {
                    return Err(format!(
                        "unit-menu item {name}: пункт отключён — {}",
                        item.note
                    ));
                }

                let rect = menu.button_rect(index);
                let point = (rect.ulx + rect.width / 2, rect.uly + rect.height / 2);
                self.detail = Some(format!("{} в ({}, {})", item.caption, point.0, point.1));
                self.send(InputEvent::MouseClick(point.0, point.1))
            }
            UnitMenuCommand::Key(character) => self.send(InputEvent::Key(Key::Char(character))),
            UnitMenuCommand::Close => self.send(InputEvent::Key(Key::Escape)),
        }
    }
}
