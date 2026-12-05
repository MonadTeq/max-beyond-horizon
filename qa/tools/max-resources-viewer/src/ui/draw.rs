//! Frame composition: the header, the list, the metadata block and the scrollbar.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

impl EditorState {
    /// The complete interface frame.
    pub fn compose(&mut self) -> RgbaBuffer {
        let _ = self.ensure_preview();

        let mut frame = RgbaBuffer::filled(FRAME_WIDTH, FRAME_HEIGHT, BG);
        let stats = self.stats();

        // The title.
        draw_text_line(&mut frame, 12, 8, "M.A.X.  MAX.RES resource editor", ACCENT);
        draw_text_line(
            &mut frame,
            12,
            30,
            &format!(
                "{} entries | {} images | {} non-image",
                stats.entries, stats.images, stats.non_images
            ),
            DIM,
        );
        draw_text_line(
            &mut frame,
            820,
            10,
            &format!("shown {}/{}", self.rows.len(), self.infos.len()),
            TEXT,
        );
        draw_text_line(
            &mut frame,
            820,
            28,
            &format!(
                "selected {}",
                self.selected_info()
                    .map(|info| info.name.as_str())
                    .unwrap_or("-")
            ),
            DIM,
        );

        // The filter field and the list — with max_render::ui widgets.
        let filter = TextBox::with_value(
            "Filter",
            self.filter.clone(),
            "substring (F3)",
            self.filter_rect(),
        )
        .with_max_chars(40);
        let mut ui = UiState::new(vec![
            Widget::TextBox(filter),
            Widget::ListBox(self.list.clone()),
        ]);
        let mut theme = UiTheme::default();
        theme.background = Rgba::TRANSPARENT;
        theme.panel = PANEL;
        theme.border = BORDER;
        theme.text = TEXT;
        theme.text_disabled = DIM;
        theme.accent = ACCENT;
        theme.selection = Rgba::rgb(62, 96, 150);
        theme.selection_text = Rgba::rgb(255, 255, 255);
        ui.theme = theme;

        if self.search_focus {
            ui.focus = Some(0);
        } else if self.list.rect.contains(self.mouse) {
            ui.hover = Some(1);
        }

        max_render::ui::render_ui(&mut frame, &ui);

        self.draw_scrollbar(&mut frame);

        // The preview.
        frame.fill_rect(PREVIEW_RECT.into(), PANEL);
        stroke_rect(&mut frame, PREVIEW_RECT, BORDER);
        let view = PREVIEW_RECT.inset(4, 4);
        checkerboard(
            &mut frame,
            Rect::new(view.x, view.y + 22, view.width, view.height - 22),
        );
        self.draw_preview(&mut frame);

        // Metadata.
        frame.fill_rect(META_RECT.into(), PANEL);
        stroke_rect(&mut frame, META_RECT, BORDER);
        self.draw_metadata(&mut frame);

        // The hint/status.
        let hint = "Up/Down select | PgUp/PgDn page | +/- zoom | 0 reset | F5 fit | F3 search | wheel/drag pan | F12 screenshot | Esc quit";
        draw_text_line(
            &mut frame,
            12,
            FOOTER_Y - 4,
            &fit(hint, FRAME_WIDTH as i32 - 24),
            DIM,
        );
        if !self.status.is_empty() {
            draw_text_line(
                &mut frame,
                12,
                FOOTER_Y - 16,
                &fit(&self.status, FRAME_WIDTH as i32 - 24),
                ACCENT,
            );
        }

        frame
    }

    fn draw_scrollbar(&self, frame: &mut RgbaBuffer) {
        if self.rows.len() <= self.list.visible_rows() {
            return;
        }

        let track = Rect::new(
            self.list.rect.right() - 9,
            self.list.rect.y + 2,
            7,
            self.list.rect.height - 4,
        );
        frame.fill_rect(track.into(), Rgba::rgb(38, 46, 60));

        let visible = self.list.visible_rows().max(1);
        let thumb_height = ((track.height as f32 * visible as f32 / self.rows.len() as f32).round()
            as i32)
            .clamp(12, track.height);
        let max_scroll = self.rows.len().saturating_sub(visible).max(1) as f32;
        let offset = (track.height - thumb_height) as f32 * self.list.scroll as f32 / max_scroll;
        let thumb = Rect::new(
            track.x + 1,
            track.y + offset.round() as i32,
            track.width - 2,
            thumb_height,
        );
        frame.fill_rect(thumb.into(), Rgba::rgb(132, 154, 190));
    }

    fn draw_metadata(&self, frame: &mut RgbaBuffer) {
        let Some(info) = self.selected_info() else {
            return;
        };

        let mut lines: Vec<(String, Rgba)> = Vec::new();
        lines.push((
            format!(
                "{}   #{} / {}   kind: {}   category: {}",
                info.name,
                info.index + 1,
                self.infos.len(),
                info.kind.as_str(),
                info.category.as_str()
            ),
            TEXT,
        ));
        lines.push((
            format!(
                "offset 0x{:08X}   size {} bytes   frame {}x{}   frame_count {}   palette {}",
                info.offset,
                info.size,
                info.width,
                info.height,
                info.frame_count,
                info.palette.as_str()
            ),
            TEXT,
        ));
        lines.push((
            format!(
                "ulx/uly {}/{}   transparent {}   frame sizes {}",
                info.ulx,
                info.uly,
                info.transparent
                    .map(|value| value.to_string())
                    .unwrap_or_else(|| "-".to_string()),
                info.frame_size_range()
            ),
            DIM,
        ));

        if let Some(kind) = info.non_image {
            lines.push((
                format!(
                    "non-image type: {}   ref: {}",
                    kind.as_str(),
                    info.file_ref.as_deref().unwrap_or("-")
                ),
                ACCENT,
            ));
            lines.push((
                format!(
                    "first bytes: {}   (offset 0x{:08X})",
                    info.first_bytes_hex(),
                    info.offset
                ),
                TEXT,
            ));
        } else {
            lines.push((
                format!(
                    "strip/export: {}   category {}",
                    info.file_name(),
                    info.category.dir().unwrap_or("-")
                ),
                ACCENT,
            ));
            if info.frame_count > 1 {
                lines.push((
                    format!(
                        "frames: {} in a horizontal strip, aligned by hot spot",
                        info.frame_count
                    ),
                    DIM,
                ));
            }
        }

        for (index, (line, color)) in lines.iter().enumerate() {
            let y = META_RECT.y + 8 + index as i32 * 12;
            if y + GLYPH_HEIGHT > META_RECT.bottom() {
                break;
            }
            draw_text_line(
                frame,
                META_RECT.x + 8,
                y,
                &fit(line, META_RECT.width - 16),
                *color,
            );
        }
    }
}

fn checkerboard(frame: &mut RgbaBuffer, rect: Rect) {
    for y in rect.y..rect.bottom() {
        for x in rect.x..rect.right() {
            let color = if ((x / 8) + (y / 8)) % 2 == 0 {
                CHECKER_A
            } else {
                CHECKER_B
            };
            frame.set(x, y, color);
        }
    }
}
