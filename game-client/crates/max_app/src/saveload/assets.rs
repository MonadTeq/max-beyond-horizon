//! Save/load window asset loading (`SAVEPIC`, slot plates, buttons).
//!
//! Split from `saveload` under HR-2.2; behaviour-neutral.

use super::*;

/// Save/load window resources from `MAX.RES`.
#[derive(Debug, Clone)]
pub struct SaveLoadAssets {
    /// `LOADPIC` background 640×480.
    pub background: Option<BigImage>,
    /// `FILE1_UP/DN`…`FILE10UP/DN` pairs (index — page slot 0..9).
    pub slots: [Option<MenuButtonPair>; 10],
    /// `FNAME_UP/DN` — the file name plate inside a slot (40,16).
    pub name_plate: Option<MenuButtonPair>,
    /// `FTYPE_UP/DN` — the save type plate inside a slot (145,16).
    pub type_plate: Option<MenuButtonPair>,
    /// Page up (`MNUUAROU/D`).
    pub page_up: Option<MenuButtonPair>,
    /// Page down (`MNUDAROU/D`).
    pub page_down: Option<MenuButtonPair>,
    /// `Save` (`MNUBTN2U/D`, 132).
    pub save: Option<MenuButtonPair>,
    /// `Quit` (`MNUBTN3U/D`, 243).
    pub quit: Option<MenuButtonPair>,
    /// `Return`/`Cancel` (`MNUBTN4U/D`, 354).
    pub cancel: Option<MenuButtonPair>,
    /// `?` (`MNUBTN5U/D`, 465).
    pub help: Option<MenuButtonPair>,
    /// `Load` (`MNUBTN6U/D`, 514).
    pub load: Option<MenuButtonPair>,
}

impl SaveLoadAssets {
    /// Loads resources from the `MAX.RES` archive; a missing part is not an error.
    pub fn load(archive: &max_assets::res::ResArchive) -> Self {
        let pair = |up: &str, down: &str| -> Option<MenuButtonPair> {
            let up = SimpleImage::decode(archive.read(up).ok()?).ok()?;
            let down = SimpleImage::decode(archive.read(down).ok()?).ok()?;
            Some(MenuButtonPair::new(up, down))
        };
        let mut slots: [Option<MenuButtonPair>; 10] = Default::default();
        for (index, slot) in slots.iter_mut().enumerate() {
            // C++ `FILE1_UP + i`: the tenth resource has no underscore in its name.
            *slot = if index < 9 {
                pair(
                    &format!("FILE{}_UP", index + 1),
                    &format!("FILE{}_DN", index + 1),
                )
            } else {
                pair("FILE10UP", "FILE10DN")
            };
        }
        Self {
            background: archive
                .read("LOADPIC")
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok()),
            slots,
            name_plate: pair("FNAME_UP", "FNAME_DN"),
            type_plate: pair("FTYPE_UP", "FTYPE_DN"),
            page_up: pair("MNUUAROU", "MNUUAROD"),
            page_down: pair("MNUDAROU", "MNUDAROD"),
            save: pair("MNUBTN2U", "MNUBTN2D"),
            quit: pair("MNUBTN3U", "MNUBTN3D"),
            cancel: pair("MNUBTN4U", "MNUBTN4D"),
            help: pair("MNUBTN5U", "MNUBTN5D"),
            load: pair("MNUBTN6U", "MNUBTN6D"),
        }
    }

    /// Slot picture pair of a page.
    pub fn slot_pair(&self, index: usize) -> Option<&MenuButtonPair> {
        self.slots.get(index).and_then(Option::as_ref)
    }

    /// Whether there is a background or slot pictures (otherwise the window is drawn with frames).
    pub fn is_ready(&self) -> bool {
        self.background.is_some() && self.slots.iter().any(Option::is_some)
    }
}
