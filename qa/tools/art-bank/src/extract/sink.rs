//! The bank sink: writing the extracted assets as PNGs and recording their
//! hashes.
//!
//! Split from `extract` under HR-2.2; behaviour-neutral.

use super::*;

/// Extracts one scale into `directory`; returns its totals and freeze entries.
///
/// The entries are relative to the bank (`sources_x<S>/<tag>.png`), exactly the
/// lines `meta/sources.sha256` carries — which is also what makes the ×4 replay
/// comparable to the freeze list.
pub(super) fn extract_scale(
    data: &GameData,
    directory: &Path,
    scale: u32,
    tile_mode: TileMode,
    sprite_mode: SpriteMode,
    ui_mode: UiMode,
    ai: Option<&AiSource>,
) -> Result<(ScaleSummary, Vec<(String, String)>)> {
    anyhow::ensure!(
        SCALES.contains(&scale),
        "unsupported presentation scale ×{scale} (expected ×2 or ×4)"
    );

    remove_stale_pngs(directory)?;

    let mut freeze = Vec::new();
    let (classes, files, bytes) = {
        let mut sink = BankSink::new(directory.to_path_buf(), &mut freeze);
        tiles::extract(data, scale, tile_mode, &mut sink)?;
        sprites::extract_with_mode(data, scale, sprite_mode, &mut sink)?;
        chrome::extract(data, scale, ui_mode, ai, &mut sink)?;
        chrome::extract_ui(scale, &mut sink)?;
        fonts::extract(scale, &mut sink)?;

        (std::mem::take(&mut sink.classes), sink.files, sink.bytes)
    };

    Ok((
        ScaleSummary {
            scale,
            classes,
            files,
            bytes,
        },
        freeze,
    ))
}

/// The sink that stores every asset as a PNG and records its hash.
pub(super) struct BankSink<'a> {
    directory: std::path::PathBuf,
    pub(super) classes: BTreeMap<AssetClass, ClassTotals>,
    pub(super) files: usize,
    pub(super) bytes: u64,
    freeze: &'a mut Vec<(String, String)>,
}

impl<'a> BankSink<'a> {
    pub(super) fn new(
        directory: std::path::PathBuf,
        freeze: &'a mut Vec<(String, String)>,
    ) -> Self {
        Self {
            directory,
            classes: BTreeMap::new(),
            files: 0,
            bytes: 0,
            freeze,
        }
    }
}

impl AssetSink for BankSink<'_> {
    fn asset(&mut self, asset: Asset) -> Result<()> {
        let file_name = asset.file_name();
        let path = self.directory.join(&file_name);
        let bytes = png::encode(asset.width, asset.height, &asset.rgba)?;

        std::fs::create_dir_all(&self.directory)
            .with_context(|| format!("cannot create {}", self.directory.display()))?;
        std::fs::write(&path, &bytes)
            .with_context(|| format!("cannot write {}", path.display()))?;

        let totals = self.classes.entry(asset.class).or_default();
        totals.tags += 1;
        totals.bytes += bytes.len() as u64;
        self.files += 1;
        self.bytes += bytes.len() as u64;

        // The freeze list is relative to the bank root, so it can be verified from
        // `game-assets/hd` with any sha256 tool.
        let relative = format!(
            "{}/{}",
            self.directory
                .file_name()
                .map(|name| name.to_string_lossy().to_string())
                .unwrap_or_default(),
            file_name
        );
        self.freeze.push((relative, sha256_hex(&bytes)));

        Ok(())
    }
}

/// Removes every PNG of a source directory (a stale asset must not survive).
pub(super) fn remove_stale_pngs(directory: &Path) -> Result<()> {
    if !directory.is_dir() {
        return Ok(());
    }

    for entry in std::fs::read_dir(directory)
        .with_context(|| format!("cannot list {}", directory.display()))?
    {
        let path = entry?.path();

        if path.is_file()
            && path
                .extension()
                .is_some_and(|extension| extension.eq_ignore_ascii_case("png"))
        {
            std::fs::remove_file(&path)
                .with_context(|| format!("cannot remove stale {}", path.display()))?;
        }
    }

    Ok(())
}
