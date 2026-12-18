//! The QoL double-click dispatch: the screen a repeated click on an already
//! selected unit opens directly.
//!
//! Split from `menus_unit` under HR-2.2; behaviour-neutral.

use super::*;

impl<D: Dispatcher> App<D> {
    /// Opens the screen a **real double click** on the selected unit shows directly —
    /// the QoL shortcut over the oracle's command menu (owner decision
    /// 2026-12-11).
    ///
    /// A real double click is two left presses at the same place no more than
    /// 500 ms apart: the SDL click counter (`SDL_EVENT_MOUSE_BUTTON_DOWN` with
    /// `button.clicks >= 2`, the `SDL_HINT_MOUSE_DOUBLE_CLICK_TIME` window) or the
    /// window layer's 500 ms fallback decides it
    /// ([`crate::input::InputEvent::MouseDoubleClick`]). A plain repeated click —
    /// a second press after the window — keeps the oracle's command menu.
    ///
    /// The oracle's second click opens the command popup
    /// (`GameManager_ClickUnit` → `GameManager_InitPopupButtons`,
    /// `game_manager.cpp:6265-6290`); the player then clicks the item of hotkey
    /// `1`. The shortcut skips that second click for the three owner groups:
    ///
    /// * `Engineer`/`Constructor` and the factories (`LIGHTPLT`/`LANDPLT`/
    ///   `AIRPLT`/`SHIPYARD`/`TRAINHAL`) → `BuildMenu`
    ///   (`UnitsManager_Popup_OnClick_Build`, `units_manager.cpp:816-831`);
    /// * `HANGAR`/`DOCK`/`DEPOT`/`BARRACKS` and the transports (`AIRTRANS`/
    ///   `CLNTRANS`/`APC`) → `RepairShopMenu`
    ///   (`UnitsManager_Popup_OnClick_Activate`, `units_manager.cpp:997-1009`);
    /// * `MININGST` → `AllocMenu` (`UnitsManager_Popup_OnClick_PowerOnAllocate`,
    ///   `units_manager.cpp:1035-1046`).
    ///
    /// The gates of [`unitmenu::direct_screen`] keep the oracle's availability:
    /// when C++ would not offer the item (a building builder, a factory with a
    /// ready unit, a powered-off shop/mine) the method returns `false` and the
    /// caller falls back to the command menu.
    pub fn open_double_click_menu(&mut self) -> bool {
        let Some(id) = self.hud.selected else {
            return false;
        };
        let Some(unit) = self.state_ref().unit(id) else {
            return false;
        };

        if unit.team != self.state_ref().player_team() {
            return false;
        }

        // The finished builder is still leaving its site: the second click must
        // not reopen the build selection (`builder_leaving_site`).
        if unitmenu::builder_leaving_site(self.state_ref(), id, unit) {
            return false;
        }

        let Some(screen) = unitmenu::direct_screen(unit) else {
            return false;
        };

        // The oracle's item handler deinits the popup first
        // (`GameManager_DeinitPopupButtons`, `UnitsManager_Popup_OnClick_Build`,
        // `units_manager.cpp:817`).
        self.unit_menu = None;

        match screen {
            unitmenu::DirectScreen::Build => self.open_build_menu(),
            unitmenu::DirectScreen::RepairShop => self.open_repair_shop_menu(),
            unitmenu::DirectScreen::Allocate => self.open_alloc_menu(),
        }
    }
}
