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

/// Team flag rectangles (`CH_TM1_U`…`CH_TM4_U`).
pub fn player_banner_rect(row: usize) -> PixelRect {
    PixelRect::new(495, 61 + 92 * row as i32, 93, 89)
}
