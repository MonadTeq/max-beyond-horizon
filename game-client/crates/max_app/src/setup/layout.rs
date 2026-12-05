//! Player row rectangles of the setup screen.
//!
//! Split from `setup` under HR-2.2; behaviour-neutral.

use super::*;

/// Team type selection buttons: (x, y) — `choose_player_menu_controls[0..12]`,
/// `y` of rows 67/159/251/343.
pub fn player_type_button_rect(row: usize, column: usize) -> PixelRect {
    let x = [175, 285, 394][column.min(2)];
    let y = 67 + 92 * row as i32;

    PixelRect::new(x, y, 55, 71)
}

/// Strip under the `Computer` type button of a slot where the driver badge is drawn
/// (`ai-plugin-design.md` §6.3).
///
/// The original `CHOSPLYR` screen has no driver art (the oracle has no plugin AI at
/// all), so the badge is port chrome: the free strip between two rows of type
/// buttons — rows step by 92 px while a button is 71 px high.
pub fn player_driver_badge_rect(row: usize) -> PixelRect {
    let button = player_type_button_rect(row, 1);

    PixelRect::new(button.ulx, button.uly + button.height + 2, button.width, 11)
}

/// Rectangle the driver label is drawn in: the button-width strip for the built-in
/// AI, the wider strip for an external driver (`bt-tree combined_arms` must fit).
pub fn player_driver_label_rect(row: usize, external: bool) -> PixelRect {
    let badge = player_driver_badge_rect(row);

    if external {
        PixelRect::new(
            badge.ulx,
            badge.uly,
            DRIVER_BADGE_EXTERNAL_WIDTH,
            badge.height,
        )
    } else {
        badge
    }
}

/// Hit area of the right click that cycles the driver of a `Computer` slot: the
/// `Computer` type button together with the badge strip under it
/// (`ai-plugin-design.md` §6.3).
///
/// The badge is the visible half of the choice, so a right click on the label itself
/// does the same as a right click on the button — the slot owns both.
pub fn player_driver_click_rect(row: usize) -> PixelRect {
    let button = player_type_button_rect(row, 1);
    let badge = player_driver_badge_rect(row);

    PixelRect::new(
        button.ulx,
        button.uly,
        button.width,
        badge.uly + badge.height - button.uly,
    )
}

/// Team flag rectangles (`CH_TM1_U`…`CH_TM4_U`).
pub fn player_banner_rect(row: usize) -> PixelRect {
    PixelRect::new(495, 61 + 92 * row as i32, 93, 89)
}
