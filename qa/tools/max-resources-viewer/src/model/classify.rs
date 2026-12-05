//! Record probe: which decoder fits a MAX.RES record, its frames and its category.
//!
//! Split from `model` under HR-2.2; behaviour-neutral.

use super::*;

/// Classifies all archive records (in file order, with duplicates).
///
/// Two passes: the interface tags are first grouped into widgets (the tags that
/// come in a state pair — down/up, on/off, disabled), because a widget is only
/// recognisable by its sibling state; then every record is classified.
pub fn classify_archive(archive: &ResArchive) -> Vec<ResourceInfo> {
    let entries = archive.list();
    let controls = control_tags(entries.iter().map(|entry| entry.name.as_str()));

    entries
        .iter()
        .map(|entry| classify_entry_with(archive, entry, &controls))
        .collect()
}

/// Classifies a single record without the archive-wide widget context.
///
/// A widget whose state sibling lives in the same archive is classified as a
/// static panel here; [`classify_archive`] is the context-aware entry point.
pub fn classify_entry(archive: &ResArchive, entry: &ResEntry) -> ResourceInfo {
    classify_entry_with(archive, entry, &HashSet::new())
}

/// Classifies a single record with the archive-wide widget set.
fn classify_entry_with(
    archive: &ResArchive,
    entry: &ResEntry,
    controls: &HashSet<String>,
) -> ResourceInfo {
    let bytes = entry_bytes(archive, entry);
    let name = entry.name.as_str();
    let mut info = ResourceInfo {
        index: entry.index,
        name: entry.name.clone(),
        offset: entry.offset,
        size: entry.size,
        kind: Kind::NonImage,
        category: Category::NonImage,
        width: 0,
        height: 0,
        frame_count: 0,
        frames: Vec::new(),
        palette: PaletteSource::None,
        transparent: None,
        ulx: 0,
        uly: 0,
        non_image: None,
        file_ref: None,
        first_bytes: bytes.iter().take(16).copied().collect(),
    };

    if let Some(cursor) = decode_cursor(name, bytes) {
        info.kind = Kind::Cursor;
        info.width = cursor.width;
        info.height = cursor.height;
        info.frame_count = usize::from(cursor.frame_count);
        info.frames = vec![
            FrameMeta {
                width: cursor.width as u16,
                height: cursor.height as u16,
                hot_x: cursor.hot_x as i16,
                hot_y: cursor.hot_y as i16,
            };
            usize::from(cursor.frame_count)
        ];
        info.palette = PaletteSource::ColorPal;
        info.transparent = Some(cursor.transparent);
        info.ulx = cursor.hot_x as i16;
        info.uly = cursor.hot_y as i16;
    } else if name.starts_with("S_") {
        if let Ok(sheet) = decode_shadow(bytes) {
            fill_shadow(&mut info, &sheet);
        }
    }

    if info.kind == Kind::NonImage {
        if let Some(image) = decode_simple(bytes) {
            info.kind = Kind::Simple;
            info.width = i32::from(image.width);
            info.height = i32::from(image.height);
            info.frame_count = 1;
            info.frames = vec![FrameMeta {
                width: image.width as u16,
                height: image.height as u16,
                hot_x: image.ulx,
                hot_y: image.uly,
            }];
            info.palette = PaletteSource::ColorPal;
            info.transparent = Some(image.transparent);
            info.ulx = image.ulx;
            info.uly = image.uly;
        }
    }

    if info.kind == Kind::NonImage {
        if let Ok(sheet) = decode_sprite(bytes) {
            info.kind = Kind::Sprite;
            info.frame_count = sheet.frames.len();
            info.frames = sheet
                .frames
                .iter()
                .map(|frame| FrameMeta {
                    width: frame.width,
                    height: frame.height,
                    hot_x: frame.hotx,
                    hot_y: frame.hoty,
                })
                .collect();
            if let Some(first) = sheet.frames.first() {
                info.width = i32::from(first.width);
                info.height = i32::from(first.height);
                info.ulx = first.hotx;
                info.uly = first.hoty;
            }
            info.palette = PaletteSource::ColorPal;
        }
    }

    if info.kind == Kind::NonImage {
        // `BigImage::decode` is very tolerant of short RLE and reads transparent
        // at offset 776; without a header check it "decodes" even text
        // (ATTRIBS/TIPS: the first ASCII bytes give width/height in the thousands).
        if big_header_plausible(bytes) {
            if let Ok(image) = BigImage::decode(bytes) {
                info.kind = Kind::Big;
                info.width = i32::from(image.width);
                info.height = i32::from(image.height);
                info.frame_count = 1;
                info.frames = vec![FrameMeta {
                    width: image.width as u16,
                    height: image.height as u16,
                    hot_x: image.ulx,
                    hot_y: image.uly,
                }];
                info.palette = PaletteSource::Own;
                info.transparent = Some(image.transparent);
                info.ulx = image.ulx;
                info.uly = image.uly;
            }
        }
    }

    if info.kind == Kind::NonImage {
        if let Ok(sheet) = decode_shadow(bytes) {
            fill_shadow(&mut info, &sheet);
        }
    }

    if info.kind == Kind::NonImage {
        if let Some(cursor) = decode_cursor_any(bytes) {
            info.kind = Kind::Cursor;
            info.width = cursor.width;
            info.height = cursor.height;
            info.frame_count = usize::from(cursor.frame_count);
            info.frames = vec![
                FrameMeta {
                    width: cursor.width as u16,
                    height: cursor.height as u16,
                    hot_x: cursor.hot_x as i16,
                    hot_y: cursor.hot_y as i16,
                };
                usize::from(cursor.frame_count)
            ];
            info.palette = PaletteSource::ColorPal;
            info.transparent = Some(cursor.transparent);
            info.ulx = cursor.hot_x as i16;
            info.uly = cursor.hot_y as i16;
        }
    }

    if info.kind.is_image() {
        info.category = image_category(name, info.kind, controls);
    } else {
        let (non_image, file_ref) = classify_non_image(name, bytes);
        info.non_image = Some(non_image);
        info.file_ref = file_ref;
        info.category = Category::NonImage;
    }

    info
}

