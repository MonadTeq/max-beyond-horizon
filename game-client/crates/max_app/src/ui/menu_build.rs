//! Menu construction: the main menu, join list and create form.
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

pub(crate) fn build_join_list(
    width: u32,
    height: u32,
    status: &str,
    mouse: Option<Point>,
    games: &[GameInfo],
    selected: usize,
) -> UiState {
    let width = width as i32;
    let height = height as i32;
    let theme = UiTheme::default();
    let native_frame = width == menu::MENU_WIDTH && height == menu::MENU_HEIGHT;
    let items: Vec<String> = games
        .iter()
        .map(|game| {
            let lock = if game.password_protected { " *" } else { "" };
            format!(
                "{}  [{}]  {}/{}{}",
                game.name,
                game.status.as_ws_str(),
                game.players,
                game.min_players,
                lock
            )
        })
        .collect();
    let empty = Rect::new(0, 0, 0, 0);

    let (list_rect, row_height, back, refresh, join, hide, help) = if native_frame {
        (
            Rect::new(
                menu::JOIN_LIST.ulx,
                menu::JOIN_LIST.uly,
                menu::JOIN_LIST.width,
                menu::JOIN_LIST.height,
            ),
            menu::JOIN_ROW_HEIGHT,
            Rect::new(354, 438, 109, 40),
            Rect::new(243, 438, 109, 40),
            Rect::new(514, 438, 109, 40),
            Rect::new(
                menu::JOIN_HIDE.ulx,
                menu::JOIN_HIDE.uly,
                menu::JOIN_HIDE.width,
                menu::JOIN_HIDE.height,
            ),
            Rect::new(465, 438, 48, 40),
        )
    } else {
        let margin = horizontal_margin(width);
        let content = (width - margin * 2).max(60);
        let x = (width - content) / 2;
        let buttons_y = (height - 72).max(44);
        let list_height = (buttons_y - 6 - 30).max(20);

        (
            Rect::new(x, 30, content, list_height),
            14,
            Rect::new(x, buttons_y, 100, 26),
            Rect::new(x + 108, buttons_y, 100, 26),
            Rect::new(x + content - 100, buttons_y, 100, 26),
            empty,
            empty,
        )
    };

    let mut list = ListBox::with_items(list_rect, items);
    list.row_height = row_height;
    list.selected = (!games.is_empty()).then_some(selected.min(games.len().saturating_sub(1)));
    list.scroll = menu::join_scroll(selected);
    list.ensure_visible();

    let title = if native_frame {
        Rect::new(
            menu::JOIN_TITLE.ulx,
            menu::JOIN_TITLE.uly,
            menu::JOIN_TITLE.width,
            menu::JOIN_TITLE.height,
        )
    } else {
        Rect::new(back.x, 12, back.width.max(100) * 4, 12)
    };
    let hint = if native_frame {
        Rect::new(150, 418, 462, 12)
    } else {
        Rect::new(back.x, (height - 38).max(0), back.width.max(100) * 4, 12)
    };
    let status_rect = if native_frame {
        Rect::new(
            menu::JOIN_STATUS.ulx,
            menu::JOIN_STATUS.uly,
            menu::JOIN_STATUS.width,
            menu::JOIN_STATUS.height,
        )
    } else {
        Rect::new(back.x, (height - 18).max(0), back.width.max(100) * 4, 12)
    };

    let widgets = vec![
        Widget::Label(Label::colored("JOIN GAME", title, theme.accent)),
        Widget::ListBox(list),
        Widget::Button(Button::new("Cancel", back)),
        Widget::Button(Button::new("Options", refresh)),
        Widget::Button(Button::new("Ready", join).with_enabled(!games.is_empty())),
        Widget::Button(Button::new("Hide", hide).with_enabled(!hide.is_empty())),
        Widget::Button(Button::new("?", help).with_enabled(!help.is_empty())),
        Widget::Label(Label::colored(
            "Up/Down, Enter — join; R — refresh; Esc — back",
            hint,
            theme.text_disabled,
        )),
        Widget::Label(Label::colored(status, status_rect, theme.accent)),
    ];

    let mut ui = UiState::new(widgets);
    ui.focus = Some(JOIN_LIST);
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

/// Next "random" planet for the `Random` button.
///
/// The original takes `Randomizer_Generate(24)`; in the Rust client the choice is deterministic
/// (without a shared UI RNG), so that frames and tests are reproducible.
pub fn random_planet(current: i64) -> i64 {
    ((current.clamp(0, MAX_WORLD) * 7 + 5) % (MAX_WORLD + 1)).clamp(0, MAX_WORLD)
}

/// Horizontal form margins.
pub(crate) fn form_content(width: i32) -> (i32, i32) {
    let margin = horizontal_margin(width);
    let content = (width - margin * 2).max(60);
    let x = (width - content) / 2;

    (x, content)
}

/// Planet grid rectangle inside the form (24 cells 8×3).
///
/// In a 640×480 frame — the exact 3×2 `PLANETSE` slot area (`192,51 388×249`),
/// otherwise — the former adaptive layout for tests/small frames.
pub fn planet_grid_rect(width: u32, height: u32) -> Rect {
    if width as i32 == menu::MENU_WIDTH && height as i32 == menu::MENU_HEIGHT {
        return menu::planet_grid_rect();
    }

    let width = width as i32;
    let height = height as i32;
    let (x, content) = form_content(width);
    let cell_height = ((height - 220) / PLANET_ROWS).clamp(30, 56);

    Rect::new(x, 24, content, cell_height * PLANET_ROWS)
}

/// Form field rectangle (the original 3×2 layout in the PLANETSE description).
pub fn create_field_rect(field: CreateField) -> Rect {
    menu::CREATE_FIELD_RECTS
        .iter()
        .find(|(item, _)| *item == field)
        .map(|(_, rect)| Rect::new(rect.ulx, rect.uly, rect.width, rect.height))
        .unwrap_or(Rect::new(0, 0, 0, 0))
}

/// Rectangle of one planet in the grid.
pub fn planet_cell_rect(width: u32, height: u32, index: usize) -> Rect {
    let grid = planet_grid_rect(width, height);
    let cell_width = (grid.width / PLANET_COLUMNS).max(1);
    let cell_height = (grid.height / PLANET_ROWS).max(1);
    let column = index as i32 % PLANET_COLUMNS;
    let row = index as i32 / PLANET_COLUMNS;

    Rect::new(
        grid.x + column * cell_width,
        grid.y + row * cell_height,
        cell_width,
        cell_height,
    )
}

/// Planet under the point (`None` — the point is outside the grid).
pub fn planet_cell_at(width: u32, height: u32, x: i32, y: i32) -> Option<usize> {
    for index in 0..PLANET_COUNT {
        let rect = planet_cell_rect(width, height, index);

        if x >= rect.x && y >= rect.y && x < rect.x + rect.width && y < rect.y + rect.height {
            return Some(index);
        }
    }

    None
}

pub(crate) fn build_create_form(
    width: u32,
    height: u32,
    status: &str,
    mouse: Option<Point>,
    form: &CreateForm,
) -> UiState {
    let width_i = width as i32;
    let height_i = height as i32;
    let (x, content) = form_content(width_i);
    let native_frame = width_i == menu::MENU_WIDTH && height_i == menu::MENU_HEIGHT;
    let theme = UiTheme::default();
    let empty = Rect::new(0, 0, 0, 0);

    let values = [
        (CreateField::Name, 24usize),
        (CreateField::World, 2),
        (CreateField::Timer, 4),
        (CreateField::EndTurn, 4),
        (CreateField::Opponent, 1),
        (CreateField::Password, 16),
    ];

    let (title_text, field_rects, back, create, random, help, hint_rect, status_rect) =
        if native_frame {
            (
                "Planet Select Menu",
                CreateField::ALL
                    .iter()
                    .map(|field| create_field_rect(*field))
                    .collect::<Vec<_>>(),
                Rect::new(354, 438, 109, 40),
                Rect::new(514, 438, 109, 40),
                Rect::new(243, 438, 109, 40),
                Rect::new(465, 438, 48, 40),
                Rect::new(41, 424, 559, 12),
                Rect::new(
                    menu::PLANET_STATUS.ulx,
                    menu::PLANET_STATUS.uly,
                    menu::PLANET_STATUS.width,
                    menu::PLANET_STATUS.height,
                ),
            )
        } else {
            let show_planets = height_i >= PLANET_GRID_MIN_HEIGHT as i32;
            let grid = planet_grid_rect(width, height);
            let fields_top = if show_planets {
                grid.y + grid.height + 6
            } else {
                28
            };
            let field_gap = 4;
            let field_height = ((height_i - fields_top - 88) / 6).clamp(12, 22);
            let rects = layout(
                Rect::new(x, fields_top, content, 0),
                &[field_height; 6],
                field_gap,
            );
            let buttons_y = fields_top + 6 * (field_height + field_gap) + 2;

            (
                if show_planets {
                    "NEW GAME - choose a planet"
                } else {
                    "NEW GAME - settings"
                },
                rects,
                Rect::new(x, buttons_y, 100, 24),
                Rect::new(x + content - 100, buttons_y, 100, 24),
                empty,
                empty,
                Rect::new(x, buttons_y + 32, content, 12),
                Rect::new(x, (height_i - 18).max(0), content, 12),
            )
        };

    let mut widgets = vec![Widget::Label(Label::colored(
        title_text,
        if native_frame {
            Rect::new(230, 6, 180, 20)
        } else {
            Rect::new(x, 10, content, 12)
        },
        theme.accent,
    ))];

    for ((field, max_chars), rect) in values.into_iter().zip(field_rects.iter().copied()) {
        let placeholder = match field {
            CreateField::Name => DEFAULT_GAME_NAME,
            CreateField::World => "0..23 (click a planet)",
            CreateField::Timer => "seconds",
            CreateField::EndTurn => "seconds",
            CreateField::Opponent => "1..3",
            CreateField::Password => "(open game)",
        };
        let text_box = TextBox::with_value(field.label(), form.value(field), placeholder, rect)
            .with_max_chars(max_chars);

        widgets.push(Widget::TextBox(text_box));
    }

    widgets.push(Widget::Button(Button::new("Cancel", back)));
    widgets.push(Widget::Button(Button::new("Done", create)));
    widgets.push(Widget::Button(
        Button::new("Random", random).with_enabled(!random.is_empty()),
    ));
    widgets.push(Widget::Button(
        Button::new("?", help).with_enabled(!help.is_empty()),
    ));

    // Planet labels are drawn in `draw_planet_picker` with the GNW Font5
    // (in C++ the planet names are `GNW_TEXT_FONT_5`), not 8×8 Labels: otherwise
    // «Valentine's Planet» is truncated to 8 characters.

    widgets.push(Widget::Label(Label::colored(
        if native_frame || height_i >= PLANET_GRID_MIN_HEIGHT as i32 {
            "Click a planet; Tab/World - number; Enter - create; Esc - back"
        } else {
            "Tab/Up/Down - field; Left/Right - numbers; Enter - create; Esc - back"
        },
        hint_rect,
        theme.text_disabled,
    )));
    widgets.push(Widget::Label(Label::colored(
        status,
        status_rect,
        theme.accent,
    )));

    let mut ui = UiState::new(widgets);
    ui.focus = Some(1 + form.focus.index());
    ui.set_hover(mouse);
    ui
}

/// Draws planet pictures into the form grid (`SNOW_PIC + world/6`).
///
/// `render_ui` fills the background and labels, so the pictures are put on top — in
/// the area above the label that the widgets do not occupy. Without assets, placeholder
/// frames are drawn so that the grid is visible in headless tests too.
pub(crate) fn draw_planet_picker(
    buffer: &mut RgbaBuffer,
    assets: Option<&crate::Assets>,
    form: &CreateForm,
    width: u32,
    height: u32,
) {
    if height < PLANET_GRID_MIN_HEIGHT {
        return;
    }

    let theme = UiTheme::default();

    for index in 0..PLANET_COUNT {
        let cell = planet_cell_rect(width, height, index);
        // A square thumbnail: `SNOW_PIC` — 128×128, stretching it by the cell
        // width is impossible (the planet turns into a pancake).
        let size = (cell.width - 4).min(cell.height - 12).max(1);
        let image_rect = Rect::new(cell.x + (cell.width - size) / 2, cell.y + 1, size, size);
        let planet = Planet::try_from(index as u8).ok();
        let picture =
            planet.and_then(|planet| assets.and_then(|assets| assets.planet_picture(planet)));

        if let Some(picture) = picture {
            blit_big_image_scaled(buffer, picture, image_rect);
        } else {
            buffer.fill_rect(image_rect.into(), theme.panel);
            draw_text_line(
                buffer,
                image_rect.x + 3,
                image_rect.y + 3,
                &format!("{index}"),
                theme.text_disabled,
            );
        }

        // Planet name — GNW Font5 (like `planetselectmenu.cpp:124-138`),
        // centered under the thumbnail; a long name is clipped to the cell width.
        if let Some(planet) = planet {
            let font = GnwFontId::Font5.font();
            let max_width = (cell.width - 2).max(1);
            let mut name = planet_name(planet).to_string();

            while font.text_width(&name) > max_width {
                if name.pop().is_none() {
                    break;
                }
            }

            let x = cell.x + (cell.width - font.text_width(&name)).max(0) / 2;
            let y = cell.y + cell.height - font.height();

            draw_text_gnw(buffer, x, y, font, &name, theme.text);
        }

        let selected = form.world == index as i64;
        let border = if selected {
            Rgba::rgb(252, 0, 0)
        } else {
            theme.border
        };
        let thickness = if selected { 2 } else { 1 };

        draw_rect_border(buffer, cell, border, thickness);
    }
}

/// `thickness` frame inside `rect`.
pub(crate) fn draw_rect_border(buffer: &mut RgbaBuffer, rect: Rect, color: Rgba, thickness: i32) {
    let thickness = thickness.max(1);

    for inset in 0..thickness {
        let x = rect.x + inset;
        let y = rect.y + inset;
        let width = rect.width - inset * 2;
        let height = rect.height - inset * 2;

        if width <= 0 || height <= 0 {
            break;
        }

        for dx in 0..width {
            buffer.set(x + dx, y, color);
            buffer.set(x + dx, y + height - 1, color);
        }
        for dy in 0..height {
            buffer.set(x, y + dy, color);
            buffer.set(x + width - 1, y + dy, color);
        }
    }
}

/// Scales a big image into `rect` (nearest neighbor), skipping the transparent
/// index — planet pictures 128×128 into a 56×40 cell.
pub(crate) fn blit_big_image_scaled(
    buffer: &mut RgbaBuffer,
    image: &max_assets::BigImage,
    rect: Rect,
) {
    if rect.width <= 0 || rect.height <= 0 || image.width <= 0 || image.height <= 0 {
        return;
    }

    for y in 0..rect.height {
        let source_y = (y * i32::from(image.height) / rect.height) as u32;

        for x in 0..rect.width {
            let source_x = (x * i32::from(image.width) / rect.width) as u32;
            let Some(index) = image.pixel(source_x, source_y) else {
                continue;
            };

            if index == image.transparent {
                continue;
            }

            let [r, g, b] = image.color(index);

            buffer.set(rect.x + x, rect.y + y, Rgba::rgb(r, g, b));
        }
    }
}
