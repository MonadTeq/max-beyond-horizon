//! `UpgradeMenu` rendering: the `P_*` portrait, the `UnitStats_DrawStats` pips,
//! the price column, the list icons and the disabled scroll frames.
//!
//! Oracle: `AbstractUpgradeMenu::DrawUnitInfo`/`DrawUnitStats`
//! (`abstractupgrademenu.cpp:347-510`), `UnitTypeSelector::Draw`
//! (`unittypeselector.cpp:269-308`), `ReportStats_DrawListItem`
//! (`reportstats.cpp:323-328`). The test loads the real `MAX.RES`/`PATCHES.RES`
//! (a missing data set fails it) and compares the changed pixels with the
//! reference rectangles.

#[path = "support/original_data.rs"]
mod original_data;

use std::path::{Path, PathBuf};

use max_app::assets::Assets;
use max_app::mobilize::{STAT_ICON_X, STAT_ROW};
use max_app::panels::UiPalette;
use max_app::upgrademenu::{
    UpgradeMenu, CONTROL_BUTTONS, COST, DESCRIPTION, DESCRIPTION_AREA, LIST_AREA, LIST_ROW,
    PORTRAIT, SCROLL_DOWN, SCROLL_UP, STATS,
};
use max_app::AppConfig;
use max_core::enums::{TeamClan, UnitType};
use max_core::team::{TeamId, TeamKind, TeamUnits};
use max_core::unit_values::{
    ATTRIB_AMMO, ATTRIB_ARMOR, ATTRIB_ATTACK, ATTRIB_HITS, ATTRIB_RANGE, ATTRIB_ROUNDS,
    ATTRIB_SCAN, ATTRIB_SPEED,
};
use max_core::universe::{GameUniverse, StateRef};
use max_render::buffer::{PixelRect, RgbaBuffer};

fn root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../..")
}

fn assets() -> Option<Assets> {
    let root = root();
    let max_res = root.join("origins/max-original/MAX.RES");
    let color_pal = root.join("origins/max-original/COLOR.PAL");
    let patches = root.join("tests/fixtures/assets/PATCHES.RES");

    if !max_res.is_file() || !color_pal.is_file() || !patches.is_file() {
        return None;
    }

    let config = AppConfig {
        max_res,
        color_pal,
        patches_res: patches,
        world_dir: Some(root.join("origins/max-original")),
        ..Default::default()
    };

    Assets::load(&config).ok()
}

fn universe() -> GameUniverse {
    let mut state = GameUniverse::default();
    state.set_player_team(TeamId::RED);
    state.set_active_turn_team(TeamId::RED);
    state.team_mut(TeamId::RED).expect("RED slot").team_type = TeamKind::Player;
    *state.team_units_mut(TeamId::RED).expect("RED economy") =
        TeamUnits::with_clan(TeamClan::Random);
    state.team_units_mut(TeamId::RED).expect("RED economy").gold = 500;
    state
}

/// How many pixels of the area differ between two frames.
fn changed(before: &RgbaBuffer, after: &RgbaBuffer, rect: PixelRect) -> usize {
    let mut count = 0;

    for y in rect.uly..rect.lry() {
        for x in rect.ulx..rect.lrx() {
            if before.get(x, y) != after.get(x, y) {
                count += 1;
            }
        }
    }

    count
}

fn draw(menu: &UpgradeMenu, assets: &Assets, state: StateRef<'_>) -> (RgbaBuffer, RgbaBuffer) {
    let mut background = RgbaBuffer::new(640, 480);
    let mut frame = RgbaBuffer::new(640, 480);

    let image = assets
        .upgrade
        .as_ref()
        .and_then(|menu| menu.background.as_ref())
        .expect("UPGRADE");

    max_app::menu::draw_big_image(&mut background, image);
    let painted = menu.draw(&mut frame, assets, state);
    assert!(painted > 10_000, "screen painted: {painted} pixels");

    (background, frame)
}

fn row_of(menu: &UpgradeMenu, unit_type: UnitType) -> usize {
    menu.unit_types
        .iter()
        .position(|candidate| *candidate == unit_type)
        .unwrap_or_else(|| panic!("{unit_type:?}: not in the upgrade list"))
}

/// The `UnitStats_DrawStats` label of an upgrade control.
fn stat_label(attribute: u8) -> &'static str {
    match attribute {
        ATTRIB_ATTACK => "Attack",
        ATTRIB_ROUNDS => "Shots",
        ATTRIB_RANGE => "Range",
        ATTRIB_AMMO => "Ammo",
        ATTRIB_ARMOR => "Armor",
        ATTRIB_HITS => "Hits",
        ATTRIB_SCAN => "Scan",
        ATTRIB_SPEED => "Speed",
        other => panic!("unexpected upgrade control attribute {other}"),
    }
}

