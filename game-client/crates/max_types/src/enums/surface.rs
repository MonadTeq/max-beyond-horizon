//! `Surface` — the cell passability bit mask (`SURFACE_TYPE_*`).
//!
//! Split from `enums` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// SurfaceType — passability bit mask
// ---------------------------------------------------------------------------

/// Cell passability — C++ `SURFACE_TYPE_*`, save.md `SurfaceType`.
///
/// This is a **bit mask**, not an exclusive enum: a cell can be
/// `LAND | COAST`, `WATER | COAST`, etc. One byte per cell (`SurfaceMap`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default, Serialize, Deserialize)]
pub struct Surface(u8);

impl Surface {
    /// `SURFACE_TYPE_NONE`.
    pub const NONE: Self = Self(0x00);
    /// `SURFACE_TYPE_LAND`.
    pub const LAND: Self = Self(0x01);
    /// `SURFACE_TYPE_WATER`.
    pub const WATER: Self = Self(0x02);
    /// `SURFACE_TYPE_COAST`.
    pub const COAST: Self = Self(0x04);
    /// `SURFACE_TYPE_AIR`.
    pub const AIR: Self = Self(0x08);
    /// All defined bits (0x0F).
    pub const ALL: Self = Self(0x0F);

    /// Creates a mask from bits; `None` if unknown bits are set.
    #[inline]
    pub const fn from_bits(bits: u8) -> Option<Self> {
        if bits & !Self::ALL.0 == 0 {
            Some(Self(bits))
        } else {
            None
        }
    }

    /// Creates a mask, discarding unknown bits.
    #[inline]
    pub const fn from_bits_truncate(bits: u8) -> Self {
        Self(bits & Self::ALL.0)
    }

    /// Raw value of the mask.
    #[inline]
    pub const fn bits(self) -> u8 {
        self.0
    }

    /// The mask is empty.
    #[inline]
    pub const fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// Contains all bits of `other`.
    #[inline]
    pub const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    /// Overlaps with `other`.
    #[inline]
    pub const fn intersects(self, other: Self) -> bool {
        self.0 & other.0 != 0
    }
}

impl From<Surface> for u8 {
    #[inline]
    fn from(value: Surface) -> Self {
        value.0
    }
}

impl TryFrom<u8> for Surface {
    type Error = InvalidEnumValue;

    #[inline]
    fn try_from(raw: u8) -> Result<Self, Self::Error> {
        Self::from_bits(raw).ok_or_else(|| InvalidEnumValue::new("Surface", raw as u32))
    }
}

impl BitOr for Surface {
    type Output = Self;
    #[inline]
    fn bitor(self, rhs: Self) -> Self {
        Self(self.0 | rhs.0)
    }
}

impl BitOrAssign for Surface {
    #[inline]
    fn bitor_assign(&mut self, rhs: Self) {
        self.0 |= rhs.0;
    }
}

impl BitAnd for Surface {
    type Output = Self;
    #[inline]
    fn bitand(self, rhs: Self) -> Self {
        Self(self.0 & rhs.0)
    }
}

impl BitAndAssign for Surface {
    #[inline]
    fn bitand_assign(&mut self, rhs: Self) {
        self.0 &= rhs.0;
    }
}

impl BitXor for Surface {
    type Output = Self;
    #[inline]
    fn bitxor(self, rhs: Self) -> Self {
        Self(self.0 ^ rhs.0)
    }
}

impl BitXorAssign for Surface {
    #[inline]
    fn bitxor_assign(&mut self, rhs: Self) {
        self.0 ^= rhs.0;
    }
}

impl Not for Surface {
    type Output = Self;
    #[inline]
    fn not(self) -> Self {
        Self(!self.0 & Self::ALL.0)
    }
}

/// Alias of the C++/save.md `SurfaceType`.
pub type SurfaceType = Surface;
