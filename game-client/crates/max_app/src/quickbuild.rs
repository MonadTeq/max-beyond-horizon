//! Quick build — the debug-only `QuickBuild` panel (`quickbuild.cpp`).
//!
//! # Oracle
//!
//! `QuickBuild_Menu()` (`quickbuild.cpp:151-337`) opens the `QWKBUILD` 416×345
//! window at `main_map + (20, 20)` = `(200, 38)` over `WINDOW_POPUP_BUTTONS`:
//!
//! * six 128×128 portrait slots at local `(8,7)`, `(145,7)`, `(280,7)`,
//!   `(8,167)`, `(145,167)`, `(280,167)` (`:63-69`);
//! * page down/up arrows `QWKDN_OF/ON`/`QWKUP_OF/ON` 24×24 at `(323,316)` /
//!   `(355,316)`; the team cycle `QWKBUILD` `QWKCN_OF/ON` at `(291,316)` and the
//!   cancel `QWKCN_OF/ON` at `(387,316)` (`:70-73`);
//! * the selected team digit `0..5` at `(260,330)` (`:80-118`):
//!   `0` = the active player team, `1..5` = a specific team
//!   (RED/GREEN/BLUE/GRAY/ALIEN, `:300-302`);
//! * pages hold six portraits, each drawn as the first FLIC frame of the type
//!   plus its singular name (`QuickBuild_MenuDrawPortraits`, `:120-149`);
//! * `QuickBuild_IsUnitValid` (`:339-351`): every `UNIT_START..UNIT_END` type
//!   except `MISSILE_UNIT`/`EXPLODING` and the slabs/cones/tape.
//!
//! Picking a slot (`1003..1008`, `:280-315`) stores the type, ends the panel loop,
//! spawns the preview unit with `ORDER_IDLE` so the AI ignores it and moves it
//! under the mouse. While the preview is active the mouse-move handler
//! (`game_manager.cpp:6578-6582`) follows the cursor; a left click validates the
//! cell (`QuickBuild_IsPlacementValid`, `:353-481`) and deploys through
//! `GameManager_DeployUnit`, a right click gives an existing target unit an
//! `ORDER_BUILD` (`QuickBuild_ProcessClick`, `:565-595`).
//!
//! `Esc` with the preview active reopens the panel (`game_manager.cpp:5459-5465`);
//! the panel itself is opened with `Alt+Z` (`:5552-5564`). **Both are inside
//! `#if !defined(NDEBUG)`** — quick build is a debug/cheat feature of the Klei
//! port, absent from release builds. The Rust port keeps the same gate:
//! [`QUICK_BUILD_ENABLED`] is `cfg!(debug_assertions)`.
//!
//! # Port notes
//!
//! * the panel and the preview are UI state (`App::quick_build`,
//!   `App::quick_build_preview`): no `Command` is issued by the panel itself;
//! * the preview unit is a real unit (as in C++): `spawn_unit` + `ORDER_IDLE`,
//!   moved by the pointer. Placing it is the only simulation change;
//! * a deploy in a lockstep match also queues packet 14
//!   (`Command::Deploy(Packet14DeployUnit)`) for the peers, like the oracle's
//!   `Remote_SendNetPacket_14`; the receiving apply path is a separate item.

use max_assets::flic::FlicFrame;
use max_core::enums::{unit_flags, UnitOrder, UnitOrderState};
use max_core::geo::Point;
use max_core::team::TeamId;
use max_core::universe::{Dispatcher, StateRef};
use max_core::UnitType;
use max_render::buffer::{PixelRect, Rgba, RgbaBuffer};
use max_render::text::{draw_text_gnw, GnwFontId};

use crate::local::SessionLocal;
use crate::menu::{draw_big_image_at, draw_image_button, MenuButtonPair};
use crate::panels::UiPalette;
use crate::ui::{InputEvent, Key};

mod assets;
mod placement;

pub use self::assets::QuickBuildAssets;
pub use self::placement::is_placement_valid;
pub(crate) use self::placement::target_unit;

/// Debug gate of the feature — the oracle's `#if !defined(NDEBUG)`
/// (`game_manager.cpp:5459-5465`, `:5552-5564`).
pub const QUICK_BUILD_ENABLED: bool = cfg!(debug_assertions);