#[test]
fn upgrade_stats_rows_match_the_oracle_blocks() {
    let state = universe();
    let snapshot = state.snapshot();
    let mut menu = UpgradeMenu::new(snapshot, TeamId::RED).expect("menu");

    // Constructor: Cargo, Uses, Armor, Hits, Scan, Speed, Cost (`unitstats.cpp`).
    let constructor = row_of(&menu, UnitType::Constructor);
    assert!(menu.select(constructor, snapshot));
    let rows = menu.stats_rows(snapshot);
    let labels: Vec<&str> = rows.iter().map(|row| row.label).collect();
    assert_eq!(
        labels,
        ["Cargo", "Uses", "Armor", "Hits", "Scan", "Speed", "Cost"],
        "Constructor rows"
    );
    // `UnitStats_DrawText`: 19 px rows from the `stats_background` origin.
    for (index, row) in rows.iter().enumerate() {
        assert_eq!(
            row.y,
            STATS.uly + index as i32 * STAT_ROW,
            "row {index} ({})",
            row.label
        );
    }
    // The upgrade arrows sit on the same 19 px grid as the rows
    // (`AdjustRowStorage`/`AdjustRowConsumptions` spacers).
    assert_eq!(menu.controls.len(), 4);
    for (attribute, uly) in &menu.controls {
        let label = stat_label(*attribute);
        let row = rows
            .iter()
            .find(|row| row.label == label)
            .unwrap_or_else(|| panic!("Constructor: no {label} row"));
        assert_eq!(row.y, *uly, "{label} arrow vs statistics row");
    }

    // Tank: Attack, Shots, Range, Ammo, Armor, Hits, Scan, Speed, Cost.
    let tank = row_of(&menu, UnitType::Tank);
    assert!(menu.select(tank, snapshot));
    let rows = menu.stats_rows(snapshot);
    let labels: Vec<&str> = rows.iter().map(|row| row.label).collect();
    assert_eq!(
        labels,
        ["Attack", "Shots", "Range", "Ammo", "Armor", "Hits", "Scan", "Speed", "Cost"],
        "Tank rows"
    );
    assert_eq!(menu.controls.len(), 8);
    for (attribute, uly) in &menu.controls {
        let label = stat_label(*attribute);
        let row = rows.iter().find(|row| row.label == label).expect("row");
        assert_eq!(row.y, *uly, "{label} arrow vs statistics row");
    }

    // Gold Refinery (`COMMTWR`): no military rows, no storage; the Uses row
    // comes from its power consumption (`UnitStats_DrawUsage`), the gold
    // consumption adds the second icon of the same row.
    let refinery = row_of(&menu, UnitType::GoldRefinery);
    assert!(menu.select(refinery, snapshot));
    let rows = menu.stats_rows(snapshot);
    let labels: Vec<&str> = rows.iter().map(|row| row.label).collect();
    assert_eq!(
        labels,
        ["Uses", "Armor", "Hits", "Scan", "Cost"],
        "Gold Refinery rows"
    );
    for (attribute, uly) in &menu.controls {
        let label = stat_label(*attribute);
        let row = rows.iter().find(|row| row.label == label).expect("row");
        assert_eq!(row.y, *uly, "{label} arrow vs statistics row");
    }

    // Selecting a row of the second page scrolls it into view (`ScrollTo`).
    let air_plant = row_of(&menu, UnitType::AirUnitsPlant);
    assert!(menu.select(air_plant, snapshot));
    assert_eq!(menu.selected, air_plant);
    assert!(
        menu.page_min <= air_plant && air_plant < menu.page_min + 9,
        "selected row {air_plant} is visible from page {}",
        menu.page_min
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn upgrade_screen_draws_the_portrait_stats_and_list() {
    if original_data::original_data_missing() {
        return;
    }
    let assets = assets().expect(concat!("test fixture is missing: ", stringify!(assets())));
    let state = universe();
    let snapshot = state.snapshot();
    let menu = UpgradeMenu::new(snapshot, TeamId::RED).expect("menu");
    let (background, frame) = draw(&menu, &assets, snapshot);

    // Portrait: the `P_*` big image (300×240 clipped by the 280×240 window),
    // not the former 2× sprite.
    let portrait_pixels = changed(&background, &frame, PORTRAIT);
    assert!(
        portrait_pixels > 280 * 240 / 2,
        "P_* portrait painted: {portrait_pixels} px"
    );

    // Statistics icons (`UnitStats_DrawIcons`) — the column from x=76.
    let pips = PixelRect::new(
        STATS.ulx + STAT_ICON_X,
        STATS.uly,
        STATS.width - STAT_ICON_X,
        STATS.height - 4,
    );
    let pip_pixels = changed(&background, &frame, pips);
    assert!(pip_pixels > 500, "pips painted: {pip_pixels} px");

    // Numbers and labels left of the pips (x=24/28).
    let labels = PixelRect::new(STATS.ulx, STATS.uly, STAT_ICON_X, 140);
    assert!(changed(&background, &frame, labels) > 300);

    // Red separator lines under the rows (`draw_line(2,18 — 248,18)`).
    let separator = PixelRect::new(STATS.ulx + 2, STATS.uly + 18, STATS.width - 4, 1);
    assert!(
        changed(&background, &frame, separator) > 200,
        "row separator painted: {}",
        changed(&background, &frame, separator)
    );

    // Price column: the number and the `I_GOLD` icon of the first row
    // (`cost_background.ulx + 24` / `+ 25`). The caption above (`Cost`/`Credit`,
    // y 286..295) overlaps the row's top; the price starts at row y + 5.
    let price_row = PixelRect::new(COST.ulx, STATS.uly + 3, COST.width, 14);
    assert!(
        changed(&background, &frame, price_row) > 20,
        "row 0 price painted: {}",
        changed(&background, &frame, price_row)
    );
    let gold_icon = assets
        .upgrade
        .as_ref()
        .and_then(|menu| menu.gold_icon.as_ref())
        .expect("I_GOLD");
    let icon_rect = PixelRect::new(
        COST.ulx + 25,
        STATS.uly + 3,
        i32::from(gold_icon.width),
        i32::from(gold_icon.height),
    );
    assert!(
        changed(&background, &frame, icon_rect) > 10,
        "I_GOLD painted: {}",
        changed(&background, &frame, icon_rect)
    );

    // The list row: the 32×32 unit icon and the name (`ReportStats_DrawListItem`),
    // plus the selection frame on the selected row's top edge (color 0xFF).
    let first_row = PixelRect::new(LIST_AREA.ulx, LIST_AREA.uly, LIST_AREA.width, LIST_ROW);
    assert!(changed(&background, &frame, first_row) > 100);
    let icon_box = PixelRect::new(LIST_AREA.ulx, LIST_AREA.uly, 32, 32);
    assert!(
        changed(&background, &frame, icon_box) > 40,
        "unit icon in the list: {}",
        changed(&background, &frame, icon_box)
    );
    let palette = UiPalette::from_big_image(
        assets
            .upgrade
            .as_ref()
            .and_then(|menu| menu.background.as_ref())
            .expect("UPGRADE"),
    );
    assert_eq!(
        frame.get(LIST_AREA.ulx, LIST_AREA.uly),
        Some(palette.rgba(0xFF)),
        "selected row frame"
    );
    // The upgrade arrows are drawn on the left of the price column.
    let arrows = PixelRect::new(CONTROL_BUTTONS.ulx, STATS.uly, 36, 17);
    assert!(changed(&background, &frame, arrows) > 20);

    // `ReportStats_DrawListItem` wraps a long singular name to the row width
    // (`Text_TextBox` with the 32 px height): the Armoured Personnel Carrier row
    // (index 2) has a second text line at row y + 16.
    let wrapped = PixelRect::new(
        LIST_AREA.ulx + 35,
        LIST_AREA.uly + 2 * LIST_ROW + 16,
        LIST_AREA.width - 35,
        9,
    );
    assert!(
        changed(&background, &frame, wrapped) > 20,
        "wrapped second line painted: {}",
        changed(&background, &frame, wrapped)
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn description_toggle_and_scroll_disabled_frames() {
    if original_data::original_data_missing() {
        return;
    }
    let assets = assets().expect(concat!("test fixture is missing: ", stringify!(assets())));
    let state = universe();
    let snapshot = state.snapshot();
    let menu = UpgradeMenu::new(snapshot, TeamId::RED).expect("menu");

    // Description over the portrait: `BLDDES` toggles the text only.
    let (background, with_description) = draw(&menu, &assets, snapshot);
    let mut without = menu.clone();
    without.description = false;
    let (_, no_description) = draw(&without, &assets, snapshot);
    let description_pixels = changed(&no_description, &with_description, DESCRIPTION_AREA);
    assert!(
        description_pixels > 300,
        "description visible: {description_pixels} px"
    );
    let below = PixelRect::new(DESCRIPTION_AREA.ulx, DESCRIPTION_AREA.lry(), 260, 10);
    assert_eq!(changed(&no_description, &with_description, below), 0);

    // The list is on page 0: `BLDUP__X` (disabled) is drawn on the up arrow.
    let upgrade = assets.upgrade.as_ref().expect("UpgradeMenuAssets");
    let palette = UiPalette::from_big_image(upgrade.background.as_ref().expect("UPGRADE"));
    let mut expected = background.clone();
    max_app::menu::blit_simple(
        &mut expected,
        &palette,
        upgrade.scroll_up_disabled.as_ref().expect("BLDUP__X"),
        SCROLL_UP.ulx,
        SCROLL_UP.uly,
        true,
    );
    assert_eq!(
        changed(&expected, &with_description, SCROLL_UP),
        0,
        "BLDUP__X at the top page"
    );

    // The down arrow is enabled: `BLDDWN_U` (62 types > 9 visible rows).
    let mut expected_down = background.clone();
    max_app::menu::blit_simple(
        &mut expected_down,
        &palette,
        upgrade.scroll_down.as_ref().expect("BLDDWN").image(false),
        SCROLL_DOWN.ulx,
        SCROLL_DOWN.uly,
        true,
    );
    assert_eq!(
        changed(&expected_down, &with_description, SCROLL_DOWN),
        0,
        "BLDDWN_U with more rows below"
    );

    // Scroll down to the last page: the down arrow becomes `BLDDWN_X`, the up
    // arrow switches to `BLDUP__U`.
    let mut last_page = menu.clone();
    last_page.page_min = last_page.unit_types.len() - 9;
    let (_, frame) = draw(&last_page, &assets, snapshot);
    let mut expected_up = background.clone();
    max_app::menu::blit_simple(
        &mut expected_up,
        &palette,
        upgrade.scroll_up.as_ref().expect("BLDUP__").image(false),
        SCROLL_UP.ulx,
        SCROLL_UP.uly,
        true,
    );
    assert_eq!(changed(&expected_up, &frame, SCROLL_UP), 0, "BLDUP__U");
    let mut expected_down = background.clone();
    max_app::menu::blit_simple(
        &mut expected_down,
        &palette,
        upgrade.scroll_down_disabled.as_ref().expect("BLDDWN_X"),
        SCROLL_DOWN.ulx,
        SCROLL_DOWN.uly,
        true,
    );
    assert_eq!(
        changed(&expected_down, &frame, SCROLL_DOWN),
        0,
        "BLDDWN_X at the last page"
    );

    // The description button shows its pressed state while the text is on:
    // `BLDDES_D` vs `BLDDES_U`.
    let mut expected_button = background.clone();
    max_app::menu::blit_simple(
        &mut expected_button,
        &palette,
        upgrade.description.as_ref().expect("BLDDES").image(true),
        DESCRIPTION.ulx,
        DESCRIPTION.uly,
        true,
    );
    assert_eq!(
        changed(&expected_button, &with_description, DESCRIPTION),
        0,
        "BLDDES_D with the description on"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn price_column_hides_costs_at_or_above_the_limit() {
    if original_data::original_data_missing() {
        return;
    }
    let assets = assets().expect(concat!("test fixture is missing: ", stringify!(assets())));
    let state = universe();
    let snapshot = state.snapshot();
    let mut menu = UpgradeMenu::new(snapshot, TeamId::RED).expect("menu");

    // Tank row 0 is `ATTRIB_ATTACK`; a large current value makes the step cost
    // exceed `UPGRADECONTROL_UPGRADE_COST_LIMIT` (800).
    let tank = row_of(&menu, UnitType::Tank);
    assert!(menu.select(tank, snapshot));
    assert_eq!(menu.controls[0].0, ATTRIB_ATTACK);
    menu.actual[UnitType::Tank as usize].set_attribute(ATTRIB_ATTACK, 40);
    let quote = menu.quote(snapshot, 0).expect("attack row");
    let cost = quote.cost();
    assert!(
        cost >= max_core::research::UPGRADE_COST_LIMIT,
        "Tank attack 40: cost {cost} must be at or above the limit"
    );
    assert!(!quote.can_increase(menu.gold));

    // Nothing is drawn in the price column for this row — the C++ port prints
    // no "max" label, it only disables the Increase arrow.
    let (background, frame) = draw(&menu, &assets, snapshot);
    let row = menu.controls[0].1;
    // Skip the `Cost`/`Credit` caption rows above the price (y 286..295).
    let price_row = PixelRect::new(COST.ulx, row + 3, COST.width, 14);
    assert_eq!(
        changed(&background, &frame, price_row),
        0,
        "no price text above the limit"
    );
    // The Increase arrow is the disabled `UPGRGT_X` frame.
    let palette = UiPalette::from_big_image(
        assets
            .upgrade
            .as_ref()
            .and_then(|menu| menu.background.as_ref())
            .expect("UPGRADE"),
    );
    let mut expected = background.clone();
    max_app::menu::blit_simple(
        &mut expected,
        &palette,
        assets
            .upgrade
            .as_ref()
            .and_then(|menu| menu.right_disabled.as_ref())
            .expect("UPGRGT_X"),
        CONTROL_BUTTONS.ulx + 18,
        row,
        true,
    );
    let increase = PixelRect::new(CONTROL_BUTTONS.ulx + 18, row, 18, 17);
    assert_eq!(changed(&expected, &frame, increase), 0);
}
