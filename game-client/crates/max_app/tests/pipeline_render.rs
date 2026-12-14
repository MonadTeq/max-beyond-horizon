//! The pipeline (`CNCT_4W` chain) render: the pipe segments of adjacent
//! connectors must meet at the cell boundary at **every** camera scale.
//!
//! Oracle — `UnitInfo::RenderWithConnectors` (`unitinfo.cpp:3151-3206`): the body is
//! drawn at the cell centre and every set `CONNECTOR_*` bit adds the frame
//! `connector_image_base + {0, 4, 2, 6, 1, 5, 3, 7}` with its **own** hotspot.
//! `D_SMLBLD` places the east pipe at `hotx = -6, width = 26` and the west pipe at
//! `hotx = 32, width = 28`, so neighbouring connectors must touch exactly at the
//! shared cell boundary. The neighbours *are* the source of the mask
//! (`connector_mask_for`, the port of `UnitsManager_UpdateConnectors`), which is
//! why the segment set is asserted here as well as the rendered seam.
//!
//! A truncating/flooring mismatch between the scaled hotspot and the scaled frame
//! length left a one-pixel transparent column between the segments at the
//! half-cell zooms (the owner's "torn pipeline"). The test draws the real
//! `D_SMLBLD` connector frames at every scale the camera accepts (8..=64) and
//! rejects a fully transparent column anywhere between the first and the last
//! junction.
//!
//! The test requires the game data (`origins/max-original/`); a missing data set
//! skips it like the other asset tests.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::render::{draw_unit_sprites_with_base, drawn_connector_mask};
use max_app::{App, AppConfig};
use max_core::enums::{UnitOrder, UnitOrderState, UnitType};
use max_core::geo::Point;
use max_core::team::{TeamId, TeamKind};
use max_core::unit::UnitPresentation;
use max_core::TeamClan;
use max_render::buffer::RgbaBuffer;
use max_render::viewport::MIN_ZOOM;

fn repo_path(relative: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn app_with_assets() -> Option<App> {
    let max_res = repo_path("origins/max-original/MAX.RES");
    let color_pal = repo_path("origins/max-original/COLOR.PAL");
    let patches = repo_path("tests/fixtures/assets/PATCHES.RES");

    if !max_res.is_file() || !color_pal.is_file() || !patches.is_file() {
        eprintln!("pipeline_render: нет данных — нет данных игры рядом с репозиторием");
        return None;
    }

    let config = AppConfig::default()
        .with_data_dir(repo_path("origins/max-original"))
        .with_assets_dir(repo_path("tests/fixtures/assets"));
    let mut app = App::new(config);
    app.init_assets().expect("ассеты игры");
    app.universe_mut().teams_mut()[0].team_type = TeamKind::Player;
    app.universe_mut().team_units_table_mut()[0] = max_core::TeamUnits::with_clan(TeamClan::Random);
    Some(app)
}

/// Three collinear `CNCT_4W` connectors (40..=42, 40); `AWAIT` is the order a
/// completed connector keeps (`UnitInfo::SpawnNewUnit`, `unitinfo.cpp:3552-3582`).
fn pipeline(app: &mut App) -> Vec<max_core::unit::UnitId> {
    let mut ids = Vec::new();

    for x in 40..=42 {
        let id = app
            .universe_mut()
            .spawn_unit(UnitType::Connector, TeamId::RED, Point::new(x, 40), 0)
            .expect("коннектор появился");
        let unit = app.universe_mut().unit_mut(id).expect("коннектор");

        unit.orders = UnitOrder::Await;
        unit.state = UnitOrderState::ExecutingOrder;
        ids.push(id);
    }

    ids
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn pipeline_segments_join_by_neighbours_at_every_zoom() {
    if original_data::original_data_missing() {
        return;
    }
    let Some(mut app) = app_with_assets() else {
        return;
    };
    let ids = pipeline(&mut app);

    // The mask of every segment comes from its neighbours: a lone end draws one
    // pipe, the middle one draws both.
    let expected = [
        max_core::enums::CONNECTOR_EAST_TOP,
        max_core::enums::CONNECTOR_EAST_TOP | max_core::enums::CONNECTOR_WEST_TOP,
        max_core::enums::CONNECTOR_WEST_TOP,
    ];
    let mut masks = Vec::new();

    for (id, expected) in ids.iter().zip(expected) {
        let unit = app.state_ref().unit(*id).expect("коннектор");
        let mask = drawn_connector_mask(app.state_ref(), unit);

        assert_eq!(mask, expected, "the segment bits follow the neighbours");
        masks.push(mask);
    }

    let assets = app.assets().expect("ассеты");
    let mut presentation = UnitPresentation::new();
    presentation.brightness = 7;

    for zoom in MIN_ZOOM..=64 {
        let spacing = i32::try_from(zoom).expect("zoom fits i32");
        let anchor_y = 80;
        let mut frame = RgbaBuffer::filled(320, 160, max_render::buffer::Rgba::TRANSPARENT);

        for (index, (id, mask)) in ids.iter().zip(&masks).enumerate() {
            let mut unit = app.state_ref().unit(*id).expect("коннектор").clone();
            unit.connectors = *mask;
            let anchor_x = 40 + spacing * i32::try_from(index).expect("index fits i32");

            draw_unit_sprites_with_base(
                assets,
                &unit,
                &presentation,
                0,
                &mut frame,
                (anchor_x, anchor_y),
                zoom,
            )
            .expect("спрайт CNCT_4W");
        }

        // The pipe band: four pixels above and five below the junction in source
        // coordinates, scaled with the same ceil as the renderer.
        let band = {
            let top = anchor_y - scale_source(4, zoom) - 2;
            let bottom = anchor_y + scale_source(5, zoom) + 2;
            top.max(0)..=bottom.min(159)
        };
        let last_anchor = 40 + spacing * 2;

        for x in 40..=last_anchor {
            let painted = band
                .clone()
                .any(|y| frame.get(x, y).is_some_and(|pixel| pixel.is_opaque()));

            assert!(
                painted,
                "zoom {zoom}: the pipeline is torn at column {x} \
                 (no connector pixel in rows {band:?})"
            );
        }
    }
}

/// `ceil(value * zoom / 64)`, the renderer's [`max_render::sprite_atlas`] length
/// rule; kept local so the test band does not depend on a private helper.
fn scale_source(value: i32, zoom: u32) -> i32 {
    ((i64::from(value) * i64::from(zoom) + 63) / 64) as i32
}
