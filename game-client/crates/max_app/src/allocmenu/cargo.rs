//! Cargo totals of a complex and the mining-station checks.
//!
//! Split from `allocmenu` under HR-2.2; behaviour-neutral.

use super::*;

/// Allocation result by resource (for log/QA).
pub fn totals(menu: &AllocMenu) -> [i32; 3] {
    [
        menu.production_of(MiningKind::Raw),
        menu.production_of(MiningKind::Fuel),
        menu.production_of(MiningKind::Gold),
    ]
}

/// Resource stock in the complex (for log/QA).
pub fn stored(state: StateRef<'_>, team: TeamId, complex: ComplexId, kind: MiningKind) -> i32 {
    let Some(complex) = state.complex(team, complex.0 as u16) else {
        return 0;
    };

    match kind {
        MiningKind::Raw => i32::from(complex.raw),
        MiningKind::Fuel => i32::from(complex.fuel),
        MiningKind::Gold => i32::from(complex.gold),
    }
}

/// Resource `CargoType` (for QA/log).
pub fn cargo_type(kind: MiningKind) -> CargoType {
    kind.cargo_type()
}

/// Whether this is a mine (for the opening check).
pub fn is_mining_station(unit: &UnitInfo) -> bool {
    unit.unit_type == max_core::enums::UnitType::MiningStation
}
