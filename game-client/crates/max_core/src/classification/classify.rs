//! The sealed `UnitType` extension trait and the per-instance `UnitInfo` helpers.
//! Split from `classification` under HR-2.2; behaviour-neutral.

use super::*;

/// Classification of [`UnitType`] — an extension trait (orphan rule, F5.2).
///
/// `UnitType` is declared in the lower layer (`max_types::enums`), and these methods read
/// `max_core` data (`UNIT_TYPE_PROPERTIES`, `BASE_UNIT_VALUES`, the
/// `TURRET_`/`PRODUCING_`/`EFFECT_`/`DECORATION_`/`PLOT_PROP_UNIT_TYPES`),
/// so they cannot remain an inherent `impl` of this crate.
///
/// The trait is **sealed** ([`sealed::Sealed`] is a private supertrait): downstream
/// crates may call the methods but cannot implement the trait for their own types.
///
/// The import is **explicit**, at the call site (`use max_core::UnitTypeClassify;`),
/// no glob re-exports. `UnitType::tag()` remains inherent and travels with the type.
//
// `self` by value — as in the former `UnitType` inherent methods (`Copy` type,
// pass by value is free and keeps call sites unchanged). Clippy
// warns about `is_*`/`self` only for trait methods where the implementor's `Copy`
// is unknown; here it is an intentional exception, not a style violation.
#[allow(clippy::wrong_self_convention)]
pub trait UnitTypeClassify: sealed::Sealed {
    /// Type combat role ([`CombatRole::classify`]).
    fn combat_role(self) -> CombatRole;

    /// Type form ([`Mobility::classify`]).
    fn mobility(self) -> Mobility;

    /// Type footprint ([`Footprint::classify`]): 1×1 or 2×2.
    fn footprint(self) -> Footprint;

    /// Whether the type occupies 2×2 (`BUILDING`). Layout, see [`Footprint`].
    fn is_quad(self) -> bool;

    /// Type environment ([`Environment::classify`]).
    fn environment(self) -> Option<Environment>;

    /// Type cargo kind ([`CargoKind::classify`]).
    fn cargo_kind(self) -> CargoKind;

    /// Type object kind ([`ObjectKind::classify`]): unit / effect / decoration /
    /// plot decoration. `UnitType` does not change (F4).
    fn object_kind(self) -> ObjectKind;

    /// A real unit or building (`ObjectKind::Unit`, 70 types).
    fn is_unit(self) -> bool;

    /// Effect (`ObjectKind::Effect`): projectile, explosion, rubble, trail (14).
    fn is_effect(self) -> bool;

    /// Decoration/build site (`ObjectKind::Decoration`, 6).
    fn is_decoration(self) -> bool;

    /// Plot decoration (`ObjectKind::PlotProp`): `MASTER`, `HARVSTER`,
    /// `WALDO`.
    fn is_plot_prop(self) -> bool;

    /// Whether the type is producing (`Cargo_GetNetProduction`, [`PRODUCING_UNIT_TYPES`]).
    fn is_producing(self) -> bool;

    /// Air environment (`MOBILE_AIR_UNIT`) — [`Environment::Air`].
    fn is_air(self) -> bool;

    /// Ground environment (`MOBILE_LAND_UNIT` without `MOBILE_SEA_UNIT`) —
    /// [`Environment::Ground`].
    fn is_ground(self) -> bool;

    /// Sea environment (`MOBILE_SEA_UNIT` without `MOBILE_LAND_UNIT`) —
    /// [`Environment::Sea`].
    fn is_sea(self) -> bool;

    /// Land-sea environment (`MOBILE_SEA_UNIT | MOBILE_LAND_UNIT`) —
    /// [`Environment::Amphibious`].
    fn is_amphibious(self) -> bool;

    /// Mobile (`STATIONARY` cleared) — [`Mobility::Mobile`].
    fn is_mobile(self) -> bool;

