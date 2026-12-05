//! Enumerations, bit masks and key constants of the M.A.X. model.
//!
//! Value sources:
//! * oracle `origins/max-cpp-port/src/enums.hpp`, `resourcetable.hpp`, `planetselectmenu.hpp`;
//! * `origins/max-cpp-port-docs/save.md` (V70) — names and values of the saved enumerations;
//! * `docs/state-model.md` §2 — the proposed Rust names.
//!
//! Module rules (DESIGN.md §3.2):
//! * every enumeration is `#[repr(uN)]` with exact C++ values;
//! * derive: `Debug, Clone, Copy, PartialEq, Eq, Hash` (+ `Serialize, Deserialize`
//!   for snapshots/debug);
//! * the inverse conversion is `TryFrom<u8>`/`TryFrom<u16>`, the error is
//!   [`InvalidEnumValue`] with the type name and the raw value;
//! * every enumeration has `ALL` and `COUNT` — round-trip tests run over
//!   all variants without "forgotten" values.

use core::fmt;
use core::ops::{BitAnd, BitAndAssign, BitOr, BitOrAssign, BitXor, BitXorAssign, Not};

use serde::{Deserialize, Serialize};

use crate::team::{TeamId, TeamKind};

// ---------------------------------------------------------------------------
// Conversion error
// ---------------------------------------------------------------------------

/// The raw numeric value does not match any variant of the enumeration.
///
/// Returned by `TryFrom<u8>`/`TryFrom<u16>` of all enumerations of the module.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct InvalidEnumValue {
    /// Name of the enumeration the conversion was performed for.
    pub type_name: &'static str,
    /// Unknown raw value.
    pub value: u32,
}

impl InvalidEnumValue {
    /// Creates a conversion error.
    #[inline]
    pub const fn new(type_name: &'static str, value: u32) -> Self {
        Self { type_name, value }
    }
}

impl fmt::Display for InvalidEnumValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "invalid value {} for enum {}",
            self.value, self.type_name
        )
    }
}

impl std::error::Error for InvalidEnumValue {}

// ---------------------------------------------------------------------------
// Enumeration declaration macros
// ---------------------------------------------------------------------------

/// Generates `From<Enum> for Repr` and `TryFrom<Repr> for Enum`.
macro_rules! impl_conversions {
    ($name:ty, $repr:ty, [$($variant:ident),+ $(,)?]) => {
        impl From<$name> for $repr {
            #[inline]
            fn from(value: $name) -> Self {
                value as $repr
            }
        }

        impl TryFrom<$repr> for $name {
            type Error = InvalidEnumValue;

            #[inline]
            fn try_from(raw: $repr) -> Result<Self, Self::Error> {
                $(
                    if raw == <$name>::$variant as $repr {
                        return Ok(<$name>::$variant);
                    }
                )+
                Err(InvalidEnumValue::new(stringify!($name), raw as u32))
            }
        }
    };
}

/// Adds `ALL` and `COUNT` — used by round-trip tests.
macro_rules! impl_all {
    ($name:ty, [$($variant:ident),+ $(,)?]) => {
        impl $name {
            /// All variants in declaration order (matches the C++ order).
            pub const ALL: &'static [Self] = &[$(Self::$variant),+];
            /// Number of variants.
            pub const COUNT: usize = Self::ALL.len();
        }
    };
}

