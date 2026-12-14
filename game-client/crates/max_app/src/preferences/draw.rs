//! Preferences drawing: the dialog frame, rows and video rows.
//!
//! Split from `preferences` under HR-2.2; behaviour-neutral.

use super::*;

impl PreferencesDialog {
    /// Draws the dialog over the 640×480 frame.
    pub fn draw(&self, frame: &mut RgbaBuffer, assets: &Assets) -> u32 {
        // The full-screen modal is laid out on the native 640×480 area; a wide
        // frame keeps it anchored at the top-left (the wide map is a session
        // presentation, the modal still fits the original controls).
        if frame.width() < 640 || frame.height() < 480 {
            return 0;
        }

        let prefs_assets = assets.preferences.as_ref();
        let palette = match self.variant {
            PreferencesVariant::Setup => assets.menu.as_ref().map(|menu| menu.palette),
            PreferencesVariant::InGame => UiPalette::from_assets(assets),
        }
        .or_else(|| assets.menu.as_ref().map(|menu| menu.palette));

        let Some(palette) = palette else {
            return 0;
        };

        let screen = PixelRect::new(0, 0, 640, 480);
        let mut painted = 0;

        match prefs_assets.and_then(|assets| assets.background.as_ref()) {
            Some(background) => {
                painted += draw_big_image_at(
                    frame,
                    background,
                    &palette,
                    (WINDOW_ULX, WINDOW_ULY),
                    screen,
                );
            }
            None => {
                frame.fill_rect(
                    PixelRect::new(WINDOW_ULX, WINDOW_ULY, WINDOW_WIDTH, WINDOW_HEIGHT),
                    palette.rgba(0x0E),
                );
                painted += 1;
            }
        }

        // Title (`COLOR_GREEN`, FONT5, centered 184×17).
        painted += draw_text_gnw_centered(
            frame,
            PixelRect::new(
                WINDOW_ULX + TITLE.ulx,
                WINDOW_ULY + TITLE.uly,
                TITLE.width,
                TITLE.height,
            ),
            LABEL_FONT.font(),
            self.variant.title(),
            palette.rgba(GREEN),
        )
        .max(0) as u32;

        for (index, row) in self.rows.iter().enumerate() {
            painted += self.draw_row(frame, &palette, prefs_assets, row, index);
        }

        // Video rows (`SETUPPIC` only): the free block below `Player Name`.
        if self.has_video_rows() {
            painted += self.draw_video_rows(frame, &palette);
        }

        painted += draw_dialog_button(
            frame,
            &palette,
            prefs_assets.and_then(|assets| assets.done.as_ref()),
            DONE_BUTTON,
            "Done",
        );
        painted += draw_dialog_button(
            frame,
            &palette,
            prefs_assets.and_then(|assets| assets.cancel.as_ref()),
            CANCEL_BUTTON,
            "Cancel",
        );
        painted += draw_dialog_button(
            frame,
            &palette,
            prefs_assets.and_then(|assets| assets.help.as_ref()),
            HELP_BUTTON,
            "",
        );

        painted
    }
    pub(crate) fn draw_row(
        &self,
        frame: &mut RgbaBuffer,
        palette: &UiPalette,
        assets: Option<&PreferencesAssets>,
        row: &Row,
        _index: usize,
    ) -> u32 {
        let label_rect = PixelRect::new(
            WINDOW_ULX + row.label.ulx,
            WINDOW_ULY + row.label.uly,
            row.label.width,
            row.label.height,
        );
        let control_rect = PixelRect::new(
            WINDOW_ULX + row.rect.ulx,
            WINDOW_ULY + row.rect.uly,
            row.rect.width,
            row.rect.height,
        );
        let mut painted = 0;

        match row.kind {
            ControlKind::Section => {}
            ControlKind::Label => {
                let text = self
                    .label_text(row.key)
                    .unwrap_or_else(|| row.caption.clone());
                let color = if row.key == PrefKey::MusicVolumeLabel {
                    GOLD
                } else {
                    BRIGHT_YELLOW
                };

                painted += draw_label_box(frame, palette, label_rect, &text, color, false);
            }
            ControlKind::Checkbox => {
                let checked = self.draft.bool_value(row.key).unwrap_or(false);
                let image = if checked {
                    assets.and_then(|assets| assets.checked.as_ref())
                } else {
                    assets.and_then(|assets| assets.unchecked.as_ref())
                };

                if let Some(image) = image {
                    painted += blit_simple(
                        frame,
                        palette,
                        image,
                        control_rect.ulx,
                        control_rect.uly,
                        true,
                    );
                }

                painted += draw_label_box(frame, palette, label_rect, &row.caption, GOLD, false);
            }
            ControlKind::Slider => {
                painted += draw_label_box(frame, palette, label_rect, &row.caption, GOLD, false);

                let value = self.draft.int_value(row.key).unwrap_or(0);
                let (min, max) = row.key.range();
                let value = value.clamp(min, max);

                if let Some(slider) = row.slider {
                    let screen = PixelRect::new(
                        WINDOW_ULX + slider.ulx,
                        WINDOW_ULY + slider.uly,
                        slider.width,
                        slider.height,
                    );

                    if let Some(slit) = assets.and_then(|assets| assets.slit.as_ref()) {
                        painted += blit_simple(frame, palette, slit, screen.ulx, screen.uly, true);
                    } else {
                        frame.fill_rect(screen, palette.rgba(0x18));
                        painted += 1;
                    }

                    if let Some(slide) = assets.and_then(|assets| assets.slide.as_ref()) {
                        let x = screen.ulx + value * SLIDER_SLIT_WIDTH / max
                            - i32::from(slide.width) / 2;
                        let y =
                            WINDOW_ULY + row.y + (SLIDER_ROW_HEIGHT - i32::from(slide.height)) / 2;

                        painted += blit_simple(frame, palette, slide, x, y, true);
                    }
                }
            }
            ControlKind::EditInt | ControlKind::EditStr => {
                painted += draw_label_box(frame, palette, label_rect, &row.caption, GOLD, false);

                let field = row.field.expect("edit field");
                let screen = PixelRect::new(
                    WINDOW_ULX + field.ulx,
                    WINDOW_ULY + field.uly,
                    field.width,
                    field.height,
                );
                let image = if row.key == PrefKey::PlayerName {
                    assets.and_then(|assets| assets.name.as_ref())
                } else {
                    assets.and_then(|assets| assets.edit.as_ref())
                };

                if let Some(image) = image {
                    painted += blit_simple(frame, palette, image, screen.ulx, screen.uly, true);
                } else {
                    frame.fill_rect(screen, palette.rgba(0x18));
                    painted += 1;
                }

                let editing = self
                    .editing
                    .and_then(|index| self.rows.get(index))
                    .is_some_and(|editing| editing.key == row.key);
                let text = if editing {
                    self.edit_buffer.clone()
                } else {
                    self.current_string(row.key)
                };
                let text = fit_text(&text, screen.width - 4, LABEL_FONT.font());

                painted += draw_text_gnw_centered(
                    frame,
                    screen,
                    LABEL_FONT.font(),
                    &text,
                    palette.rgba(EDIT_TEXT),
                )
                .max(0) as u32;

                if editing {
                    let width = LABEL_FONT.font().text_width(&text);
                    let x = screen.ulx + (screen.width - (width + 1)).max(0) / 2 + width + 1;
                    let y = screen.uly + 5;
                    frame.fill_rect(PixelRect::new(x, y, 1, 9), palette.rgba(EDIT_TEXT));
                    painted += 1;
                }
            }
        }

        painted
    }
    /// Draws the video rows (`SETUPPIC` only).
    ///
    /// The idiom is the dialog's own: a `GOLD` caption, the alternatives in
    /// `BRIGHT_YELLOW`, the running one inside a one-pixel box (the selector
    /// idiom of `GameConfigMenu::DrawSelector`). The `Resolution` row is one
    /// **cyclic** cell showing the running target (click/Space/Left/Right
    /// advances it); the anti-aliasing row keeps three cells and the three
    /// `Glow*` rows of `bloom-design.md` §4.2 keep their own cells — all of them
    /// are drawn dim while the running scale is `S = 1`, where there is no HD
    /// frame to smooth and nothing to glow.
    pub(crate) fn draw_video_rows(&self, frame: &mut RgbaBuffer, palette: &UiPalette) -> u32 {
        let mut painted = 0;

        // Row captions.
        for row in VideoRow::ALL {
            let label = video_label_rect(row);
            let caption = PixelRect::new(
                WINDOW_ULX + label.ulx,
                WINDOW_ULY + label.uly,
                label.width,
                label.height,
            );

            painted += draw_label_box(frame, palette, caption, row.label(), GOLD, false);
        }

        // `Resolution`: the cyclic cell.
        let local = video_resolution_rect();
        let rect = PixelRect::new(
            WINDOW_ULX + local.ulx,
            WINDOW_ULY + local.uly,
            local.width,
            local.height,
        );
        painted += draw_label_box(
            frame,
            palette,
            rect,
            &VideoRow::Resolution.current_caption(self.video),
            BRIGHT_YELLOW,
            false,
        );
        painted += draw_option_box(frame, palette, rect);

        // `Antialiasing` and the three `Glow*` rows: one cell per option, inert
        // at `S = 1`.
        for row in [
            VideoRow::AntiAliasing,
            VideoRow::Bloom,
            VideoRow::BloomIntensity,
            VideoRow::BloomRadius,
        ] {
            let enabled = row.is_enabled(self.video);
            let selected = row.selected(self.video).unwrap_or(0);
            // The oracle's match-setup screen draws every alternative in one
            // color and marks the chosen one with a box (`DrawSelector`); a
            // green fill with a green outline would merge the glyphs.
            let color = if enabled {
                BRIGHT_YELLOW
            } else {
                // Inert row: `S = 1` keeps the effect off, so the options are
                // shown, but greyed out in the field text color.
                (EDIT_TEXT, EDIT_TEXT, EDIT_TEXT)
            };

            for index in 0..row.option_count() {
                let local = video_option_rect(row, index);
                let rect = PixelRect::new(
                    WINDOW_ULX + local.ulx,
                    WINDOW_ULY + local.uly,
                    local.width,
                    local.height,
                );

                painted += draw_label_box(
                    frame,
                    palette,
                    rect,
                    &row.option_caption(index),
                    color,
                    false,
                );

                if enabled && index == selected {
                    painted += draw_option_box(frame, palette, rect);
                }
            }
        }

        // `GPU adapter`: one cyclic cell over `Auto` and the probed adapters.
        let local = video_adapter_rect(&self.adapters);
        let rect = PixelRect::new(
            WINDOW_ULX + local.ulx,
            WINDOW_ULY + local.uly,
            local.width,
            local.height,
        );
        painted += draw_label_box(
            frame,
            palette,
            rect,
            &self.adapter_caption(),
            BRIGHT_YELLOW,
            false,
        );
        painted += draw_option_box(frame, palette, rect);

        painted
    }
}

