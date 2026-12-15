//! Widget identifiers of the main menu.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

/// Widget levels/indices the mouse handling relies on.
///
/// The order as in `menu.cpp::main_menu`: `New Game`, `Load Game`,
/// `Multiplayer Game`, `Setup`, `Introduction`, `Credits`, `Exit`.
pub(crate) const MAIN_CREATE: usize = 0;

/// `Load Game` (`SaveLoadMenu_MenuLoop(MISSION_CATEGORY_CUSTOM, false)`).
pub(crate) const MAIN_LOAD: usize = 1;

pub(crate) const MAIN_JOIN: usize = 2;

pub(crate) const MAIN_SETUP: usize = 3;

pub(crate) const MAIN_INTRO: usize = 4;

pub(crate) const MAIN_CREDITS: usize = 5;

pub(crate) const MAIN_QUIT: usize = 6;

/// Rust client actions in focus order (`ctx.focus`).
///
/// Every button of `menu.cpp::main_menu` is ported: `Load Game` opens the
/// `SaveLoadMenu` in `Custom` load mode, `Setup` opens the `OptionsMenu(SETUPPIC)`
/// dialog, the other actions — as in C++.
pub(crate) const MAIN_ACTIONS: [usize; 7] = [
    MAIN_CREATE,
    MAIN_LOAD,
    MAIN_JOIN,
    MAIN_SETUP,
    MAIN_INTRO,
    MAIN_CREDITS,
    MAIN_QUIT,
];
