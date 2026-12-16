//! FLC animation export: PNG frames, the GIF and the source-file copy.
//!
//! Split from `export` under HR-2.2; behaviour-neutral.

use max_assets::flic::FlicFrame;

use super::*;

/// FLC export: PNG frames, `animation.gif`, the HUD `preview.png` (single frame)
/// or `preview.gif` (multi-frame), a copy of the `.FLC`.
pub(super) fn export_animation(
    archive: &ResArchive,
    options: &ExportOptions,
    tag: &str,
    window: &[[u8; 3]; 256],
    files: &mut UnitFiles,
    notes: &mut Vec<String>,
) -> Result<(String, usize)> {
    let bytes = archive
        .read(tag)
        .map_err(|error| anyhow!("ресурс {tag}: {error}"))?;
    let reference = max_assets::res::parse_file_ref(bytes)
        .ok_or_else(|| anyhow!("ресурс {tag}: не ссылка на файл"))?;
    let path = find_flc(&options.flc_dir, reference)
        .ok_or_else(|| anyhow!("файл {reference} не найден в {}", options.flc_dir.display()))?;

    let flic = Flic::open(&path).map_err(|error| anyhow!("{}: {error}", path.display()))?;
    let frames = flic
        .decode_all()
        .map_err(|error| anyhow!("{}: {error}", path.display()))?;

    if frames.is_empty() {
        bail!("{}: ни одного кадра", path.display());
    }

    let file_name = path
        .file_name()
        .map(|name| name.to_string_lossy().to_uppercase())
        .unwrap_or_else(|| reference.to_uppercase());
    let speed_ms = flic.speed_ms();
    let delay = gif::delay_from_ms(speed_ms);
    let first_palette = flic_palette(&frames[0].palette);
    let mut local_palettes: Vec<Option<[[u8; 3]; 256]>> = Vec::with_capacity(frames.len());

    // The HUD corner portrait: frames through the window palette (FRAMEPIC) on a
    // 128×128 canvas. A multi-frame FLC becomes an animated GIF (15 FPS, looping);
    // a single-frame FLC becomes a static PNG.
    export_preview(files, &frames, window);

    for (index, frame) in frames.iter().enumerate() {
        let colors = flic_palette(&frame.palette);
        let image = flic_frame_image(frame, &colors);

        files.png(format!("animation/frame_{index:03}.png"), &image);

        // A local color table — only if the palette differs from frame 0.
        local_palettes.push(if frame.palette == frames[0].palette {
            None
        } else {
            Some(colors)
        });
    }

    let width = u16::try_from(frames[0].width).unwrap_or(u16::MAX);
    let height = u16::try_from(frames[0].height).unwrap_or(u16::MAX);
    let gif_frames: Vec<GifFrame<'_>> = frames
        .iter()
        .zip(local_palettes.iter())
        .map(|(frame, local)| GifFrame {
            indices: &frame.pixels,
            local_palette: local.as_ref(),
            delay_cs: delay,
        })
        .collect();

    files.raw(
        "animation/animation.gif",
        gif::encode(width, height, &first_palette, &gif_frames),
    );
    files.raw(
        format!("animation/{file_name}"),
        fs::read(&path).with_context(|| format!("копия {}", path.display()))?,
    );

    if speed_ms == 0 {
        notes.push(format!(
            "{file_name}: speed = 0 в заголовке FLC — GIF идёт с задержкой {delay} (1/100 с)"
        ));
    }

    Ok((file_name, frames.len()))
}

/// Writes the HUD corner preview: `preview.gif` for a multi-frame FLC (looping
/// at the game's 15 FPS) or `preview.png` for a single-frame FLC.
fn export_preview(files: &mut UnitFiles, frames: &[FlicFrame], window: &[[u8; 3]; 256]) {
    if frames.len() == 1 {
        files.png("preview.png", &preview_frame_image(&frames[0], window));

        return;
    }

    let preview_frames: Vec<Vec<u8>> = frames.iter().map(preview_frame_indices).collect();
    let delay = gif::delay_from_ms(1000 / PREVIEW_FPS);
    let gif_frames: Vec<GifFrame<'_>> = preview_frames
        .iter()
        .map(|indices| GifFrame {
            indices,
            local_palette: None,
            delay_cs: delay,
        })
        .collect();

    files.raw(
        "preview.gif",
        gif::encode(
            PREVIEW_SIZE as u16,
            PREVIEW_SIZE as u16,
            window,
            &gif_frames,
        ),
    );
}

/// Looks up the FLC file in the directory case-insensitively (`tank03.flc` → `TANK03.FLC`).
pub fn find_flc(dir: &Path, reference: &str) -> Option<PathBuf> {
    let wanted = reference.to_uppercase();
    let direct = dir.join(&wanted);

    if direct.is_file() {
        return Some(direct);
    }

    for entry in fs::read_dir(dir).ok()?.flatten() {
        if entry.file_name().to_string_lossy().to_uppercase() == wanted {
            return Some(entry.path());
        }
    }

    None
}
