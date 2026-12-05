//! Story screen drawing: the text page, the OK button and the footer.
//!
//! Split from `story` under HR-2.2; behaviour-neutral.

use super::*;

impl StoryScreen {
    /// Draws the screen into the frame.
    ///
    /// `menu` is the loaded menu resource set; without it the screen still renders
    /// (text and diagnostics over a black background) — a visible fallback, never an
    /// empty frame.
    pub fn draw(
        &self,
        frame: &mut RgbaBuffer,
        menu: Option<&MenuAssets>,
        _mouse: Option<(i32, i32)>,
    ) -> u32 {
        if self.phase == StoryPhase::Video {
            if let (Some(video), Some(menu)) = (self.video.as_ref(), menu) {
                return video.draw(frame, menu);
            }
        }

        let mut painted = self.draw_background(frame, menu);

        if self.phase == StoryPhase::Text {
            painted += self.draw_text(frame, menu);
        }

        painted += self.draw_ok(frame, menu);
        painted += self.draw_footer(frame, menu);

        painted
    }
    /// Draws the story background or the menu briefing fallback.
    pub(crate) fn draw_background(&self, frame: &mut RgbaBuffer, menu: Option<&MenuAssets>) -> u32 {
        if let Some(background) = self.background.as_ref() {
            return draw_big_image(frame, background);
        }

        let Some(menu) = menu else {
            frame.fill(Rgba::BLACK);

            return 0;
        };

        if let Some(background) = menu.endgame_backgrounds.get(self.background_index) {
            return draw_big_image(frame, background);
        }

        if let Some(background) = menu.framepic.as_ref() {
            return draw_big_image(frame, background);
        }

        draw_big_image(frame, &menu.mainpic)
    }
    /// `Text_TypeWriter_TextBoxMultiLineWrapText`: every row is typed character by
    /// character (10 ms per character, `menu.cpp:795/816`). A `dt = 0` frame draws
    /// the complete page, so QA screenshots stay deterministic.
    ///
    /// Each character is drawn through `Text_TextLine` with `Fonts_BrightSilverColor`
    /// (`text.cpp:840`: `Text_TextLine(window, character, …, Fonts_BrightSilverColor)`),
    /// i.e. fill `0xA2` **plus** the outline `0xAC`/shadow `0xC7` relief — the typed
    /// text must not be a flat single-colour fill.
    pub(crate) fn draw_text(&self, frame: &mut RgbaBuffer, menu: Option<&MenuAssets>) -> u32 {
        let font = GnwFontId::Font1.font();
        let line_height = font.line_height();
        let rows = self.visible_rows();

        if rows.is_empty() {
            return 0;
        }

        let top = STORY_TEXT_RECT.uly
            + (STORY_TEXT_HEIGHT + 1 - rows.len() as i32 * line_height).max(0) / 2;
        let (base, outline, shadow) = match menu {
            Some(menu) => (
                menu.palette.rgba(SILVER.0),
                menu.palette.rgba(SILVER.1),
                menu.palette.rgba(SILVER.2),
            ),
            None => (
                Rgba::rgb(SILVER.0, SILVER.0, SILVER.0),
                Rgba::rgb(SILVER.1, SILVER.1, SILVER.1),
                Rgba::rgb(SILVER.2, SILVER.2, SILVER.2),
            ),
        };
        // Complete page until the first positive `dt` (deterministic freeze-frame).
        let mut budget = if self.typing_started {
            self.typed
        } else {
            usize::MAX
        };
        let mut painted = 0u32;

        for (row, line) in rows.iter().enumerate() {
            if line.is_empty() || budget == 0 {
                continue;
            }

            let shown: String = if budget >= line.chars().count() {
                line.clone()
            } else {
                line.chars().take(budget).collect()
            };

            budget = budget.saturating_sub(line.chars().count());

            painted += draw_text_gnw_shadowed(
                frame,
                STORY_TEXT_RECT.ulx,
                top + row as i32 * line_height,
                font,
                &shown,
                base,
                outline,
                shadow,
            )
            .max(0) as u32;
        }

        painted
    }
    /// `ENDOK` at (293,458) labelled "OK".
    pub(crate) fn draw_ok(&self, frame: &mut RgbaBuffer, menu: Option<&MenuAssets>) -> u32 {
        let font = GnwFontId::Font5.font();
        let (base, outline, shadow) = match menu {
            Some(menu) => (
                menu.palette.rgba(SILVER.0),
                menu.palette.rgba(0x00),
                menu.palette.rgba(0x00),
            ),
            None => (
                Rgba::rgb(SILVER.0, SILVER.1, SILVER.2),
                Rgba::BLACK,
                Rgba::BLACK,
            ),
        };
        let mut painted = 0u32;

        match menu {
            Some(menu) => {
                if let Some(pair) = menu.endok.as_ref() {
                    painted += blit_simple(
                        frame,
                        &menu.palette,
                        pair.image(false),
                        STORY_OK.ulx,
                        STORY_OK.uly,
                        true,
                    );
                } else {
                    frame.fill_rect(STORY_OK, Rgba::rgb(24, 28, 34));
                }
            }
            None => {
                frame.fill_rect(STORY_OK, Rgba::rgb(24, 28, 34));
            }
        }

        painted += draw_text_gnw_centered_shadowed(
            frame,
            STORY_OK,
            font,
            STORY_OK_CAPTION,
            base,
            outline,
            shadow,
        )
        .max(0) as u32;

        painted
    }
    /// Page counter and the visible fallback diagnostics.
    pub(crate) fn draw_footer(&self, frame: &mut RgbaBuffer, menu: Option<&MenuAssets>) -> u32 {
        let font = GnwFontId::Font5.font();
        let mut painted = 0u32;

        // The page counter/hint and the diagnostics panel are port chrome (the
        // oracle's story screen has neither): drawn only with `--debug-text`.
        if self.page_count() > 1 && crate::debug_text::enabled() {
            let green = match menu {
                Some(menu) => menu.palette.rgba(GREEN),
                None => Rgba::rgb(0, 0, 0),
            };
            let text = format!("Page {}/{} (Up/Down)", self.page + 1, self.page_count());

            painted += draw_text_gnw(
                frame,
                STORY_PAGE_LINE.ulx,
                STORY_PAGE_LINE.uly,
                font,
                &clean_status(&text),
                green,
            )
            .max(0) as u32;
        }

        if !self.diagnostics.is_empty() && crate::debug_text::enabled() {
            let silver = match menu {
                Some(menu) => menu.palette.rgba(SILVER.0),
                None => Rgba::rgb(SILVER.0, SILVER.1, SILVER.2),
            };
            let text = clean_status(&self.diagnostics.join("; "));
            let text = truncate_to_width(font, &text, STORY_STATUS.width);

            // The panel keeps the diagnostics readable over any background
            // (deviation: the oracle has no status line here).
            frame.fill_rect(STORY_STATUS, Rgba::BLACK);
            painted += draw_text_gnw(
                frame,
                STORY_STATUS.ulx + 2,
                STORY_STATUS.uly + 2,
                font,
                &text,
                silver,
            )
            .max(0) as u32;
        }

        painted
    }
}
