//! Reports window asset loading (`REPORTS`, buttons, checkboxes).
//!
//! Split from `reports` under HR-2.2; behaviour-neutral.

use super::*;

/// Resources of the reports screen (`REP_FRME` + `DPT*`/checks).
#[derive(Debug, Clone)]
pub struct ReportsAssets {
    /// `REP_FRME` 640×480 — the window background.
    pub background: Option<BigImage>,
    /// `DPTMNUUP/DN` — tabs and `Done`.
    pub radio: Option<MenuButtonPair>,
    /// `DPTHP_UP/DN` — `Help`.
    pub help: Option<MenuButtonPair>,
    /// `DPTUP_UP/DN` — page up.
    pub page_up: Option<MenuButtonPair>,
    /// `DPTUP_X` — disabled page up.
    pub page_up_disabled: Option<SimpleImage>,
    /// `DPTDN_UP/DN` — page down.
    pub page_down: Option<MenuButtonPair>,
    /// `DPTDN_X` — disabled page down.
    pub page_down_disabled: Option<SimpleImage>,
    /// `UNCHKED` — the unchecked box.
    pub unchecked: Option<SimpleImage>,
    /// `CHECKED` — the checked box.
    pub checked: Option<SimpleImage>,
}

impl ReportsAssets {
    /// Loads the resources; a missing part is not an error (the screen is skipped).
    pub fn load(archive: &max_assets::res::ResArchive) -> Self {
        let simple = |name: &str| -> Option<SimpleImage> {
            archive
                .read(name)
                .ok()
                .and_then(|bytes| SimpleImage::decode(bytes).ok())
        };
        let big = |name: &str| -> Option<BigImage> {
            archive
                .read(name)
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok())
        };
        let pair = |up: &str, down: &str| -> Option<MenuButtonPair> {
            Some(MenuButtonPair::new(simple(up)?, simple(down)?))
        };

        Self {
            background: big("REP_FRME"),
            radio: pair("DPTMNUUP", "DPTMNUDN"),
            help: pair("DPTHP_UP", "DPTHP_DN"),
            page_up: pair("DPTUP_UP", "DPTUP_DN"),
            page_up_disabled: simple("DPTUP_X"),
            page_down: pair("DPTDN_UP", "DPTDN_DN"),
            page_down_disabled: simple("DPTDN_X"),
            unchecked: simple("UNCHKED"),
            checked: simple("CHECKED"),
        }
    }

    /// The screen can be drawn: the background and the tab button are present.
    pub fn is_ready(&self) -> bool {
        self.background.is_some() && self.radio.is_some()
    }
}
