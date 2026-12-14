//! Preferences dialog asset loading (`OPTIONPIC`, buttons, sliders).
//!
//! Split from `preferences` under HR-2.2; behaviour-neutral.

use super::*;

/// Dialog resources from `MAX.RES`.
#[derive(Debug, Clone)]
pub struct PreferencesAssets {
    /// `PREFSPIC` 400×422.
    pub background: Option<BigImage>,
    /// `UNCHKED` 18×17.
    pub unchecked: Option<SimpleImage>,
    /// `CHECKED` 18×17.
    pub checked: Option<SimpleImage>,
    /// `PRFSLIT` 57×3.
    pub slit: Option<SimpleImage>,
    /// `PRFSLIDE` 14×17.
    pub slide: Option<SimpleImage>,
    /// `PREFEDIT` 60×19.
    pub edit: Option<SimpleImage>,
    /// `PREFNAME` 187×17.
    pub name: Option<SimpleImage>,
    /// `PRFDNE_U/D` 62×23.
    pub done: Option<MenuButtonPair>,
    /// `PRFCAN_U/D` 62×23.
    pub cancel: Option<MenuButtonPair>,
    /// `PRFHLP_U/D` 25×23.
    pub help: Option<MenuButtonPair>,
    /// `BLANK_UP/DN` 200×29 — the standard game button of the video rows.
    pub button: Option<MenuButtonPair>,
}

impl PreferencesAssets {
    /// Loads resources; a missing part is not an error (frames are drawn).
    pub fn load(archive: &max_assets::res::ResArchive) -> Self {
        let pair = |up: &str, down: &str| -> Option<MenuButtonPair> {
            let up = SimpleImage::decode(archive.read(up).ok()?).ok()?;
            let down = SimpleImage::decode(archive.read(down).ok()?).ok()?;
            Some(MenuButtonPair::new(up, down))
        };
        let simple = |name: &str| -> Option<SimpleImage> {
            SimpleImage::decode(archive.read(name).ok()?).ok()
        };

        Self {
            background: archive
                .read("PREFSPIC")
                .ok()
                .and_then(|bytes| BigImage::decode(bytes).ok()),
            unchecked: simple("UNCHKED"),
            checked: simple("CHECKED"),
            slit: simple("PRFSLIT"),
            slide: simple("PRFSLIDE"),
            edit: simple("PREFEDIT"),
            name: simple("PREFNAME"),
            done: pair("PRFDNE_U", "PRFDNE_D"),
            cancel: pair("PRFCAN_U", "PRFCAN_D"),
            help: pair("PRFHLP_U", "PRFHLP_D"),
            button: pair("BLANK_UP", "BLANK_DN"),
        }
    }

    /// All mandatory pictures were loaded.
    pub fn is_ready(&self) -> bool {
        self.background.is_some()
            && self.unchecked.is_some()
            && self.checked.is_some()
            && self.slit.is_some()
            && self.slide.is_some()
            && self.done.is_some()
            && self.cancel.is_some()
    }
}