/// Panel size (`quickbuild.cpp:154-155`).
pub const WINDOW_SIZE: (i32, i32) = (416, 345);
/// Panel position: `main_map + (20, 20)` (`quickbuild.cpp:175`) — the map area
/// starts at `(180, 18)`.
pub const WINDOW_RECT: PixelRect = PixelRect::new(180 + 20, 18 + 20, 416, 345);
/// Slots per page (`MENU_QUICK_BUILD_UNIT_SLOTS`, `quickbuild.cpp:42`).
pub const SLOTS_PER_PAGE: usize = 6;
/// The six portrait slots (`quickbuild.cpp:63-69`).
pub const SLOT_RECTS: [PixelRect; SLOTS_PER_PAGE] = [
    PixelRect::new(8, 7, 128, 128),
    PixelRect::new(145, 7, 128, 128),
    PixelRect::new(280, 7, 128, 128),
    PixelRect::new(8, 167, 128, 128),
    PixelRect::new(145, 167, 128, 128),
    PixelRect::new(280, 167, 128, 128),
];
/// Page up (`QWKUP_OF/ON`, `(355, 316)`).
pub const PAGE_UP_RECT: PixelRect = PixelRect::new(355, 316, 24, 24);
/// Page down (`QWKDN_OF/ON`, `(323, 316)`).
pub const PAGE_DOWN_RECT: PixelRect = PixelRect::new(323, 316, 24, 24);
/// Team cycle (`QWKCN_OF/ON`, `(291, 316)`).
pub const TEAM_RECT: PixelRect = PixelRect::new(291, 316, 24, 24);
/// Cancel (`QWKCN_OF/ON`, `(387, 316)`).
pub const CANCEL_RECT: PixelRect = PixelRect::new(387, 316, 24, 24);
/// The team digit (`win_print(..., 20, 260, 330, ...)`, `quickbuild.cpp:117`).
pub const TEAM_DIGIT: PixelRect = PixelRect::new(260, 330, 20, 12);
/// Team digit color index by selection (`quickbuild.cpp:87-115`).
pub const TEAM_COLORS: [u8; 6] = [0x20, 0x01, 0x02, 0x03, 0xFF, 0xFF];
/// The yellow index used for ALIEN (`COLOR_YELLOW`).
pub const YELLOW: u8 = 0xFF;

/// What an input event did in the panel or with the preview.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum QuickBuildAction {
    /// Nothing.
    None,
    /// Close the panel (`Esc`/`Cancel`).
    Close,
    /// A slot was picked: the caller spawns the preview.
    Pick(UnitType),
}

/// State of the open `QWKBUILD` panel.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickBuildMenu {
    /// The buildable types in [`UnitType`] order (`QuickBuild_IsUnitValid`).
    pub units: Vec<UnitType>,
    /// Index of the first slot of the page.
    pub page: usize,
    /// Selected team `0..=5` (`QuickBuild_SelectedTeam`).
    pub team: u8,
}

impl QuickBuildMenu {
    /// The panel with the filtered buildable list.
    pub fn new(_state: &StateRef<'_>) -> Self {
        Self {
            units: valid_units(),
            page: 0,
            team: 0,
        }
    }

    /// The six types of the current page (empty slots are absent).
    pub fn page_units(&self) -> &[UnitType] {
        let end = (self.page + SLOTS_PER_PAGE).min(self.units.len());
        &self.units[self.page.min(self.units.len())..end]
    }

    /// `QuickBuild_SelectedTeam`: a deploy team, `0` — the active player team.
    pub fn spawn_team(&self, player: TeamId) -> TeamId {
        if self.team == 0 {
            player
        } else {
            TeamId(self.team - 1)
        }
    }

    /// Control code under `(x, y)` (frame pixels).
    pub fn control_at(&self, x: i32, y: i32) -> Option<u8> {
        if !WINDOW_RECT.contains(x, y) {
            return None;
        }
        let local = (x - WINDOW_RECT.ulx, y - WINDOW_RECT.uly);

        if PAGE_UP_RECT.contains(local.0, local.1) {
            return Some(1);
        }
        if PAGE_DOWN_RECT.contains(local.0, local.1) {
            return Some(2);
        }
        if TEAM_RECT.contains(local.0, local.1) {
            return Some(3);
        }
        if CANCEL_RECT.contains(local.0, local.1) {
            return Some(4);
        }
        for (index, rect) in SLOT_RECTS.iter().enumerate() {
            if rect.contains(local.0, local.1) {
                return Some(10 + index as u8);
            }
        }

        None
    }

