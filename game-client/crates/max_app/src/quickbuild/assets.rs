//! Quick-build asset loading (`QWKBUILD` + arrows/cancel).
//!
//! Split from `quickbuild` under HR-2.2; behaviour-neutral.

use max_assets::image::BigImage;

use crate::menu::MenuButtonPair;

/// Resources of the `QWKBUILD` panel (`quickbuild.cpp:70-73`, `:185-222`).
#[derive(Debug, Clone)]
pub struct QuickBuildAssets {
    /// `QWKBUILD` 416×345 (big image with its own palette).
    pub background: Option<BigImage>,
    /// Page up (`QWKUP_OF`/`QWKUP_ON`, 24×24).
    pub up: Option<MenuButtonPair>,
    /// Page down (`QWKDN_OF`/`QWKDN_ON`, 24×24).
    pub down: Option<MenuButtonPair>,
    /// Team cycle and cancel (`QWKCN_OF`/`QWKCN_ON`, 24×24).
    pub cancel: Option<MenuButtonPair>,
}

impl QuickBuildAssets {
    /// Loads the resources; a missing part is not an error (the panel is not drawn).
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
                .read("QWKBUILD")
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok()),
            up: pair("QWKUP_OF", "QWKUP_ON"),
            down: pair("QWKDN_OF", "QWKDN_ON"),
            cancel: pair("QWKCN_OF", "QWKCN_ON"),
        }
    }

    /// The background and the paging buttons are in place.
    pub fn is_ready(&self) -> bool {
        self.background.is_some() && self.up.is_some() && self.down.is_some()
    }
}
