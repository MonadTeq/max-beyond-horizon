//! Command menu of the selected unit (popup `UNTBTN_U/D`) — 1:1 with the C++ port.
//!
//! Oracle: `origins/max-cpp-port/src/game_manager.cpp`
//!
//! * `GameManager_InitPopupButtons` (`game_manager.cpp:3568`) —
//!   opening conditions, layout, button pictures/labels;
//! * `GameManager_DeinitPopupButtons` (`:3664`) — closing;
//! * `GameManager_ProcessPopupMenuInput` (`:2607`) — keys: the position character
//!   or the first letter of the label;
//! * `GameManager_ClickUnit` (`:6265`) / `GameManager_UnitSelect` (`:6246`) —
//!   trigger (a repeated click on an already selected unit);
//! * `game_manager.cpp:5455` (`Esc`) — closing the menu;
//! * `units_manager.cpp:543-1352` — the composition of the items:
//!   `UnitsManager_Popup_InitCommons` and `UnitsManager_Popup_Init*` by unit
//!   type (`UnitInfo::Init`, `unitinfo.cpp:454-582` — the table
//!   `UnitsManager_PopupCallbacks[0..22]`).
//!
//! # Trigger (exact, from C++)
//!
//! The menu opens on a **repeated click on an already selected own unit**:
//! `GameManager_ClickUnit` gets `unit1 == unit2` (a click on the same unit) and
//! calls `GameManager_InitPopupButtons`; if the menu is already open — closes it
//! (`DeinitPopupButtons`) and the same click walks the cell stack
//! (`Access_GetSelectableUnit`: the focus moves to the next unit of the stack,
//! cyclically — see `ui::session_click_selected_unit`). The left button on another
//! own unit only re-selects. The right button does **not** open the menu: on the
//! selected unit it opens statistics (`UnitStats_Menu`), on another — selects it.
//!
//! QoL (owner decision 2026-12-11): for a builder/factory, a repair shop or a
//! mine the repeated click skips the popup and opens the screen of the oracle's
//! first command item directly — `BuildMenu`, `RepairShopMenu` or `AllocMenu`
//! ([`crate::App::open_double_click_menu`], `DirectScreen`). The popup items stay
//! reachable through their global hotkeys (`GameManager_ProcessPopupMenuInput`
//! works with the popup closed, `game_manager.cpp:2661-2692`).
//!
//! `GameManager_InitPopupButtons` requires:
//!
//! * `unit->GetOrder() != ORDER_DISABLE`;
//! * the unit is inside the visible map area;
//! * for `MOBILE_LAND_UNIT` — the state is not `ORDER_STATE_UNIT_READY`;
//! * `popup->init` registered at least one item.
//!
//! # Layout (per C++)
//!
//! A vertical list of `UNTBTN_U` buttons (42×21, `BUTTON_WIDTH`×`BUTTON_HEIGHT`)
//! with a step of `height + 3`; the window is `image.width + 6` × `image.height * count +
//! (count + 1) * 3`, i.e. 3 px of margin and 3 px between buttons. Anchor:
//! `ulx = unit->x + 32` (the right edge of the unit cell), `uly = unit->y - height/2`
//! (the cell center by Y; `unit->x/y` — the cell center, `UnitInfo::SetPosition`).
//! If the menu goes beyond the right edge of the map window — shift left by
//! `width + Gfx_ZoomLevel` (one cell); vertically — within the map window.
//!
//! Label — `Button::SetCaption(caption, -1, 2)`: the `GNW_TEXT_FONT_2` font, the
//! default colours of `button.hpp:91-92` (`Fonts_GoldColor(165, 175, 199)` on the up
//! picture, `Fonts_DarkOrageColor(5, 56, 199)` on the down one — **not** green),
//! centered in the button with the offsets shrinking the centering rectangle; the
//! pressed item is drawn with the `UNTBTN_D` picture (C++: `state[i]` →
//! `image_up = UNTBTN_D`).
//!
//! # Input
//!
//! * mouse: a click on a button — the item (C++ `Button` with `r_func`);
//! * keyboard: `toupper(position)` or `toupper(first letter of the label)`
//!   (`GameManager_ProcessPopupMenuInput`); arrows/Enter in C++ **do not**
//!   work — neither here;
//! * `Esc` — close (C++ `game_manager.cpp:5469`);
//! * a second click on the unit — close, and the focus moves one step down the
//!   stack (`GameManager_ClickUnit` → `Access_GetSelectableUnit`; a cell with a
//!   single unit keeps the focus);
//! * a click outside the menu — close (the menu is modal: the map receives no order).
//!
//! # Item composition
//!
//! The order of the items is not the registration order but `UnitsManager_RegisterButton`:
//! insertion by ascending `key_code` (the position character, `'0'` → `':'`, so that
//! "remove"/"place" come last); equal positions keep the registration order
//! (stable insertion). Therefore the tank menu goes
//! `attack → x-fer → enter → stop → sentry → Done`, and the builder —
//! `Build → …`.
//!
//! # Implemented / disabled
//!
//! An item whose mechanics are not ported in our stack remains in the list
//! (as in C++), but is drawn gray and does not trigger — the reason is in
//! [`UnitMenuItem::note`]. Since 2026-11-20 (B1) `attack` (targeting_mode),
//! `load` (cursor mode 7), `disable`/`steal` (modes 9/8), bulldozer
//! (`ORDER_CLEAR`), `remove` (`UnitsManager_SelfDestructMenu`) and `Upg. All` are enabled.
//! `activate` is enabled for every repair shop (`AIRTRANS`/`CLNTRANS`/`SEATRANS`
//! and `BARRACKS`/`DEPOT`/`HANGAR`/`DOCK`): it opens the slot list of the hold
//! (`crate::repairshopmenu`, C++ `RepairShopMenu`) where the player chooses the
//! stored unit to release, exactly like `RepairShopMenu::Activate`
//! (`repairshopmenu.cpp:661-690`). The master builder does not register the item
//! (`FindValidPowerGeneratorPosition`). The list of reasons and
//! references — `docs/analysis/visual-1to1-status.md` §33.
//!
//! # Deliberate divergences
//!
//! 1. For a stationary unit C++ opens the menu already on selection
//!    (`GameManager_UnitSelect` → `InitPopupButtons`). Here selection does not
//!    change the frame (golden `mine-selected` and others), so the menu opens only
//!    on a repeated click — like `GameManager_ClickUnit`, see the trigger above.
//!    Consequence for stacked cells: in C++ the click that walks the stack to a
//!    stationary unit already has its popup open, so the next click closes it and
//!    keeps walking; here after the walk one click is spent opening that popup
//!    (`ui::session_click_selected_unit`).
//! 2. `Done` (`UnitsManager_PerformAction`) — orders in our stack are
//!    executed immediately when issued, there is no separate "confirm" step: the item
//!    closes the menu and clears the selection (plus switches `Await` +
//!    `STATIONARY` to `ORDER_STATE_READY_TO_EXECUTE_ORDER`, like C++).
//! 3. C++ cursor modes (`unit->cursor`: x-fer 3, repair 4, reload 6,
//!    load 7) live in the UI state ([`crate::hud::HudState`]), not in
//!    `UnitInfo`: `UnitInfo::cursor` is not part of the snapshot, but must not
//!    affect the digest either. Switching a mode — like C++ (`cursor = N`).

