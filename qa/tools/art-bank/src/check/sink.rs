//! The check sink: gate A and gate B of one asset, and the per-scale accounting.
//!
//! Split from `check` under HR-2.2; behaviour-neutral.

use super::*;

impl<'a> CheckSink<'a> {
    #[cfg(test)]
    pub(super) fn new(
        bank: &'a ArtBank,
        cache: &'a RemasterCache,
        scale: u32,
        strict: bool,
    ) -> Self {
        Self::with_palettes(bank, cache, None, None, scale, strict)
    }

    pub(super) fn with_palettes(
        bank: &'a ArtBank,
        cache: &'a RemasterCache,
        palettes: Option<&'a Palettes>,
        preview: Option<&'a PreviewPalette>,
        scale: u32,
        strict: bool,
    ) -> Self {
        Self {
            bank,
            cache,
            palettes,
            preview,
            scale,
            strict,
            classes: BTreeMap::new(),
            tiles_per_world: BTreeMap::new(),
            hd_sprites: 0,
            hd_shadows: 0,
            hd_chrome: 0,
            hd_ui: 0,
            hd_fonts: 0,
            sprites_bytes: 0,
            chrome_bytes: 0,
            ui_bytes: 0,
            fonts_bytes: 0,
            tags: BTreeSet::new(),
            gaps: BTreeMap::new(),
            failures: Vec::new(),
        }
    }

    /// Compares one asset and accumulates the accounting.
    pub(super) fn check(&mut self, asset: &Asset) -> Result<()> {
        let class = asset.class;
        let mut entry = self.classes.get(&class).copied().unwrap_or_default();

        entry.tags += 1;
        self.tags.insert(asset.tag.clone());

        let outcome = self.compare(asset, &mut entry);

        self.classes.insert(class, entry);

        outcome
    }

