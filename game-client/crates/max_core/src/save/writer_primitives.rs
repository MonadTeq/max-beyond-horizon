//! V70 byte writer primitives.
//! Split from `save` under HR-2.2; behaviour-neutral.

use super::*;

impl Writer {
    pub(crate) fn new() -> Self {
        Self {
            out: Vec::new(),
            objects: 0,
        }
    }
    pub(crate) fn u8(&mut self, value: u8) {
        self.out.push(value);
    }
    pub(crate) fn i8(&mut self, value: i8) {
        self.out.push(value as u8);
    }
    pub(crate) fn bool(&mut self, value: bool) {
        self.out.push(u8::from(value));
    }
    pub(crate) fn u16(&mut self, value: u16) {
        self.out.extend_from_slice(&value.to_le_bytes());
    }
    pub(crate) fn i16(&mut self, value: i16) {
        self.out.extend_from_slice(&value.to_le_bytes());
    }
    pub(crate) fn u32(&mut self, value: u32) {
        self.out.extend_from_slice(&value.to_le_bytes());
    }
    pub(crate) fn i32(&mut self, value: i32) {
        self.out.extend_from_slice(&value.to_le_bytes());
    }
    pub(crate) fn point(&mut self, value: Point) {
        self.i16(value.x);
        self.i16(value.y);
    }
    pub(crate) fn rect(&mut self, value: Rect) {
        self.i32(value.ulx);
        self.i32(value.uly);
        self.i32(value.lrx);
        self.i32(value.lry);
    }
    pub(crate) fn bytes(&mut self, value: &[u8]) {
        self.out.extend_from_slice(value);
    }
}
