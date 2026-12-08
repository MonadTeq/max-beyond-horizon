//! Main menu asset loading (`MAINPIC`, buttons, portraits).
//!
//! Split from `menu` under HR-2.2; behaviour-neutral.

use super::*;

/// Loaded menu resources.
#[derive(Debug, Clone)]
pub struct MenuAssets {
    /// Main menu background 640×480 (`MAINPIC`).
    pub mainpic: BigImage,
    /// Planet screen background (`PLANETSE`).
    pub planetse: Option<BigImage>,
    /// Game list background (`MULTGAME`).
    pub multgame: Option<BigImage>,
    /// Game window background (`FRAMEPIC`) — fallback if something of the menu is missing.
    pub framepic: Option<BigImage>,
    /// Match setup screen background (`OPTNFRM`, `GameConfigMenu`).
    pub optnfrm: Option<BigImage>,
    /// Team selection screen background (`CHOSPLYR`, `ChoosePlayerMenu`).
    pub chosplyr: Option<BigImage>,
    /// Planet pictures by groups (`SNOW_PIC`/`CRTR_PIC`/`GREN_PIC`/`DSRT_PIC`).
    pub planet_group_pictures: [Option<BigImage>; 4],
    /// Planet group switch arrows (`MNULAROU`, `MNURAROU`).
    pub planet_arrows: Option<(SimpleImage, SimpleImage)>,
    /// Team type selection buttons: `CH_HUM_U/D`, `CH_CMP_U/D`, `CH_NON_U/D`.
    pub team_kind_buttons: [Option<MenuButtonPair>; 3],
    /// Team flags `CH_TM1_U/D` … `CH_TM4_U/D`.
    pub team_banners: [Option<MenuButtonPair>; 4],
    /// Clan emblem `CLN0LOGO` (42×65): `ChoosePlayerMenu::ButtonInit`
    /// copies it onto the team flag at (41,40).
    pub clan_logo: Option<SimpleImage>,
    /// Clan button of the `NetworkMenu` (`M_CLAN_U/D`, 85×84).
    pub clan_button: Option<MenuButtonPair>,
    /// Clan emblems `CLN0LOGO`…`CLN8LOGO` (0 — Random).
    pub clan_logos: [Option<SimpleImage>; 9],
    /// `CH_CN1_U/D`…`CH_CN8_U/D` cards (91×86) of the `ClanSelectMenu` screen.
    pub clan_buttons: [Option<MenuButtonPair>; 8],
    /// Clan selection screen background (`CLANSEL`).
    pub clansel: Option<BigImage>,
    /// Mobilization screen background (`CARGOPIC`, 640×480) — `CargoMenu`.
    pub cargopic: Option<BigImage>,
    /// `Buy` button of the mobilization screen (`CRGBUY_U/D`, 41×22).
    pub cargo_buy: Option<MenuButtonPair>,
    /// `Delete` button (`CRGDEL_U/D`, 53×23).
    pub cargo_delete: Option<MenuButtonPair>,
    /// `Cancel` button (`BLDCAN_U/D`, 62×23).
    pub cargo_cancel: Option<MenuButtonPair>,
    /// `Done` button (`BLDONE_U/D`, 54×23).
    pub cargo_done: Option<MenuButtonPair>,
    /// Victory/defeat screen backgrounds (`ENDGAME1`…`ENDGAME9`).
    pub endgame_backgrounds: Vec<BigImage>,
    /// `ENDARM` — the picture in the bottom-right corner of the victory screen.
    pub endarm: Option<SimpleImage>,
    /// `OK` button of the victory screen (`ENDOK_U/D`).
    pub endok: Option<MenuButtonPair>,
    /// `HELPFRAM` — `DialogMenu` window background 301×231 (M-HS turn-transition screen).
    pub helpfram: Option<BigImage>,
    /// `OK` button of the `DialogMenu` window (`HELPOK_U/D`, 65×24).
    pub helpok: Option<MenuButtonPair>,
    /// Main menu "portrait" (`P_TANK` 300×240).
    pub portrait: Option<BigImage>,
    /// Big buttons `BLANK_UP/DN` 200×29.
    pub blank: MenuButtonPair,
    /// Small buttons `SBLNK_UP/DN` 100×30.
    pub small_blank: MenuButtonPair,
    /// `MNUBTN1U/D` … `MNUBTN6U/D` (index 0 — resource 1).
    pub mnubtn: [MenuButtonPair; 6],
    /// `MNUUAROU/D` — page/briefing scroll up 28×29 (`GameSetupMenu`, `Tips`).
    pub arrow_up: Option<MenuButtonPair>,
    /// `MNUDAROU/D` — page/briefing scroll down 28×29.
    pub arrow_down: Option<MenuButtonPair>,
    /// `SUBTITLE` 181×22 — the caption plate of the `GameSetupMenu` description.
    pub subtitle: Option<SimpleImage>,
    /// `BIGSCRNL` 140×229 — the left description panel of the `GameSetupMenu`.
    pub info_panel_left: Option<SimpleImage>,
    /// `BIGSCRNR` 149×229 — the right description panel of the `GameSetupMenu`.
    pub info_panel_right: Option<SimpleImage>,
    /// `BTNHIDE` button 38×21.
    pub btnhide: Option<SimpleImage>,
    /// Left portrait frame `BGRSCRNL` 160×259.
    pub portrait_frame_left: Option<SimpleImage>,
    /// Right portrait frame `BGRSCRNR` 160×259.
    pub portrait_frame_right: Option<SimpleImage>,
    /// Credits screen background `CREDITS` 640×480 (big image with its own palette,
    /// `menu_credits_menu_loop`).
    pub credits: Option<BigImage>,
    /// `Introduction` placeholder background: `MLOGO` 640×480 (big image), if present.
    pub mlogo: Option<BigImage>,
    /// Window system palette (from `MAINPIC`).
    pub palette: UiPalette,
}