    /// Building — [`Mobility::Building`] (`BUILDING` or a turret).
    ///
    /// **Not equivalent to the `BUILDING` bit**: turrets are buildings by the owner's
    /// decision, although their `BUILDING` flag (`0x10`, "2×2 structure") is cleared.
    /// Where the 2×2 layout specifically is checked, [`Footprint`] is used
    /// ([`is_quad()`](Self::is_quad)).
    fn is_building(self) -> bool;

    /// Stationary-other ([`Mobility::Stationary`]): `STATIONARY` without
    /// `BUILDING`, not a turret.
    ///
    /// Not to be confused with "immobile in general" (building or stationary-other): for
    /// that use `!is_mobile()`, which is equivalent to the `STATIONARY` bit.
    fn is_stationary(self) -> bool;

    /// Combat ([`CombatRole::Combat`]): `attack > 0`.
    fn is_combat(self) -> bool;
}

impl UnitTypeClassify for UnitType {
    /// Type combat role — [`CombatRole::classify`].
    #[inline]
    fn combat_role(self) -> CombatRole {
        CombatRole::classify(self)
    }
    /// Type form — [`Mobility::classify`].
    #[inline]
    fn mobility(self) -> Mobility {
        Mobility::classify(self)
    }
    /// Type footprint — [`Footprint::classify`].
    #[inline]
    fn footprint(self) -> Footprint {
        Footprint::classify(self)
    }
    /// Whether the type occupies 2×2 (`BUILDING`).
    #[inline]
    fn is_quad(self) -> bool {
        self.footprint().is_quad()
    }
    /// Type environment — [`Environment::classify`].
    #[inline]
    fn environment(self) -> Option<Environment> {
        Environment::classify(self)
    }
    /// Type cargo kind — [`CargoKind::classify`].
    #[inline]
    fn cargo_kind(self) -> CargoKind {
        CargoKind::classify(self)
    }
    /// Type object kind — [`ObjectKind::classify`].
    #[inline]
    fn object_kind(self) -> ObjectKind {
        ObjectKind::classify(self)
    }
    /// A real unit or building (`ObjectKind::Unit`, 70 types).
    #[inline]
    fn is_unit(self) -> bool {
        self.object_kind() == ObjectKind::Unit
    }
    /// Effect (`ObjectKind::Effect`): projectile, explosion, rubble, trail (14).
    #[inline]
    fn is_effect(self) -> bool {
        self.object_kind() == ObjectKind::Effect
    }
    /// Decoration/build site (`ObjectKind::Decoration`, 6).
    #[inline]
    fn is_decoration(self) -> bool {
        self.object_kind() == ObjectKind::Decoration
    }
    /// Plot decoration (`ObjectKind::PlotProp`): `MASTER`, `HARVSTER`,
    /// `WALDO`.
    #[inline]
    fn is_plot_prop(self) -> bool {
        self.object_kind() == ObjectKind::PlotProp
    }
    /// Whether the type is producing (`Cargo_GetNetProduction`).
    #[inline]
    fn is_producing(self) -> bool {
        PRODUCING_UNIT_TYPES.contains(&self)
    }
    /// Air environment — [`Environment::Air`].
    ///
    /// An exact equivalent of the `flags & MOBILE_AIR_UNIT != 0` check:
    /// `Environment::classify_flags` sets `Air` first and only by this
    /// bit, so there are no other sources of `Environment::Air`.
    #[inline]
    fn is_air(self) -> bool {
        self.environment() == Some(Environment::Air)
    }
    /// Ground environment — [`Environment::Ground`].
    ///
    /// Amphibious types do **not** fall here: for the `MOBILE_LAND_UNIT` bit
    /// (including amphibians) the condition is `is_ground() || is_amphibious()`.
    #[inline]
    fn is_ground(self) -> bool {
        self.environment() == Some(Environment::Ground)
    }
    /// Sea environment — [`Environment::Sea`].
    ///
    /// Amphibious types do **not** fall here: for the `MOBILE_SEA_UNIT` bit
    /// (including amphibians) the condition is `is_sea() || is_amphibious()`.
    #[inline]
    fn is_sea(self) -> bool {
        self.environment() == Some(Environment::Sea)
    }
    /// Land-sea environment — [`Environment::Amphibious`].
    #[inline]
    fn is_amphibious(self) -> bool {
        self.environment() == Some(Environment::Amphibious)
    }
    /// Mobile (`STATIONARY` cleared) — [`Mobility::Mobile`].
    #[inline]
    fn is_mobile(self) -> bool {
        self.mobility() == Mobility::Mobile
    }
    /// Building — [`Mobility::Building`] (`BUILDING` or a turret).
    #[inline]
    fn is_building(self) -> bool {
        self.mobility() == Mobility::Building
    }
    /// Stationary-other — [`Mobility::Stationary`].
    #[inline]
    fn is_stationary(self) -> bool {
        self.mobility() == Mobility::Stationary
    }
    /// Combat — [`CombatRole::Combat`] (`attack > 0`).
    #[inline]
    fn is_combat(self) -> bool {
        self.combat_role().is_combat()
    }
}

