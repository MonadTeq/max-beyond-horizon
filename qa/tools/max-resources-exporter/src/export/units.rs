//! Export of one unit type: the frame ranges, the sprites, the shadow, the portrait and the JSON.
//!
//! Split from `export` under HR-2.2; behaviour-neutral.

use super::*;

/// Frames of one kind (body/turret/firing/connectors) from `D_*`.
struct FrameRanges {
    body: std::ops::Range<usize>,
    turret: std::ops::Range<usize>,
    firing: std::ops::Range<usize>,
    connectors: std::ops::Range<usize>,
    info: FrameInfo,
}

impl FrameRanges {
    /// Parses [`FrameInfo`] and clamps the ranges to the sprite frame count.
    ///
    /// `image_count == 0` for the body means "the whole sprite" (that is how `D_*` behaves without
    /// the fields), while for turret/firing/connectors it means "no frames".
    fn new(info: FrameInfo, total: usize) -> Self {
        let body = if info.image_count == 0 {
            0..total
        } else {
            clamp_range(info.image_base, info.image_count, total)
        };

        Self {
            body,
            turret: clamp_range(info.turret_image_base, info.turret_image_count, total),
            firing: clamp_range(info.firing_image_base, info.firing_image_count, total),
            connectors: clamp_range(info.connector_image_base, info.connector_image_count, total),
            info,
        }
    }
}

/// `base..base + count` clamped to `total`; `count == 0` — empty.
fn clamp_range(base: u8, count: u8, total: usize) -> std::ops::Range<usize> {
    let start = usize::from(base).min(total);
    let end = (usize::from(base) + usize::from(count)).min(total);

    start..end.max(start)
}