    /// Gate A + gate B of one asset; `entry` is the running class counter.
    fn compare(&mut self, asset: &Asset, entry: &mut ClassCheck) -> Result<()> {
        let class = asset.class;
        let channel = Channel::of(class);

        // Gate A — the frozen PNG is the ×S nearest upscale of the source.
        let path = self.bank.sources(self.scale).join(asset.file_name());

        match png::read(&path) {
            Err(error) => {
                entry.missing += 1;
                self.failures.push(format!("{}: {error:#}", asset.tag));

                return Ok(());
            }
            Ok((width, height, rgba)) => {
                let identical = (width, height) == (asset.width, asset.height)
                    && png::diff(&rgba, &asset.rgba).is_identical();

                if !identical {
                    entry.identity_mismatch += 1;
                    self.failures.push(format!(
                        "{}: the PNG is not the re-derived x{} source ({}x{} on disk)",
                        asset.tag, self.scale, width, height
                    ));
                }

                // Gate G2 of the tile class — the source PNG uses only map-palette
                // colours and is fully opaque. The check is on the PNG, not on the
                // ETC1S payload: ETC1S is the planned lossy transport and its RGB
                // drift is reported (`texels exact` / `max delta`).
                if class == AssetClass::TerrainTile {
                    if let Some(palettes) = self.palettes {
                        if (width, height) == (asset.width, asset.height) {
                            let world = world_of_terrain_tag(&asset.tag);

                            if let Some(world_palette) = palettes.get(&world) {
                                let mask = &world_palette.mask;
                                let mut palette_escapes = 0_u64;
                                let mut alpha_escapes = 0_u64;

                                for texel in rgba.chunks_exact(4) {
                                    if texel[3] != u8::MAX {
                                        alpha_escapes += 1;
                                    }

                                    if !mask_contains(mask, [texel[0], texel[1], texel[2]]) {
                                        palette_escapes += 1;
                                    }
                                }

                                entry.palette_escapes += palette_escapes;
                                entry.alpha_escapes += alpha_escapes;

                                if palette_escapes > 0 {
                                    self.failures.push(format!(
                                        "{}: {palette_escapes} tile texels are outside the `{world}` map palette",
                                        asset.tag
                                    ));
                                }

                                if alpha_escapes > 0 {
                                    self.failures.push(format!(
                                        "{}: {alpha_escapes} tile texels are not opaque",
                                        asset.tag
                                    ));
                                }
                            }
                        }
                    }
                }
            }
        }

        // Gate B — the transport preserves what the class needs.
        //
        // An allowlisted gap has no transport at all: the tag must be absent from
        // the manifest so the runtime draws the original sprite, and the payload
        // and VRAM accounting do not apply to it.
        if let Some(policy) = gap_of_tag(&asset.tag) {
            entry.gaps += 1;
            *self.gaps.entry(policy.pattern.to_string()).or_default() += 1;

            if self.cache.resolve(&asset.tag).is_some() {
                self.failures.push(format!(
                    "{}: allowlisted gap is encoded (it must be absent from the manifest)",
                    asset.tag
                ));
            }

            return Ok(());
        }

        let Some(texture) = self.cache.resolve(&asset.tag) else {
            entry.missing += 1;
            self.failures.push(format!(
                "{}: not resolvable through the remaster manifest",
                asset.tag
            ));

            return Ok(());
        };

        if (texture.width(), texture.height()) != (asset.width, asset.height) {
            entry.size_mismatch += 1;
            self.failures.push(format!(
                "{}: decoded {}x{}, source {}x{}",
                asset.tag,
                texture.width(),
                texture.height(),
                asset.width,
                asset.height
            ));

            return Ok(());
        }

        let diff = png::diff(&asset.rgba, texture.pixels());

        entry.texels += diff.texels;
        entry.exact_texels += diff.texels - diff.rgba;
        entry.coverage_mismatch += diff.a;
        entry.payload_mismatch += diff.r;
        entry.max_delta = entry.max_delta.max(diff.max_delta);

        // Variant b: the ×2 index maps are stored as RGBA8 + zstd, so the decoded
        // bytes must not differ at all. This is the gate that UASTC failed (7.2 %
        // of texels drifted on 1514 of 1530 frames in the Phase 0 measurement).
        if transport_is_lossless(&asset.tag) {
            entry.lossless_mismatch += diff.rgba;

            if diff.rgba > 0 {
                self.failures.push(format!(
                    "{}: the lossless transport changed {}/{} texels (max delta {})",
                    asset.tag, diff.rgba, diff.texels, diff.max_delta
                ));
            }
        }

        if let Channel::IndexMap = channel {
            // G2's reference is the **original** frame, not the derived PNG: a
            // quantized map legitimately uses only a subset of the source indices.
            let source_indices = asset
                .origin_indices
                .unwrap_or_else(|| png::index_set(&asset.rgba));
            let escaped = texture
                .pixels()
                .chunks_exact(4)
                .filter(|texel| texel[3] != 0 && !source_indices[usize::from(texel[0])])
                .count();

            entry.index_escapes += escaped;

            if escaped > 0 {
                self.failures.push(format!(
                    "{}: {escaped} texels use a palette index outside the source frame",
                    asset.tag
                ));
            }

            // G2''' — every palette-cycle group of the source frame must stay
            // represented in the bank, the bank must not invent a group the frame
            // does not use, and the **share** of each group must stay near the
            // source's own share.
            //
            // G2 alone let the wrong-preview-palette defect through: the collapsed
            // index 9 is present in the frame's index set (a few body lights), so
            // containment held while the whole factory smoke moved into `9..16`
            // and the smoke groups `17..31` became empty. A group may vanish only
            // when all its source colours are duplicated in another cycle group
            // (the original palette has identical entries, e.g. `23` and `19` are
            // both `(15,15,15)`), which moves a texel between groups without
            // changing the colour.
            //
            // The share bound is the second half of the same gate: the
            // anchor-class tie-break keeps a static body texel static, so a group
            // cannot receive a large multiple of its own source texels either.
            // `glow-clan-landing.md` §1.2: without it the quantizer's colour ties
            // put the whole static body of `POWERSTN`/`LANDPLT` into one cycle
            // group (×9.6…×40 of the source share) — the "glowing building" of the
            // HD frame. The tolerance ([`CYCLE_GROUP_BANK_TOLERANCE`]) leaves room
            // for xBRZ border blends.
            if let Some(source_groups) = asset.origin_cycle_groups {
                let source_indices = asset
                    .origin_indices
                    .unwrap_or_else(|| png::index_set(&asset.rgba));
                let mut bank_groups = [0_u64; crate::scale::SPRITE_CYCLE_RANGES.len()];

                for texel in texture.pixels().chunks_exact(4) {
                    if texel[3] == 0 {
                        continue;
                    }

                    for (group, (start, end)) in
                        crate::scale::SPRITE_CYCLE_RANGES.iter().enumerate()
                    {
                        if (*start..=*end).contains(&texel[0]) {
                            bank_groups[group] += 1;
                        }
                    }
                }

                let scale = u64::from(self.scale);
                let share = scale * scale * CYCLE_GROUP_BANK_TOLERANCE;

                for (group, (start, end)) in crate::scale::SPRITE_CYCLE_RANGES.iter().enumerate() {
                    let source = source_groups[group];
                    let bank = bank_groups[group];

                    let missing = source > 0 && bank == 0;
                    let invented = source == 0 && bank > 0;
                    let tied = missing
                        && match self.preview {
                            None => true,
                            Some(preview) => {
                                group_ties_in_other_cycles(&source_indices, preview, *start, *end)
                            }
                        };

                    if (missing && !tied) || invented {
                        entry.cycle_escapes += 1;
                        self.failures.push(format!(
                            "{}: palette-cycle group {start}..={end} has {bank} bank texels, \
                             the source frame has {source}",
                            asset.tag
                        ));
                    } else if !invented && bank > u64::from(source) * share {
                        entry.cycle_escapes += 1;
                        self.failures.push(format!(
                            "{}: palette-cycle group {start}..={end} has {bank} bank texels, \
                             more than x{CYCLE_GROUP_BANK_TOLERANCE} the source share \
                             ({source} source texels x{scale}² = {} texels)",
                            asset.tag,
                            u64::from(source) * scale * scale
                        ));
                    }
                }
            }
        }

        match channel {
            Channel::Payload => {
                if diff.a != 0 || diff.r != 0 {
                    self.failures.push(format!(
                        "{}: the payload is not exact (A {}/{}, R {}/{})",
                        asset.tag, diff.a, diff.texels, diff.r, diff.texels
                    ));
                }
            }
            Channel::Coverage | Channel::IndexMap => {
                if diff.a != 0 {
                    self.failures.push(format!(
                        "{}: coverage drifted on {}/{} texels",
                        asset.tag, diff.a, diff.texels
                    ));
                }
            }
            Channel::Tile => {
                // The tile silhouette is the rectangle: coverage must stay exact.
                // The RGB drift of ETC1S is the planned lossy transport and is
                // reported in the table (`texels exact` / `max delta`).
                if diff.a != 0 {
                    self.failures.push(format!(
                        "{}: tile coverage drifted on {}/{} texels",
                        asset.tag, diff.a, diff.texels
                    ));
                }
            }
            Channel::Picture => {
                if self.strict && !diff.is_identical() {
                    self.failures.push(format!(
                        "{}: picture class differs on {}/{} texels (max delta {})",
                        asset.tag, diff.rgba, diff.texels, diff.max_delta
                    ));
                }
            }
        }

        self.account(asset, &texture, entry);

        Ok(())
    }