impl MenuAssets {
    /// Loads the menu resources from `MAX.RES`.
    ///
    /// Returns `None` only if `MAINPIC`/`FRAMEPIC` or the main
    /// buttons are missing: without them the menu cannot be assembled. The rest (`PLANETSE`, `MULTGAME`,
    /// portrait, frames, `BTNHIDE`) — optional.
    pub fn load(max_res: &max_assets::ResArchive) -> Option<Self> {
        let read_big = |name: &str| {
            max_res
                .read(name)
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok())
        };
        let read_simple = |name: &str| {
            max_res
                .read(name)
                .ok()
                .and_then(|bytes| SimpleImage::decode(bytes).ok())
        };
        let pair = |up: &str, down: &str| -> Option<MenuButtonPair> {
            Some(MenuButtonPair {
                up: read_simple(up)?,
                down: read_simple(down)?,
            })
        };

        let framepic = read_big("FRAMEPIC");
        let mainpic = read_big("MAINPIC").or_else(|| framepic.clone())?;
        let palette = UiPalette::from_big_image(&mainpic);

        let mut mnubtn = Vec::with_capacity(6);
        for index in 1..=6 {
            mnubtn.push(pair(
                &format!("MNUBTN{index}U"),
                &format!("MNUBTN{index}D"),
            )?);
        }

        let portrait = ["P_TANK", "P_DEPOT", "P_HANGAR", "P_TRANSP"]
            .iter()
            .find_map(|name| read_big(name))
            .or_else(|| {
                // Any `P_*` 300×240, if the usual names are missing.
                max_res
                    .list()
                    .iter()
                    .map(|entry| entry.name.as_str())
                    .find(|name| name.starts_with("P_"))
                    .and_then(read_big)
            });