use max_assets::image::SimpleImage;
use max_core::enums::{unit_flags, PlayMode, UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::unit::{UnitId, UnitInfo};
use max_core::unit_values::{
    ATTRIB_AMMO, ATTRIB_ARMOR, ATTRIB_ATTACK, ATTRIB_HITS, ATTRIB_RANGE, ATTRIB_ROUNDS,
    ATTRIB_SCAN, ATTRIB_SPEED, ATTRIB_STORAGE, ATTRIB_TURNS,
};
use max_core::universe::StateRef;
use max_core::victory::{cargo_type_of, CargoType};
use max_render::buffer::{PixelRect, RgbaBuffer};
use max_render::text::{button_caption_position, draw_text_gnw_shadowed, GnwFontId};

use crate::panels::UiPalette;
use crate::ui::Key;
use crate::Assets;

/// Popup button width (`UNTBTN_U`/`UNTBTN_D`, `MAX.RES`): 42.
pub const BUTTON_WIDTH: i32 = 42;
/// Popup button height (`UNTBTN_U`/`UNTBTN_D`, `MAX.RES`): 21.
pub const BUTTON_HEIGHT: i32 = 21;
/// Window margin and gap between buttons (`(count + 1) * 3` in C++): 3.
pub const MARGIN: i32 = 3;

/// Item label colours — `Fonts_GoldColor(165, 175, 199)` (`fonts.cpp:24`),
/// base/outline/shadow palette indices.
///
/// Oracle: `GameManager_InitPopupButtons` calls `button->SetCaption(caption, -1, 2)`
/// (`game_manager.cpp:3640`) with the offsets **only**, so the defaults of
/// `button.hpp:91-92` apply: `color_up = Fonts_GoldColor`,
/// `color_down = Fonts_DarkOrageColor`, `color_up_disabled = color_down_disabled =
/// Fonts_DarkGrayColor`. The label is not green (`COLOR_GREEN` of `color.h` is a map
/// colour, never a `FontColor` of this menu); it is baked gold into the `UNTBTN_U`
/// picture (`button.cpp:419-449`).
pub const CAPTION_GOLD: (u8, u8, u8) = (165, 175, 199);
/// Item label colours of the **down** picture — `Fonts_DarkOrageColor(5, 56, 199)`
/// (`fonts.cpp:25`): `SetCaption` bakes it into `UNTBTN_D`, so a held item switches
/// its caption colour together with the picture.
pub const CAPTION_GOLD_DOWN: (u8, u8, u8) = (5, 56, 199);
/// Colour of an item whose mechanics are not ported yet — the oracle's disabled
/// caption defaults `Fonts_DarkGrayColor(179, 215, 199)` (`fonts.cpp:26`). In C++ the
/// command menu has no disabled items (every entry is an enabled `Button`); the port
/// keeps the grey sign for its unported entries, hence the oracle's disabled colours.
pub const CAPTION_DISABLED: (u8, u8, u8) = (179, 215, 199);

/// Cursor mode `x-fer` — C++ `unit->cursor = 3` (`CURSOR_TRANSFER`).
pub const CURSOR_TRANSFER: u8 = 3;
/// Cursor mode `repair` — C++ `unit->cursor = 4` (`CURSOR_REPAIR`).
pub const CURSOR_REPAIR: u8 = 4;
/// Cursor mode `reload` — C++ `unit->cursor = 6` (`CURSOR_RELOAD`).
pub const CURSOR_RELOAD: u8 = 6;
/// Cursor mode `load` — C++ `unit->cursor = 7` (`CURSOR_LOAD`).
pub const CURSOR_LOAD: u8 = 7;

/// `_(755b)` (`language.json`, en-US) — `RepairShopMenu::Activate`
/// (`repairshopmenu.cpp:683`) asks the player to point at the cell where the
/// stored unit is set down (`MESSAGE_BOX_INFO`).
pub const SELECT_DROP_SQUARE: &str = "Select an open square to place unit.";

/// `_(a1f0)`/`_(eeb4)` (`language.json`, en-US) — `RepairShopMenu::Activate`
/// (`repairshopmenu.cpp:672/687`): no cell next to the container accepts the
/// stored unit (`MESSAGE_BOX_NOTICE`).
pub const UNABLE_TO_ACTIVATE: &str = "Unable to activate unit at this site.";

/// Menu item identifier (all items of the C++ popup).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ItemId {
    /// `Manual` (`_(b0b9)`) — the return fire toggle in simultaneous moves.
    Manual,
    /// `x-fer` (`_(886b)`) — the cargo transfer cursor mode.
    Transfer,
    /// `enter` (`_(e08d)`) — the boarding mode into a transport/platform.
    Enter,
    /// `stop` (`_(6c45)`) — cancels the route (`ORDER_AWAIT` + `CLEAR_PATH`).
    Stop,
    /// `upgrade` (`_(7fef)`) — the `ORDER_UPGRADE` order.
    Upgrade,
    /// `Upg. All` (`_(97a2)`) — upgrade all buildings of the complex.
    UpgradeAll,
    /// `sentry` (`_(0cf6)`/`_(524e)`) — `ORDER_SENTRY` / `ORDER_AWAIT`.
    Sentry,
    /// `Done` (`_(2b7d)`) — `UnitsManager_PerformAction`.
    Done,
    /// `remove` (`_(7e56)`) — building self-destruct (`SelfDestructMenu`).
    RemoveStationary,
    /// `Auto` (`_(0286)`) — surveyor auto-survey.
    Auto,
    /// `attack` (`_(e183)`/`_(5f6b)`) — the targeting mode.
    Attack,
    /// `disable` (`_(6d6a)`) — commando: disable the target.
    Disable,
    /// `steal` (`_(a0fd)`) — commando: capture the target.
    Steal,
    /// `reload` (`_(9d39)`) — the refuel/recharge cursor mode.
    Reload,
    /// `place` (`_(81df)`) — placing a mine.
    PlaceMine,
    /// `remove` (`_(bfe6)`) — removing a mine.
    RemoveMine,
    /// `repair` (`_(a1a1)`) — the repair cursor mode.
    Repair,
    /// `Build` (`_(7b6d)`/`_(b3ef)`) — the order screen.
    Build,
    /// `stop` (`_(bf85)`/`_(bcf7)`) — cancels construction (`GameManager_SelectBuildSite`).
    StopBuild,
    /// `start` (`_(cced)`) — resumes factory construction (`BuildOrder`).
    StartBuild,
    /// `start` (`_(e7b6)`/`_(283e)`/`_(98c9)`/`_(53c3)`/`_(bd97)`/`_(5fe9)`).
    PowerOn,
    /// `stop` (`_(7a07)`/`_(6889)`/`_(d9c8)`/`_(3f13)`/`_(df26)`).
    PowerOff,
    /// `resrch` (`_(2e00)`) — the research screen.
    Research,
    /// `buy upg` (`_(1da0)`) — the upgrades screen.
    BuyUpgrade,
    /// `allocate` (`_(33b7)`) — mine allocation (`AllocMenu`).
    Allocate,
    /// `activate` (`_(200c)`/`_(cec1)`) — `RepairShopMenu`.
    Activate,
    /// `load` (`_(8452)`) — the boarding cursor mode into a transport.
    Load,
    /// `stop` (`_(bc20)`) — cancels bulldozer clearing.
    StopRemove,
    /// `remove` (`_(9737)`) — clears rubble with a bulldozer.
    RemoveRubble,
    /// `start` (`_(2c2a)`) — master builder (`UnitsManager_FindValidPowerGeneratorPosition`).
    StartMaster,
}

