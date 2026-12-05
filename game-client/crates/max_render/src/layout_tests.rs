use super::*;

#[test]
fn main_map_matches_original_seven_by_seven_tiles() {
    assert_eq!(MAIN_MAP.ulx, 180);
    assert_eq!(MAIN_MAP.uly, 18);
    assert_eq!(MAIN_MAP.width, 448);
    assert_eq!(MAIN_MAP.height, 448);
    assert!(MAIN_MAP.lrx() < WINDOW_WIDTH, "карта не вылезает за окно");
    assert!(MAIN_MAP.lry() < WINDOW_HEIGHT);
}

/// The fuel-strip rectangles the glow may use (`bloom-design.md` §2.5): the
/// three allocation rows and the cargo bar, in the original layout.
#[test]
fn fuel_strip_rects_match_the_allocation_and_cargo_dialogs() {
    assert_eq!(ALLOC_BAR, PixelRect::new(174, 0, 240, 30));
    assert_eq!(ALLOC_SECTION_TOP, [70, 190, 310]);
    assert_eq!(ALLOC_BAR_STEP, 37);

    assert_eq!(ALLOC_FUEL_BARS[0], PixelRect::new(174, 190, 240, 30));
    assert_eq!(ALLOC_FUEL_BARS[1], PixelRect::new(174, 227, 240, 30));
    assert_eq!(ALLOC_FUEL_BARS[2], PixelRect::new(174, 264, 240, 30));
    assert_eq!(CARGO_BAR, PixelRect::new(421, 301, 20, 115));

    // The X-FER dialog is centred on the map; its bar is the fifth fuel target.
    assert_eq!(XFER_WINDOW_SIZE, (308, 162));
    assert_eq!(XFER_BAR, PixelRect::new(44, 89, 223, 16));
    assert_eq!(XFER_FUEL_BAR, PixelRect::new(293, 249, 223, 16));

    // The fuel rows are inside the fuel section and never overlap each other.
    for (row, bar) in ALLOC_FUEL_BARS.iter().enumerate() {
        assert_eq!(bar.ulx, ALLOC_BAR.ulx);
        assert_eq!(bar.width, ALLOC_BAR.width);
        assert_eq!(bar.height, ALLOC_BAR.height);
        assert_eq!(bar.uly, ALLOC_SECTION_TOP[1] + row as i32 * ALLOC_BAR_STEP);
        assert!(!bar.is_empty());
    }
}

#[test]
fn side_panel_is_split_at_239() {
    assert_eq!(SIDE_PANEL_WIDTH, 171);
    assert_eq!(
        SIDE_PANEL_TOP_HEIGHT + (WINDOW_HEIGHT - SIDE_PANEL_TOP_HEIGHT),
        WINDOW_HEIGHT
    );
    const {
        assert!(
            SIDE_PANEL_WIDTH < MAIN_MAP.ulx,
            "между панелью и картой есть зазор (скроллбар), как в оригинале"
        );
    }
}

/// Intersection of rectangles (for layout checks).
fn overlaps(a: PixelRect, b: PixelRect) -> bool {
    a.ulx < b.lrx() && a.lrx() > b.ulx && a.uly < b.lry() && a.lry() > b.uly
}

#[test]
fn side_panel_controls_do_not_overlap_main_map() {
    // In the original End Turn deliberately overlaps the map slightly (y=2..23 at
    // uly=18), so it is excluded: it is drawn on top.
    for rect in [
        FILES_BUTTON,
        PREFS_BUTTON,
        SURVEY_BUTTON,
        STATUS_BUTTON,
        COLORS_BUTTON,
        HITS_BUTTON,
        AMMO_BUTTON,
        RANGE_BUTTON,
        SCAN_BUTTON,
        GRID_BUTTON,
        NAME_BUTTON,
        STAT_WINDOW,
        CORNER_FLIC,
        MINIMAP,
    ] {
        assert!(
            !overlaps(rect, MAIN_MAP),
            "элемент {rect:?} пересекается с областью карты"
        );
    }

    assert!(
        overlaps(END_TURN_BUTTON, MAIN_MAP),
        "End Turn в оригинале заходит на карту — если это изменится, поправить раскладку"
    );
}
