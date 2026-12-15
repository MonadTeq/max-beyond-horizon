//! Hit testing of the main menu and multiplayer menu buttons.
//!
//! Split from `menu` under HR-2.2; behaviour-neutral.

use super::*;

/// `Multiplayer Menu` button under the point `(x, y)`.
pub fn multiplayer_button_at(x: i32, y: i32) -> Option<MultiplayerAction> {
    MULTIPLAYER_BUTTONS
        .iter()
        .find(|button| button.rect.contains(x, y))
        .map(|button| button.action)
}

/// Main menu button under the point.
pub fn main_menu_at(x: i32, y: i32) -> Option<MainMenuAction> {
    MAIN_MENU_BUTTONS
        .iter()
        .find(|button| button.rect.contains(x, y))
        .map(|button| button.action)
}

/// Main menu button rectangle by action.
pub fn main_menu_rect(action: MainMenuAction) -> Option<PixelRect> {
    MAIN_MENU_BUTTONS
        .iter()
        .find(|button| button.action == action)
        .map(|button| button.rect)
}

/// Planet by index `0..24` (`Planet::try_from`).
pub(crate) fn planet_for_world(world: i64) -> max_core::enums::Planet {
    crate::ui::planet_from_index(world.clamp(0, 23) as usize)
        .unwrap_or(max_core::enums::Planet::Snowcrab)
}