impl ItemId {
    /// Item name for the log/QA (coincides with the en-US label, except
    /// `Upg. All`/`buy upg` — there the space is replaced with `_`).
    pub const fn name(self) -> &'static str {
        match self {
            Self::Manual => "Manual",
            Self::Transfer => "x-fer",
            Self::Enter => "enter",
            Self::Stop => "stop",
            Self::Upgrade => "upgrade",
            Self::UpgradeAll => "Upg. All",
            Self::Sentry => "sentry",
            Self::Done => "Done",
            Self::RemoveStationary => "remove",
            Self::Auto => "Auto",
            Self::Attack => "attack",
            Self::Disable => "disable",
            Self::Steal => "steal",
            Self::Reload => "reload",
            Self::PlaceMine => "place",
            Self::RemoveMine => "remove",
            Self::Repair => "repair",
            Self::Build => "Build",
            Self::StopBuild => "stop build",
            Self::StartBuild => "start",
            Self::PowerOn => "power on",
            Self::PowerOff => "power off",
            Self::Research => "resrch",
            Self::BuyUpgrade => "buy upg",
            Self::Allocate => "allocate",
            Self::Activate => "activate",
            Self::Load => "load",
            Self::StopRemove => "stop remove",
            Self::RemoveRubble => "remove rubble",
            Self::StartMaster => "master",
        }
    }
}

