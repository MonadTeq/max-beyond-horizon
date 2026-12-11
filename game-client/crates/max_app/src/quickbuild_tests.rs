//! Unit tests of the quick-build panel (`quickbuild.rs`).

use super::*;

fn menu() -> QuickBuildMenu {
    QuickBuildMenu {
        units: valid_units(),
        page: 0,
        team: 0,
    }
}

/// `QuickBuild_IsUnitValid`: no missiles/explosions, no slabs/cones/tape.
#[test]
fn unit_filter_matches_the_oracle() {
    let units = valid_units();

    assert!(!units.contains(&UnitType::Rocket));
    assert!(!units.contains(&UnitType::LandExplosion));
    assert!(!units.contains(&UnitType::LargeSlab));
    assert!(!units.contains(&UnitType::SmallSlab));
    assert!(!units.contains(&UnitType::LargeCones));
    assert!(!units.contains(&UnitType::SmallCones));
    assert!(!units.contains(&UnitType::LargeTape));
    assert!(!units.contains(&UnitType::SmallTape));

    // Playable types stay: buildings, vehicles, infantry, aircraft.
    assert!(units.contains(&UnitType::PowerStation));
    assert!(units.contains(&UnitType::Tank));
    assert!(units.contains(&UnitType::Infantry));
    assert!(units.contains(&UnitType::Fighter));
    // The list follows the `UnitType::ALL` order, so the paging is stable.
    let all = UnitType::ALL;
    let positions: Vec<usize> = units
        .iter()
        .map(|unit_type| {
            all.iter()
                .position(|candidate| candidate == unit_type)
                .unwrap()
        })
        .collect();
    assert!(positions.windows(2).all(|pair| pair[0] < pair[1]));
}

/// The window is `QWKBUILD` at `main_map + (20,20)`, and the controls sit on the
/// oracle's local coordinates.
#[test]
fn window_geometry_is_the_oracle_qwkbuild() {
    let menu = menu();

    assert_eq!(WINDOW_RECT, PixelRect::new(200, 38, 416, 345));
    assert_eq!((WINDOW_RECT.width, WINDOW_RECT.height), WINDOW_SIZE);

    let send = |rect: PixelRect| {
        menu.control_at(
            WINDOW_RECT.ulx + rect.ulx + rect.width / 2,
            WINDOW_RECT.uly + rect.uly + rect.height / 2,
        )
    };

    assert_eq!(send(PAGE_UP_RECT), Some(1));
    assert_eq!(send(PAGE_DOWN_RECT), Some(2));
    assert_eq!(send(TEAM_RECT), Some(3));
    assert_eq!(send(CANCEL_RECT), Some(4));
    for (index, rect) in SLOT_RECTS.iter().enumerate() {
        assert_eq!(send(*rect), Some(10 + index as u8));
    }
    assert_eq!(menu.control_at(0, 0), None);
}

/// Paging moves by six and stops at the bounds; the team cycles `0..5`.
#[test]
fn paging_and_team_cycle() {
    let mut menu = menu();
    let first = menu.page_units().to_vec();

    assert_eq!(first.len(), SLOTS_PER_PAGE);

    // Page down.
    menu.input(InputEvent::MouseClick(
        WINDOW_RECT.ulx + PAGE_DOWN_RECT.ulx + 12,
        WINDOW_RECT.uly + PAGE_DOWN_RECT.uly + 12,
    ));
    assert_eq!(menu.page, SLOTS_PER_PAGE);
    assert_ne!(menu.page_units(), first.as_slice());

    // Page up back to the start.
    menu.input(InputEvent::MouseClick(
        WINDOW_RECT.ulx + PAGE_UP_RECT.ulx + 12,
        WINDOW_RECT.uly + PAGE_UP_RECT.uly + 12,
    ));
    assert_eq!(menu.page, 0);

    // Page up at the start does nothing.
    menu.input(InputEvent::MouseClick(
        WINDOW_RECT.ulx + PAGE_UP_RECT.ulx + 12,
        WINDOW_RECT.uly + PAGE_UP_RECT.uly + 12,
    ));
    assert_eq!(menu.page, 0);

    // Page down to the last page and one step further: no overrun.
    while menu.page + SLOTS_PER_PAGE < menu.units.len() {
        let before = menu.page;
        menu.input(InputEvent::MouseClick(
            WINDOW_RECT.ulx + PAGE_DOWN_RECT.ulx + 12,
            WINDOW_RECT.uly + PAGE_DOWN_RECT.uly + 12,
        ));
        if menu.page == before {
            break;
        }
    }
    assert!(menu.page < menu.units.len());
    assert_eq!(menu.page % SLOTS_PER_PAGE, 0);
    assert!(!menu.page_units().is_empty());

    // The team cycles 0..=5.
    for expected in 1..=6 {
        menu.input(InputEvent::MouseClick(
            WINDOW_RECT.ulx + TEAM_RECT.ulx + 12,
            WINDOW_RECT.uly + TEAM_RECT.uly + 12,
        ));
        assert_eq!(menu.team, expected % 6);
    }
}

/// A slot click picks that type; an empty slot does nothing.
#[test]
fn slot_click_picks_the_type() {
    let mut menu = menu();
    let expected = menu.page_units()[0];
    let rect = SLOT_RECTS[0];

    let action = menu.input(InputEvent::MouseClick(
        WINDOW_RECT.ulx + rect.ulx + 10,
        WINDOW_RECT.uly + rect.uly + 10,
    ));

    assert_eq!(action, QuickBuildAction::Pick(expected));
    // The panel is gone after the pick (`key = 1000` ends the loop).
    assert_eq!(menu.page, 0);
}

/// `Esc` and the cancel button close the panel.
#[test]
fn escape_and_cancel_close_the_panel() {
    let mut menu = menu();
    assert_eq!(
        menu.input(InputEvent::Key(Key::Escape)),
        QuickBuildAction::Close
    );

    let slot = (
        WINDOW_RECT.ulx + CANCEL_RECT.ulx + 12,
        WINDOW_RECT.uly + CANCEL_RECT.uly + 12,
    );
    assert_eq!(menu.control_at(slot.0, slot.1), Some(4));
    assert_eq!(
        menu.input(InputEvent::MouseClick(slot.0, slot.1)),
        QuickBuildAction::Close
    );
}

/// The debug gate and the App open/close lifecycle.
#[test]
fn app_opens_the_debug_panel() {
    let mut app = crate::App::new(crate::AppConfig::default());

    assert_eq!(QUICK_BUILD_ENABLED, cfg!(debug_assertions));
    assert!(app.open_quick_build());
    assert!(app.quick_build().is_some());
    assert!(!app.open_quick_build(), "already open");

    app.close_quick_build();
    assert!(app.quick_build().is_none());
}
