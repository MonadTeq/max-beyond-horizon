//! Cursor image lookup from the context and the simple cursor images.
//!
//! Split from `cursor` under HR-2.2; behaviour-neutral.

use super::*;

/// Cursor for a context — like `Cursor_SetCursor` in `game_manager.cpp:6449-6468`.
pub const fn cursor_for_context(context: CursorContext) -> CursorId {
    match context {
        CursorContext::Menu | CursorContext::Panel | CursorContext::Minimap => CursorId::Hand,
        CursorContext::MapIdle => CursorId::Hand,
        CursorContext::MapSelected(CursorHover::Friend) => CursorId::Friend,
        CursorContext::MapSelected(CursorHover::Enemy) => CursorId::Enemy,
        CursorContext::MapSelected(CursorHover::Empty) => CursorId::UnitGo,
        CursorContext::Order { valid: true } => CursorId::UnitGo,
        CursorContext::Order { valid: false } => CursorId::UnitNoGo,
        CursorContext::Load { valid: true } => CursorId::Load,
        CursorContext::Load { valid: false } => CursorId::UnitNoGo,
        CursorContext::Steal { valid: true } => CursorId::Steal,
        CursorContext::Steal { valid: false } => CursorId::UnitNoGo,
        CursorContext::Disable { valid: true } => CursorId::Disable,
        CursorContext::Disable { valid: false } => CursorId::UnitNoGo,
        CursorContext::Targeting { valid: true } => CursorId::Enemy,
        CursorContext::Targeting { valid: false } => CursorId::UnitNoGo,
        CursorContext::BuildSite { valid: true } => CursorId::Map2,
        CursorContext::BuildSite { valid: false } => CursorId::UnitNoGo,
        CursorContext::Help => CursorId::Help,
    }
}

/// RGBA cursor frame with a hotspot — for `Cursor::from_surface` (SDL3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CursorImage {
    /// Frame width.
    pub width: u32,
    /// Frame height.
    pub height: u32,
    /// Hotspot x (`Cursor_Descriptor::ulx`).
    pub hot_x: i32,
    /// Hotspot y (`Cursor_Descriptor::uly`).
    pub hot_y: i32,
    /// RGBA8 pixels (`width * height * 4`), transparent — alpha 0.
    pub rgba: Vec<u8>,
}

impl CursorImage {
    /// RGBA pixel by frame coordinates.
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }

        let offset = (y as usize * self.width as usize + x as usize) * 4;

        self.rgba
            .get(offset..offset + 4)
            .map(|pixel| [pixel[0], pixel[1], pixel[2], pixel[3]])
    }
}

/// Prepares the cursor frame for SDL: window palette indices → RGBA.
///
/// Returns `None` if the cursor was not loaded or there is no frame.
pub fn cursor_image(
    cursors: &CursorSet,
    palette: &PaletteRgba,
    id: CursorId,
    frame: usize,
) -> Option<CursorImage> {
    cursor_image_with_attack_power(cursors, palette, id, frame, None)
}