/// A menu item — the `UNTBTN_U/D` button with a label.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitMenuItem {
    /// What the item does.
    pub id: ItemId,
    /// Label (en-US from `language.json`, like `_(...)` in C++).
    pub caption: String,
    /// Position character for the keyboard (`UnitsManager_RegisterButton::position`).
    pub hotkey: char,
    /// C++ `state[i]`: the pressed look (`UNTBTN_D`) — the mode is on.
    pub pressed: bool,
    /// The item triggers; `false` — the mechanics are not ported (gray).
    pub enabled: bool,
    /// Why the item is disabled (for the log/documentation); `""` — enabled.
    pub note: &'static str,
}

impl UnitMenuItem {
    fn new(id: ItemId, caption: &str, hotkey: char, pressed: bool) -> Self {
        Self {
            id,
            caption: caption.to_string(),
            hotkey,
            pressed,
            enabled: true,
            note: "",
        }
    }

    /// Marks the item as not triggering and records the reason (C++: a button
    /// without a handler). Public so that a caller can build such an item too.
    pub fn disabled(mut self, note: &'static str) -> Self {
        self.enabled = false;
        self.note = note;
        self
    }
}

/// C++ stable sort key (`'0'` → `':'`, so that "remove" is last).
pub fn key_code(position: char) -> char {
    if position == '0' {
        ':'
    } else {
        position
    }
}