    /// Handles one event. Page/team clicks are applied here; a slot pick is
    /// returned so the caller can spawn the preview.
    pub fn input(&mut self, event: InputEvent) -> QuickBuildAction {
        match event {
            InputEvent::Key(Key::Escape) => QuickBuildAction::Close,
            InputEvent::MouseClick(x, y) => match self.control_at(x, y) {
                Some(1) => {
                    if self.page >= SLOTS_PER_PAGE {
                        self.page -= SLOTS_PER_PAGE;
                    }
                    QuickBuildAction::None
                }
                Some(2) => {
                    if self.page + SLOTS_PER_PAGE < self.units.len() {
                        self.page += SLOTS_PER_PAGE;
                    }
                    QuickBuildAction::None
                }
                Some(3) => {
                    // `QuickBuild_SelectedTeam = (selected + 1) % 6`.
                    self.team = (self.team + 1) % 6;
                    QuickBuildAction::None
                }
                Some(4) => QuickBuildAction::Close,
                Some(slot @ 10..=15) => {
                    let index = slot - 10;
                    match self.page_units().get(index as usize) {
                        Some(unit_type) => QuickBuildAction::Pick(*unit_type),
                        None => QuickBuildAction::None,
                    }
                }
                _ => QuickBuildAction::None,
            },
            InputEvent::MouseMove(..)
            | InputEvent::MouseRelease(..)
            | InputEvent::MouseDoubleClick(..)
            | InputEvent::RightClick(..)
            | InputEvent::MouseWheel(..)
            | InputEvent::Key(_) => QuickBuildAction::None,
        }
    }

    /// Draws the panel over the map.
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        assets: &QuickBuildAssets,
        flics: &crate::assets::Assets,
    ) -> u32 {
        let Some(background) = assets.background.as_ref() else {
            return 0;
        };
        let palette = UiPalette::from_big_image(background);
        let font = GnwFontId::Font5.font();
        let mut painted = 0;

        painted += draw_big_image_at(
            frame,
            background,
            &palette,
            (WINDOW_RECT.ulx, WINDOW_RECT.uly),
            WINDOW_RECT,
        );

        // Portraits and names (`QuickBuild_MenuDrawPortraits`, `:120-149`).
        for (slot, rect) in SLOT_RECTS.iter().enumerate() {
            let Some(unit_type) = self.page_units().get(slot).copied() else {
                // An empty slot: a black rectangle and a disabled button.
                frame.fill_rect(
                    PixelRect::new(
                        WINDOW_RECT.ulx + rect.ulx,
                        WINDOW_RECT.uly + rect.uly,
                        rect.width,
                        rect.height,
                    ),
                    Rgba::BLACK,
                );
                painted += 1;
                continue;
            };

            // The first FLIC frame (`flicsmgr_construct(..., animate = false)`).
            if let Some(flic) = flics.flic(unit_type) {
                if let Ok(frames) = flic.decode_all() {
                    if let Some(frame_pixels) = frames.first() {
                        painted += blit_flic(
                            frame,
                            &palette,
                            frame_pixels,
                            WINDOW_RECT.ulx + rect.ulx,
                            WINDOW_RECT.uly + rect.uly,
                            *rect,
                        );
                    }
                }
            }

            let name = crate::buildmenu::unit_name(unit_type);
            let name = fit_name(name, rect.width - 2, font);
            painted += draw_text_gnw(
                frame,
                WINDOW_RECT.ulx + rect.ulx,
                WINDOW_RECT.uly + rect.uly + rect.height,
                font,
                &name,
                palette.rgba(0x20),
            )
            .max(0) as u32;
        }

        // Page/team/cancel buttons (`quickbuild.cpp:70-73`).
        painted += draw_pair(frame, &palette, assets.up.as_ref(), PAGE_UP_RECT, false);
        painted += draw_pair(frame, &palette, assets.down.as_ref(), PAGE_DOWN_RECT, false);
        painted += draw_pair(
            frame,
            &palette,
            assets.cancel.as_ref(),
            TEAM_RECT,
            self.team != 0,
        );
        painted += draw_pair(frame, &palette, assets.cancel.as_ref(), CANCEL_RECT, false);

        // Team digit (`QuickBuild_DrawTeamIndicator`, `:80-118`).
        let color = TEAM_COLORS[usize::from(self.team.min(5))];
        painted += draw_text_gnw(
            frame,
            WINDOW_RECT.ulx + TEAM_DIGIT.ulx,
            WINDOW_RECT.uly + TEAM_DIGIT.uly,
            font,
            &self.team.to_string(),
            palette.rgba(color),
        )
        .max(0) as u32;

        painted
    }
}

