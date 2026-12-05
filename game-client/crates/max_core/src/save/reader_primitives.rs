//! V70 byte reader primitives and fixed strings.
//! Split from `save` under HR-2.2; behaviour-neutral.

use super::*;

pub(crate) fn fixed_bytes_to_string(bytes: &[u8]) -> String {
    let end = bytes
        .iter()
        .position(|byte| *byte == 0)
        .unwrap_or(bytes.len());
    String::from_utf8_lossy(&bytes[..end]).into_owned()
}

impl<'a> Reader<'a> {
    pub(crate) fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            kinds: Vec::new(),
            units: Vec::new(),
            values_by_object: Vec::new(),
            complexes_by_object: Vec::new(),
            paths_by_object: Vec::new(),
        }
    }
    pub(crate) fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
    pub(crate) fn take(&mut self, size: usize) -> Result<&'a [u8]> {
        if self.remaining() < size {
            return Err(SaveError::UnexpectedEof {
                offset: self.pos,
                needed: size,
            });
        }
        let slice = &self.data[self.pos..self.pos + size];
        self.pos += size;
        Ok(slice)
    }
    pub(crate) fn u8(&mut self) -> Result<u8> {
        Ok(self.take(1)?[0])
    }
    pub(crate) fn i8(&mut self) -> Result<i8> {
        Ok(self.u8()? as i8)
    }
    pub(crate) fn bool(&mut self) -> Result<bool> {
        Ok(self.u8()? != 0)
    }
    pub(crate) fn u16(&mut self) -> Result<u16> {
        let bytes = self.take(2)?;
        Ok(u16::from_le_bytes([bytes[0], bytes[1]]))
    }
    pub(crate) fn i16(&mut self) -> Result<i16> {
        Ok(self.u16()? as i16)
    }
    pub(crate) fn u32(&mut self) -> Result<u32> {
        let bytes = self.take(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
    pub(crate) fn i32(&mut self) -> Result<i32> {
        Ok(self.u32()? as i32)
    }
    pub(crate) fn point(&mut self) -> Result<Point> {
        Ok(Point::new(self.i16()?, self.i16()?))
    }
    pub(crate) fn rect(&mut self) -> Result<Rect> {
        Ok(Rect {
            ulx: self.i32()?,
            uly: self.i32()?,
            lrx: self.i32()?,
            lry: self.i32()?,
        })
    }
    pub(crate) fn bytes<const N: usize>(&mut self) -> Result<[u8; N]> {
        let slice = self.take(N)?;
        let mut out = [0u8; N];
        out.copy_from_slice(slice);
        Ok(out)
    }
    pub(crate) fn u16_array<const N: usize>(&mut self) -> Result<[u16; N]> {
        let mut out = [0u16; N];
        for item in out.iter_mut() {
            *item = self.u16()?;
        }
        Ok(out)
    }
    pub(crate) fn i16_array<const N: usize>(&mut self) -> Result<[i16; N]> {
        let mut out = [0i16; N];
        for item in out.iter_mut() {
            *item = self.i16()?;
        }
        Ok(out)
    }
    pub(crate) fn enum_u8<T>(&mut self, what: &'static str) -> Result<T>
    where
        T: TryFrom<u8>,
    {
        let offset = self.pos;
        let raw = self.u8()?;
        T::try_from(raw).map_err(|_| SaveError::InvalidEnum {
            what,
            value: u32::from(raw),
            offset,
        })
    }
    pub(crate) fn enum_u16<T>(&mut self, what: &'static str) -> Result<T>
    where
        T: TryFrom<u16>,
    {
        let offset = self.pos;
        let raw = self.u16()?;
        T::try_from(raw).map_err(|_| SaveError::InvalidEnum {
            what,
            value: u32::from(raw),
            offset,
        })
    }
    /// Reads a `signed int` from the file and converts it to an enum (`IniOptions`).
    pub(crate) fn enum_i32<T>(
        &mut self,
        what: &'static str,
        convert: impl Fn(i32) -> Option<T>,
    ) -> Result<T> {
        let offset = self.pos;
        let raw = self.i32()?;
        convert(raw).ok_or(SaveError::InvalidEnum {
            what,
            value: raw as u32,
            offset,
        })
    }
}