// ---------------------------------------------------------------------------
// Resources
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Item composition
// ---------------------------------------------------------------------------

// ---------------------------------------------------------------------------
// Menu
// ---------------------------------------------------------------------------

/// Open command menu of one unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnitMenu {
    /// Whose unit.
    pub unit: UnitId,
    /// Items in drawing order (top to bottom).
    pub items: Vec<UnitMenuItem>,
    /// Menu window in frame pixels (`GameManager_PopupButtons` ulx/uly/width/height).
    pub rect: PixelRect,
    /// Index of the item under the cursor (C++ has no highlight, needed for QA/debug).
    pub hover: Option<usize>,
}

impl UnitMenu {
    /// Menu layout — `GameManager_InitPopupButtons` (`game_manager.cpp:3586-3617`).
    ///
    /// `anchor` — `(unit->x + 32, unit->y)` in map area pixels, i.e.
    /// the right edge of the unit cell by X and its center by Y; `area` — the map window,
    /// `zoom` — `Gfx_ZoomLevel` (pixels per cell).
    pub fn layout(anchor: (i32, i32), count: usize, area: PixelRect, zoom: u32) -> PixelRect {
        let count = count.max(1) as i32;
        let width = BUTTON_WIDTH + 2 * MARGIN;
        let height = BUTTON_HEIGHT * count + (count + 1) * MARGIN;

        let mut ulx = anchor.0;
        let mut uly = anchor.1 - height / 2;

        if ulx + width > area.lrx() {
            ulx -= width + zoom as i32;
        }

        ulx = ulx.max(area.ulx);

        if uly < area.uly {
            uly = area.uly;
        } else if uly + height > area.lry() {
            uly = area.lry() - height;
        }

        PixelRect::new(ulx, uly, width, height)
    }

    /// Opens the menu for a unit; `None` — no items/the menu is not allowed.
    ///
    /// `anchor`/`area` — in frame pixels (already with the map window offset).
    pub fn new(
        state: StateRef<'_>,
        unit: &UnitInfo,
        anchor: (i32, i32),
        area: PixelRect,
        zoom: u32,
    ) -> Option<Self> {
        if !can_open(unit) {
            return None;
        }

        let items = items_for(state, unit);

        if items.is_empty() {
            return None;
        }

        let rect = Self::layout(anchor, items.len(), area, zoom);

        Some(Self {
            unit: unit.id,
            items,
            rect,
            hover: None,
        })
    }

    /// Rectangle of button `index` (C++: `ulx += 3`, `uly += image->height + 3`).
    pub fn button_rect(&self, index: usize) -> PixelRect {
        PixelRect::new(
            self.rect.ulx + MARGIN,
            self.rect.uly + MARGIN + index as i32 * (BUTTON_HEIGHT + MARGIN),
            BUTTON_WIDTH,
            BUTTON_HEIGHT,
        )
    }