/// `OptionsMenu::Init` layout for the variant.
///
/// `debug` — the `invalid` debug section is enabled (debug build with
/// `settings["debug"]`): the in-game list starts 20 px higher (`window_uly = -20`),
/// the three read-only `options` labels are skipped and the `invalid` section is not
/// a stop, which is exactly how the six extra rows fit above the dialog buttons.
pub(crate) fn layout(variant: PreferencesVariant, debug: bool) -> Vec<Row> {
    let mut rows = Vec::new();
    let mut y = if debug && variant == PreferencesVariant::InGame {
        -20
    } else {
        20
    };
    let font_height = LABEL_FONT.height();

    for def in &DEFS {
        if !is_visible(variant, def.key) {
            continue;
        }

        if def.kind == ControlKind::Section {
            // `SETUPPIC` ends the list at the `preferences` section, `PREFSPIC` — at
            // `invalid` unless the debug section is enabled.
            let stop = match def.key {
                PrefKey::SectionPreferences => variant == PreferencesVariant::Setup,
                PrefKey::SectionInvalid => !debug,
                _ => false,
            };

            if stop {
                break;
            }

            y += 20;
            continue;
        }

        // With the debug section the three read-only `options` labels are dropped
        // (`OptionsMenu::Init`, `#if !defined(NDEBUG)`), which is where the room for
        // the debug rows comes from.
        if debug
            && matches!(
                def.key,
                PrefKey::PlayModeLabel | PrefKey::OpponentLabel | PrefKey::VictoryLabel
            )
        {
            continue;
        }

        if def.ulx == 25 {
            y += 20;
        }

        let row = build_row(def, y);

        if def.kind == ControlKind::Label {
            // `window_uly -= 20 - (Text_GetHeight() + 3)`.
            y -= 20 - (font_height + 3);
        }

        rows.push(row);
    }

    rows
}

