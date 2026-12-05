//! Type-safe unit classification layer — "kind" over bit flags (F2).
//!
//! The layer **changes nothing**: `UnitInfo::flags` remains serializable
//! state (snapshot/CRC — rule 1.3 of `rust-programming-rules.md`), and everything
//! below is derived values computable from already existing data:
//!
//! * [`UnitType`] — from the [`crate::access::UNIT_TYPE_PROPERTIES`] table
//!   (`SC_UNITS`) and [`crate::unit_values::BASE_UNIT_VALUES`] (`SC_ATTRI`);
//! * [`UnitInfo`] — from the **instance** flags (`unit.flags`): at runtime they
//!   may differ from the type table (`HOVERING`, `EXPLODING`, cleared
//!   `STATIONARY`), so the instance has its own classification.
//!
//! The taxonomy source is `docs/object-classifier.md` ("Key
//! criteria", "Unit classification axes", "Non-units").
//!
//! # Separation of non-units (F4)
//!
//! [`ObjectKind`] separates **units** from **non-units** (effects, decorations,
//! plot objects) at the semantic level. [`UnitType`] itself **does not
//! change**: the 93 variants with discriminants `0x00–0x5C` remain `ResourceID`
//! (`SC_UNITS`) — CRC, the replay digest and the V70 format depend on them. `ObjectKind`
//! is a derived value, like [`Footprint`].
//!
//! Axes:
//!
//! | Axis | Values | Rust |
//! |---|---|---|
//! | Object kind | unit / effect / decoration / plot decoration | [`ObjectKind`] |
//! | Combat role | combat / non-combat | [`CombatRole`] |
//! | Form | building / mobile / stationary-other | [`Mobility`] |
//! | Footprint (map size) | 1×1 / 2×2 | [`Footprint`] |
//! | Mobile environment | air / amphibious / ground / sea | [`Environment`] |
//! | Production | producing / non-producing | [`UnitType::is_producing`] |
//! | Cargo | none / resource / unit | [`CargoKind`] |
//!
//! # Decision on marker traits (variant C)
//!
//! Marker traits without implementations are **not used** (rule 1, the owner's
//! decision): `UnitType` is a closed `enum` of 93 variants, and `impl Combat for
//! UnitType` would claim "combat" for all 93 at once — dead code. The
//! classification is carried by the `enum` (the single source of truth); behavior — by behavioral
//! traits (`CanMove`, `CanAttack`) in generic code, not category markers.
//!
//! C++ source: `enums.hpp` (`BUILDING`, `STATIONARY`, `MOBILE_*_UNIT`),
//! `units.cpp` (`Units::LoadResource` — `SC_UNITS` flags), `attributes.cpp`
//! (`Attributes::LoadResource` — `SC_ATTRI`), `cargo.cpp` (`Cargo_GetNetProduction`),
//! `unit.hpp` (`Unit::CargoType`).

use crate::access::unit_type_flags;
use crate::enums::unit_flags::{
    BUILDING, MOBILE_AIR_UNIT, MOBILE_LAND_UNIT, MOBILE_SEA_UNIT, STATIONARY,
};
use crate::enums::UnitType;
use crate::unit::UnitInfo;
use crate::unit_values::base_unit_values;
use crate::victory::{cargo_type_of, CargoType};
mod classify;
mod kinds;

pub use self::classify::UnitTypeClassify;
pub use self::kinds::is_turret;
pub use self::kinds::CargoKind;
pub use self::kinds::CombatRole;
pub use self::kinds::Environment;
pub use self::kinds::Footprint;
pub use self::kinds::Mobility;
pub use self::kinds::ObjectKind;
pub use self::kinds::DECORATION_UNIT_TYPES;
pub use self::kinds::EFFECT_UNIT_TYPES;
pub use self::kinds::PLOT_PROP_UNIT_TYPES;
pub use self::kinds::PRODUCING_UNIT_TYPES;
pub use self::kinds::TURRET_UNIT_TYPES;

// ---------------------------------------------------------------------------
// Unit-type classification (per-type)
// ---------------------------------------------------------------------------

/// Private supertrait module of the sealed trait: [`Sealed`] (and thus
/// [`UnitTypeClassify`]) can be implemented only inside this crate.
mod sealed {
    /// "Own" marker for `UnitType` (see [`super::UnitTypeClassify`]).
    pub trait Sealed {}

    impl Sealed for max_types::enums::UnitType {}
}

// ---------------------------------------------------------------------------
// Tests: exhaustive verification of the 93 types against direct flag/attribute checks
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "classification_tests.rs"]
mod tests;
