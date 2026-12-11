//! The owner notification classification (owner decision 2026-12-11).
//!
//! Every top-of-screen notification is one of three classes, and the class picks
//! the background and label colours:
//!
//! | Class | Style | Events |
//! |---|---|---|
//! | negative | semi-transparent red, white text | the recipient is the **victim**: own unit/building destroyed, own unit captured, own unit disabled |
//! | informational | semi-transparent dark, white text | the recipient is the **actor**: a unit built, an enemy unit destroyed/captured/disabled, a failed sabotage attempt |
//! | warning | semi-transparent orange, white text | auto allocation and factory on/off (`Adjustments made: …`), an enemy spotted, an attack attempt against the recipient |
//!
//! The mapping is deliberately one table (not a style argument at every call
//! site), so adding an event cannot silently pick a different class. The oracle
//! sources of the events are `GameManager_NotifyEvent` (`game_manager.cpp:3445-
//! 3527`), `UnitInfo::AttackUnit` (`unitinfo.cpp:1594-1610`),
//! `ProductionManager::ComposeIndustryMessage` (`production_manager.cpp:308-330`)
//! and the turn-start production report (`GameManager_ReportNewUnitsMessage`,
//! `game_manager.cpp:8103-8181`).

use super::HudState;
use crate::panels::NotificationStyle;

/// One kind of top-of-screen notification and its owner class.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NoticeKind {
    /// The recipient's unit or building was destroyed — negative
    /// (`%s has been destroyed!`, `unitinfo.cpp:1594-1597`).
    OwnUnitDestroyed,
    /// The recipient's unit was captured — negative (`Enemy unit captured.`,
    /// `game_manager.cpp:3489-3494`).
    OwnUnitCaptured,
    /// The recipient's unit was disabled — negative (`Enemy unit disabled for %i
    /// turns.`, `game_manager.cpp:3496-3501`).
    OwnUnitDisabled,
    /// A unit or building finished production — informational
    /// (`GameManager_ReportNewUnitsMessage`, `game_manager.cpp:8103-8181`).
    UnitBuilt,
    /// A visible enemy unit or building was destroyed — informational
    /// (`Enemy %s at [x,y] destroyed.`, `unitinfo.cpp:1599-1609`).
    EnemyUnitDestroyed,
    /// The recipient captured an enemy unit — informational
    /// (`%s has been captured!`, `game_manager.cpp:3489-3494`).
    EnemyUnitCaptured,
    /// The recipient disabled an enemy unit — informational
    /// (`%s has been disabled!`, `game_manager.cpp:3496-3501`).
    EnemyUnitDisabled,
    /// The recipient's own sabotage attempt failed — informational
    /// (`Unable to capture/disable enemy unit.`, `units_manager.cpp:4316-4327`).
    SabotageFailed,
    /// A generic informational hint of the selected unit / F1 tag
    /// (`GameManager_DrawUnitStatusMessage`, `MessageManager` `MESSAGE_BOX_INFO`).
    Hint,
    /// An enemy entered the radar range — warning
    /// (`Enemy %s in radar range.`, `game_manager.cpp:3458-3470`).
    EnemySpotted,
    /// The recipient's unit is under attack — warning
    /// (`%s under attack!`, `unitinfo.cpp:1594-1597`).
    OwnUnitUnderAttack,
    /// A revealed sabotage attempt against the recipient — warning
    /// (`Attempt to capture/disable %s!`, `game_manager.cpp:3503-3515`).
    SabotageAttempt,
    /// A production line paused for a missing resource — warning
    /// (`More X needed, Y turned off.`, `production_manager.cpp:308-330`).
    ProductionShortage,
    /// The complex power/worker optimisation adjusted the industry — warning.
    ///
    /// This covers both the auto-allocation of resources and the factory
    /// on/off automation reported by `ComposeIndustryMessage`
    /// (`production_manager.cpp:308-330`): «Adjustments made: More power needed,
    /// Power Generator turned off.» / «… turned on.».
    ResourceAllocation,
}

impl NoticeKind {
    /// The owner class of the notification.
    pub const fn style(self) -> NotificationStyle {
        match self {
            Self::OwnUnitDestroyed | Self::OwnUnitCaptured | Self::OwnUnitDisabled => {
                NotificationStyle::Negative
            }
            Self::UnitBuilt
            | Self::EnemyUnitDestroyed
            | Self::EnemyUnitCaptured
            | Self::EnemyUnitDisabled
            | Self::SabotageFailed
            | Self::Hint => NotificationStyle::Info,
            Self::EnemySpotted
            | Self::OwnUnitUnderAttack
            | Self::SabotageAttempt
            | Self::ProductionShortage
            | Self::ResourceAllocation => NotificationStyle::Warning,
        }
    }
}

impl HudState {
    /// Shows a notification of `kind` above the map with its owner class style.
    pub fn set_notice(&mut self, text: impl Into<String>, kind: NoticeKind) {
        self.set_hint_styled(text, kind.style());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The owner table: the event class must not drift when call sites multiply.
    #[test]
    fn notice_kinds_map_to_the_three_owner_classes() {
        let negative = [
            NoticeKind::OwnUnitDestroyed,
            NoticeKind::OwnUnitCaptured,
            NoticeKind::OwnUnitDisabled,
        ];
        let info = [
            NoticeKind::UnitBuilt,
            NoticeKind::EnemyUnitDestroyed,
            NoticeKind::EnemyUnitCaptured,
            NoticeKind::EnemyUnitDisabled,
            NoticeKind::SabotageFailed,
            NoticeKind::Hint,
        ];
        let warning = [
            NoticeKind::EnemySpotted,
            NoticeKind::OwnUnitUnderAttack,
            NoticeKind::SabotageAttempt,
            NoticeKind::ProductionShortage,
            NoticeKind::ResourceAllocation,
        ];

        for kind in negative {
            assert_eq!(kind.style(), NotificationStyle::Negative, "{kind:?}");
        }
        for kind in info {
            assert_eq!(kind.style(), NotificationStyle::Info, "{kind:?}");
        }
        for kind in warning {
            assert_eq!(kind.style(), NotificationStyle::Warning, "{kind:?}");
        }
    }

    /// `set_notice` stores the text and the class style in the HUD.
    #[test]
    fn set_notice_stores_the_class_style() {
        let mut hud = HudState::new();
        hud.set_notice("Enemy Tank in radar range.", NoticeKind::EnemySpotted);

        assert_eq!(hud.hint.as_deref(), Some("Enemy Tank in radar range."));
        assert_eq!(hud.hint_style, NotificationStyle::Warning);

        hud.set_notice("Tank has been destroyed!", NoticeKind::OwnUnitDestroyed);

        assert_eq!(hud.hint_style, NotificationStyle::Negative);
    }
}