    /// Index of the item under the frame point.
    pub fn item_at(&self, x: i32, y: i32) -> Option<usize> {
        (0..self.items.len()).find(|index| self.button_rect(*index).contains(x, y))
    }

    /// Index of the item by identifier.
    pub fn index_of(&self, id: ItemId) -> Option<usize> {
        self.items.iter().position(|item| item.id == id)
    }

    /// Index of the item by label (case-insensitive) or by the position character.
    ///
    /// C++ searches the same way: `toupper(position)` or `toupper(caption[0])`.
    pub fn index_by_text(&self, text: &str) -> Option<usize> {
        let wanted = text.trim().to_ascii_lowercase();
        let mut chars = wanted.chars();

        if let (Some(character), None) = (chars.next(), chars.next()) {
            if let Some(index) = self
                .items
                .iter()
                .position(|item| item.hotkey.eq_ignore_ascii_case(&character))
            {
                return Some(index);
            }
        }

        self.items.iter().position(|item| {
            item.caption.eq_ignore_ascii_case(&wanted)
                || item.id.name().eq_ignore_ascii_case(&wanted)
        })
    }

    /// Key in the open menu — `GameManager_ProcessPopupMenuInput`.
    ///
    /// First the comparison with the position character, then with the first letter of
    /// the label (`toupper`); arrows/Enter are not handled, `Esc` — close.
    pub fn key(&self, key: Key) -> Option<MenuKey> {
        match key {
            Key::Escape => Some(MenuKey::Close),
            Key::Char(character) => item_index_by_key(&self.items, character).map(MenuKey::Item),
            _ => None,
        }
    }

    /// Draws the menu over the frame (`UNTBTN_U/D` + `FONT2` label in `Fonts_GoldColor`).
    pub fn draw(&self, frame: &mut RgbaBuffer, assets: &Assets, palette: &UiPalette) -> u32 {
        let Some(menu_assets) = assets.unit_menu.as_ref() else {
            return 0;
        };
        let (Some(up), Some(down)) = (menu_assets.up.as_ref(), menu_assets.down.as_ref()) else {
            return 0;
        };
        let font = GnwFontId::Font2.font();
        let mut painted = 0;

        for (index, item) in self.items.iter().enumerate() {
            let rect = self.button_rect(index);
            // The mode's pressed picture (`state[i]`) plus the mouse press feedback
            // (`Button::Run`: `*D` while the pointer is held, `button.c:479-531`).
            let held = crate::press::pressed(rect);
            let image = if item.pressed || held { down } else { up };
            painted += crate::menu::blit_simple(frame, palette, image, rect.ulx, rect.uly, true);

            // `SetCaption(caption, -1, 2)` keeps the default colours: gold on the up
            // picture, dark orange on the down one (`button.cpp:419-449`). The offsets
            // shrink the centering rectangle (they are not added to the label point).
            let (base, outline, shadow) = if !item.enabled {
                CAPTION_DISABLED
            } else if held {
                CAPTION_GOLD_DOWN
            } else {
                CAPTION_GOLD
            };
            let (x, y) = button_caption_position(rect, -1, 2, font, &item.caption);
            let drawn = draw_text_gnw_shadowed(
                frame,
                x,
                y,
                font,
                &item.caption,
                palette.rgba(base),
                palette.rgba(outline),
                palette.rgba(shadow),
            );

            if drawn > 0 {
                painted += 1;
            }
        }

        painted
    }
}

/// Result of a key in the menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuKey {
    /// `Esc` — close.
    Close,
    /// Item `index` (position or first letter of the label).
    Item(usize),
}

/// What to do with an input event in the open menu.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MenuEvent {
    /// The event does not concern the menu (mouse movement etc.).
    None,
    /// Hover over an item (for debug/frame highlight).
    Hover(Option<usize>),
    /// Close the menu (Esc, click outside, repeated click on the unit).
    Close,
    /// Activate item `index`.
    Item(usize),
}