fn fill_shadow(info: &mut ResourceInfo, sheet: &max_assets::ShadowSheet) {
    info.kind = Kind::Shadow;
    info.frame_count = sheet.frames.len();
    info.frames = sheet
        .frames
        .iter()
        .map(|frame| FrameMeta {
            width: frame.width,
            height: frame.height,
            hot_x: frame.hotx,
            hot_y: frame.hoty,
        })
        .collect();
    if let Some(first) = sheet.frames.first() {
        info.width = i32::from(first.width);
        info.height = i32::from(first.height);
        info.ulx = first.hotx;
        info.uly = first.hoty;
    }
    info.palette = PaletteSource::ColorPal;
}

fn entry_bytes<'a>(archive: &'a ResArchive, entry: &ResEntry) -> &'a [u8] {
    let start = entry.offset as usize;
    let end = start
        .saturating_add(entry.size as usize)
        .min(archive.data().len());

    if start <= end {
        &archive.data()[start..end]
    } else {
        &[]
    }
}

fn big_header_plausible(bytes: &[u8]) -> bool {
    if bytes.len() <= 776 {
        return false;
    }

    let width = i16::from_le_bytes([bytes[4], bytes[5]]);
    let height = i16::from_le_bytes([bytes[6], bytes[7]]);

    width > 0
        && height > 0
        && width <= 1024
        && height <= 1024
        && usize::from(width as u16) * usize::from(height as u16) <= 1_048_576
}

fn decode_simple(bytes: &[u8]) -> Option<SimpleImage> {
    // Exactly 8 bytes — a header without pixels; `SimpleImage::decode` reads
    // `bytes[8]` as transparent_color and panics on such a slice.
    if bytes.len() < 9 {
        return None;
    }
    let image = SimpleImage::decode(bytes).ok()?;
    let expected =
        8usize.checked_add(usize::from(image.width as u16) * usize::from(image.height as u16))?;

    (bytes.len() == expected).then_some(image)
}

fn decode_cursor(name: &str, bytes: &[u8]) -> Option<CursorDescriptor> {
    if !CURSOR_RESOURCES.contains(&name) {
        return None;
    }

    decode_cursor_any(bytes)
}

fn decode_cursor_any(bytes: &[u8]) -> Option<CursorDescriptor> {
    // `CursorDescriptor::decode` also reads the 9th byte (transparent).
    if bytes.len() < 9 {
        return None;
    }
    let cursor = CursorDescriptor::decode(bytes).ok()?;
    let expected =
        8usize + cursor.width as usize * cursor.height as usize * usize::from(cursor.frame_count);

    (bytes.len() == expected).then_some(cursor)
}
