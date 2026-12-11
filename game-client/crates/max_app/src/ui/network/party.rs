//! The party of a loaded network save or scenario applied to the lobby.
//!
//! Split from `ui::network` under HR-2.2; behaviour-neutral.
//!
//! `NetworkMenu::EventLoadButton` (`networkmenu.cpp:440-472`) and
//! `EventScenarioButton` (`:474-509`).

use max_core::save::SaveFile;
use max_core::victory::MissionCategory;

use super::super::*;
use crate::networkmenu::NetworkMenuForm;

impl Screen {
    /// `NetworkMenu::EventLoadButton` (`networkmenu.cpp:440-472`): the chosen `.mlt`
    /// save replaces the party of the Multiplayer Setup Menu under the window.
    ///
    /// The window stays open with the save-menu status line if the file cannot be
    /// read/parsed; on success the origin screen is restored and the party applied
    /// (`UpdateSaveSettings` + `NetSync`, the packet-37 analogue).
    pub(crate) fn apply_network_save(
        &mut self,
        ctx: &mut UiContext,
        path: &std::path::Path,
        slot: i32,
    ) -> Transition {
        let loaded = std::fs::read(path)
            .map_err(|error| format!("Load {}: {error}", path.display()))
            .and_then(|bytes| {
                SaveFile::parse(&bytes).map_err(|error| format!("Load {}: {error}", path.display()))
            });

        let save = match loaded {
            Ok(save) => save,
            Err(error) => {
                if let Self::SaveLoad { menu, .. } = self {
                    menu.status = error.clone();
                }
                ctx.status = error;
                return Transition::None;
            }
        };

        let Self::SaveLoad { origin, .. } = std::mem::replace(self, Self::MainMenu) else {
            return Transition::None;
        };

        *self = *origin;
        if let Self::NetworkMenu(form) = self {
            apply_network_party(
                ctx,
                form,
                &save,
                MissionCategory::Multiplayer,
                slot,
                Vec::new(),
            );
            ctx.status = form.status.clone();
        }

        Transition::None
    }
}

/// `NetworkMenu::UpdateSaveSettings` → `Remote_SendNetPacket_37` and the
/// `NetSync` of the loaded party (`networkmenu.cpp:712-739`, `:458-462`).
///
/// The form keeps the block; a live host broadcasts it to the lobby. A party of the
/// offline QA driver has no transport (`ctx.live_host` is `None`).
pub(crate) fn apply_network_party(
    ctx: &mut UiContext,
    form: &mut NetworkMenuForm,
    save: &SaveFile,
    category: MissionCategory,
    slot: i32,
    mission_hashes: Vec<String>,
) {
    // `EventScenarioButton` replaces the file's name with `_(2954) Scenario #N`
    // before `UpdateSaveSettings` (`networkmenu.cpp:485`); a network save keeps its
    // own header name (`networkmenu.cpp:726`).
    let party_name = match category {
        MissionCategory::MultiPlayerScenario => format!("Scenario #{slot}"),
        _ => save.header.save_name(),
    };

    form.apply_party_save(save, category, slot, mission_hashes, &party_name);

    if let Some(host) = ctx.live_host.as_mut() {
        let party = form.status.clone();

        match host.update_settings(form.settings.clone()) {
            Ok(()) => form.status = format!("{party} (sent to the lobby)"),
            Err(error) => form.status = format!("Party: {error}"),
        }
    }
}