/// Input event in the open menu — like C++ `Button` in the `WINDOW_MAIN_MAP` window.
///
/// A click **outside** the menu closes it (modality: the map receives no order).
pub fn menu_event(menu: &UnitMenu, event: crate::ui::InputEvent) -> MenuEvent {
    match event {
        crate::ui::InputEvent::MouseMove(x, y) => MenuEvent::Hover(menu.item_at(x, y)),
        crate::ui::InputEvent::MouseClick(x, y) => match menu.item_at(x, y) {
            Some(index) if menu.items[index].enabled => MenuEvent::Item(index),
            Some(_) => MenuEvent::None,
            None => MenuEvent::Close,
        },
        crate::ui::InputEvent::RightClick(..) => MenuEvent::Close,
        crate::ui::InputEvent::MouseRelease(..) => MenuEvent::None,
        // The double-click marker is a flag of the press that follows and is taken
        // by the session before the menu sees the press; the arm keeps the match
        // exhaustive.
        crate::ui::InputEvent::MouseDoubleClick(..) => MenuEvent::None,
        // The wheel zooms the map and closes the popup before the menu sees it
        // (`session_mouse_wheel`); the arm keeps the match exhaustive.
        crate::ui::InputEvent::MouseWheel(..) => MenuEvent::None,
        crate::ui::InputEvent::Key(key) => match menu.key(key) {
            Some(MenuKey::Close) => MenuEvent::Close,
            Some(MenuKey::Item(index)) => {
                if menu.items[index].enabled {
                    MenuEvent::Item(index)
                } else {
                    MenuEvent::None
                }
            }
            None => MenuEvent::None,
        },
    }
}

// ---------------------------------------------------------------------------
// Orders from the menu (packets 08, processors P1–P5)
// ---------------------------------------------------------------------------

/// Order packet (08) constructors — the **single** implementation lives in
/// `max_core::order_build` (`ai-plugin-design.md` §5.2, hybrid light).
///
/// The menu, the HUD and the external `PlayerDriver`s of `max_drivers` build their
/// orders with these very functions, so there is no second order semantics: a driver
/// fills the same payload levels from the same unit fields as a click does.
/// Re-exported here because the whole UI calls them through `unitmenu::…`.
pub use max_core::order_build::{
    order_for_unit, order_with_reaction_fire, p1_order, p2_order, p3_order,
};

// The `unitmenu` body is split by concern into private child
// modules (HR-2.2); their items are re-exported below, so the
// `crate::unitmenu::*` paths are unchanged.
mod assets;
mod init;
mod modes;
mod orders;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::assets::UnitMenuAssets;
pub use self::init::accepts_command_keys;
pub use self::init::builder_leaving_site;
pub use self::init::can_open;
pub use self::init::direct_screen;
pub use self::init::is_upgrade_available;
pub use self::init::item_index_by_key;
pub use self::init::items_for;
pub use self::init::DirectScreen;
pub use self::modes::cursor_mode_click;
pub use self::modes::enter_mode_click;
pub use self::modes::is_valid_stealth_target;
pub use self::modes::load_mode_applies;
pub use self::modes::load_mode_click;
pub use self::modes::stealth_mode_click;
pub use self::orders::activation_line;
pub use self::orders::clear_order;
pub use self::orders::disabled_line;
pub use self::orders::explode_order;
pub use self::orders::item_enabled;
pub use self::orders::removable_rubble;
pub use self::orders::roman_version;
pub use self::orders::upgrade_all_orders;
pub use self::orders::UpgradeAllReport;

/// Commando "capture" cursor mode — C++ `unit->cursor = 8`
/// (`CURSOR_ARROW_W`, `UnitsManager_Popup_OnClick_Steal`).
pub const CURSOR_STEAL: u8 = 8;
/// Commando "disable" cursor mode — C++ `unit->cursor = 9`
/// (`CURSOR_ARROW_NW`, `UnitsManager_Popup_OnClick_Disable`).
pub const CURSOR_DISABLE: u8 = 9;

#[cfg(test)]
#[path = "unitmenu_tests.rs"]
mod tests;
