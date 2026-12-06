//! Rename, build cancel and load-mode actions of the unit menu.
//!
//! Split from `menus_unit` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Opens the rename field over the corner portrait —
    /// `GameManager_FlicButtonRFunction` (`game_manager.cpp:3993-4023`).
    ///
    /// The C++ corner portrait is a button (`Gamemanager_FlicButton`) that is
    /// enabled only when `unit->team == GameManager_PlayerTeam` and
    /// `UnitsManager_TeamInfo[PlayerTeam].team_type == TEAM_TYPE_PLAYER`
    /// (`game_manager.cpp:7140`); a click on it creates the `TextEdit` unless one
    /// is already open. The same gate is repeated here, so a click on the
    /// portrait of a foreign/AI unit does nothing.
    ///
    /// `true` — the field is open (freshly opened or already open).
    pub fn open_unit_rename(&mut self) -> bool {
        let team = self.player_team();

        let Some(unit) = self.selected_unit() else {
            return false;
        };

        if unit.team != team
            || self.state_ref().teams()[team.0 as usize].team_type != TeamKind::Player
        {
            return false;
        }

        let unit = unit.clone();

        self.hud_mut().open_rename(&unit)
    }
    /// Open rename field (read-only) — the drawing path of the corner portrait.
    pub fn unit_rename(&self) -> Option<&rename::RenameEditor> {
        self.hud().rename()
    }
    /// Closes the rename field without committing (`Esc`, selection change).
    pub fn close_unit_rename(&mut self) -> Option<Box<rename::RenameEditor>> {
        self.hud_mut().close_rename()
    }
    /// `stop` of a construction — `GameManager_SelectBuildSite`
    /// (`game_manager.cpp:3548-3552`): the cancel path stages
    /// `move_to = own cell` **before** the new order and only then issues
    /// `ORDER_BUILD`/`ORDER_STATE_BUILD_CANCEL` (the `SELECT_SITE` branch above
    /// is not this path: there no order is sent).
    ///
    /// The staged cell is not a UI-only value: `ORDER_BUILD` is processor 4
    /// (`Remote_Init`, `remote.cpp:686-692`) and
    /// `Remote_OrderProcessor3_Write` carries `move_to_grid_x/y`
    /// (`:446-447`), so the P4 tail delivers it to every peer. The receiver's
    /// `UnitInfo::CancelBuilding` (`unitinfo.cpp:4280-4284`) uses it for
    /// `ORDER_AWAIT_TAPE_POSITIONING`/`TAPE_POSITIONING_DEINIT`, and the port's
    /// `target_grid` (the `move_to` mirror) stops pointing at the site. Without
    /// the staging the packet sent whatever cell the builder was heading to.
    pub(crate) fn build_cancel_order(&mut self, unit: UnitId) -> Option<Command> {
        let grid = self.state_ref().unit(unit)?.grid;
        // `GameManager_SelectBuildSite` (`game_manager.cpp:3529-3534`) starts with
        // `MessageManager_ClearMessageBox()`: the builder status hint («Currently
        // building …» / «Number of turns to clear site …») dies with the site, so
        // `stop` must not leave it above the map during the tape drive-back.
        self.hud_mut().clear_hint();
        let mut data = self.state_ref().order_data(unit);
        data.move_to = grid;
        self.universe.set_order_data(unit, data);

        unitmenu::order_for_unit(
            self.state_ref(),
            unit,
            max_core::enums::UnitOrder::Build,
            max_core::enums::UnitOrderState::BuildCancel,
        )
    }
    /// `load` click (`cursor = 7`) — `GameManager_ProcessMouse`, `CURSOR_LOAD`
    /// (`game_manager.cpp:6807-6842`): the order of
    /// [`unitmenu::load_mode_click`] plus the branch's local `SetParent`.
    ///
    /// The same-cell case gives the passenger `ORDER_LAND`/`INIT`; the order is
    /// processor 1 (`Remote_Init`, `remote.cpp:661-724`), and the P1 body has no
    /// parent field (`Remote_OrderProcessor1_Write`, `:371-377`). C++ therefore
    /// stages the carrier with `GameManager_Unit->SetParent(GameManager_SelectedUnit)`
    /// (`:6830`) **before** `UnitsManager_SetNewOrder`, and only order/state ride
    /// the wire — the parent is local state (as in the original, a peer applies the
    /// P1 body without it).
    pub fn load_mode_click(
        &mut self,
        selected: UnitId,
        target: UnitId,
    ) -> Result<Option<Command>, String> {
        let command = unitmenu::load_mode_click(self.state_ref(), selected, target)?;

        if let Some(Command::Order(packet)) = &command {
            if packet.payload.order() == Some(UnitOrder::Land) {
                if let Some(passenger) = self.universe.unit_mut(target) {
                    passenger.parent_unit = Some(selected);
                }
            }
        }

        Ok(command)
    }
}
