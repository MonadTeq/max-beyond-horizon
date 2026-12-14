//! The HD sprite bank of one `MAX.RES` resource: the HD frames and shadow
//! masks with the original sheet as the per-asset fallback, and the hot-spot
//! scaling of the loader.
//!
//! Split from `hd_sprites` under HR-2.2; behaviour-neutral.

use super::*;

// ---------------------------------------------------------------------------
// Sprite bank and loader
// ---------------------------------------------------------------------------

/// HD frames of one `MAX.RES` sprite resource, with the original sheets as the
/// per-asset fallback.
///
/// Mirrors [`crate::hd_terrain::HdTerrainAtlas`]: the original data is kept, so
/// every frame without an HD asset still draws through [`SpriteRenderer`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HdSpriteBank {
    id: u16,
    source: SpriteSheet,
    source_shadow: Option<ShadowSheet>,
    scale: RenderScale,
    /// `source.len()` entries: `Some` — an HD index frame for that index.
    frames: Vec<Option<HdIndexFrame>>,
    /// `source.len()` entries: `Some` — an HD shadow mask for that index.
    shadows: Vec<Option<HdShadowFrame>>,
    /// `source.len()` entries: `Some` — an SDF field for that index.
    sdfs: Vec<Option<HdSdfFrame>>,
}

impl HdSpriteBank {
    /// A bank with no HD assets: every frame falls back to `source`.
    pub fn new(
        source: SpriteSheet,
        source_shadow: Option<ShadowSheet>,
        scale: RenderScale,
    ) -> Self {
        let frames = vec![None; source.len()];
        let shadows = vec![None; source.len()];
        let sdfs = vec![None; source.len()];

        Self {
            id: 0,
            source,
            source_shadow,
            scale,
            frames,
            shadows,
            sdfs,
        }
    }

    /// A bank from already decoded frames (`tests`, or callers that resolve
    /// assets themselves). Both vectors are aligned to `source.len()`: missing
    /// entries become `None` (fallback), extra entries are dropped.
    pub fn with_frames(
        source: SpriteSheet,
        source_shadow: Option<ShadowSheet>,
        scale: RenderScale,
        mut frames: Vec<Option<HdIndexFrame>>,
        mut shadows: Vec<Option<HdShadowFrame>>,
    ) -> Self {
        let frame_count = source.len();
        frames.resize(frame_count, None);
        frames.truncate(frame_count);
        shadows.resize(frame_count, None);
        shadows.truncate(frame_count);

        Self {
            id: 0,
            source,
            source_shadow,
            scale,
            frames,
            shadows,
            sdfs: vec![None; frame_count],
        }
    }

    /// Replaces the SDF frames of the bank (`tests`, or callers that resolve
    /// the fields themselves). The vector is aligned to `source.len()`:
    /// missing entries become `None` (per-asset fallback), extra entries are
    /// dropped.
    pub fn with_sdf_frames(mut self, mut sdfs: Vec<Option<HdSdfFrame>>) -> Self {
        sdfs.resize(self.source.len(), None);
        sdfs.truncate(self.source.len());
        self.sdfs = sdfs;

        self
    }

