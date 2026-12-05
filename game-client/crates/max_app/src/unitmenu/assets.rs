//! Unit menu asset loading (`MENUPIC`, cursor icons).
//!
//! Split from `unitmenu` under HR-2.2; behaviour-neutral.

use super::*;

/// Menu pictures: `UNTBTN_U` (released) and `UNTBTN_D` (pressed), 42×21.
#[derive(Debug, Clone)]
pub struct UnitMenuAssets {
    /// Released button.
    pub up: Option<SimpleImage>,
    /// Pressed button (C++: `state[i]` → `image_up = UNTBTN_D`).
    pub down: Option<SimpleImage>,
}

impl UnitMenuAssets {
    /// Loads `UNTBTN_U/D` from `MAX.RES` (missing — `None`, the menu is not drawn).
    pub fn load(max_res: &max_assets::ResArchive) -> Self {
        Self {
            up: max_res
                .read("UNTBTN_U")
                .ok()
                .and_then(|bytes| SimpleImage::decode(bytes).ok()),
            down: max_res
                .read("UNTBTN_D")
                .ok()
                .and_then(|bytes| SimpleImage::decode(bytes).ok()),
        }
    }

    /// Both pictures are loaded.
    pub fn is_ready(&self) -> bool {
        self.up.is_some() && self.down.is_some()
    }
}
