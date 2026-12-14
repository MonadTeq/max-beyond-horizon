//! Upgrade window asset loading (`UGPIC`, arrows, buttons).
//!
//! Split from `upgrademenu` under HR-2.2; behaviour-neutral.

use super::*;

/// Upgrade screen assets from `MAX.RES`.
#[derive(Debug, Clone)]
pub struct UpgradeMenuAssets {
    /// `UPGRADE` background 640×480.
    pub background: Option<BigImage>,
    /// Left arrow `UPGLFT_U/D`.
    pub left: Option<SimpleImage>,
    /// `UPGLFT_X` — unavailable.
    pub left_disabled: Option<SimpleImage>,
    /// Right arrow `UPGRGT_U/D`.
    pub right: Option<SimpleImage>,
    /// `UPGRGT_X`.
    pub right_disabled: Option<SimpleImage>,
    /// Gold icon `I_GOLD`.
    pub gold_icon: Option<SimpleImage>,
    /// `BLDUP__U/D`.
    pub scroll_up: Option<MenuButtonPair>,
    /// `BLDUP__X` — the page is already at the top.
    pub scroll_up_disabled: Option<SimpleImage>,
    /// `BLDDWN_U/D`.
    pub scroll_down: Option<MenuButtonPair>,
    /// `BLDDWN_X` — the page is already at the bottom.
    pub scroll_down_disabled: Option<SimpleImage>,
    /// `BLDDES_U/D`.
    pub description: Option<MenuButtonPair>,
    /// `BLDONE_U/D`.
    pub done: Option<MenuButtonPair>,
    /// `BLDHLP_U/D`.
    pub help: Option<MenuButtonPair>,
    /// `BLDCAN_U/D`.
    pub cancel: Option<MenuButtonPair>,
    /// `SELGRD_U/D`.
    pub filter_ground: Option<MenuButtonPair>,
    /// `SELAIR_U/D`.
    pub filter_air: Option<MenuButtonPair>,
    /// `SELSEA_U/D`.
    pub filter_sea: Option<MenuButtonPair>,
    /// `SELBLD_U/D`.
    pub filter_building: Option<MenuButtonPair>,
    /// `SELCBT_U/D`.
    pub filter_combat: Option<MenuButtonPair>,
}

impl UpgradeMenuAssets {
    /// Loads the resources; a missing part is a warning, not an error.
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
                .read("UPGRADE")
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok()),
            left: simple("UPGLFT_U"),
            left_disabled: simple("UPGLFT_X"),
            right: simple("UPGRGT_U"),
            right_disabled: simple("UPGRGT_X"),
            gold_icon: simple("I_GOLD"),
            scroll_up: pair("BLDUP__U", "BLDUP__D"),
            scroll_up_disabled: simple("BLDUP__X"),
            scroll_down: pair("BLDDWN_U", "BLDDWN_D"),
            scroll_down_disabled: simple("BLDDWN_X"),
            description: pair("BLDDES_U", "BLDDES_D"),
            done: pair("BLDONE_U", "BLDONE_D"),
            help: pair("BLDHLP_U", "BLDHLP_D"),
            cancel: pair("BLDCAN_U", "BLDCAN_D"),
            filter_ground: pair("SELGRD_U", "SELGRD_D"),
            filter_air: pair("SELAIR_U", "SELAIR_D"),
            filter_sea: pair("SELSEA_U", "SELSEA_D"),
            filter_building: pair("SELBLD_U", "SELBLD_D"),
            filter_combat: pair("SELCBT_U", "SELCBT_D"),
        }
    }

    /// Whether the background and the key buttons are present.
    pub fn is_ready(&self) -> bool {
        self.background.is_some() && self.done.is_some() && self.cancel.is_some()
    }
}
