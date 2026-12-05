//! Allocation window asset loading (`ALLOCPIC`, bars, buttons).
//!
//! Split from `allocmenu` under HR-2.2; behaviour-neutral.

use super::*;

/// Extraction allocation dialog assets.
#[derive(Debug, Clone)]
pub struct AllocMenuAssets {
    /// `ALLOCFRM` background 640×480.
    pub background: Option<BigImage>,
    /// `LFARO_OF`/`LFARO_ON` 28×29.
    pub left: Option<MenuButtonPair>,
    /// `RTARO_OF`/`RTARO_ON` 28×29.
    pub right: Option<MenuButtonPair>,
    /// `BARRAW` 241×32.
    pub bar_raw: Option<SimpleImage>,
    /// `BARFUEL` 273×33.
    pub bar_fuel: Option<SimpleImage>,
    /// `BARGOLD` 241×33.
    pub bar_gold: Option<SimpleImage>,
    /// `BARTAPE` 240×30.
    pub tape: Option<SimpleImage>,
    /// `MNUBTN5U/D` 48×40 (`?`).
    pub help: Option<MenuButtonPair>,
    /// `MNUBTN6U/D` 109×40 (`Done`).
    pub done: Option<MenuButtonPair>,
}

impl AllocMenuAssets {
    /// Loads the dialog resources; a missing part is a warning, not an error.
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
                .read("ALLOCFRM")
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok()),
            left: pair("LFARO_OF", "LFARO_ON"),
            right: pair("RTARO_OF", "RTARO_ON"),
            bar_raw: simple("BARRAW"),
            bar_fuel: simple("BARFUEL"),
            bar_gold: simple("BARGOLD"),
            tape: simple("BARTAPE"),
            help: pair("MNUBTN5U", "MNUBTN5D"),
            done: pair("MNUBTN6U", "MNUBTN6D"),
        }
    }

    /// Whether the background and the key bar pictures are present.
    pub fn is_ready(&self) -> bool {
        self.background.is_some() && self.bar_raw.is_some() && self.tape.is_some()
    }

    /// Fill texture for the resource.
    pub fn bar(&self, kind: MiningKind) -> Option<&SimpleImage> {
        match kind {
            MiningKind::Raw => self.bar_raw.as_ref(),
            MiningKind::Fuel => self.bar_fuel.as_ref(),
            MiningKind::Gold => self.bar_gold.as_ref(),
        }
    }
}
