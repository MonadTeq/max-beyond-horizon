//! Help window asset loading (`HELPFRAM`, buttons).
//!
//! Split from `helpmenu` under HR-2.2; behaviour-neutral.

use super::*;

/// Help window assets (`HELPFRAM` + `HELPOK` + `BLDUP__/BLDDWN`).
#[derive(Debug, Clone)]
pub struct HelpMenuAssets {
    /// `HELPFRAM` background 301×231.
    pub background: Option<BigImage>,
    /// `HELPOK_U/D` button 65×24 (Done/Keys).
    pub done: Option<MenuButtonPair>,
    /// `BLDUP__U/D` 18×17.
    pub up: Option<MenuButtonPair>,
    /// `BLDDWN_U/D` 18×17.
    pub down: Option<MenuButtonPair>,
}

impl HelpMenuAssets {
    /// Loads resources; a missing part is a warning, not an error.
    pub fn load(archive: &max_assets::res::ResArchive) -> Self {
        let simple = |name: &str| -> Option<SimpleImage> {
            let bytes = archive.read(name).ok()?;
            SimpleImage::decode(bytes).ok()
        };
        let pair = |up: &str, down: &str| -> Option<MenuButtonPair> {
            Some(MenuButtonPair::new(simple(up)?, simple(down)?))
        };

        Self {
            background: archive
                .read("HELPFRAM")
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok()),
            done: pair("HELPOK_U", "HELPOK_D"),
            up: pair("BLDUP__U", "BLDUP__D"),
            down: pair("BLDDWN_U", "BLDDWN_D"),
        }
    }

    /// Whether the background and the `Done` button are present.
    pub fn is_ready(&self) -> bool {
        self.background.is_some() && self.done.is_some()
    }
}
