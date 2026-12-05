//! Unit tests of the game-data access layer (`art-bank::data`).
//!
//! The tests need the licensed `origins/max-original/` data and skip with a message when it
//! is absent (a clean checkout), exactly like the client's real-data tests.

use super::*;

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .canonicalize()
        .expect("the crate lives in <repo>/qa/tools/art-bank")
}

fn data() -> Option<GameData> {
    let root = repo_root();

    if !root.join("origins/max-original/MAX.RES").is_file() {
        eprintln!("skipped: origins/max-original/MAX.RES отсутствует");

        return None;
    }

    Some(GameData::open(&root).expect("the original data opens"))
}

#[test]
fn the_unit_table_covers_the_client_sprite_table_without_master() {
    let Some(data) = data() else {
        return;
    };

    let units = data.units();

    assert_eq!(units.len(), 92);
    assert_eq!(
        units.len() + UNIT_TYPES_WITHOUT_SPRITE_DATA.len(),
        UNIT_SPRITES.len(),
        "every type of the client's table is banked except the one without a body"
    );
    assert!(units
        .iter()
        .all(|unit| unit.unit_type != UnitType::MasterBuilder));
    assert!(units.iter().any(|unit| unit.sprite == "TANK"));
}

#[test]
fn every_planet_map_parses_and_has_tiles() {
    let Some(data) = data() else {
        return;
    };

    assert_eq!(data.worlds().len(), 24);

    for world in data.worlds() {
        let map = data.wrl(world).expect("the map parses");

        assert!(map.tile_count() > 0, "{world} has no tiles");
        assert_eq!(
            map.tile_map().len(),
            map.width() as usize * map.height() as usize
        );
        assert_eq!(map.palette().len(), 768, "{world} palette");
    }
}

#[test]
fn the_tank_sprite_and_shadow_decode_from_max_res() {
    let Some(data) = data() else {
        return;
    };

    let sheet = data.sprite("TANK").expect("TANK decodes");
    let shadow = data.shadow("S_TANK").expect("S_TANK decodes");

    assert!(!sheet.is_empty());
    assert!(!shadow.is_empty());
    assert!(sheet
        .frame(0)
        .is_some_and(|frame| frame.opaque_pixels() > 0));
    assert!(shadow
        .frame(0)
        .is_some_and(|frame| frame.darkened_pixels() > 0));
}

#[test]
fn the_declared_submarine_shadow_is_absent_from_the_data() {
    let Some(data) = data() else {
        return;
    };

    // `SUBMARNE` → `S_SUBMAR` is declared, but the game data has no such resource;
    // the tool must report it as a warning and bank the unit without a shadow.
    let declared = data
        .units()
        .into_iter()
        .find(|unit| unit.sprite == "SUBMARNE")
        .and_then(|unit| unit.shadow);

    assert_eq!(declared, Some("S_SUBMAR"));
    assert!(data.shadow("S_SUBMAR").is_err());
}

#[test]
fn the_window_chrome_decodes_from_max_res() {
    let Some(data) = data() else {
        return;
    };

    let frame = data.big_image("FRAMEPIC").expect("FRAMEPIC decodes");
    assert_eq!((frame.width, frame.height), (640, 480));
    assert!(frame.rgb(0, 0).is_some());

    let top = data.simple_image("PANELTOP").expect("PANELTOP decodes");
    assert_eq!((top.width, top.height), (171, 239));

    let bottom = data.simple_image("PANELBTM").expect("PANELBTM decodes");
    assert_eq!((bottom.width, bottom.height), (171, 241));
}

/// The quantizer's preview palette is the **system palette** of the game, not
/// `COLOR.PAL`.
///
/// `COLOR.PAL` carries the placeholder magenta `(53, 1, 63) · 4` in slots 9..32 and
/// 64..160, while the runtime paints those indices with `FRAMEPIC`'s colours
/// (`World::ApplyPaletteAndTints`, `world.cpp:329-331`). A preview over the
/// placeholder made every smoke and light index the same colour; the quantizer's
/// tie-break then moved the whole factory smoke onto slot 9 (light blue) or 15
/// (red) — the "blue smoke"/"red steam" defects of `tape-factory-anims.md` §2.
#[test]
fn the_preview_palette_is_the_framepic_system_palette() {
    let Some(data) = data() else {
        return;
    };

    let frame = data.big_image("FRAMEPIC").expect("FRAMEPIC decodes");
    let palette = data.preview_palette().expect("preview palette");

    // Every slot is `FRAMEPIC`'s colour truncated to the 6-bit DAC, exactly what
    // `max_app::assets::system_palette` hands to the renderer.
    for index in 0..256_usize {
        let entry = &frame.palette[index * 3..index * 3 + 3];
        let expected = [entry[0] & 0xFC, entry[1] & 0xFC, entry[2] & 0xFC];

        assert_eq!(
            palette.color(index as u8),
            expected,
            "slot {index}: the preview must be FRAMEPIC's own palette"
        );
    }

    // The magenta placeholder of `COLOR.PAL` is gone from the light/smoke slots.
    for index in 9..=31_u8 {
        assert_ne!(
            palette.color(index),
            [212, 4, 252],
            "slot {index}: COLOR.PAL's placeholder must not reach the quantizer"
        );
    }

    // The root cause: a light slot and a smoke slot must not share a preview
    // colour, otherwise the tie-break collapses the smoke into the light range.
    for light in 9..=16_u8 {
        for smoke in 17..=30_u8 {
            assert_ne!(
                palette.color(light),
                palette.color(smoke),
                "light slot {light} and smoke slot {smoke} must differ"
            );
        }
    }

    // The smoke core (25..28) is grey — `FRAMEPIC` (15,15,15) … (55,55,55).
    for index in 25..=28_u8 {
        let [r, g, b] = palette.color(index);
        assert!(r == g && g == b, "slot {index}: smoke must be grey, got {r},{g},{b}");
    }
}
