//! Menu construction: the main menu and the planet name lookup.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

pub(crate) fn horizontal_margin(width: i32) -> i32 {
    (width / 12).clamp(12, 48)
}

pub(crate) fn build_main_menu(
    width: u32,
    height: u32,
    status: &str,
    mouse: Option<Point>,
    focus: usize,
) -> UiState {
    let width = width as i32;
    let height = height as i32;
    let theme = UiTheme::default();
    let native_frame = width == menu::MENU_WIDTH && height == menu::MENU_HEIGHT;
    let mut widgets = Vec::with_capacity(12);

    if native_frame {
        // Seven original buttons: indices 0..=6, of which the Rust client actions are —
        // 0 (New Game), 2 (Multiplayer Game), 6 (Exit).
        for button in &menu::MAIN_MENU_BUTTONS {
            widgets.push(Widget::Button(Button::new(
                button.label,
                Rect::new(
                    button.rect.ulx,
                    button.rect.uly,
                    button.rect.width,
                    button.rect.height,
                ),
            )));
        }

        widgets.push(Widget::Label(Label::colored(
            "Main Menu",
            Rect::new(236, 145, 172, 15),
            theme.accent,
        )));
        widgets.push(Widget::Label(Label::colored(
            status,
            Rect::new(10, 452, 370, 12),
            theme.accent,
        )));
        widgets.push(Widget::Label(Label::colored(
            "Up/Down + Enter or mouse; C/L/J/S/I/R/Q; Esc — quit",
            Rect::new(10, 436, 370, 12),
            theme.text_disabled,
        )));
    } else {
        let margin = horizontal_margin(width);
        let content = (width - margin * 2).max(60);
        let x = (width - content) / 2;
        let heights = [24, 12, 28, 28, 28, 12];
        let gap = 8;
        let total = heights.iter().sum::<i32>() + gap * (heights.len() as i32 - 1);
        let top = ((height - total) / 2).max(8);
        let rects = layout(Rect::new(x, top, content, total), &heights, gap);
        let empty = Rect::new(0, 0, 0, 0);

        // The indices must match the original order (`MAIN_*`):
        // 0 — Create, 1 — Load, 2 — Join, 3..=5 — Setup/Introduction/Credits,
        // 6 — Exit. The adaptive frame (non-640×480) keeps the disabled picture
        // slots of the port chrome; the native frame draws all seven.
        let buttons = [
            ("New Game", rects[2]),
            ("Load Game", empty),
            ("Multiplayer Game", rects[3]),
            ("Setup", empty),
            ("Introduction", empty),
            ("Credits", empty),
            ("Exit", rects[4]),
        ];

        for (label, rect) in buttons {
            let enabled = !rect.is_empty();
            widgets.push(Widget::Button(
                Button::new(label, rect).with_enabled(enabled),
            ));
        }

        widgets.push(Widget::Label(Label::colored(
            "M.A.X.",
            rects[0],
            theme.accent,
        )));
        widgets.push(Widget::Label(Label::colored(
            "Rust client — M4.1 UI",
            rects[1],
            theme.text_disabled,
        )));
        widgets.push(Widget::Label(Label::colored(
            "Up/Down + Enter or mouse; C/L/J/S/I/R/Q; Esc — quit",
            rects[5],
            theme.text_disabled,
        )));
        widgets.push(Widget::Label(Label::colored(
            status,
            Rect::new(margin, (height - 18).max(0), content, 12),
            theme.accent,
        )));
    }

    let mut ui = UiState::new(widgets);
    ui.focus = Some(MAIN_ACTIONS[focus.min(MAIN_ACTIONS.len() - 1)]);
    ui.set_hover(mouse);
    ui
}

/// Planet name (`planetselectmenu.cpp:138`).
pub fn planet_name(planet: Planet) -> &'static str {
    PLANET_NAMES
        .get(planet as usize)
        .copied()
        .unwrap_or("Unknown")
}

/// Planet by grid index `0..24` (`Planet::try_from`).
pub fn planet_from_index(index: usize) -> Option<Planet> {
    (index < PLANET_COUNT)
        .then(|| Planet::try_from(index as u8).ok())
        .flatten()
}
