//! Mouse cursors: context (`Cursor_SetCursor`) and drawing/preparation for SDL.
//!
//! The format and loading of the 30 resources — [`max_assets::cursor`] (`Cursor_Descriptor`,
//! `Cursor_ResourceLut` from `cursor.cpp:55-58`). Here — what depends on
//! the game state:
//!
//! * [`CursorId`] — indices exactly as the `enum` in `cursor.hpp`;
//! * [`CursorContext`] — a simplified `Cursor_GetDefaultWindowCursor` +
//!   `GameManager_GetWindowCursor`: menu/panel/minimap → `HANDPTR`, map without
//!   a selected unit (and the rectangle drag) → `HANDPTR`, map with an order →
//!   `UNIT_GO`/`UNIT_NGO`, over an own/foreign unit → `FRND_PTR`/`ENMY_PTR`;
//! * [`CursorImage`] — an RGBA frame with a hotspot for the SDL layer (`Cursor::
//!   from_surface`), headless tests work without SDL.
//!
//! The animation (`PTR_PATH`, 10 frames) is provided frame by frame: the SDL layer itself decides
//! when to switch the frame (`Cursor_AnimationTick`, 200 ms in C++).

use max_assets::{CursorSet, CURSOR_RESOURCES};
use max_core::access;
use max_core::classification::Environment;
use max_core::enums::{unit_flags, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_core::unit::{UnitId, UnitInfo, UnitListKind};
use max_core::universe::StateRef;
use max_render::terrain::PaletteRgba;

// The `cursor` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::cursor::*` paths are unchanged.
mod attack;
mod context;
mod mode;
mod stealth;
mod window;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::attack::attack_power;
pub use self::attack::attack_power_segments;
pub use self::attack::attack_power_under_cursor;
pub use self::attack::cursor_image_with_attack_power;
pub use self::attack::cursor_image_with_bar;
pub use self::attack::stealth_chance_pixels;
pub use self::attack::AttackPower;
pub use self::attack::CursorBar;
pub use self::context::cursor_for_context;
pub use self::context::cursor_image;
pub use self::context::CursorImage;
pub use self::mode::air_unit_cursor;
pub use self::mode::builder_unit_cursor;
pub use self::mode::get_enemy_unit;
pub use self::mode::is_group_order_interrupted;
pub use self::mode::is_unit_next_to_position;
pub use self::mode::is_valid_transfer_target;
pub use self::mode::military_cursor;
pub use self::mode::ready_to_take_orders;
pub use self::mode::unit_action_cursor;
pub use self::stealth::stealth_chance_under_cursor;
pub use self::window::cursor_grid;
pub use self::window::session_cursor;
pub use self::window::window_cursor;

/// Cursor index (`CursorId` from `cursor.hpp:34-65`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(u8)]
pub enum CursorId {
    /// `CURSOR_HIDDEN` — the cursor is hidden.
    Hidden = 0,
    /// `CURSOR_HAND` — the usual hand arrow (menus, panels).
    Hand = 1,
    /// `CURSOR_ARROW_N`.
    ArrowN = 2,
    /// `CURSOR_ARROW_NE`.
    ArrowNe = 3,
    /// `CURSOR_ARROW_E`.
    ArrowE = 4,
    /// `CURSOR_ARROW_SE`.
    ArrowSe = 5,
    /// `CURSOR_ARROW_S`.
    ArrowS = 6,
    /// `CURSOR_ARROW_SW`.
    ArrowSw = 7,
    /// `CURSOR_ARROW_W`.
    ArrowW = 8,
    /// `CURSOR_ARROW_NW`.
    ArrowNw = 9,
    /// `CURSOR_MAP` — the map without selection.
    Map = 10,
    /// `CURSOR_MINI` — the minimap (not used in the original, the LUT gives HANDPTR).
    Mini = 11,
    /// `CURSOR_REPAIR`.
    Repair = 12,
    /// `CURSOR_TRANSFER`.
    Transfer = 13,
    /// `CURSOR_FUEL`.
    Fuel = 14,
    /// `CURSOR_RELOAD`.
    Reload = 15,
    /// `CURSOR_LOAD`.
    Load = 16,
    /// `CURSOR_FRIEND` — over an own unit.
    Friend = 17,
    /// `CURSOR_ENEMY` — over an enemy (with an attack power bar).
    Enemy = 18,
    /// `CURSOR_FAR_TARGET`.
    FarTarget = 19,
    /// `CURSOR_UNIT_GO` — the order is possible.
    UnitGo = 20,
    /// `CURSOR_UNIT_NO_GO` — the order is impossible.
    UnitNoGo = 21,
    /// `CURSOR_WAY` — a route point.
    Way = 22,
    /// `CURSOR_GROUP`.
    Group = 23,
    /// `CURSOR_ACTIVATE`.
    Activate = 24,
    /// `CURSOR_MAP2` (the second `MAP_PTR` in the LUT).
    Map2 = 25,
    /// `CURSOR_STEAL`.
    Steal = 26,
    /// `CURSOR_DISABLE`.
    Disable = 27,
    /// `CURSOR_PATH` — an animated path (10 frames).
    Path = 28,
    /// `CURSOR_HELP`.
    Help = 29,
}

impl CursorId {
    /// All cursors in `Cursor_ResourceLut` order.
    pub const ALL: [Self; 30] = [
        Self::Hidden,
        Self::Hand,
        Self::ArrowN,
        Self::ArrowNe,
        Self::ArrowE,
        Self::ArrowSe,
        Self::ArrowS,
        Self::ArrowSw,
        Self::ArrowW,
        Self::ArrowNw,
        Self::Map,
        Self::Mini,
        Self::Repair,
        Self::Transfer,
        Self::Fuel,
        Self::Reload,
        Self::Load,
        Self::Friend,
        Self::Enemy,
        Self::FarTarget,
        Self::UnitGo,
        Self::UnitNoGo,
        Self::Way,
        Self::Group,
        Self::Activate,
        Self::Map2,
        Self::Steal,
        Self::Disable,
        Self::Path,
        Self::Help,
    ];

    /// Index in the resource array.
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Cursor by index (`None` outside 0..30).
    pub fn from_index(index: usize) -> Option<Self> {
        Self::ALL.get(index).copied()
    }

    /// Resource name in `MAX.RES`.
    pub fn resource_name(self) -> &'static str {
        CURSOR_RESOURCES[self.index()]
    }
}