    /// Loads every HD frame, shadow and SDF field of `source` from the remaster root.
    ///
    /// For frame `i` the R1 cache is asked for
    /// [`sprite_frame_tag(resource, i, scale)`](sprite_frame_tag) and
    /// [`sprite_shadow_tag(resource, i, scale)](sprite_shadow_tag). A tag the
    /// manifest does not list, a missing `.ktx2`, a transcode failure or a
    /// truncated texture leaves that frame on the original sheet — the fallback
    /// is per asset and never aborts the load.
    ///
    /// The hot spot of an HD frame (and shadow) is the original hot spot scaled
    /// by the resolution ratio of the asset, so an asset authored exactly `×S`
    /// keeps its anchor. A shadow whose original frame is absent is not loaded:
    /// its hot spot would be unknown.
    ///
    /// Frame `i` also resolves the additive SDF field
    /// [`sdf_sprite_tag(resource, i)`](sdf_sprite_tag). The field is authored at
    /// 1:1, so it keeps the **original** hot spot verbatim and is decoded once
    /// here (it has no recolor dependency); a missing tag or an undecodable
    /// field leaves that frame without an SDF frame — the per-asset fallback.
    pub fn load(
        cache: &RemasterCache,
        resource: &str,
        source: SpriteSheet,
        source_shadow: Option<ShadowSheet>,
        scale: RenderScale,
    ) -> Self {
        let multiplier = scale.scale();
        let mut frames = Vec::with_capacity(source.len());
        let mut shadows = Vec::with_capacity(source.len());
        let mut sdfs = Vec::with_capacity(source.len());

        for index in 0..source.len() {
            let frame_index = u16::try_from(index).unwrap_or(u16::MAX);
            let frame = source.frame(index);
            let frame_tag = sprite_frame_tag(resource, frame_index, multiplier);

            let hd_frame = cache
                .resolve(&frame_tag)
                .and_then(|texture| HdIndexMap::from_texture(&texture))
                .map(|map| {
                    let hot = frame
                        .map(|frame| scaled_hot_spot(frame, map.width(), map.height()))
                        .unwrap_or((0, 0));

                    HdIndexFrame::new(map, hot.0, hot.1)
                });

            frames.push(hd_frame);

            let shadow_frame = source_shadow.as_ref().and_then(|sheet| sheet.frame(index));
            let shadow_tag = sprite_shadow_tag(resource, frame_index, multiplier);
            let hd_shadow = match shadow_frame {
                Some(shadow) => cache
                    .resolve(&shadow_tag)
                    .and_then(|texture| HdIndexMap::from_texture(&texture))
                    .map(|map| {
                        let hot = scaled_hot_spot(shadow, map.width(), map.height());

                        HdShadowFrame::new(map, hot.0, hot.1)
                    }),
                None => None,
            };

            shadows.push(hd_shadow);

            let sdf_tag = sdf_sprite_tag(resource, frame_index);
            let sdf = cache.resolve_field(&sdf_tag).map(|field| {
                let hot = frame
                    .map(|frame| (frame.hotx, frame.hoty))
                    .unwrap_or((0, 0));

                HdSdfFrame::new(field, hot.0, hot.1)
            });

            sdfs.push(sdf);
        }

        Self::with_frames(source, source_shadow, scale, frames, shadows).with_sdf_frames(sdfs)
    }
    /// Assigns the stable sprite id used in [`HdSpriteKey`] when one
    /// [`HdSpriteCache`] serves several banks.
    pub fn with_id(mut self, id: u16) -> Self {
        self.id = id;
        self
    }

    /// Stable sprite id of the bank.
    pub fn id(&self) -> u16 {
        self.id
    }

    /// The original sheet (the fallback source).
    pub fn source(&self) -> &SpriteSheet {
        &self.source
    }

    /// The original shadow sheet, if the resource has one.
    pub fn source_shadow(&self) -> Option<&ShadowSheet> {
        self.source_shadow.as_ref()
    }

    /// Presentation scale the bank was loaded for.
    pub fn scale(&self) -> RenderScale {
        self.scale
    }

    /// Number of frames (from the original sheet).
    pub fn frame_count(&self) -> usize {
        self.source.len()
    }

    /// HD index frame, if one was loaded for `index`.
    pub fn hd_frame(&self, index: usize) -> Option<&HdIndexFrame> {
        self.frames.get(index)?.as_ref()
    }

    /// HD shadow mask, if one was loaded for `index`.
    pub fn hd_shadow(&self, index: usize) -> Option<&HdShadowFrame> {
        self.shadows.get(index)?.as_ref()
    }

    /// How many frames have an HD asset (`0..=frame_count()`).
    pub fn hd_frame_count(&self) -> usize {
        self.frames.iter().filter(|frame| frame.is_some()).count()
    }

    /// How many frames have an HD shadow (`0..=frame_count()`).
    pub fn hd_shadow_count(&self) -> usize {
        self.shadows
            .iter()
            .filter(|shadow| shadow.is_some())
            .count()
    }

    /// The SDF frame of `index`, if the field bank has one for that frame.
    pub fn sdf_frame(&self, index: usize) -> Option<&HdSdfFrame> {
        self.sdfs.get(index)?.as_ref()
    }

    /// How many frames have an SDF field (`0..=frame_count()`).
    pub fn sdf_frame_count(&self) -> usize {
        self.sdfs.iter().filter(|frame| frame.is_some()).count()
    }

    /// Resident bytes of the SDF fields of the bank (`width * height` each).
    pub fn sdf_bytes(&self) -> usize {
        self.sdfs
            .iter()
            .flatten()
            .map(|frame| frame.field().distance().len())
            .sum()
    }

    /// At least one frame has an HD asset (index frame, shadow or SDF field).
    pub fn is_hd(&self) -> bool {
        self.hd_frame_count() > 0 || self.hd_shadow_count() > 0 || self.sdf_frame_count() > 0
    }
}
