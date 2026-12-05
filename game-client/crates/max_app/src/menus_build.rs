//! The build menu and the camera shortcut.
//!
//! Split from `lib` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Open `BuildMenu` (P2); `None` — the screen is closed.
    pub fn build_menu(&self) -> Option<&buildmenu::BuildMenu> {
        self.build_menu.as_ref()
    }
    /// Open `BuildMenu` for input (editable).
    pub fn build_menu_mut(&mut self) -> Option<&mut buildmenu::BuildMenu> {
        self.build_menu.as_mut()
    }
    /// Opens `BuildMenu` for the selected unit — the `Build` button in C++
    /// (`GameManager_MenuClickBuildButton` → `BuildMenu_Menu`).
    ///
    /// `false` if no unit is selected or it cannot build.
    pub fn open_build_menu(&mut self) -> bool {
        let Some(id) = self.hud.selected else {
            return false;
        };

        let Some(menu) = buildmenu::BuildMenu::new(self.state_ref(), id) else {
            return false;
        };

        if menu.team != self.state_ref().player_team() {
            return false;
        }

        self.build_menu = Some(menu);
        true
    }
    /// Closes `BuildMenu` (Esc/`Cancel`/after an order) and centres the camera on
    /// the unit that opened it.
    ///
    /// # Owner specification
    ///
    /// Leaving the construction screen — a type confirmed, the site selection
    /// opened, or the screen cancelled — must leave the camera on the builder or,
    /// for a factory screen, on the production building (hangar/garage/barracks/…).
    /// Both modes are one screen in C++ (`BuildMenu_Menu` picks `FactoryBuildMenu`
    /// for `STATIONARY` and `MobileBuildMenu` otherwise, `buildmenu.cpp:669-686`),
    /// and the menu keeps the same unit id in both, so the focus target is
    /// [`buildmenu::BuildMenu::unit`] without a mode branch.
    ///
    /// # Oracle
    ///
    /// The C++ port does **not** move the camera on this path: `AbstractBuildMenu::Run`
    /// (`buildmenu.cpp:796-819`) only ends the modal loop and calls
    /// `GameManager_EnableMainMenu(unit)`, which re-enables the buttons and selects
    /// the unit (`game_manager.cpp:5242-5277`, `:7141`) — neither touches
    /// `GameManager_MapViewCenter`. C++ centres the map view only on explicit
    /// requests: `GameManager_SelectNextUnit` when the target is outside the map
    /// window (`:1556-1558`), `UnitInfo::FollowUnit` (`unitinfo.cpp:3600-3602`), the
    /// minimap/report screens and team switches. The centring is therefore a port
    /// addition by the owner's decision (2026-12-01), not a 1:1 oracle path.
    ///
    /// Presentation only: the camera is not part of the match state, so the
    /// snapshot and the CRC do not change (`state-model.md`). A unit that has left
    /// the match has no cell to show, and the camera stays where it is.
    pub fn close_build_menu(&mut self) {
        let Some(menu) = self.build_menu.take() else {
            return;
        };

        self.center_camera_on_unit(menu.unit);
    }
    /// `GameManager_UpdateMainMapView(MAP_VIEW_CENTER, unit->grid_x, unit->grid_y)`
    /// (`game_manager.cpp:1755-1759`): puts the camera centre on the unit's cell,
    /// clamped by the map window ([`Viewport::center_on_grid`]).
    ///
    /// Returns `false` — no such unit, the camera was not moved.
    pub(crate) fn center_camera_on_unit(&mut self, id: UnitId) -> bool {
        let Some(grid) = self.state_ref().unit(id).map(|unit| unit.grid) else {
            return false;
        };

        self.viewport.center_on_grid(grid.x, grid.y);
        true
    }
}
