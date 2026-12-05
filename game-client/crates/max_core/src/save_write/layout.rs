//! V70 object numbering and the unit bodies written from live state.
//! Split from `save_write` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Object layout
// ---------------------------------------------------------------------------

/// V70 object key: what exactly the object is in the graph.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum ObjectKey {
    /// Team `UnitValues`: base or current values of a type.
    TeamValues {
        /// Team.
        team: u8,
        /// `false` — current values, `true` — base.
        base: bool,
        /// Unit type index 0..92.
        unit_type: u16,
    },
    /// A `Complex` from the `TeamUnits::complexes` list.
    TeamComplex {
        /// Team.
        team: u8,
        /// `Complex::id`.
        id: i16,
    },
    /// `UnitValues` of a concrete unit (`UnitInfo::base_values`).
    UnitValues {
        /// The unit's `UnitId`.
        id: u16,
    },
    /// Unit path (`AirPath`/`BuilderPath`/`GroundPath`).
    UnitPath {
        /// The unit's `UnitId`.
        id: u16,
    },
    /// A `Complex` referenced by a unit but absent from the team list
    /// (corrupt save/desync): a minimal body is written.
    OrphanComplex {
        /// Team.
        team: u8,
        /// `Complex::id`.
        id: i16,
    },
    /// `UnitInfo`.
    Unit {
        /// The unit's `UnitId`.
        id: u16,
    },
}

/// Assignment of object numbers in traversal order (C++ `SmartFileWriter`).
#[derive(Debug, Default)]
pub(crate) struct Layout {
    next: u16,
    objects: BTreeMap<ObjectKey, u16>,
}

impl Layout {
    pub(crate) fn new() -> Self {
        Self {
            next: 1,
            objects: BTreeMap::new(),
        }
    }
    /// Object number for a key; a new object gets the next number.
    pub(crate) fn object(&mut self, key: ObjectKey) -> u16 {
        if let Some(index) = self.objects.get(&key) {
            return *index;
        }

        let index = self.next;
        self.next = self.next.saturating_add(1);
        self.objects.insert(key, index);
        index
    }
    /// Number of an already assigned object.
    pub(crate) fn get(&self, key: ObjectKey) -> Option<u16> {
        self.objects.get(&key).copied()
    }
    /// `UnitInfo` object number (0 — no unit).
    pub(crate) fn unit(&self, id: Option<UnitId>) -> u16 {
        id.and_then(|id| self.get(ObjectKey::Unit { id: id.0 }))
            .unwrap_or(0)
    }
}

/// `UnitValues` object number for the unit's `base_values`.
///
/// In C++ `UnitInfo::base_values` is a pointer to the team's `UnitValues` (base
/// or current — depending on when the unit was created), so the object is usually
/// **shared** with `TeamUnits`. At runtime only values remain, so
/// the restoration rule is: the unit's values equal the team's base → the base
/// object, equal the current → the current, otherwise (an upgrade not in the table) —
/// the unit's own object. For SAVE1/SAVE2 the rule matches the file
/// (checked by `tests/save_write.rs`).
pub(crate) fn unit_values_object(state: &GameState, info: &UnitInfo, layout: &mut Layout) -> u16 {
    let team = info.team.0 as usize;
    let unit_type = info.unit_type as usize;
    // Only the four playing teams' `TeamUnits` exist in the file. The derelict
    // team (`PLAYER_TEAM_ALIEN`) is a service team without a `TeamUnits` section,
    // so sharing a derelict unit's values with its live table would leave a
    // dangling object number; C++ writes such values as a separate object on
    // first reference.
    if team < SAVE_TEAM_COUNT {
        if let Some(units) = state.team_units.get(team) {
            if unit_type < UNIT_COUNT {
                if info.base_values == units.base_values[unit_type] {
                    return layout.object(ObjectKey::TeamValues {
                        team: info.team.0,
                        base: true,
                        unit_type: info.unit_type as u16,
                    });
                }
                if info.base_values == units.current_values[unit_type] {
                    return layout.object(ObjectKey::TeamValues {
                        team: info.team.0,
                        base: false,
                        unit_type: info.unit_type as u16,
                    });
                }
            }
        }
    }

    layout.object(ObjectKey::UnitValues { id: info.id.0 })
}

/// Writes a unit body and its nested objects; returns the object number.
///
/// Nested object order — as in C++ `UnitInfo::FileSave`: path,
/// `base_values`, complex, `parent_unit`, `enemy_unit`.
pub(crate) fn walk_unit(
    state: &GameState,
    id: UnitId,
    layout: &mut Layout,
    units: &mut Vec<SaveUnit>,
    depth: usize,
) -> Option<u16> {
    if depth > crate::save::MAX_UNIT_DEPTH {
        return None;
    }
    if let Some(object_index) = layout.get(ObjectKey::Unit { id: id.0 }) {
        return Some(object_index);
    }

    let info: &UnitInfo = state.unit(id)?;
    // Presentation is stored next to the unit in `GameState` (F5.3/B) and written to
    // V70 in the original byte order (`save::write_unit_body`).
    let presentation = state.presentation(id).cloned().unwrap_or_default();
    let object_index = layout.object(ObjectKey::Unit { id: id.0 });
    let team = info.team.0;

    let path_object_index = if info.path.is_some() {
        layout.object(ObjectKey::UnitPath { id: id.0 })
    } else {
        0
    };

    let base_values_object_index = unit_values_object(state, info, layout);

    let (complex_object_index, complex_value) = match info.complex {
        Some(complex_id) => {
            let in_team = state
                .team_units
                .get(team as usize)
                .and_then(|units| units.get_complex(complex_id))
                .copied();
            match in_team {
                Some(complex) => (
                    layout.object(ObjectKey::TeamComplex {
                        team,
                        id: complex_id.0,
                    }),
                    complex,
                ),
                None => {
                    // The complex is lost (the unit references a nonexistent id):
                    // write a minimal body so the reference stays valid.
                    let value = Complex::new(complex_id.0);
                    (
                        layout.object(ObjectKey::OrphanComplex {
                            team,
                            id: complex_id.0,
                        }),
                        value,
                    )
                }
            }
        }
        None => (0, Complex::new(0)),
    };

    let parent_object_index = match info.parent_unit {
        Some(parent) if parent != id => {
            walk_unit(state, parent, layout, units, depth + 1).unwrap_or(0)
        }
        _ => 0,
    };
    let enemy_object_index = match info.enemy_unit {
        Some(enemy) if enemy != id => {
            walk_unit(state, enemy, layout, units, depth + 1).unwrap_or(0)
        }
        _ => 0,
    };

    units.push(SaveUnit {
        object_index,
        info: info.clone(),
        presentation,
        path_object_index,
        base_values_object_index,
        complex_object_index,
        complex_value,
        parent_object_index,
        enemy_object_index,
    });

    Some(object_index)
}
