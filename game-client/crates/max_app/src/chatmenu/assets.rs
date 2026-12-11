//! Chat window asset loading (`CHATWNDO` + buttons).
//!
//! Split from `chatmenu` under HR-2.2; behaviour-neutral.

use super::*;
use crate::menu::MenuButtonPair;

/// The `CHATWNDO` window resources from `MAX.RES`.
#[derive(Debug, Clone)]
pub struct ChatMenuAssets {
    /// `CHATWNDO` 430×164 (big image with its own palette).
    pub background: Option<BigImage>,
    /// `Send` (`CHTSND_U/D`, 65×23).
    pub send: Option<MenuButtonPair>,
    /// `Cancel` (`CHTCAN_U/D`, 63×23).
    pub cancel: Option<MenuButtonPair>,
    /// `?` (`CHTHLP_U/D`, 27×23).
    pub help: Option<MenuButtonPair>,
    /// Team targets: Red, Green, Blue, Gray (`CHT*_U/D`, 31×27).
    pub teams: [Option<MenuButtonPair>; 4],
}

impl ChatMenuAssets {
    /// Loads the resources; a missing part is not an error (the window is not drawn).
    pub fn load(archive: &max_assets::res::ResArchive) -> Self {
        let simple = |name: &str| -> Option<max_assets::image::SimpleImage> {
            archive
                .read(name)
                .ok()
                .and_then(|bytes| max_assets::image::SimpleImage::decode(bytes).ok())
        };
        let pair = |up: &str, down: &str| -> Option<MenuButtonPair> {
            Some(MenuButtonPair::new(simple(up)?, simple(down)?))
        };

        Self {
            background: archive
                .read("CHATWNDO")
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok()),
            send: pair("CHTSND_U", "CHTSND_D"),
            cancel: pair("CHTCAN_U", "CHTCAN_D"),
            help: pair("CHTHLP_U", "CHTHLP_D"),
            teams: [
                pair("CHTRED_U", "CHTRED_D"),
                pair("CHTGRN_U", "CHTGRN_D"),
                pair("CHTBLU_U", "CHTBLU_D"),
                pair("CHTGRY_U", "CHTGRY_D"),
            ],
        }
    }

    /// The window background and the three action buttons are in place.
    pub fn is_ready(&self) -> bool {
        self.background.is_some() && self.send.is_some() && self.cancel.is_some()
    }

    /// The team target pair of slot `team` (`0..=3`).
    pub fn team(&self, team: usize) -> Option<&MenuButtonPair> {
        self.teams.get(team).and_then(|pair| pair.as_ref())
    }
}
