//! Story text layout: wrapping, truncation and the OK rect.
//!
//! Split from `story` under HR-2.2; behaviour-neutral.

use super::*;

/// `ENDOK` hit (`StoryScreen::input` uses it for the click).
pub fn ok_at(x: i32, y: i32) -> bool {
    STORY_OK.contains(x, y)
}

/// Wraps `text` to [`STORY_TEXT_WIDTH`] with `GNW_TEXT_FONT_1` (`Text_SplitText`).
pub fn wrap_story_text(text: &str) -> Vec<String> {
    let font = GnwFontId::Font1.font();
    let mut lines = Vec::new();

    for paragraph in text.split('\n') {
        let mut line = String::new();

        for word in paragraph.split_whitespace() {
            let candidate = if line.is_empty() {
                word.to_string()
            } else {
                format!("{line} {word}")
            };

            if font.text_width(&candidate) > STORY_TEXT_WIDTH && !line.is_empty() {
                lines.push(clean_status(&line));
                line = word.to_string();
            } else {
                line = candidate;
            }
        }

        lines.push(clean_status(&line));
    }

    // The shipped descriptors end with blank lines (`…\n\n`); they are paragraph
    // separators, not an empty page. `Text_SplitText` drops the trailing rows too.
    while lines.last().is_some_and(|line| line.is_empty()) {
        lines.pop();
    }

    lines
}

/// Cuts `text` so it fits `width` pixels of `font`, appending an ellipsis.
pub(crate) fn truncate_to_width(
    font: &max_render::text::GnwFont,
    text: &str,
    width: i32,
) -> String {
    if font.text_width(text) <= width {
        return text.to_string();
    }

    let mut output = String::new();

    for character in text.chars() {
        let mut candidate = output.clone();
        candidate.push(character);

        if font.text_width(&format!("{candidate}...")) > width {
            break;
        }

        output = candidate;
    }

    output.push_str("...");

    output
}
