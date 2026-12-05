//! Transfer window asset loading (`TRANPIC`, buttons, slider).
//!
//! Split from `transfermenu` under HR-2.2; behaviour-neutral.

use super::*;

/// X-FER window resources from `MAX.RES` (`TransferMenu`).
#[derive(Debug, Clone)]
pub struct TransferMenuAssets {
    /// `XFERPIC` background 308×162 (big image; drawn with the window system palette,
    /// because `Window` is created with `palette_from_image = false`).
    pub background: Option<BigImage>,
    /// `Cancel` (`XFRCAN_U/D`, 64×24).
    pub cancel: Option<MenuButtonPair>,
    /// `?` (`XFRHLP_U/D`, 26×24) — the picture already has the question mark.
    pub help: Option<MenuButtonPair>,
    /// `Done` (`XFRDNE_U/D`, 57×24).
    pub done: Option<MenuButtonPair>,
    /// `−` (`XFRLFT_U/D`, 18×17).
    pub left: Option<MenuButtonPair>,
    /// `+` (`XFRRGT_U/D`, 18×17).
    pub right: Option<MenuButtonPair>,
    /// `XFRLFARO` 31×16 — the **left** arrow, `total < 0` (`button_arrow`
    /// released: `rest_state = total >= 0` = `false`, the `up` frame is drawn).
    pub arrow_left: Option<SimpleImage>,
    /// `XFRRTARO` 31×16 — the **right** arrow, `total >= 0` (pressed
    /// `rest_state`: `win_set_button_rest_state` draws the `down` frame of the button,
    /// and `down` of `Button(XFRLFARO, XFRRTARO, …)` is `XFRRTARO`).
    pub arrow_right: Option<SimpleImage>,
    /// `SMBRRAW` 285×16 — the raw bar.
    pub bar_raw: Option<SimpleImage>,
    /// `SMBRFUEL` 342×17 — the fuel bar.
    pub bar_fuel: Option<SimpleImage>,
    /// `SMBRGOLD` 342×17 — the gold bar.
    pub bar_gold: Option<SimpleImage>,
}

impl TransferMenuAssets {
    /// Loads resources; a missing part is not an error (the window is not drawn).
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
            background: big("XFERPIC"),
            cancel: pair("XFRCAN_U", "XFRCAN_D"),
            help: pair("XFRHLP_U", "XFRHLP_D"),
            done: pair("XFRDNE_U", "XFRDNE_D"),
            left: pair("XFRLFT_U", "XFRLFT_D"),
            right: pair("XFRRGT_U", "XFRRGT_D"),
            arrow_left: simple("XFRLFARO"),
            arrow_right: simple("XFRRTARO"),
            bar_raw: simple("SMBRRAW"),
            bar_fuel: simple("SMBRFUEL"),
            bar_gold: simple("SMBRGOLD"),
        }
    }

    /// The background and the main buttons are in place.
    pub fn is_ready(&self) -> bool {
        self.background.is_some()
            && self.cancel.is_some()
            && self.done.is_some()
            && self.bar_raw.is_some()
    }

    /// The bar by cargo type (`material_id` from `TransferMenu`).
    pub fn bar(&self, cargo: CargoType) -> Option<&SimpleImage> {
        match cargo {
            CargoType::Raw => self.bar_raw.as_ref(),
            CargoType::Fuel => self.bar_fuel.as_ref(),
            CargoType::Gold => self.bar_gold.as_ref(),
            _ => None,
        }
    }
}
