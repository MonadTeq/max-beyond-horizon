//! Build menu asset loading (`BLDPIC`, icons and buttons).
//!
//! Split from `buildmenu` under HR-2.2; behaviour-neutral.

use super::*;

/// `BuildMenu` pictures from `MAX.RES`.
///
/// Loaded once in [`Assets::load`]; the absence of any resource is not an
/// error (the button/background are drawn with a frame, as in `mobilize.rs`).
#[derive(Debug, Clone)]
pub struct BuildMenuAssets {
    /// Factory menu background (`FACBUILD`, 640×480).
    pub facbuild: Option<BigImage>,
    /// Builder menu background (`CONBUILD`, 640×480).
    pub conbuild: Option<BigImage>,
    /// `Build` / `BLDBLD_U/D` (78×23).
    pub build: Option<MenuButtonPair>,
    /// `2×` (`BLD2X_U/D`).
    pub build2x: Option<MenuButtonPair>,
    /// `4×` (`BLD4X_U/D`).
    pub build4x: Option<MenuButtonPair>,
    /// `Done` (`BLDONE_U/D`).
    pub done: Option<MenuButtonPair>,
    /// `Cancel` (`BLDCAN_U/D`).
    pub cancel: Option<MenuButtonPair>,
    /// Up arrow (`BLDUP__U/D`).
    pub up: Option<MenuButtonPair>,
    /// Down arrow (`BLDDWN_U/D`).
    pub down: Option<MenuButtonPair>,
    /// `Delete` (`BLDDEL_U/D`).
    pub delete: Option<MenuButtonPair>,
    /// `Repeat` (`BLDREP_U/D`).
    pub repeat: Option<MenuButtonPair>,
    /// Description (`BLDDES_U/D`).
    pub description: Option<MenuButtonPair>,
    /// `Path` (`BLDPTH_U/D`) — only for the engineer (`buildmenu.cpp:836`).
    pub path_build: Option<MenuButtonPair>,
}

impl BuildMenuAssets {
    /// Loads resources from the archive (missing — `None`).
    pub fn load(max_res: &max_assets::ResArchive) -> Self {
        let read_big = |name: &str| -> Option<BigImage> {
            let bytes = max_res.read(name).ok()?;
            BigImage::decode(bytes).ok()
        };
        let read_pair = |up: &str, down: &str| -> Option<MenuButtonPair> {
            let up = SimpleImage::decode(max_res.read(up).ok()?).ok()?;
            let down = SimpleImage::decode(max_res.read(down).ok()?).ok()?;
            Some(MenuButtonPair::new(up, down))
        };

        Self {
            facbuild: read_big("FACBUILD"),
            conbuild: read_big("CONBUILD"),
            build: read_pair("BLDBLD_U", "BLDBLD_D"),
            build2x: read_pair("BLD2X_U", "BLD2X_D"),
            build4x: read_pair("BLD4X_U", "BLD4X_D"),
            done: read_pair("BLDONE_U", "BLDONE_D"),
            cancel: read_pair("BLDCAN_U", "BLDCAN_D"),
            up: read_pair("BLDUP__U", "BLDUP__D"),
            down: read_pair("BLDDWN_U", "BLDDWN_D"),
            delete: read_pair("BLDDEL_U", "BLDDEL_D"),
            repeat: read_pair("BLDREP_U", "BLDREP_D"),
            description: read_pair("BLDDES_U", "BLDDES_D"),
            path_build: read_pair("BLDPTH_U", "BLDPTH_D"),
        }
    }

    /// Whether the background and buttons are present (for the asset report warning).
    pub fn is_ready(&self) -> bool {
        self.facbuild.is_some() && self.conbuild.is_some() && self.done.is_some()
    }
}