/// Positions of the preview unit's state inside the simulation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QuickBuildPreview {
    /// The preview unit.
    pub unit: max_core::unit::UnitId,
    /// The picked type (`QuickBuild_UnitId`).
    pub unit_type: UnitType,
    /// `QuickBuild_SelectedTeam` at pick time (`0` — the active player team).
    pub team: u8,
}

// ---------------------------------------------------------------------------
// Integration with the application
// ---------------------------------------------------------------------------

impl<D: Dispatcher> crate::App<D> {
    /// The open quick-build panel, if any.
    pub fn quick_build(&self) -> Option<&QuickBuildMenu> {
        self.quick_build.as_ref()
    }

    /// The cursor-following preview unit, if any (`QuickBuild_PreviewUnit`).
    pub fn quick_build_preview(&self) -> Option<&QuickBuildPreview> {
        self.quick_build_preview.as_ref()
    }

    /// Opens the panel with `Alt+Z` (`game_manager.cpp:5552-5564`).
    ///
    /// Returns `false` in a release build (`QUICK_BUILD_ENABLED`) or when the
    /// panel is already open.
    pub fn open_quick_build(&mut self) -> bool {
        if !QUICK_BUILD_ENABLED || self.quick_build.is_some() {
            return false;
        }

        self.quick_build = Some(QuickBuildMenu::new(&self.state_ref()));

        true
    }

    /// Closes the panel (`Esc`/`Cancel`), keeping the preview.
    pub fn close_quick_build(&mut self) {
        self.quick_build = None;
    }

    /// Input in the open panel. A pick spawns the preview and closes the panel.
    pub fn quick_build_input(&mut self, event: InputEvent) -> QuickBuildAction {
        let Some(mut menu) = self.quick_build.take() else {
            return QuickBuildAction::None;
        };
        let action = menu.input(event);

        match &action {
            QuickBuildAction::None => {
                self.quick_build = Some(menu);
            }
            QuickBuildAction::Close => {
                self.play_sfx(crate::sfx::Sfx::Cancel);
            }
            QuickBuildAction::Pick(unit_type) => {
                let unit_type = *unit_type;
                let team = menu.team;
                self.play_sfx(crate::sfx::Sfx::Done);
                self.spawn_quick_build_preview(unit_type, team);
            }
        }

        action
    }

    /// `QuickBuild_MenuUnitSelect` of the picked slot: spawns the preview unit at
    /// the cursor (or at the map center) with `ORDER_IDLE`.
    fn spawn_quick_build_preview(&mut self, unit_type: UnitType, selected_team: u8) {
        self.remove_quick_build_preview();

        let team = deploy_team(selected_team, self.player_team());
        let cell = self
            .cursor_map_cell()
            .filter(|cell| self.free_cell(*cell, unit_type))
            .unwrap_or_else(|| self.free_cell_near_center(unit_type));
        let flags = max_core::access::unit_type_flags(unit_type);
        let Some(id) = self.universe.spawn_unit(unit_type, team, cell, flags) else {
            return;
        };

        if let Some(unit) = self.universe.unit_mut(id) {
            // `QuickBuild_PreviewUnit->SetOrder(ORDER_IDLE)`: the AI ignores the
            // preview (`game_manager.cpp:6578-6582`).
            unit.orders = UnitOrder::Idle;
            unit.state = UnitOrderState::ExecutingOrder;
            unit.set_visible_to_team(team, true);
        }

        self.quick_build_preview = Some(QuickBuildPreview {
            unit: id,
            unit_type,
            team: selected_team,
        });
    }

