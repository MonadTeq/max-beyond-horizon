//! V70 object references and the saved object bodies.
//! Split from `save` under HR-2.2; behaviour-neutral.

use super::*;

impl<'a> Reader<'a> {
    pub(crate) fn object_ref(&mut self, allowed: &[SaveObjectKind]) -> Result<ObjRef> {
        let index = self.u16()?;
        if index == 0 {
            return Ok(ObjRef::Null);
        }
        if usize::from(index) <= self.kinds.len() {
            let kind = self.kinds[usize::from(index) - 1];
            if !allowed.contains(&kind) {
                return Err(SaveError::ObjectKindMismatch {
                    index,
                    expected: allowed[0].name(),
                    actual: kind.name(),
                });
            }
            return Ok(ObjRef::Existing(index));
        }
        let expected = (self.kinds.len() + 1) as u16;
        if index != expected {
            return Err(SaveError::InvalidObject {
                index,
                expected,
                offset: self.pos - 2,
            });
        }
        let type_index = self.u16()?;
        let kind =
            SaveObjectKind::from_type_index(type_index).ok_or(SaveError::InvalidObjectKind {
                type_index,
                offset: self.pos - 2,
            })?;
        if !allowed.contains(&kind) {
            return Err(SaveError::ObjectKindMismatch {
                index,
                expected: allowed[0].name(),
                actual: kind.name(),
            });
        }
        self.kinds.push(kind);
        Ok(ObjRef::New(index))
    }
    pub(crate) fn lookup_values(&self, index: u16) -> Result<UnitValues> {
        self.values_by_object
            .iter()
            .find(|(object, _)| *object == index)
            .map(|(_, values)| *values)
            .ok_or(SaveError::ObjectKindMismatch {
                index,
                expected: "UnitValues",
                actual: "unknown",
            })
    }
    pub(crate) fn lookup_complex(&self, index: u16) -> Result<Complex> {
        self.complexes_by_object
            .iter()
            .find(|(object, _)| *object == index)
            .map(|(_, complex)| *complex)
            .ok_or(SaveError::ObjectKindMismatch {
                index,
                expected: "Complex",
                actual: "unknown",
            })
    }
    pub(crate) fn lookup_path(&self, index: u16) -> Result<UnitPath> {
        self.paths_by_object
            .iter()
            .find(|(object, _)| *object == index)
            .map(|(_, path)| path.clone())
            .ok_or(SaveError::ObjectKindMismatch {
                index,
                expected: "UnitPath",
                actual: "unknown",
            })
    }
    pub(crate) fn read_unit_values_body(&mut self) -> Result<UnitValues> {
        let mut values = UnitValues::new();
        values.turns = self.u16()?;
        values.hits = self.u16()?;
        values.armor = self.u16()?;
        values.attack = self.u16()?;
        values.speed = self.u16()?;
        values.range = self.u16()?;
        values.rounds = self.u16()?;
        values.move_and_fire = self.u8()?;
        values.scan = self.u16()?;
        values.storage = self.u16()?;
        values.ammo = self.u16()?;
        values.attack_radius = self.u16()?;
        values.agent_adjust = self.u16()?;
        values.version = self.u16()?;
        // V70: `uint8_t legacy_units_built` -> `m_is_in_use = (value != 0)`.
        values.in_use = self.u8()? != 0;
        Ok(values)
    }
    pub(crate) fn read_complex_body(&mut self) -> Result<Complex> {
        Ok(Complex {
            raw: self.i16()?,
            fuel: self.i16()?,
            gold: self.i16()?,
            power: self.i16()?,
            workers: self.i16()?,
            buildings: self.i16()?,
            id: self.i16()?,
        })
    }
    pub(crate) fn read_path_body(&mut self, kind: SaveObjectKind) -> Result<UnitPath> {
        match kind {
            SaveObjectKind::GroundPath => {
                let end_x = self.i16()?;
                let end_y = self.i16()?;
                // V70: the step index is u16 (`GroundPath::FileLoad`).
                let step_index = u32::from(self.u16()?);
                let count = usize::from(self.u16()?);
                let mut steps = Vec::with_capacity(count);
                for _ in 0..count {
                    steps.push(crate::geo::PathStep::new(self.i8()?, self.i8()?));
                }
                Ok(UnitPath::Ground(GroundPath {
                    end_x,
                    end_y,
                    step_index,
                    steps,
                }))
            }
            SaveObjectKind::AirPath => Ok(UnitPath::Air(AirPath {
                length: self.i16()?,
                angle: self.i8()?,
                start_x: self.i16()?,
                start_y: self.i16()?,
                end_x: self.i16()?,
                end_y: self.i16()?,
                step_x: self.i32()?,
                step_y: self.i32()?,
                delta_x: self.i32()?,
                delta_y: self.i32()?,
            })),
            SaveObjectKind::BuilderPath => Ok(UnitPath::Builder(BuilderPath {
                direction_x: self.i16()?,
                direction_y: self.i16()?,
            })),
            other => Err(SaveError::ObjectKindMismatch {
                index: 0,
                expected: "UnitPath",
                actual: other.name(),
            }),
        }
    }
    pub(crate) fn read_unit_values_slot(&mut self) -> Result<SavedUnitValues> {
        Ok(match self.object_ref(&[SaveObjectKind::UnitValues])? {
            ObjRef::Null => SavedUnitValues {
                object_index: 0,
                values: UnitValues::new(),
            },
            ObjRef::New(index) => {
                let values = self.read_unit_values_body()?;
                self.values_by_object.push((index, values));
                SavedUnitValues {
                    object_index: index,
                    values,
                }
            }
            ObjRef::Existing(index) => SavedUnitValues {
                object_index: index,
                values: self.lookup_values(index)?,
            },
        })
    }
    pub(crate) fn read_path_slot(&mut self) -> Result<(u16, Option<UnitPath>)> {
        Ok(match self.object_ref(&PATH_KINDS)? {
            ObjRef::Null => (0, None),
            ObjRef::New(index) => {
                let kind = self.kinds[usize::from(index) - 1];
                let path = self.read_path_body(kind)?;
                self.paths_by_object.push((index, path.clone()));
                (index, Some(path))
            }
            ObjRef::Existing(index) => (index, Some(self.lookup_path(index)?)),
        })
    }
    pub(crate) fn read_complex_slot(&mut self) -> Result<SavedComplex> {
        Ok(match self.object_ref(&[SaveObjectKind::Complex])? {
            ObjRef::Null => SavedComplex {
                object_index: 0,
                complex: Complex::new(0),
            },
            ObjRef::New(index) => {
                let complex = self.read_complex_body()?;
                self.complexes_by_object.push((index, complex));
                SavedComplex {
                    object_index: index,
                    complex,
                }
            }
            ObjRef::Existing(index) => SavedComplex {
                object_index: index,
                complex: self.lookup_complex(index)?,
            },
        })
    }
}