    /// The `HdPresenter::stats` accounting of one resolved texture.
    ///
    /// The byte counts mirror `max_app::hd`: terrain is RGBA8 (`pixels().len()`),
    /// an index map keeps two bytes per texel (`bank_bytes`), chrome is RGBA8 and a
    /// font atlas one coverage byte per texel (`fonts_bytes`). UI skins are not part
    /// of `HdStats` (the screen loads `HdUiSkin` itself), so they only count as tags.
    fn account(&mut self, asset: &Asset, texture: &RemasterTexture, entry: &mut ClassCheck) {
        let texels = u64::from(texture.width()) * u64::from(texture.height());

        match asset.class {
            AssetClass::TerrainTile => {
                let world = world_of_terrain_tag(&asset.tag);
                // A palette-cycle tile keeps one extra index byte per HD texel
                // (the animated index map of `HdTile`), so the VRAM accounting of
                // the HD terrain atlas includes it.
                let animated = tile_id_of_terrain_tag(&asset.tag)
                    .and_then(|tile_id| {
                        self.palettes
                            .and_then(|palettes| palettes.get(&world))
                            .and_then(|palette| palette.animated.get(usize::from(tile_id)))
                    })
                    .copied()
                    .unwrap_or(false);
                let bytes = texels * 4 + if animated { texels } else { 0 };
                let tiles = self.tiles_per_world.entry(world).or_insert((0, 0));

                tiles.0 += 1;
                tiles.1 += bytes;
                entry.decoded_bytes += bytes;
            }
            AssetClass::UnitSprite | AssetClass::UnitShadow => {
                if asset.class == AssetClass::UnitSprite {
                    self.hd_sprites += 1;
                } else {
                    self.hd_shadows += 1;
                }

                self.sprites_bytes += texels * 2;
                entry.decoded_bytes += texels * 2;
            }
            AssetClass::Chrome => {
                entry.decoded_bytes += texels * 4;

                // The three `HdChrome` images are resident for the whole match;
                // every further interface picture is loaded lazily by `HdUiBank`
                // and lives in a bounded cache (the match accounting below adds
                // that budget instead of the whole 537-picture bank).
                let core = chrome::CHROME_IMAGES.iter().any(|resource| {
                    asset.tag == max_assets::remaster::chrome_image_tag(resource, self.scale)
                });

                if core {
                    self.hd_chrome += 1;
                    self.chrome_bytes += texels * 4;
                } else {
                    self.hd_ui += 1;
                    self.ui_bytes += texels * 4;
                }
            }
            AssetClass::UiSlot => {
                entry.decoded_bytes += texels * 4;
            }
            AssetClass::Font => {
                self.hd_fonts += 1;
                self.fonts_bytes += texels;
                entry.decoded_bytes += texels;
            }
        }
    }