    /// Removes the preview unit (`GameManager_MenuUnitSelect(nullptr)`).
    pub fn remove_quick_build_preview(&mut self) -> bool {
        let Some(preview) = self.quick_build_preview.take() else {
            return false;
        };

        self.universe.destroy_unit(preview.unit);

        true
    }

    /// Keeps the preview under the mouse (`QuickBuild_MenuActive` mouse-move,
    /// `game_manager.cpp:6578-6582`).
    pub fn move_quick_build_preview(&mut self) -> bool {
        let Some(preview) = self.quick_build_preview else {
            return false;
        };
        let Some(cell) = self.cursor_map_cell() else {
            return false;
        };

        let tile = max_core::unit_order::GFX_MAP_TILE_SIZE as u16;

        if let Some(unit) = self.universe.unit_mut(preview.unit) {
            unit.grid = cell;
            unit.x = cell.x.max(0) as u16 * tile;
            unit.y = cell.y.max(0) as u16 * tile;
        }

        true
    }

    /// Places the picked type at the cell (`GameManager_DeployUnit`,
    /// `quickbuild.cpp:565-595`). Returns `false` for an invalid cell.
    pub fn deploy_quick_build(&mut self) -> bool
    where
        crate::App<D>: SessionLocal,
    {
        let Some(preview) = self.quick_build_preview else {
            return false;
        };
        let team = deploy_team(preview.team, self.player_team());
        let Some(cell) = self.cursor_map_cell() else {
            return false;
        };

        if !is_placement_valid(&self.state_ref(), preview.unit_type, team, cell) {
            self.play_sfx(crate::sfx::Sfx::Cancel);

            return false;
        }

        let flags = max_core::access::unit_type_flags(preview.unit_type);
        let Some(id) = self
            .universe
            .spawn_unit(preview.unit_type, team, cell, flags)
        else {
            return false;
        };

        // `Remote_SendNetPacket_14` of the oracle (`quickbuild.cpp:586-590`): the
        // deploy reaches the peers as packet 14. The local spawn above is the
        // deploying client's copy; the receiving apply path is a separate item.
        if self.session_channel().is_lockstep() {
            self.hud_mut()
                .pending
                .push(max_core::input::Command::Deploy(
                    max_core::input::Packet14DeployUnit {
                        team,
                        unit_type: preview.unit_type,
                        grid: cell,
                    },
                ));
        }

        let player = self.player_team();
        if let Some(unit) = self.universe.unit_mut(id) {
            unit.set_visible_to_team(player, true);
        }
        self.play_sfx(crate::sfx::Sfx::Click);

        true
    }

    /// The map cell under the pointer, in the map window.
    pub(crate) fn cursor_map_cell(&self) -> Option<Point> {
        let (x, y) = self.scroll.pointer()?;
        let (map_x, map_y) = if self.chrome_active() {
            crate::panels::screen_to_map(x, y)?
        } else {
            (x, y)
        };
        let (grid_x, grid_y) = self.map_viewport().screen_to_grid(map_x, map_y);

        if grid_x < 0
            || grid_y < 0
            || grid_x >= max_core::geo::MAP_WIDTH
            || grid_y >= max_core::geo::MAP_HEIGHT
        {
            return None;
        }

        Some(Point::new(grid_x, grid_y))
    }

    /// A cell where the type fits (the same free-cell scan as the QA spawn).
    fn free_cell(&self, cell: Point, unit_type: UnitType) -> bool {
        let size = max_core::production::footprint(unit_type);

        (0..size).all(|dy| {
            (0..size).all(|dx| {
                let point = Point::new(cell.x + dx, cell.y + dy);
                self.state_ref().map().index(point.x, point.y).is_some()
                    && self.state_ref().units_at(point).is_empty()
            })
        })
    }

    fn free_cell_near_center(&self, unit_type: UnitType) -> Point {
        let center = Point::new(max_core::geo::MAP_WIDTH / 2, max_core::geo::MAP_HEIGHT / 2);

        for radius in 0..=8 {
            for dy in -radius..=radius {
                for dx in -radius..=radius {
                    let cell = Point::new(center.x + dx, center.y + dy);

                    if self.free_cell(cell, unit_type) {
                        return cell;
                    }
                }
            }
        }

        center
    }
}