pub(crate) fn build_row(def: &Def, y: i32) -> Row {
    let x = def.ulx;
    let caption = def.caption.to_string();
    let width = LABEL_FONT.font().text_width(def.caption);

    let label = match def.kind {
        ControlKind::Checkbox => PixelRect::new(x + 25, y - 2, 155, 24),
        ControlKind::Slider => PixelRect::new(x, y, 185, 20),
        ControlKind::EditInt | ControlKind::EditStr => PixelRect::new(x, y, 185, 20),
        ControlKind::Label => PixelRect::new(x, y, WINDOW_WIDTH - x, 20),
        ControlKind::Section => PixelRect::new(0, 0, 0, 0),
    };

    let (rect, slider, field) = match def.kind {
        ControlKind::Checkbox => (PixelRect::new(x, y, 18, 17), None, None),
        ControlKind::Slider => {
            let track_x = x + width + 10;
            let slider = PixelRect::new(track_x, y + 8, SLIDER_SLIT_WIDTH, 3);

            (PixelRect::new(x + width, y, 77, 20), Some(slider), None)
        }
        ControlKind::EditInt => {
            let field = PixelRect::new(x + width + 10, y + (20 - EDIT_H) / 2, EDIT_W, EDIT_H);

            (field, None, Some(field))
        }
        ControlKind::EditStr => {
            let (field_w, field_h) = if def.key == PrefKey::PlayerName {
                (NAME_W, NAME_H)
            } else {
                (EDIT_W, EDIT_H)
            };
            let field = PixelRect::new(x + width + 10, y + (20 - field_h) / 2, field_w, field_h);

            (field, None, Some(field))
        }
        ControlKind::Label => (label, None, None),
        ControlKind::Section => (PixelRect::new(0, 0, 0, 0), None, None),
    };

    Row {
        key: def.key,
        kind: def.kind,
        caption,
        x,
        y,
        label,
        rect,
        slider,
        field,
    }
}

