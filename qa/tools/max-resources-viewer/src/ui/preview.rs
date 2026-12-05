//! Preview raster of the selected record: scaling, panning and the frame border.
//!
//! Split from `ui` under HR-2.2; behaviour-neutral.

use super::*;

impl EditorState {
    pub(super) fn draw_preview(&mut self, frame: &mut RgbaBuffer) {
        let Some(info) = self.selected_info().cloned() else {
            draw_text_line(
                frame,
                PREVIEW_RECT.x + 12,
                PREVIEW_RECT.y + 12,
                "no selection",
                DIM,
            );
            return;
        };

        let title = if info.kind.is_image() {
            format!(
                "{} | {} | {}x{} | {} frames | zoom {}x",
                info.name,
                info.kind.as_str(),
                info.width,
                info.height,
                info.frame_count,
                self.zoom
            )
        } else {
            format!(
                "{} | non-image | {}",
                info.name,
                info.non_image.map(|kind| kind.as_str()).unwrap_or("?")
            )
        };

        if !info.kind.is_image() {
            draw_text_line(
                frame,
                PREVIEW_RECT.x + 16,
                PREVIEW_RECT.y + 40,
                "NON-IMAGE - preview disabled",
                DIM,
            );
            draw_text_line(
                frame,
                PREVIEW_RECT.x + 16,
                PREVIEW_RECT.y + 58,
                &format!(
                    "type: {}   {}",
                    info.non_image.map(|kind| kind.as_str()).unwrap_or("?"),
                    info.file_ref.as_deref().unwrap_or("")
                ),
                TEXT,
            );
            draw_text_line(
                frame,
                PREVIEW_RECT.x + 16,
                PREVIEW_RECT.y + 76,
                &format!("first bytes: {}", info.first_bytes_hex()),
                TEXT,
            );
            draw_text_line(
                frame,
                PREVIEW_RECT.x + 8,
                PREVIEW_RECT.y + 6,
                &fit(&title, PREVIEW_RECT.width - 16),
                ACCENT,
            );
            return;
        }

        let Some((_, image)) = self.preview.as_ref() else {
            return;
        };
        let image_width = image.width as i32;
        let image_height = image.height as i32;
        if image_width == 0 || image_height == 0 {
            return;
        }

        let view = PREVIEW_RECT.inset(4, 4);
        let view_top = view.y + 22;
        let scaled_width = image_width * self.zoom;
        let scaled_height = image_height * self.zoom;
        let base_x = if scaled_width > view.width {
            view.x + self.pan.0
        } else {
            view.x + (view.width - scaled_width) / 2 + self.pan.0
        };
        let base_y = if scaled_height > view.height - 22 {
            view_top + self.pan.1
        } else {
            view_top + (view.height - 22 - scaled_height) / 2 + self.pan.1
        };

        let clip = Rect::new(
            base_x.max(view.x),
            base_y.max(view_top),
            (base_x + scaled_width).min(view.right()) - base_x.max(view.x),
            (base_y + scaled_height).min(view.bottom()) - base_y.max(view_top),
        );
        let clip = Rect::new(
            clip.x,
            clip.y,
            clip.width.min(view.right() - clip.x),
            clip.height.min(view.bottom() - clip.y),
        );

        if clip.is_empty() {
            return;
        }

        for screen_y in clip.y..clip.bottom() {
            for screen_x in clip.x..clip.right() {
                let source_x = (screen_x - base_x) / self.zoom;
                let source_y = (screen_y - base_y) / self.zoom;
                if source_x < 0
                    || source_y < 0
                    || source_x >= image_width
                    || source_y >= image_height
                {
                    continue;
                }
                let Some(pixel) = image.pixel(source_x as u32, source_y as u32) else {
                    continue;
                };
                if pixel[3] == 0 {
                    continue;
                }
                let destination = frame.get(screen_x, screen_y).unwrap_or(Rgba::BLACK);
                let blended = if pixel[3] == 255 {
                    Rgba::rgb(pixel[0], pixel[1], pixel[2])
                } else {
                    blend(destination, pixel)
                };
                frame.set(screen_x, screen_y, blended);
            }
        }

        // A border around the image.
        let bounds = Rect::new(base_x, base_y, scaled_width, scaled_height);
        if bounds.right() > view.x && bounds.x < view.right() {
            stroke_rect(frame, bounds, Rgba::rgb(70, 84, 104));
        }

        // The title is drawn last so that the frames do not cover it.
        draw_text_line(
            frame,
            PREVIEW_RECT.x + 8,
            PREVIEW_RECT.y + 6,
            &fit(&title, PREVIEW_RECT.width - 16),
            ACCENT,
        );
    }
}

fn blend(destination: Rgba, source: [u8; 4]) -> Rgba {
    let alpha = u32::from(source[3]);
    let rest = 255 - alpha;
    let mix = |dst: u8, src: u8| ((u32::from(dst) * rest + u32::from(src) * alpha) / 255) as u8;

    Rgba::rgb(
        mix(destination.r, source[0]),
        mix(destination.g, source[1]),
        mix(destination.b, source[2]),
    )
}
