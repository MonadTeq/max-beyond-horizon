//! Hit testing of the menu buttons, fields and the planet grid.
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

/// First visible row when `selected` is chosen.
pub fn join_scroll(selected: usize) -> usize {
    selected.saturating_sub(JOIN_VISIBLE_ROWS - 1)
}

/// List row rectangle (0 — the first visible).
pub fn join_row_rect(row: usize) -> PixelRect {
    if row >= JOIN_VISIBLE_ROWS {
        return PixelRect::new(0, 0, 0, 0);
    }

    PixelRect::new(
        JOIN_LIST.ulx,
        JOIN_LIST.uly + row as i32 * JOIN_ROW_HEIGHT,
        JOIN_LIST.width,
        JOIN_ROW_HEIGHT,
    )
}

/// List row under the point (taking scrolling into account); `None` — outside the list.
pub fn join_row_at(x: i32, y: i32, games: usize, selected: usize) -> Option<usize> {
    if !JOIN_LIST.contains(x, y) {
        return None;
    }

    let row = ((y - JOIN_LIST.uly) / JOIN_ROW_HEIGHT) as usize;
    let index = join_scroll(selected) + row;

    (row < JOIN_VISIBLE_ROWS && index < games).then_some(index)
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

/// Bottom row form button under the point.
pub fn create_button_at(x: i32, y: i32) -> Option<ActionButton> {
    PLANET_BUTTONS
        .iter()
        .copied()
        .find(|b| b.rect.contains(x, y))
}

/// Form field under the point.
pub fn create_field_at(x: i32, y: i32) -> Option<CreateField> {
    CREATE_FIELD_RECTS
        .iter()
        .find(|(_, rect)| rect.contains(x, y))
        .map(|(field, _)| *field)
}

/// Game list button under the point.
pub fn join_button_at(x: i32, y: i32) -> Option<JoinButton> {
    if JOIN_HIDE.contains(x, y) {
        return Some(JoinButton::Hide);
    }

    JOIN_BUTTONS
        .iter()
        .find(|button| button.rect.contains(x, y))
        .map(|button| match button.action {
            MenuButtonAction::Random => JoinButton::Refresh,
            MenuButtonAction::Cancel => JoinButton::Back,
            MenuButtonAction::Help => JoinButton::Help,
            MenuButtonAction::Done => JoinButton::Join,
        })
}

/// Planet by index `0..24` (`Planet::try_from`).
pub(crate) fn planet_for_world(world: i64) -> max_core::enums::Planet {
    crate::ui::planet_from_index(world.clamp(0, (PLANET_COUNT - 1) as i64) as usize)
        .unwrap_or(max_core::enums::Planet::Snowcrab)
}