/// What is under the cursor on the map (`GameManager_GetWindowCursor`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorHover {
    /// Own unit (`CURSOR_FRIEND`).
    Friend,
    /// Visible enemy (`CURSOR_ENEMY`).
    Enemy,
    /// Empty cell.
    Empty,
}

/// Cursor context.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CursorContext {
    /// Menu/creation form (the usual arrow).
    Menu,
    /// Map without a selected unit — `CURSOR_HAND` (the owner rule: with no unit
    /// selected the pointer is the plain hand, not the "no-go" sign; the rectangle
    /// drag below is the same hand in the oracle, `game_manager.cpp:4289-4302`).
    MapIdle,
    /// Map with a unit selected: hovering over a unit/an empty cell.
    MapSelected(CursorHover),
    /// Panel/button (`HANDPTR`).
    Panel,
    /// Minimap (in C++ default — `HANDPTR`).
    Minimap,
    /// The order is possible/impossible.
    Order {
        /// Whether the order can be executed.
        valid: bool,
    },
    /// Cursor mode `load` (`unit->cursor = 7`): `CURSOR_LOAD` over a target
    /// that can board a transport (`GameManager_GetWindowCursor`).
    Load {
        /// The target under the cursor is accepted by the transport.
        valid: bool,
    },
    /// Commando "capture" cursor mode (`cursor = 8`) — `CURSOR_STEAL`.
    Steal {
        /// The target is a valid capture target.
        valid: bool,
    },
    /// Commando "disable" cursor mode (`cursor = 9`) — `CURSOR_DISABLE`.
    Disable {
        /// The target is a valid disable target.
        valid: bool,
    },
    /// Targeting mode (`targeting_mode`): `CURSOR_ENEMY` over the target,
    /// `CURSOR_UNIT_NO_GO` outside the radius/without shots.
    Targeting {
        /// Whether the cell is within the radius and whether there are shots.
        valid: bool,
    },
    /// Build site selection mode (`ORDER_STATE_SELECT_SITE`):
    /// `CURSOR_MAP2`/`CURSOR_UNIT_NO_GO` (`GameManager_GetBuilderUnitCursor`).
    BuildSite {
        /// Whether the cursor is inside the 2×2 and whether the site is passable.
        valid: bool,
    },
    /// Help (`CURSOR_HELP`).
    Help,
}

/// Width of the attack-power bar interior (`buf_fill(..., 35, 3, ...)`,
/// `cursor.cpp:220-235`).
pub const ATTACK_POWER_BAR_WIDTH: u32 = 35;

/// Whether the cursor has an animation (for the SDL tick).
pub fn frame_count(cursors: &CursorSet, id: CursorId) -> usize {
    cursors
        .get(id.index())
        .map_or(0, |cursor| usize::from(cursor.frame_count))
}

/// The minimap TNT filter condition — extracted for tests and reuse.
pub fn has_firing_sprite(flags: u32) -> bool {
    flags & (unit_flags::HAS_FIRING_SPRITE | unit_flags::FIRES_MISSILES) != 0
}

#[cfg(test)]
#[path = "cursor_tests.rs"]
mod tests;