    /// Builds the per-scale result and the accounting of a match.
    pub(super) fn finish(mut self, scale: u32, manifest: &RemasterManifest) -> ScaleCheck {
        // A manifest tag no source backs (a stale encode) and a source the manifest
        // lacks are both fatal: the bank and the remaster root must be one set.
        let scale_tags: BTreeSet<&str> = manifest
            .assets
            .keys()
            .filter(|tag| scale_of_tag(tag) == Some(scale))
            .map(String::as_str)
            .collect();

        for missing in self
            .tags
            .iter()
            .filter(|tag| !scale_tags.contains(tag.as_str()))
        {
            // An allowlisted gap is expected to be absent from the manifest.
            if gap_of_tag(missing.as_str()).is_some() {
                continue;
            }

            self.failures
                .push(format!("{missing}: encoded but not in the manifest"));
        }

        for extra in scale_tags.iter().filter(|tag| !self.tags.contains(**tag)) {
            if gap_of_tag(extra).is_some() {
                self.failures.push(format!(
                    "{extra}: allowlisted gap is encoded but not in the bank"
                ));

                continue;
            }

            self.failures
                .push(format!("{extra}: in the manifest but not in the bank"));
        }

        let heaviest = self
            .tiles_per_world
            .iter()
            .max_by_key(|(_, (tags, bytes))| (*tags as u64, *bytes))
            .map(|(world, (tags, bytes))| (world.clone(), *tags, *bytes));
        let bank_tiles: usize = self.tiles_per_world.values().map(|(tags, _)| *tags).sum();
        let bank_tiles_bytes: u64 = self.tiles_per_world.values().map(|(_, bytes)| *bytes).sum();

        let bank_stats = HdStats {
            hd_tiles: bank_tiles,
            hd_sprites: self.hd_sprites,
            hd_shadows: self.hd_shadows,
            hd_chrome: self.hd_chrome,
            hd_ui: self.hd_ui,
            hd_fonts: self.hd_fonts,
            tiles_bytes: bank_tiles_bytes as usize,
            sprites_bytes: self.sprites_bytes as usize,
            chrome_bytes: self.chrome_bytes as usize,
            ui_bytes: self.ui_bytes as usize,
            fonts_bytes: self.fonts_bytes as usize,
            cache_bytes: 0,
            // The SDF layer and the GPU sprite-pass caches are runtime
            // presentation additions of the client; the offline bank check
            // measures the encoded/data layers only.
            sdf_frames: 0,
            sdf_bytes: 0,
            gpu_sprite_bytes: 0,
        };
        let render_scale = RenderScale::from_scale(scale).unwrap_or(RenderScale::Hd2);
        // A match holds the three chrome images plus the bounded interface cache;
        // the entire 537-picture bank is never resident (`HdUiBank` evicts).
        let ui_cache = if self.hd_ui > 0 {
            ui_cache_budget(render_scale)
        } else {
            0
        };
        let stats = HdStats {
            hd_tiles: heaviest.as_ref().map(|(_, tags, _)| *tags).unwrap_or(0),
            tiles_bytes: heaviest
                .as_ref()
                .map(|(_, _, bytes)| *bytes as usize)
                .unwrap_or(0),
            hd_ui: 0,
            ui_bytes: ui_cache,
            ..bank_stats
        };

        if !stats.fits_quota(render_scale) {
            self.failures.push(format!(
                "VRAM: {:.1} MiB of decoded layers exceed the {:.0} MiB quota at x{scale}",
                stats.total_mib(),
                vram_quota(render_scale) as f64 / (1024.0 * 1024.0)
            ));
        }

        ScaleCheck {
            scale,
            classes: std::mem::take(&mut self.classes),
            stats,
            heaviest_world: heaviest.map(|(world, _, _)| world),
            bank_stats,
            tiles_per_world: std::mem::take(&mut self.tiles_per_world),
            gaps: std::mem::take(&mut self.gaps),
            seams: None,
            failures: self.failures,
        }
    }
}

impl AssetSink for CheckSink<'_> {
    fn asset(&mut self, asset: Asset) -> Result<()> {
        self.check(&asset)
    }
}