        Some(Self {
            mainpic,
            planetse: read_big("PLANETSE"),
            multgame: read_big("MULTGAME"),
            framepic,
            optnfrm: read_big("OPTNFRM"),
            chosplyr: read_big("CHOSPLYR"),
            planet_group_pictures: [
                read_big("SNOW_PIC"),
                read_big("CRTR_PIC"),
                read_big("GREN_PIC"),
                read_big("DSRT_PIC"),
            ],
            planet_arrows: read_simple("MNULAROU").zip(read_simple("MNURAROU")),
            team_kind_buttons: [
                pair("CH_HUM_U", "CH_HUM_D"),
                pair("CH_CMP_U", "CH_CMP_D"),
                pair("CH_NON_U", "CH_NON_D"),
            ],
            team_banners: [
                pair("CH_TM1_U", "CH_TM1_D"),
                pair("CH_TM2_U", "CH_TM2_D"),
                pair("CH_TM3_U", "CH_TM3_D"),
                pair("CH_TM4_U", "CH_TM4_D"),
            ],
            clan_logo: read_simple("CLN0LOGO"),
            clan_button: pair("M_CLAN_U", "M_CLAN_D"),
            clan_logos: std::array::from_fn(|index| read_simple(&format!("CLN{index}LOGO"))),
            clan_buttons: std::array::from_fn(|index| {
                pair(
                    &format!("CH_CN{}_U", index + 1),
                    &format!("CH_CN{}_D", index + 1),
                )
            }),
            clansel: read_big("CLANSEL"),
            cargopic: read_big("CARGOPIC"),
            cargo_buy: pair("CRGBUY_U", "CRGBUY_D"),
            cargo_delete: pair("CRGDEL_U", "CRGDEL_D"),
            cargo_cancel: pair("BLDCAN_U", "BLDCAN_D"),
            cargo_done: pair("BLDONE_U", "BLDONE_D"),
            endgame_backgrounds: [
                "ENDGAME1", "ENDGAME2", "ENDGAME3", "ENDGAME4", "ENDGAME5", "ENDGAME6", "ENDGAME7",
                "ENDGAME8", "ENDGAME9",
            ]
            .iter()
            .filter_map(|name| read_big(name))
            .collect(),
            endarm: read_simple("ENDARM"),
            endok: pair("ENDOK_U", "ENDOK_D"),
            helpfram: read_big("HELPFRAM"),
            helpok: pair("HELPOK_U", "HELPOK_D"),
            portrait,
            blank: pair("BLANK_UP", "BLANK_DN")?,
            small_blank: pair("SBLNK_UP", "SBLNK_DN")?,
            mnubtn: mnubtn.try_into().ok()?,
            arrow_up: pair("MNUUAROU", "MNUUAROD"),
            arrow_down: pair("MNUDAROU", "MNUDAROD"),
            subtitle: read_simple("SUBTITLE"),
            info_panel_left: read_simple("BIGSCRNL"),
            info_panel_right: read_simple("BIGSCRNR"),
            btnhide: read_simple("BTNHIDE"),
            portrait_frame_left: read_simple("BGRSCRNL"),
            portrait_frame_right: read_simple("BGRSCRNR"),
            credits: read_big("CREDITS"),
            mlogo: read_big("MLOGO"),
            palette,
        })
    }

    /// Planet screen background (`PLANETSE`, else `FRAMEPIC`, else `MAINPIC`).
    pub fn planet_background(&self) -> &BigImage {
        self.planetse
            .as_ref()
            .or(self.framepic.as_ref())
            .unwrap_or(&self.mainpic)
    }

    /// Game list background (`MULTGAME`, else `PLANETSE`, else `MAINPIC`).
    pub fn join_background(&self) -> &BigImage {
        self.multgame
            .as_ref()
            .or(self.planetse.as_ref())
            .or(self.framepic.as_ref())
            .unwrap_or(&self.mainpic)
    }

    /// `MNUBTNnU/D` pair by resource number (1..=6).
    pub fn mnubtn_pair(&self, resource: usize) -> Option<&MenuButtonPair> {
        self.mnubtn.get(resource.checked_sub(1)?)
    }
}
