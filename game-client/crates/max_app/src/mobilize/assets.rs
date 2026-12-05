//! Mobilization window assets and the unit icon.
//!
//! Split from `mobilize` under HR-2.2; behaviour-neutral.

use super::*;

/// Type icon in the lists (`I_*`): body and a separate turret/gun frame.
///
/// In C++ `ReportStats_DrawListItemIcon` draws frame 0, and for
/// `TURRET_SPRITE`/`SPINNING_TURRET` — also frame 1 with the shift
/// `angle_offsets[2] >> divisor` (`divisor` = 1 for mobile, 2 for stationary).
#[derive(Debug, Clone)]
pub struct UnitIcon {
    /// Body — frame 0 of the `I_*` resource.
    pub body: SpriteFrame,
    /// Turret/gun — frame 1 (for turret types).
    pub turret: Option<SpriteFrame>,
    /// `angle_offsets[2]` from `D_*` — the turret shift before scaling.
    pub turret_offset: (i32, i32),
}

impl UnitIcon {
    /// Whether there is a separate turret frame.
    pub fn has_turret(&self) -> bool {
        self.turret.is_some()
    }
}

/// `CargoMenu` resources from `MAX.RES`.
#[derive(Debug, Clone)]
pub struct CargoMenuAssets {
    /// `CARGOPIC` background 640×480.
    pub background: Option<BigImage>,
    /// `Buy` (`CRGBUY_U/D`).
    pub buy: Option<MenuButtonPair>,
    /// `CRGBUY_X` — unavailable.
    pub buy_disabled: Option<SimpleImage>,
    /// `Delete` (`CRGDEL_U/D`).
    pub delete: Option<MenuButtonPair>,
    /// `CRGDEL_X`.
    pub delete_disabled: Option<SimpleImage>,
    /// `Cancel` (`BLDCAN_U/D`).
    pub cancel: Option<MenuButtonPair>,
    /// `Done` (`BLDONE_U/D`).
    pub done: Option<MenuButtonPair>,
    /// `Help` (`BLDHLP_U/D`).
    pub help: Option<MenuButtonPair>,
    /// Toggle (`CRGTOG_U/D`).
    pub toggle: Option<MenuButtonPair>,
    /// Description (`BLDDES_U/D`).
    pub description: Option<MenuButtonPair>,
    /// Scroll up (`BLDUP__U/D`).
    pub scroll_up: Option<MenuButtonPair>,
    /// `BLDUP__X`.
    pub scroll_up_disabled: Option<SimpleImage>,
    /// Scroll down (`BLDDWN_U/D`).
    pub scroll_down: Option<MenuButtonPair>,
    /// `BLDDWN_X`.
    pub scroll_down_disabled: Option<SimpleImage>,
    /// Upgrade left arrow (`UPGLFT_U/D`).
    pub left: Option<SimpleImage>,
    /// `UPGLFT_X`.
    pub left_disabled: Option<SimpleImage>,
    /// Upgrade right arrow (`UPGRGT_U/D`).
    pub right: Option<SimpleImage>,
    /// `UPGRGT_X`.
    pub right_disabled: Option<SimpleImage>,
    /// Gold icon `I_GOLD` (upgrade price column).
    pub gold_icon: Option<SimpleImage>,
    /// Unavailable filter (`CRGSELDX`).
    pub filter_disabled: Option<SimpleImage>,
    /// Domain filters (`SELGRD`/`SELAIR`/`SELSEA`/`SELBLD`/`SELCBT`).
    pub filters: [Option<MenuButtonPair>; 5],
    /// `VERTRAW`/`VERTFUEL`/`VERTGOLD` bars (index — [`CargoBarKind`]).
    pub bars: [Option<SimpleImage>; 3],
    /// Type icons (`I_*`): body (frame 0) and turret (frame 1).
    pub icons: Vec<(UnitType, UnitIcon)>,
    /// Statistics row icons (`I_*` simple images, `UnitStats_DrawStats`).
    pub stat_icons: Vec<(&'static str, SimpleImage)>,
    /// Portrait cache `P_*` (`Unit::GetPortrait`, big image 300×240).
    ///
    /// Loaded lazily when a type is selected: 71 big images are not needed at start.
    /// `Arc<Mutex<…>>` — `CargoMenuAssets` remains `Clone`/`Sync`.
    pub portraits: Arc<Mutex<HashMap<UnitType, Option<Arc<BigImage>>>>>,
}

impl CargoMenuAssets {
    /// Loads resources; a missing part is not an error (the button is drawn with a frame).
    pub fn load(archive: &max_assets::res::ResArchive) -> Self {
        let simple = |name: &str| -> Option<SimpleImage> {
            archive
                .read(name)
                .ok()
                .and_then(|bytes| SimpleImage::decode(bytes).ok())
        };
        let pair = |up: &str, down: &str| -> Option<MenuButtonPair> {
            Some(MenuButtonPair::new(simple(up)?, simple(down)?))
        };
        let icon = |unit: UnitType, name: &str| -> Option<(UnitType, UnitIcon)> {
            let bytes = archive.read(name).ok()?;
            let sheet = decode_sprite(bytes).ok()?;
            let body = sheet.frame(0)?.clone();
            let turret = sheet.frame(1).cloned();
            // `ReportStats_DrawListItemIcon`: the turret shift — `angle_offsets[2]`.
            let turret_offset = cargo_unit_data::unit_frame_data(unit)
                .and_then(|data| archive.read(data).ok())
                .and_then(max_assets::sprite::FrameInfo::decode)
                .map(|info| info.turret_offset(2))
                .unwrap_or((0, 0));

            Some((
                unit,
                UnitIcon {
                    body,
                    turret,
                    turret_offset,
                },
            ))
        };

        let mut icons = Vec::new();
        for (unit, name) in UNIT_ICONS {
            if let Some(entry) = icon(unit, name) {
                icons.push(entry);
            }
        }

        let mut stat_icons = Vec::new();
        for name in STAT_ICONS {
            if let Some(image) = simple(name) {
                stat_icons.push((name, image));
            }
        }

        Self {
            background: archive
                .read("CARGOPIC")
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok()),
            buy: pair("CRGBUY_U", "CRGBUY_D"),
            buy_disabled: simple("CRGBUY_X"),
            delete: pair("CRGDEL_U", "CRGDEL_D"),
            delete_disabled: simple("CRGDEL_X"),
            cancel: pair("BLDCAN_U", "BLDCAN_D"),
            done: pair("BLDONE_U", "BLDONE_D"),
            help: pair("BLDHLP_U", "BLDHLP_D"),
            toggle: pair("CRGTOG_U", "CRGTOG_D"),
            description: pair("BLDDES_U", "BLDDES_D"),
            scroll_up: pair("BLDUP__U", "BLDUP__D"),
            scroll_up_disabled: simple("BLDUP__X"),
            scroll_down: pair("BLDDWN_U", "BLDDWN_D"),
            scroll_down_disabled: simple("BLDDWN_X"),
            left: simple("UPGLFT_U"),
            left_disabled: simple("UPGLFT_X"),
            right: simple("UPGRGT_U"),
            right_disabled: simple("UPGRGT_X"),
            gold_icon: simple("I_GOLD"),
            filter_disabled: simple("CRGSELDX"),
            filters: [
                pair("SELGRD_U", "SELGRD_D"),
                pair("SELAIR_U", "SELAIR_D"),
                pair("SELSEA_U", "SELSEA_D"),
                pair("SELBLD_U", "SELBLD_D"),
                pair("SELCBT_U", "SELCBT_D"),
            ],
            bars: [simple("VERTRAW"), simple("VERTFUEL"), simple("VERTGOLD")],
            icons,
            stat_icons,
            portraits: Arc::new(Mutex::new(HashMap::new())),
        }
    }