/// Export of a single type.
pub(super) fn export_unit(
    archive: &ResArchive,
    palette: &Palette,
    window: &[[u8; 3]; 256],
    options: &ExportOptions,
    unit: &CargoUnit,
    index: usize,
) -> Result<UnitReport> {
    let unit_type = u16::try_from(index).expect("93 типа");
    let unit_kind = max_core::enums::UnitType::try_from(unit_type)
        .map_err(|_| anyhow!("тип {unit_type} вне UnitType"))?;
    let flags = max_core::access::unit_type_flags(unit_kind);
    let building = flags & max_core::enums::unit_flags::BUILDING != 0;
    let name = display_name(index, &unit.token).to_string();
    let mut files = UnitFiles::new();
    let mut notes = Vec::new();

    // --- sprite: body, turret, firing, connectors -----------------------
    let mut body_frames = 0;
    let mut turret_frames = 0;
    let mut firing_frames = 0;
    let mut connector_frames = 0;
    let mut shadow_frames = 0;
    let mut sprite_width = 0u32;
    let mut sprite_height = 0u32;

    let sprite_sheet: Option<SpriteSheet> = match &unit.sprite {
        Some(tag) => match archive.read(tag) {
            Ok(bytes) => match decode_sprite(bytes) {
                Ok(sheet) => Some(sheet),
                Err(error) => {
                    notes.push(format!("спрайт {tag}: {error}"));

                    None
                }
            },
            Err(_) => {
                // Types cut from the game (`MASTER`): the tag exists in `SC_UNITS`,
                // but the resource is no longer in `MAX.RES` — we create the directory anyway.
                notes.push(format!("спрайт {tag}: ресурса нет в MAX.RES"));

                None
            }
        },
        None => {
            notes.push("SC_UNITS: sprite = INVALID_ID".to_string());

            None
        }
    };

    let frame_info = match &unit.data {
        Some(tag) => match archive.read(tag) {
            Ok(bytes) => FrameInfo::decode(bytes),
            Err(error) => {
                notes.push(format!("D_* {tag}: {error}"));

                None
            }
        },
        None => {
            notes.push("SC_UNITS: data = INVALID_ID (кадры — весь спрайт)".to_string());

            None
        }
    };

    let mut sprite_json: Option<Value> = None;

    if let Some(sheet) = &sprite_sheet {
        let total = sheet.len();
        let ranges = FrameRanges::new(frame_info.unwrap_or_default(), total);

        if total < usize::from(ranges.info.image_base) + usize::from(ranges.info.image_count) {
            notes.push(format!(
                "D_*: image_base+image_count = {} > кадров в спрайте {total} — диапазон обрезан",
                usize::from(ranges.info.image_base) + usize::from(ranges.info.image_count)
            ));
        }

        for (dir, range, counter) in [
            ("sprites", &ranges.body, &mut body_frames),
            ("turret", &ranges.turret, &mut turret_frames),
            ("firing", &ranges.firing, &mut firing_frames),
            ("connectors", &ranges.connectors, &mut connector_frames),
        ] {
            for frame_index in range.clone() {
                files.png(
                    format!("{dir}/frame_{frame_index:03}.png"),
                    &sprite_frame_image(&sheet.frames[frame_index], palette),
                );
                *counter += 1;
            }
        }

        if body_frames == 0 {
            notes.push(format!(
                "корпус: пустой диапазон кадров (image_base={}, image_count={}, в спрайте {total})",
                ranges.info.image_base, ranges.info.image_count
            ));
        }

        let body: Vec<&SpriteFrame> = ranges.body.clone().map(|i| &sheet.frames[i]).collect();

        if let Some(first) = body.first() {
            sprite_width = u32::from(first.width);
            sprite_height = u32::from(first.height);

            let sheet_image = sprite_strip(&body, palette);
            let (sheet_width, sheet_height) = strip_dimensions(&sprite_meta(&body));

            files.png("sprites/sheet.png", &sheet_image);

            sprite_json = Some(json!({
                "unit": unit.token,
                "sprite_resource": unit.sprite,
                "data_resource": unit.data,
                "image_base": ranges.info.image_base,
                "image_count": ranges.info.image_count,
                "turret_image_base": ranges.info.turret_image_base,
                "turret_image_count": ranges.info.turret_image_count,
                "firing_image_base": ranges.info.firing_image_base,
                "firing_image_count": ranges.info.firing_image_count,
                "connector_image_base": ranges.info.connector_image_base,
                "connector_image_count": ranges.info.connector_image_count,
                "angle_offsets": ranges.info.angle_offsets
                    .iter()
                    .map(|(dx, dy)| [*dx, *dy])
                    .collect::<Vec<[i8; 2]>>(),
                "sheet_image_count": total,
                "sheet": {
                    "file": "sheet.png",
                    "width": sheet_width,
                    "height": sheet_height,
                    "frames": body.len(),
                    "layout": "horizontal_strip_by_hotspot",
                },
                "frame_size": [sprite_width, sprite_height],
                "hotspot": [
                    body[0].hotx,
                    body[0].hoty,
                ],
                "dirs": {
                    "sprites": ranges.body.clone().count(),
                    "turret": ranges.turret.clone().count(),
                    "firing": ranges.firing.clone().count(),
                    "connectors": ranges.connectors.clone().count(),
                },
                "palette": "COLOR.PAL (6-bit * 4)",
                "frames": collect_frames_json(sheet, &ranges),
            }));
        }
    }

    // --- shadow ---------------------------------------------------------
    let shadow_sheet: Option<ShadowSheet> = match &unit.shadow {
        Some(tag) => match archive.read(tag) {
            Ok(bytes) => match decode_shadow(bytes) {
                Ok(sheet) => Some(sheet),
                Err(error) => {
                    notes.push(format!("тень {tag}: {error}"));

                    None
                }
            },
            Err(error) => {
                notes.push(format!("тень {tag}: {error}"));

                None
            }
        },
        None => {
            notes.push("SC_UNITS: shadow = INVALID_ID (тени нет)".to_string());

            None
        }
    };

    let mut shadow_json = Value::Null;

    if let Some(sheet) = &shadow_sheet {
        for (frame_index, frame) in sheet.frames.iter().enumerate() {
            files.png(
                format!("shadow/frame_{frame_index:03}.png"),
                &shadow_frame_image(frame),
            );
            shadow_frames += 1;
        }

        if let Some(first) = sheet.frames.first() {
            shadow_json = json!({
                "resource": unit.shadow,
                "dir": "shadow",
                "frames": sheet.len(),
                "frame_size": [first.width, first.height],
                "hotspot": [first.hotx, first.hoty],
            });
        }
    }

    if let Some(json) = sprite_json.as_mut() {
        json["shadow"] = shadow_json.clone();
    }

    // --- portrait -------------------------------------------------------
    let mut portrait_source = PortraitSource::None;
    let mut portrait_width = 0;
    let mut portrait_height = 0;
    let mut portrait_scale = 0;

    if let Some(tag) = &unit.portrait {
        match archive.read(tag) {
            Ok(bytes) => match BigImage::decode(bytes) {
                Ok(image) => {
                    let portrait = big_image_image(&image, window);

                    portrait_width = portrait.width;
                    portrait_height = portrait.height;
                    portrait_source = PortraitSource::Resource;

                    if (portrait.width, portrait.height) != (PORTRAIT_WIDTH, PORTRAIT_HEIGHT) {
                        notes.push(format!(
                            "портрет {tag}: размер {}×{} вместо {PORTRAIT_WIDTH}×{PORTRAIT_HEIGHT}",
                            portrait.width, portrait.height
                        ));
                    }

                    files.png("portrait.png", &portrait);
                }
                Err(error) => notes.push(format!("портрет {tag}: {error}")),
            },
            Err(error) => notes.push(format!("портрет {tag}: {error}")),
        }
    }

    if portrait_source == PortraitSource::None {
        let mut made_fallback = false;

        if let Some(sheet) = &sprite_sheet {
            let ranges = FrameRanges::new(frame_info.unwrap_or_default(), sheet.len());

            if let Some(frame) = ranges.body.clone().next().map(|i| &sheet.frames[i]) {
                let portrait = portrait_fallback(frame, palette);

                portrait_width = portrait.width;
                portrait_height = portrait.height;
                portrait_scale = fallback_scale(frame);
                portrait_source = PortraitSource::Fallback;
                made_fallback = true;

                files.png("portrait.png", &portrait);
                notes.push(format!(
                    "портрет: P_* нет — fallback «первый кадр спрайта ×{portrait_scale}»"
                ));
            }
        }

        if !made_fallback {
            notes.push("портрет: нет ни P_*, ни спрайта — portrait.png не создан".to_string());
        }
    }

    // --- FLC animation --------------------------------------------------
    let mut flc_file = None;
    let mut flc_frames = 0;

    if let Some(tag) = &unit.flics {
        match export_animation(archive, options, tag, window, &mut files, &mut notes) {
            Ok((file, frames)) => {
                flc_file = Some(file);
                flc_frames = frames;
            }
            Err(error) => notes.push(format!("FLC {tag}: {error:#}")),
        }
    } else {
        notes.push("SC_UNITS: flics_animation = INVALID_ID (анимации нет)".to_string());
    }

    // --- sprite.json / unit.json ---------------------------------------
    if let Some(sprite_json) = &sprite_json {
        files.json("sprites/sprite.json", sprite_json);
    }

    let animation_json = if flc_frames > 0 {
        json!({
            "dir": "animation",
            "frames": flc_frames,
            "gif": "animation/animation.gif",
            "source_file": flc_file,
            "first_frame": "animation/frame_000.png",
            "preview": if flc_frames > 1 { "preview.gif" } else { "preview.png" },
        })
    } else {
        Value::Null
    };
    let portrait_file = if portrait_source == PortraitSource::None {
        Value::Null
    } else {
        json!("portrait.png")
    };
    // Sprite files exist only if the sprite was really exported (`MASTER` — no).
    let (sheet_file, sprite_json_file) = if sprite_json.is_some() {
        (json!("sprites/sheet.png"), json!("sprites/sprite.json"))
    } else {
        (Value::Null, Value::Null)
    };
    let kind = if building { "building" } else { "mobile" };

    let unit_json = json!({
        "token": unit.token,
        "unit_type": unit_type,
        "name": name,
        "kind": kind,
        "flags": {
            "building": building,
            "stationary": flags & max_core::enums::unit_flags::STATIONARY != 0,
            "mobile_land": flags & max_core::enums::unit_flags::MOBILE_LAND_UNIT != 0,
            "mobile_air": flags & max_core::enums::unit_flags::MOBILE_AIR_UNIT != 0,
            "mobile_sea": flags & max_core::enums::unit_flags::MOBILE_SEA_UNIT != 0,
            "turret_sprite": flags & max_core::enums::unit_flags::TURRET_SPRITE != 0,
            "spinning_turret": flags & max_core::enums::unit_flags::SPINNING_TURRET != 0,
        },
        "sources": {
            "sprite": unit.sprite,
            "shadow": unit.shadow,
            "data": unit.data,
            "portrait": unit.portrait,
            "flics": unit.flics,
        },
        "sprite": {
            "dir": "sprites",
            "sheet": sheet_file,
            "sprite_json": sprite_json_file,
            "frames_body": body_frames,
            "frames_turret": turret_frames,
            "frames_firing": firing_frames,
            "frames_connectors": connector_frames,
            "frames_shadow": shadow_frames,
            "frame_width": sprite_width,
            "frame_height": sprite_height,
        },
        "portrait": {
            "file": portrait_file,
            "source": portrait_source.as_str(),
            "resource": unit.portrait,
            "width": portrait_width,
            "height": portrait_height,
            "scale": portrait_scale,
            "palette": "window (FRAMEPIC)",
        },
        "animation": animation_json,
        "notes": notes.clone(),
    });

    files.json("unit.json", &unit_json);

    // --- writing to disk ------------------------------------------------
    let class = Class::of(&unit.token);
    let dir = options.class_root(class).join(&unit.token);
    let (pngs, bytes) = sync_unit_dir(&dir, &files)?;

    Ok(UnitReport {
        token: unit.token.clone(),
        class,
        unit_type,
        name,
        building,
        sprite_tag: unit.sprite.clone(),
        shadow_tag: unit.shadow.clone(),
        portrait_tag: unit.portrait.clone(),
        flc_tag: unit.flics.clone(),
        body_frames,
        turret_frames,
        firing_frames,
        connector_frames,
        shadow_frames,
        portrait_source,
        portrait_width,
        portrait_height,
        flc_file,
        flc_frames,
        sprite_width,
        sprite_height,
        pngs,
        bytes,
        notes,
    })
}

/// JSON records about the exported frames of all four kinds.
fn collect_frames_json(sheet: &SpriteSheet, ranges: &FrameRanges) -> Vec<Value> {
    let mut frames = Vec::new();

    for (dir, range) in [
        ("sprites", &ranges.body),
        ("turret", &ranges.turret),
        ("firing", &ranges.firing),
        ("connectors", &ranges.connectors),
    ] {
        for frame_index in range.clone() {
            let frame = &sheet.frames[frame_index];

            frames.push(json!({
                "dir": dir,
                "file": format!("{dir}/frame_{frame_index:03}.png"),
                "sheet_index": frame_index,
                "width": frame.width,
                "height": frame.height,
                "hotx": frame.hotx,
                "hoty": frame.hoty,
                "opaque_pixels": frame.opaque_pixels(),
            }));
        }
    }

    frames
}
