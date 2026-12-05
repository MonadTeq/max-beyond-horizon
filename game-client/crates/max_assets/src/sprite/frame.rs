//! The sprite/shadow data model: runs, rows, frames, sheets and the unit frame info.
//!
//! Split from `sprite` under HR-2.2; behaviour-neutral.

/// One row run as recorded in the file.
///
/// For an ordinary sprite `pixels.len() == count`; for a shadow row `pixels` is empty:
/// there are no pixel bytes after the counter pair.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteRun {
    /// `u8 skip` — how many transparent pixels to skip.
    pub skip: u8,
    /// `u8 count` — how many pixels (for a shadow, darkened ones) follow.
    pub count: u8,
    /// Palette indices of the run; empty for shadows.
    pub pixels: Vec<u8>,
}

impl SpriteRun {
    /// The run contains no pixel bytes (a shadow row).
    #[inline]
    pub fn is_shadow(&self) -> bool {
        self.pixels.is_empty()
    }

    /// How many pixels of the row the run covers (`skip + count`).
    #[inline]
    pub fn span(&self) -> u32 {
        u32::from(self.skip) + u32::from(self.count)
    }
}

/// One frame row: a sequence of runs up to the `0xFF` terminator.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SpriteRow {
    /// Runs in file order.
    pub runs: Vec<SpriteRun>,
    /// Sum of `skip + count` over the runs; may be less than `width` (§4.2).
    pub painted: u32,
}

impl SpriteRow {
    /// How many runs have a non-empty pixel field.
    pub fn painted_runs(&self) -> usize {
        self.runs.iter().filter(|run| run.count > 0).count()
    }
}

/// Frame of an ordinary (non-shadow) sprite.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteFrame {
    /// Frame width in pixels.
    pub width: u16,
    /// Frame height in pixels.
    pub height: u16,
    /// Hot spot (anchor) along x.
    pub hotx: i16,
    /// Hot spot (anchor) along y.
    pub hoty: i16,
    /// Parsed rows — as in the file (no data is lost).
    pub rows: Vec<SpriteRow>,
    /// Frame pixels `width * height`, row-major: `None` is transparency.
    pub pixels: Vec<Option<u8>>,
}

impl SpriteFrame {
    /// Pixel by frame coordinates; `None` outside the boundary and on transparency.
    #[inline]
    pub fn pixel(&self, x: u32, y: u32) -> Option<u8> {
        if x >= u32::from(self.width) || y >= u32::from(self.height) {
            return None;
        }

        self.pixels[(y as usize) * (self.width as usize) + (x as usize)]
    }

    /// Frame row by index.
    #[inline]
    pub fn row(&self, y: usize) -> Option<&SpriteRow> {
        self.rows.get(y)
    }

    /// Number of opaque pixels in the frame.
    pub fn opaque_pixels(&self) -> usize {
        self.pixels.iter().filter(|pixel| pixel.is_some()).count()
    }

    /// Frame rectangle taking the hot spot into account in "anchor" coordinates:
    /// `ulx = point.x - hotx`, `uly = point.y - hoty` (§5.1 with `divisor = 2`).
    pub fn bounds_for_anchor(&self, x: i32, y: i32) -> (i32, i32, i32, i32) {
        let ulx = x - i32::from(self.hotx);
        let uly = y - i32::from(self.hoty);

        (
            ulx,
            uly,
            ulx + i32::from(self.width),
            uly + i32::from(self.height),
        )
    }
}

/// Multi-frame sprite: `u16 image_count` + frames in sequence.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SpriteSheet {
    /// `image_count` from the header.
    pub image_count: u16,
    /// Frames in `frame_offset[]` order (`len() == image_count`).
    pub frames: Vec<SpriteFrame>,
}

impl SpriteSheet {
    /// Frame by index (`GetSpriteFrame`).
    #[inline]
    pub fn frame(&self, index: usize) -> Option<&SpriteFrame> {
        self.frames.get(index)
    }

    /// Number of frames (matches `image_count`).
    #[inline]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// No frames (impossible for a successfully parsed sprite).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }

    /// Frame by index with wrap-around modulo 8 — the unit frame layout is
    /// "phase × 8 + angle" (§5.3): `image_base + phase * 8 + angle`.
    ///
    /// Returns `None` if the resulting index is outside `image_count`.
    #[inline]
    pub fn directional_frame(
        &self,
        image_base: usize,
        phase: usize,
        angle: usize,
    ) -> Option<&SpriteFrame> {
        self.frames.get(image_base + phase * 8 + angle)
    }
}

/// Unit frame header — the `D_*` resource (`Unit::GetFrameInfo`,
/// `origins/max-cpp-port/src/unit.cpp:51-76`).
///
/// This is **not** a sprite but an 8-byte (or 24-byte for turrets) block of
/// metadata: bases and counts of hull, turret, firing and connector frames.
/// For units with `TURRET_SPRITE`/`SPINNING_TURRET` there follow 8 pairs
/// `(dx, dy): i8` — `angle_offsets[body_angle]`, by how many pixels to shift
/// the turret relative to the anchor of the hull.
///
/// C++ reads the counters as `int8_t` (`D_INFANT[1] = 0xC8` → -56); here
/// the counters are `u8`, because negative frame counts do not exist and
/// the value is used only to choose a frame (200 for infantry).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FrameInfo {
    /// Hull frame base (`image_base`).
    pub image_base: u8,
    /// Number of hull frames (`image_count`).
    pub image_count: u8,
    /// Turret frame base (`turret_image_base`).
    pub turret_image_base: u8,
    /// Number of turret frames (`turret_image_count`).
    pub turret_image_count: u8,
    /// Firing frame base (`firing_image_base`).
    pub firing_image_base: u8,
    /// Number of firing frames (`firing_image_count`).
    pub firing_image_count: u8,
    /// Connector frame base (`connector_image_base`).
    pub connector_image_base: u8,
    /// Number of connector frames (`connector_image_count`).
    pub connector_image_count: u8,
    /// Turret offset for each of the 8 hull angles; zeros if the block is shorter.
    pub angle_offsets: [(i8, i8); 8],
}