/// `IsControlVisible`: graphics and network — only in `SETUPPIC`.
pub(crate) fn is_visible(variant: PreferencesVariant, key: PrefKey) -> bool {
    if matches!(
        key,
        PrefKey::EnhancedGraphics | PrefKey::HostAddress | PrefKey::HostPort
    ) {
        return variant == PreferencesVariant::Setup;
    }

    true
}

/// `Text_TextBox` label with `FontColor`: word wrap, vertical centering.
pub(crate) fn draw_label_box(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    rect: PixelRect,
    text: &str,
    color: (u8, u8, u8),
    centered: bool,
) -> u32 {
    let font = LABEL_FONT.font();
    let lines = wrap_gnw_text(text, rect.width);
    let max_lines = ((rect.height / LINE_HEIGHT).max(1)) as usize;
    let lines = &lines[..lines.len().min(max_lines)];
    let block = LINE_HEIGHT * lines.len() as i32;
    let mut y = rect.uly + ((rect.height + 1) - block).max(0) / 2;

    for line in lines {
        let x = if centered {
            rect.ulx + (rect.width - (font.text_width(line) + 1)).max(0) / 2
        } else {
            rect.ulx
        };

        draw_text_gnw_shadowed(
            frame,
            x,
            y,
            font,
            line,
            palette.rgba(color.0),
            palette.rgba(color.1),
            palette.rgba(color.2),
        );
        y += LINE_HEIGHT;
    }

    1
}

/// One-pixel box around the chosen video option — the selector idiom of the
/// oracle's own match-setup screen (`GameConfigMenu::DrawSelector`, color `0xFF`).
pub(crate) fn draw_option_box(frame: &mut RgbaBuffer, palette: &UiPalette, rect: PixelRect) -> u32 {
    let color = palette.rgba(0xFF);
    let x0 = rect.ulx - 2;
    let y0 = rect.uly - 1;
    let x1 = rect.ulx + rect.width + 1;
    let y1 = rect.uly + rect.height;
    let mut painted = 0;

    for x in x0..=x1 {
        frame.set(x, y0, color);
        frame.set(x, y1, color);
        painted += 2;
    }

    for y in y0..=y1 {
        frame.set(x0, y, color);
        frame.set(x1, y, color);
        painted += 2;
    }

    painted
}

/// Dialog button: `up` picture + `FONT5` label (`Button::SetCaption`).
pub(crate) fn draw_dialog_button(
    frame: &mut RgbaBuffer,
    palette: &UiPalette,
    pair: Option<&MenuButtonPair>,
    rect: PixelRect,
    label: &str,
) -> u32 {
    let screen = PixelRect::new(
        WINDOW_ULX + rect.ulx,
        WINDOW_ULY + rect.uly,
        rect.width,
        rect.height,
    );
    let mut painted = 0;

    if let Some(pair) = pair {
        painted += blit_simple(
            frame,
            palette,
            pair.image(false),
            screen.ulx,
            screen.uly,
            true,
        );
    } else {
        frame.fill_rect(screen, palette.rgba(0x12));
        painted += 1;
    }

    if !label.is_empty() {
        let font = LABEL_FONT.font();
        let width = font.text_width(label) + 1;
        let x = screen.ulx + (screen.width - width).max(0) / 2;
        let y = screen.uly + (screen.height - font.height()) / 2;

        painted += draw_text_gnw_shadowed(
            frame,
            x,
            y,
            font,
            label,
            palette.rgba(GOLD.0),
            palette.rgba(GOLD.1),
            palette.rgba(GOLD.2),
        )
        .max(0) as u32;
    }

    painted
}

/// Clipping of a long value by the field width.
pub(crate) fn fit_text(text: &str, max_width: i32, font: &max_render::text::GnwFont) -> String {
    if font.text_width(text) <= max_width {
        return text.to_string();
    }

    let mut out = text.to_string();

    while !out.is_empty() && font.text_width(&out) > max_width {
        out.pop();
    }

    out
}