/// The buildable types (`QuickBuild_IsUnitValid`, `quickbuild.cpp:339-351`).
pub fn valid_units() -> Vec<UnitType> {
    UnitType::ALL
        .iter()
        .copied()
        .filter(|unit_type| {
            let flags = max_core::access::unit_type_flags(*unit_type);

            flags & (unit_flags::MISSILE_UNIT | unit_flags::EXPLODING) == 0
                && !matches!(
                    unit_type,
                    UnitType::LargeSlab
                        | UnitType::SmallSlab
                        | UnitType::LargeCones
                        | UnitType::SmallCones
                        | UnitType::LargeTape
                        | UnitType::SmallTape
                )
        })
        .collect()
}

/// The type is a valid target for a right-click build order (`QuickBuild_GetTargetUnit`,
/// `quickbuild.cpp:514-563`).
pub(crate) fn quick_build_target_for(
    state: &StateRef<'_>,
    preview: Option<&QuickBuildPreview>,
    cell: Point,
    player: TeamId,
    selected_team: u8,
) -> Option<max_core::unit::UnitId> {
    let team = if selected_team == 0 {
        player
    } else {
        TeamId(selected_team - 1)
    };

    target_unit(state, preview.map(|preview| preview.unit), cell, team)
}

/// A right-click on the preview gives the target unit an `ORDER_BUILD`
/// (`quickbuild.cpp:565-595`). Returns the unit the order went to.
pub fn quick_build_build_order<D: Dispatcher>(
    app: &mut crate::App<D>,
    cell: Point,
) -> Option<max_core::unit::UnitId> {
    let preview = app.quick_build_preview().copied();
    let selected_team = preview.map_or(0, |preview| preview.team);
    let player = app.player_team();
    let state = app.state_ref();
    let target = quick_build_target_for(&state, preview.as_ref(), cell, player, selected_team)
        .or_else(|| {
            // `QuickBuild_ProcessClick`: a right click on a unit under the cursor
            // uses it directly.
            let unit = preview.map(|preview| preview.unit);

            target_unit(&state, unit, cell, player)
        })?;

    app.universe
        .set_order(target, UnitOrder::Build, UnitOrderState::BuildClearing);

    Some(target)
}

/// Team of the deploy (`QuickBuild_SelectedTeam`): `0` — the player, `1..5` — a
/// specific team.
pub(crate) fn deploy_team(selected: u8, player: TeamId) -> TeamId {
    if selected == 0 {
        player
    } else {
        TeamId(selected - 1)
    }
}

/// [`draw_pair`] at a window-local rectangle.
fn draw_pair(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    pair: Option<&MenuButtonPair>,
    rect: PixelRect,
    pressed: bool,
) -> u32 {
    let frame_rect = PixelRect::new(
        WINDOW_RECT.ulx + rect.ulx,
        WINDOW_RECT.uly + rect.uly,
        rect.width,
        rect.height,
    );
    let Some(pair) = pair else {
        frame.fill_rect(frame_rect, palette.rgba(0x17));

        return 1;
    };

    draw_image_button(
        frame,
        palette,
        pair.image(pressed),
        pair.image(true),
        frame_rect,
        "",
        false,
    )
}

/// Blits one FLIC frame into a slot with the window palette.
fn blit_flic(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    flic: &FlicFrame,
    x: i32,
    y: i32,
    slot: PixelRect,
) -> u32 {
    let width = flic.width.min(slot.width as usize);
    let height = flic.height.min(slot.height as usize);
    let mut painted = 0;

    for row in 0..height {
        for column in 0..width {
            let index = flic.pixels[row * flic.width + column];

            if frame.set(x + column as i32, y + row as i32, palette.rgba(index)) {
                painted += 1;
            }
        }
    }

    painted
}

/// Truncates a slot name to the portrait width (`GNW_TEXT_ALLOW_TRUNCATED`).
fn fit_name(text: &str, max_width: i32, font: &max_render::text::GnwFont) -> String {
    if font.text_width(text) <= max_width {
        return text.to_string();
    }
    let mut out = text.to_string();
    while !out.is_empty() && font.text_width(&format!("{out}..")) > max_width {
        out.pop();
    }

    format!("{out}..")
}

#[cfg(test)]
#[path = "quickbuild_tests.rs"]
mod tests;
