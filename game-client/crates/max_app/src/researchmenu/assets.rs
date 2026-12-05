//! Research window asset loading (`RSRCHPIC`, topic icons, buttons).
//!
//! Split from `researchmenu` under HR-2.2; behaviour-neutral.

use super::*;

/// Research screen assets.
#[derive(Debug, Clone)]
pub struct ResearchMenuAssets {
    /// `RSRCHPIC` background 360×331.
    pub background: Option<BigImage>,
    /// `I_HRDATK`/`I_SHOTS`/`I_RANGE`/`I_ARMOR`/`I_HITS`/`I_SPEED`/
    /// `I_SCAN`/`I_GOLD`.
    pub icons: [Option<SimpleImage>; RESEARCH_TOPIC_COUNT],
    /// `UPGLFT_U/D` 18×17.
    pub left: Option<MenuButtonPair>,
    /// `UPGLFT_X` 16×16.
    pub left_disabled: Option<SimpleImage>,
    /// `UPGRGT_U/D` 18×17.
    pub right: Option<MenuButtonPair>,
    /// `UPGRGT_X` 16×16.
    pub right_disabled: Option<SimpleImage>,
    /// `PRFSLIDE` 14×17.
    pub slider: Option<SimpleImage>,
    /// `DPTBAYUP/DN` 75×25 (Cancel/Done).
    pub cancel: Option<MenuButtonPair>,
    /// `DPTBAYUP/DN` 75×25 (Done; the same resource in C++).
    pub done: Option<MenuButtonPair>,
    /// `DPTHP_UP/DN` 31×26.
    pub help: Option<MenuButtonPair>,
}

impl ResearchMenuAssets {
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
                .read("RSRCHPIC")
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok()),
            icons: TOPIC_ICONS.map(simple),
            left: pair("UPGLFT_U", "UPGLFT_D"),
            left_disabled: simple("UPGLFT_X"),
            right: pair("UPGRGT_U", "UPGRGT_D"),
            right_disabled: simple("UPGRGT_X"),
            slider: simple("PRFSLIDE"),
            cancel: pair("DPTBAYUP", "DPTBAYDN"),
            done: pair("DPTBAYUP", "DPTBAYDN"),
            help: pair("DPTHP_UP", "DPTHP_DN"),
        }
    }

    /// Whether the background and the key buttons are present.
    pub fn is_ready(&self) -> bool {
        self.background.is_some() && self.done.is_some() && self.slider.is_some()
    }
}