impl UnitInfo {
    /// Instance combat role by its `base_values` ([`CombatRole::classify_unit`]).
    #[inline]
    pub fn combat_role(&self) -> CombatRole {
        CombatRole::classify_unit(self)
    }
    /// Instance form by its flags ([`Mobility::classify_unit`]).
    #[inline]
    pub fn mobility(&self) -> Mobility {
        Mobility::classify_unit(self)
    }
    /// Instance footprint by its flags ([`Footprint::classify_unit`]).
    #[inline]
    pub fn footprint(&self) -> Footprint {
        Footprint::classify_unit(self)
    }
    /// Whether the instance occupies 2×2 (`BUILDING` in its flags).
    #[inline]
    pub fn is_quad(&self) -> bool {
        self.footprint().is_quad()
    }
    /// Instance environment by its flags ([`Environment::classify_unit`]).
    #[inline]
    pub fn environment(&self) -> Option<Environment> {
        Environment::classify_unit(self)
    }
    /// Instance cargo kind ([`CargoKind::classify_unit`]).
    #[inline]
    pub fn cargo_kind(&self) -> CargoKind {
        CargoKind::classify_unit(self)
    }
    /// Whether the instance is producing (a type property).
    #[inline]
    pub fn is_producing(&self) -> bool {
        self.unit_type.is_producing()
    }
    /// Instance air environment by its flags — [`UnitType::is_air`].
    #[inline]
    pub fn is_air(&self) -> bool {
        self.environment() == Some(Environment::Air)
    }
    /// Instance ground environment by its flags — [`UnitType::is_ground`].
    #[inline]
    pub fn is_ground(&self) -> bool {
        self.environment() == Some(Environment::Ground)
    }
    /// Instance sea environment by its flags — [`UnitType::is_sea`].
    #[inline]
    pub fn is_sea(&self) -> bool {
        self.environment() == Some(Environment::Sea)
    }
    /// Instance land-sea environment — [`UnitType::is_amphibious`].
    #[inline]
    pub fn is_amphibious(&self) -> bool {
        self.environment() == Some(Environment::Amphibious)
    }
    /// Whether the instance is mobile (`STATIONARY` cleared) — [`UnitType::is_mobile`].
    #[inline]
    pub fn is_mobile(&self) -> bool {
        self.mobility() == Mobility::Mobile
    }
    /// Whether the instance is a building — [`UnitType::is_building`] (turrets are buildings).
    #[inline]
    pub fn is_building(&self) -> bool {
        self.mobility() == Mobility::Building
    }
    /// Whether the instance is stationary-other — [`UnitType::is_stationary`].
    #[inline]
    pub fn is_stationary(&self) -> bool {
        self.mobility() == Mobility::Stationary
    }
    /// Whether the instance is combat (by its `base_values`) — [`UnitType::is_combat`].
    #[inline]
    pub fn is_combat(&self) -> bool {
        self.combat_role().is_combat()
    }
}