impl FrameInfo {
    /// Size of the minimal block (8 counters).
    pub const HEADER_SIZE: usize = 8;
    /// Size of the block with `angle_offsets` (8 counters + 8 pairs).
    pub const TURRET_SIZE: usize = 24;

    /// Parses the `D_*` resource; `None` if it is shorter than 8 bytes.
    pub fn decode(bytes: &[u8]) -> Option<Self> {
        if bytes.len() < Self::HEADER_SIZE {
            return None;
        }

        let mut angle_offsets = [(0i8, 0i8); 8];

        if bytes.len() >= Self::TURRET_SIZE {
            for (index, offset) in angle_offsets.iter_mut().enumerate() {
                offset.0 = bytes[Self::HEADER_SIZE + index * 2] as i8;
                offset.1 = bytes[Self::HEADER_SIZE + index * 2 + 1] as i8;
            }
        }

        Some(Self {
            image_base: bytes[0],
            image_count: bytes[1],
            turret_image_base: bytes[2],
            turret_image_count: bytes[3],
            firing_image_base: bytes[4],
            firing_image_count: bytes[5],
            connector_image_base: bytes[6],
            connector_image_count: bytes[7],
            angle_offsets,
        })
    }

    /// `angle_offsets[body_angle]` — where to draw the turret (`angle` 0..7).
    pub fn turret_offset(&self, body_angle: u8) -> (i32, i32) {
        let (x, y) = self.angle_offsets[usize::from(body_angle & 7)];

        (i32::from(x), i32::from(y))
    }

    /// Turret frame index: `turret_image_base + turret_angle` (0..7).
    pub fn turret_frame_index(&self, turret_angle: u8) -> usize {
        usize::from(self.turret_image_base) + usize::from(turret_angle & 7)
    }
}

/// Shadow frame: a darkening mask instead of pixels (§4.3).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowFrame {
    /// Frame width in pixels.
    pub width: u16,
    /// Frame height in pixels.
    pub height: u16,
    /// Hot spot (anchor) along x.
    pub hotx: i16,
    /// Hot spot (anchor) along y.
    pub hoty: i16,
    /// Parsed rows: `{skip, count}` pairs without pixel bytes.
    pub rows: Vec<SpriteRow>,
    /// Mask `width * height`, row-major: `true` — darken the map pixel.
    pub mask: Vec<bool>,
}

impl ShadowFrame {
    /// Whether the frame pixel is darkened by coordinates.
    #[inline]
    pub fn darkened(&self, x: u32, y: u32) -> bool {
        if x >= u32::from(self.width) || y >= u32::from(self.height) {
            return false;
        }

        self.mask[(y as usize) * (self.width as usize) + (x as usize)]
    }

    /// Number of darkened pixels in the frame.
    pub fn darkened_pixels(&self) -> usize {
        self.mask.iter().filter(|&&cell| cell).count()
    }

    /// Shadow rectangle taking the hot spot into account (like [`SpriteFrame::bounds_for_anchor`]).
    pub fn bounds_for_anchor(&self, x: i32, y: i32) -> (i32, i32, i32, i32) {
        let ulx = x - i32::from(self.hotx);
        let uly = y - i32::from(self.hoty);

        (
            ulx,
            uly,
            ulx + i32::from(self.width),
            uly + i32::from(self.height),
        )
    }
}

/// Multi-frame shadow (`S_*` resource).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShadowSheet {
    /// `image_count` from the header.
    pub image_count: u16,
    /// Frames in `frame_offset[]` order.
    pub frames: Vec<ShadowFrame>,
}

impl ShadowSheet {
    /// Frame by index.
    #[inline]
    pub fn frame(&self, index: usize) -> Option<&ShadowFrame> {
        self.frames.get(index)
    }

    /// Number of frames.
    #[inline]
    pub fn len(&self) -> usize {
        self.frames.len()
    }

    /// No frames (impossible for a successfully parsed shadow).
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.frames.is_empty()
    }
}

/// Result of [`decode`](crate::sprite::decode()): a sprite or a shadow — the mode is set by the caller.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum DecodedSprite {
    /// Ordinary sprite: palette index pixels.
    Sprite(SpriteSheet),
    /// Shadow: a darkening mask.
    Shadow(ShadowSheet),
}

impl DecodedSprite {
    /// Sprite, if the body was decoded in ordinary mode.
    pub fn as_sprite(&self) -> Option<&SpriteSheet> {
        match self {
            Self::Sprite(sheet) => Some(sheet),
            Self::Shadow(_) => None,
        }
    }

    /// Shadow, if the body was decoded in shadow mode.
    pub fn as_shadow(&self) -> Option<&ShadowSheet> {
        match self {
            Self::Sprite(_) => None,
            Self::Shadow(sheet) => Some(sheet),
        }
    }

    /// The body was decoded as a shadow.
    pub fn is_shadow(&self) -> bool {
        matches!(self, Self::Shadow(_))
    }
}