/// Declares an enumeration with `#[repr(u8)]` and the full set of conversions.
macro_rules! enum_u8 {
    ($(#[$doc:meta])* $name:ident {
        $($(#[$vmeta:meta])* $variant:ident = $value:expr),+ $(,)?
    }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[repr(u8)]
        pub enum $name {
            $($(#[$vmeta])* $variant = $value),+
        }

        impl_all!($name, [$($variant),+]);
        impl_conversions!($name, u8, [$($variant),+]);
        impl_conversions!($name, u16, [$($variant),+]);
    };
}

/// Declares an enumeration with `#[repr(u16)]` and the full set of conversions.
macro_rules! enum_u16 {
    ($(#[$doc:meta])* $name:ident {
        $($(#[$vmeta:meta])* $variant:ident = $value:expr),+ $(,)?
    }) => {
        $(#[$doc])*
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
        #[repr(u16)]
        pub enum $name {
            $($(#[$vmeta])* $variant = $value),+
        }

        impl_all!($name, [$($variant),+]);
        impl_conversions!($name, u16, [$($variant),+]);
        impl_conversions!($name, u8, [$($variant),+]);
    };
}

// The `enums` body is split by concern into private child modules (HR-2.2);
// their items are re-exported below, so the `crate::enums::*` paths are unchanged.
mod constants;
mod surface;
mod teams;
mod unit_orders;
mod unit_type;

// Re-exports of the moved items keep the crate paths unchanged.
pub use self::constants::unit_flags;
pub use self::constants::AI_STATE_MOVE_FINISHED_REMINDER;
pub use self::constants::AI_STATE_NO_RETREAT;
pub use self::constants::AI_STATE_RETREAT_REMINDER;
pub use self::constants::AI_STATE_TARGET_COOLDOWN_MASK;
pub use self::constants::CARGO_FUEL;
pub use self::constants::CARGO_GOLD;
pub use self::constants::CARGO_MASK;
pub use self::constants::CARGO_MATERIALS;
pub use self::constants::CONNECTION_BEING_TESTED;
pub use self::constants::CONNECTOR_EAST_BOTTOM;
pub use self::constants::CONNECTOR_EAST_TOP;
pub use self::constants::CONNECTOR_NORTH_LEFT;
pub use self::constants::CONNECTOR_NORTH_RIGHT;
pub use self::constants::CONNECTOR_SOUTH_LEFT;
pub use self::constants::CONNECTOR_SOUTH_RIGHT;
pub use self::constants::CONNECTOR_WEST_BOTTOM;
pub use self::constants::CONNECTOR_WEST_TOP;
pub use self::constants::INFO_MAP_CLEAR_OUT_ZONE;
pub use self::constants::INFO_MAP_EXPLORED;
pub use self::constants::INFO_MAP_FRONTIER;
pub use self::constants::INFO_MAP_MINE_FIELD;
pub use self::constants::INFO_MAP_NO_INFO;
pub use self::constants::RESOURCE_MAP_VISIBILITY_MASK;
pub use self::surface::Surface;
pub use self::surface::SurfaceType;
pub use self::teams::AiStrategy;
pub use self::teams::CautionLevel;
pub use self::teams::FileType;
pub use self::teams::GameStateType;
pub use self::teams::Opponent;
pub use self::teams::OpponentType;
pub use self::teams::Planet;
pub use self::teams::PlanetType;
pub use self::teams::PlayMode;
pub use self::teams::ResearchTopic;
pub use self::teams::ResearchTopicType;
pub use self::teams::TeamClan;
pub use self::teams::TeamClanType;
pub use self::teams::TeamIndex;
pub use self::teams::TeamType;
pub use self::teams::VictoryType;
pub use self::teams::WinLossState;
pub use self::teams::AI_STRATEGY_MAX;
pub use self::teams::PLAYER_TEAM_MAX;
pub use self::teams::RESEARCH_TOPIC_COUNT;
pub use self::unit_orders::UnitOrder;
pub use self::unit_orders::UnitOrderState;
pub use self::unit_orders::UnitOrderStateType;
pub use self::unit_orders::UnitOrderType;
pub use self::unit_orders::ORDER_COUNT_MAX;
pub use self::unit_type::UnitType;
pub use self::unit_type::UNIT_END;
pub use self::unit_type::UNIT_TYPE_COUNT;

// ---------------------------------------------------------------------------
// Tests: values, sizes, round-trip of all variants
// ---------------------------------------------------------------------------

#[cfg(test)]
#[path = "enums_tests.rs"]
mod tests;
