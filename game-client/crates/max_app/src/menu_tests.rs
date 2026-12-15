#[path = "../tests/support/original_data.rs"]
mod original_data;

use super::*;

use std::path::PathBuf;

fn repo_path(relative: &str) -> PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join(relative)
}

fn test_assets() -> Option<(max_assets::ResArchive, MenuAssets)> {
    let max_res = repo_path("origins/max-original/MAX.RES");

    if !max_res.is_file() {
        return None;
    }

    let archive = max_assets::ResArchive::open(&max_res).ok()?;
    let menu = MenuAssets::load(&archive)?;

    Some((archive, menu))
}

#[test]
fn main_menu_layout_matches_the_cpp_oracle() {
    // `menu.cpp::main_menu`: 6 big buttons 200×29 at x=385 with a step of 35,
    // Exit 100×30 at (435,420).
    for (index, button) in MAIN_MENU_BUTTONS.iter().take(6).enumerate() {
        assert_eq!(
            button.rect,
            PixelRect::new(385, 175 + index as i32 * 35, 200, 29)
        );
        assert!(button.big);
    }

    let exit = MAIN_MENU_BUTTONS[6];
    assert_eq!(exit.rect, PixelRect::new(435, 420, 100, 30));
    assert!(!exit.big);
    assert_eq!(exit.action, MainMenuAction::Quit);

    assert_eq!(MAIN_MENU_BUTTONS[0].label, "New Game");
    assert_eq!(MAIN_MENU_BUTTONS[2].label, "Multiplayer Game");
    assert_eq!(MAIN_MENU_BUTTONS[6].label, "Exit");

    // Bottom row buttons — `planetselectmenu.hpp` / `networkmenu.hpp`.
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn clan_logos_are_drawn_at_their_anchor() {
    if original_data::original_data_missing() {
        return;
    }
    // `WindowManager_DecodeSimpleImage`: `ulx -= image->ulx`, `uly -= image->uly`.
    let (_archive, menu) = test_assets().expect(concat!(
        "test fixture is missing: ",
        stringify!(test_assets())
    ));

    let logo = menu.clan_logos[1].as_ref().expect("CLN1LOGO");
    // CLN1LOGO: 74×57, ulx=37, uly=28 — the anchor inside the picture.
    assert_eq!((logo.width, logo.height), (74, 57));
    assert_eq!((logo.ulx, logo.uly), (37, 28));

    let mut frame = RgbaBuffer::filled(640, 480, Rgba::rgb(0, 0, 0));
    blit_simple_anchored(&mut frame, &menu.palette, logo, 41, 40, true);

    // Rectangle of the drawn area: from (41-37, 40-28) = (4, 12) and no wider
    // than the picture — otherwise (as before the fix) the logo went beyond the button.
    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for y in 0..480 {
        for x in 0..640 {
            if frame.get(x, y) != Some(Rgba::rgb(0, 0, 0)) {
                xs.push(x);
                ys.push(y);
            }
        }
    }

    assert!(!xs.is_empty(), "логотип нарисован");
    assert!(xs.iter().min().copied().unwrap() >= 4);
    assert!(ys.iter().min().copied().unwrap() >= 12);
    assert!(
        xs.iter().max().copied().unwrap() < 4 + 74,
        "логотип не должен выходить за 74 px от левого края картинки"
    );
    assert!(ys.iter().max().copied().unwrap() < 12 + 57);
}

#[test]
fn quest_caption_is_centered_like_cpp() {
    // `Button::SetCaption` + `Text_TextLine` (`button.cpp:433`, `text.cpp:778`):
    //   uly = ((40 - 16) / 2) = 12; ulx = (48 - (Text_GetWidth+1)) / 2.
    let font = GnwFontId::Font1.font();
    let text_width = font.text_width("?") + 1;
    let expected_x = 465 + (48 - text_width).max(0) / 2;
    let expected_y = 438 + (40 - font.height()).max(0) / 2;

    assert_eq!(expected_x, 484, "знак ? в кнопке 48×40");
    assert_eq!(expected_y, 450);

    let mut frame = RgbaBuffer::filled(640, 480, Rgba::rgb(0, 0, 0));
    draw_text_gnw_centered(
        &mut frame,
        PixelRect::new(465, 438, 48, 40),
        font,
        "?",
        Rgba::WHITE,
    );

    let mut xs = Vec::new();
    let mut ys = Vec::new();
    for y in 438..478 {
        for x in 465..513 {
            if frame.get(x, y) == Some(Rgba::WHITE) {
                xs.push(x);
                ys.push(y);
            }
        }
    }

    assert_eq!(xs.iter().min().copied(), Some(expected_x));
    // The '?' "ink" starts from the second row of the cell (ink bbox y0 = 1).
    assert_eq!(ys.iter().min().copied(), Some(expected_y + 1));
    // Horizontally the sign is indeed inside the button, not at the edge.
    assert!(xs.iter().max().copied().unwrap() < 513);
    assert!(ys.iter().max().copied().unwrap() < 478);
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn menu_assets_load_all_button_images_from_max_res() {
    if original_data::original_data_missing() {
        return;
    }
    let (_archive, menu) = test_assets().expect(concat!(
        "test fixture is missing: ",
        stringify!(test_assets())
    ));

    assert_eq!(menu.blank.size(), (200, 29));
    assert_eq!(menu.small_blank.size(), (100, 30));

    for index in 0..6 {
        let pair = &menu.mnubtn[index];
        let expected = if index == 4 { (48, 40) } else { (109, 40) };
        assert_eq!(pair.size(), expected, "MNUBTN{}", index + 1);
    }

    assert_eq!(
        (menu.mainpic.width, menu.mainpic.height),
        (640, 480),
        "MAINPIC — фон главного меню"
    );
    assert_eq!(
        menu.planet_background().width,
        640,
        "PLANETSE или fallback 640×480"
    );
    assert_eq!(menu.join_background().width, 640);
    assert!(menu.portrait.is_some(), "P_* портрет 300×240");
    assert!(menu.btnhide.is_some(), "BTNHIDE 38×21");
    assert!(menu.portrait_frame_left.is_some());
    assert!(menu.portrait_frame_right.is_some());
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn main_menu_draws_mainpic_title_and_gold_captions() {
    if original_data::original_data_missing() {
        return;
    }
    let (_archive, menu) = test_assets().expect(concat!(
        "test fixture is missing: ",
        stringify!(test_assets())
    ));
    let mut frame = RgbaBuffer::new(640, 480);

    draw_main_menu(&mut frame, &menu, "", Some((390, 180)));

    // Background — MAINPIC (0,0 in its palette).
    assert_eq!(
        frame.get(0, 0),
        menu.mainpic.rgb(0, 0).map(Rgba::from_rgb),
        "фон главного меню — MAINPIC"
    );

    let gold = menu.palette.rgba(165);
    let mut gold_pixels = 0;

    for y in 160..460 {
        for x in 380..600 {
            if frame.get(x, y) == Some(gold) {
                gold_pixels += 1;
            }
        }
    }

    assert!(
        gold_pixels > 50,
        "подписи кнопок — Fonts_GoldColor: {gold_pixels}"
    );

    // Mouse hover does not press the button: the frame with the cursor is bitwise equal to
    // the frame without the cursor (in the original `*D` — only while the button is pressed).
    let mut idle = RgbaBuffer::new(640, 480);
    draw_main_menu(&mut idle, &menu, "", None);
    assert_eq!(
        frame.pixels(),
        idle.pixels(),
        "наведение не должно рисовать нажатую кнопку *D"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn main_menu_copyright_is_relief_gold() {
    if original_data::original_data_missing() {
        return;
    }
    let (_archive, menu) = test_assets().expect(concat!(
        "test fixture is missing: ",
        stringify!(test_assets())
    ));
    let mut frame = RgbaBuffer::new(640, 480);

    draw_main_menu(&mut frame, &menu, "", None);

    // The owner asked for the button-caption relief instead of the oracle's solid
    // `COLOR_BLACK`: `Fonts_GoldColor` fill, outline and shadow, FONT5 unchanged.
    let (base, outline, shadow) = crate::setup::GOLD;
    let mut counts = [0usize; 3];

    for y in COPYRIGHT.uly..COPYRIGHT.uly + COPYRIGHT.height {
        for x in COPYRIGHT.ulx..COPYRIGHT.ulx + COPYRIGHT.width {
            let Some(pixel) = frame.get(x, y) else {
                continue;
            };

            if pixel == menu.palette.rgba(base) {
                counts[0] += 1;
            }
            if pixel == menu.palette.rgba(outline) {
                counts[1] += 1;
            }
            if pixel == menu.palette.rgba(shadow) {
                counts[2] += 1;
            }
        }
    }

    assert!(
        counts.iter().all(|count| *count > 0),
        "copyright relief: fill/outline/shadow = {counts:?}"
    );
}

#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[cfg_attr(
    not(has_original_data),
    ignore = "original game data is not present: place it into origins/max-original/; test skipped"
)]
#[test]
fn hit_testing_follows_the_cpp_rectangles() {
    assert_eq!(
        main_menu_at(385 + 100, 175 + 14),
        Some(MainMenuAction::Create)
    );
    assert_eq!(
        main_menu_at(385 + 100, 245 + 14),
        Some(MainMenuAction::Join)
    );
    assert_eq!(main_menu_at(435 + 50, 420 + 15), Some(MainMenuAction::Quit));
    assert_eq!(main_menu_at(100, 100), None);
}

/// The main-menu copyright line names the build and the displayed version
/// (`draw_copyright_label`, `menu.cpp:1051-1058`): the owner's form is
/// `Copyright 1996 Interplay Productions. v1.04  (BRH v0.1.28a)`.
#[test]
fn copyright_line_names_brh_and_the_displayed_version() {
    let line = copyright_line();

    assert!(
        line.starts_with("Copyright 1996 Interplay Productions. v1.04"),
        "{line}"
    );
    assert!(
        line.contains(&format!("(BRH v{})", crate::version::DISPLAY_VERSION)),
        "the parentheses carry BRH and the displayed version: {line}"
    );
    assert!(line.ends_with(')'), "{line}");
    // The picture is 620x10 in `FONT5`: an over-long line would be clipped.
    assert!(
        GnwFontId::Font5.font().text_width(&line) <= COPYRIGHT.width,
        "the line fits the `COPYRIGHT` rectangle: {line}"
    );
}