    /// Type icon (`I_*`, frame 0).
    pub fn icon(&self, unit: UnitType) -> Option<&UnitIcon> {
        self.icons
            .iter()
            .find(|(candidate, _)| *candidate == unit)
            .map(|(_, icon)| icon)
    }

    /// Statistics row icon (`I_*` simple image).
    pub fn stat_icon(&self, resource: &str) -> Option<&SimpleImage> {
        self.stat_icons
            .iter()
            .find(|(name, _)| *name == resource)
            .map(|(_, image)| image)
    }

    /// Type portrait (`Unit::GetPortrait()` → big image `P_*` 300×240).
    ///
    /// Lazily reads and decodes the resource, caches the result (including
    /// the absence of the resource). Returns `Arc` so as not to copy 72 KiB of the frame
    /// on every draw call.
    pub fn portrait(&self, archive: &ResArchive, unit: UnitType) -> Option<Arc<BigImage>> {
        let mut cache = self
            .portraits
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());

        if let Some(entry) = cache.get(&unit) {
            return entry.clone();
        }

        let image = cargo_unit_data::unit_portrait(unit)
            .and_then(|name| archive.read(name).ok())
            .and_then(|bytes| BigImage::decode(bytes).ok())
            .map(Arc::new);

        cache.insert(unit, image.clone());
        image
    }

    /// Whether the background and key buttons are present.
    pub fn is_ready(&self) -> bool {
        self.background.is_some() && self.done.is_some() && self.cancel.is_some()
    }
}
