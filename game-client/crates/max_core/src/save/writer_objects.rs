//! V70 object references and saved object bodies.
//! Split from `save` under HR-2.2; behaviour-neutral.

use super::*;

impl Writer {
    /// Object reference header. Returns `true` if the body must be written
    /// immediately after the header.
    pub(crate) fn object_ref(&mut self, stored: u16, kind: SaveObjectKind) -> Result<bool> {
        if stored == 0 {
            self.u16(0);
            return Ok(false);
        }
        let next = self.objects + 1;
        if stored > next {
            return Err(SaveError::ForwardReference {
                index: stored,
                next,
            });
        }
        if stored == next {
            self.u16(stored);
            self.u16(kind.type_index());
            self.objects += 1;
            Ok(true)
        } else {
            self.u16(stored);
            Ok(false)
        }
    }
    pub(crate) fn write_unit_values_body(&mut self, values: &UnitValues) {
        self.u16(values.turns);
        self.u16(values.hits);
        self.u16(values.armor);
        self.u16(values.attack);
        self.u16(values.speed);
        self.u16(values.range);
        self.u16(values.rounds);
        self.u8(values.move_and_fire);
        self.u16(values.scan);
        self.u16(values.storage);
        self.u16(values.ammo);
        self.u16(values.attack_radius);
        self.u16(values.agent_adjust);
        self.u16(values.version);
        // V70: `legacy_units_built` (u8), not bool.
        self.u8(u8::from(values.in_use));
    }
    pub(crate) fn write_complex_body(&mut self, complex: &Complex) {
        self.i16(complex.raw);
        self.i16(complex.fuel);
        self.i16(complex.gold);
        self.i16(complex.power);
        self.i16(complex.workers);
        self.i16(complex.buildings);
        self.i16(complex.id);
    }
    pub(crate) fn write_path_body(&mut self, path: &UnitPath) {
        match path {
            UnitPath::Ground(ground) => {
                self.i16(ground.end_x);
                self.i16(ground.end_y);
                self.u16(ground.step_index as u16);
                self.u16(ground.steps.len() as u16);
                for step in &ground.steps {
                    self.i8(step.x);
                    self.i8(step.y);
                }
            }
            UnitPath::Air(air) => {
                self.i16(air.length);
                self.i8(air.angle);
                self.i16(air.start_x);
                self.i16(air.start_y);
                self.i16(air.end_x);
                self.i16(air.end_y);
                self.i32(air.step_x);
                self.i32(air.step_y);
                self.i32(air.delta_x);
                self.i32(air.delta_y);
            }
            UnitPath::Builder(builder) => {
                self.i16(builder.direction_x);
                self.i16(builder.direction_y);
            }
        }
    }
    pub(crate) fn write_unit_values_slot(&mut self, slot: &SavedUnitValues) -> Result<()> {
        if self.object_ref(slot.object_index, SaveObjectKind::UnitValues)? {
            let values = slot.values;
            self.write_unit_values_body(&values);
        }
        Ok(())
    }
    pub(crate) fn write_complex_slot(&mut self, slot: &SavedComplex) -> Result<()> {
        if self.object_ref(slot.object_index, SaveObjectKind::Complex)? {
            let complex = slot.complex;
            self.write_complex_body(&complex);
        }
        Ok(())
    }
}
